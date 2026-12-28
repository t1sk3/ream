//! What a copy of a sealed project remembers between syncs.

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use loro::VersionVector;
use ream_project::manage;
use serde::{Deserialize, Serialize};

use super::{
    Vault, Written,
    crypto::{Keyring, hex},
    hash_of,
    store::write_through,
    tree::Tree,
};
use crate::{FileId, ProjectId, SharedText, comments::Comment};

/// As every Ream since 0.8.0 reads and writes it.
#[derive(Serialize, Deserialize)]
struct Saved {
    project: ProjectId,
    root: PathBuf,
    me: u64,
    count: u64,
    keys: Keyring,
    tree: Vec<u8>,
    texts: Vec<(FileId, Vec<u8>)>,
    seen: BTreeSet<String>,
    written: BTreeMap<FileId, Written>,
    sent_tree: Vec<u8>,
    sent_texts: Vec<(FileId, Vec<u8>)>,
    sent_comments: BTreeMap<u64, [u8; 32]>,
}

/// Stands behind [`Saved`] since 0.11. Older versions stop reading before it,
/// and leave it out when they save.
#[derive(Serialize, Deserialize)]
struct Since011 {
    landed: Vec<(FileId, Vec<u8>)>,
    unsent: BTreeSet<String>,
    locked: BTreeSet<String>,
    news_for_editor: Vec<Comment>,
}

type Versions = BTreeMap<FileId, VersionVector>;

fn read_versions(all: Vec<(FileId, Vec<u8>)>) -> Versions {
    all.into_iter()
        .filter_map(|(id, it)| Some((id, VersionVector::decode(&it).ok()?)))
        .collect()
}

fn write_versions(all: &Versions) -> Vec<(FileId, Vec<u8>)> {
    all.iter().map(|(id, it)| (*id, it.encode())).collect()
}

impl Vault {
    /// Goes on from the last time.
    pub fn open(state: &Path) -> Result<Self> {
        let bytes = fs::read(state).with_context(|| state.display().to_string())?;
        let (saved, rest) =
            postcard::take_from_bytes::<Saved>(&bytes).context("the copy cannot be read")?;
        let more = postcard::from_bytes::<Since011>(rest).ok();
        let texts = saved
            .texts
            .iter()
            .map(|(id, snapshot)| anyhow::Ok((*id, SharedText::from_snapshot(snapshot)?)));
        let mut this = Self {
            project: saved.project,
            root: saved.root,
            state: state.to_path_buf(),
            me: saved.me,
            count: saved.count,
            keys: saved.keys,
            tree: Tree::from_snapshot(&saved.tree)?,
            texts: texts.collect::<Result<_>>()?,
            seen: saved.seen,
            waiting: BTreeMap::new(),
            locked: BTreeSet::new(),
            damaged: BTreeSet::new(),
            round: 0,
            unreadable: BTreeMap::new(),
            written: saved.written,
            landed: Versions::new(),
            sent_tree: VersionVector::decode(&saved.sent_tree).unwrap_or_default(),
            sent_texts: read_versions(saved.sent_texts),
            sent_comments: saved.sent_comments,
            unsent: BTreeSet::new(),
            news_for_editor: Vec::new(),
            is_unsaved: false,
            last_saved: Cell::new(None),
            discard: manage::move_to_trash,
        };
        match more {
            Some(more) => {
                this.landed = read_versions(more.landed);
                this.unsent = more.unsent;
                this.locked = more.locked;
                this.news_for_editor = more.news_for_editor;
            }
            None => this.repair(),
        }
        Ok(this)
    }

    /// Ream before 0.11 could take a change for sent that never arrived, and
    /// one for read that was not. So once, all that we have goes out again,
    /// and all that the store has is read again. Whoever has it already loses
    /// nothing and gets nothing twice.
    fn repair(&mut self) {
        self.sent_tree = VersionVector::default();
        self.sent_texts.clear();
        self.sent_comments.clear();
        self.seen.clear();
        // Those versions saved only after writing the files.
        let texts = self.texts.iter();
        self.landed = texts.map(|(id, it)| (*id, it.version())).collect();
        for (id, entry) in self.tree.entries() {
            let written = self.written.get(&id).map(|it| hex(&it.hash));
            if let Some(blob) = entry.blob.filter(|it| Some(&it.hash) == written.as_ref()) {
                self.unsent.insert(blob.name);
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let texts = self
            .texts
            .iter()
            .map(|(id, text)| Ok((*id, text.snapshot()?)));
        let saved = Saved {
            project: self.project,
            root: self.root.clone(),
            me: self.me,
            count: self.count,
            keys: self.keys.clone(),
            tree: self.tree.snapshot()?,
            texts: texts.collect::<Result<_>>()?,
            seen: self.seen.clone(),
            written: self.written.clone(),
            sent_tree: self.sent_tree.encode(),
            sent_texts: write_versions(&self.sent_texts),
            sent_comments: self.sent_comments.clone(),
        };
        let more = Since011 {
            landed: write_versions(&self.landed),
            unsent: self.unsent.clone(),
            locked: self.locked.clone(),
            news_for_editor: self.news_for_editor.clone(),
        };
        let bytes = postcard::to_extend(&more, postcard::to_stdvec(&saved)?)?;
        let hash = hash_of(&bytes);
        if self.last_saved.get() == Some(hash) && self.state.is_file() {
            return Ok(());
        }
        if let Some(folder) = self.state.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.state.with_extension("new");
        write_private(&new, &bytes)?;
        fs::rename(new, &self.state).context("cannot remember the project")?;
        self.last_saved.set(Some(hash));
        Ok(())
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    Ok(write_through(options.open(path)?, bytes)?)
}

/// Leaves the state as a Ream before 0.11 would have written it, after it read
/// the one that is there.
#[cfg(test)]
pub(super) fn save_as_before_011(state: &Path) {
    let saved: Saved = postcard::from_bytes(&fs::read(state).unwrap()).unwrap();
    fs::write(state, postcard::to_stdvec(&saved).unwrap()).unwrap();
}
