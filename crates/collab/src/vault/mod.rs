//! A project whose changes travel sealed, so that whatever keeps or passes
//! them on cannot read them. There is no host: every copy works out the same
//! names by itself, and changes may arrive in any order.

mod crypto;
pub mod nearby;
mod store;
mod tree;
mod writer;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use loro::VersionVector;
use ream_project::{Entry as DiskEntry, TextFile, manage, scan};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

pub use crypto::{Key, Keyring};
pub use store::{FolderStore, Store, is_plain};
use tree::{Blob, Tree};
use writer::Writer;

use crate::{
    FileId, ProjectId, SharedText,
    comments::{Comment, Comments},
    is_safe_path,
    renames::{bring_rest, is_behind_link, seen_on_disk},
    version::is_newer,
};

/// Larger files are left out, as in sessions.
const MAX_FILE: u64 = 40_000_000;

/// What was on disk the last time that we looked or wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Written {
    path: String,
    hash: [u8; 32],
}

/// One person's sealed changes.
#[derive(Default, Serialize, Deserialize)]
struct Change {
    tree: Option<Vec<u8>>,
    texts: Vec<(FileId, Vec<u8>)>,
    /// Those that are new or changed here, whole: they merge by themselves.
    comments: Vec<Comment>,
}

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

/// What became of someone's change.
enum Read {
    /// With the comments in it, which are for the editor.
    Taken(Vec<Comment>),
    /// Only a Ream of this version can read it.
    Needs(String),
}

const INVITE_PREFIX: &str = "ream-sealed-";

/// Lets someone into a sealed project. Whoever has it can read everything, so
/// it goes only to people the project is shared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    pub project: ProjectId,
    pub name: String,
    pub key: Key,
    /// Where the server is, for a project on one.
    pub server: Option<String>,
}

impl Invitation {
    pub fn to_text(&self) -> Result<String> {
        use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
        let bytes = postcard::to_stdvec(self)?;
        Ok(format!(
            "{INVITE_PREFIX}{}",
            BASE64_URL_SAFE_NO_PAD.encode(bytes)
        ))
    }

    pub fn is_one(text: &str) -> bool {
        text.trim().starts_with(INVITE_PREFIX)
    }

    pub fn parse(text: &str) -> Result<Self> {
        use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
        let text: String = text.split_whitespace().collect();
        let text = text.strip_prefix(INVITE_PREFIX).context("not an invite")?;
        let bytes = BASE64_URL_SAFE_NO_PAD
            .decode(text)
            .context("the invite is damaged")?;
        postcard::from_bytes(&bytes).context("the invite is damaged")
    }
}

/// What a sync did here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Synced {
    /// Our changes went out.
    pub sent: bool,
    /// Files on disk that others changed, added, moved or removed.
    pub changed: Vec<PathBuf>,
    /// Files that are not here yet, because their content is still on its way.
    pub missing: usize,
    /// Comments that others added or changed, to merge into
    /// `.ream/comments.json`. The vault leaves that file to the editor,
    /// which may be changing it at the same time.
    pub comments: Vec<Comment>,
    /// The change that went out, by its name, for [`nearby::Nearby::pass`].
    pub sent_change: Option<(String, Vec<u8>)>,
    /// The newest version of Ream that wrote changes which this one cannot
    /// read. They are taken once this one is new enough.
    pub needs: Option<String>,
}

/// This computer's copy of a sealed project.
pub struct Vault {
    project: ProjectId,
    root: PathBuf,
    /// Where we remember everything between syncs.
    state: PathBuf,
    /// Our changes are named after this, and counted.
    me: u64,
    count: u64,
    keys: Keyring,
    tree: Tree,
    texts: BTreeMap<FileId, SharedText>,
    /// Changes that we have taken.
    seen: BTreeSet<String>,
    /// Changes that need a newer Ream, with its version. Not remembered on
    /// disk, so that the newer one takes them.
    unreadable: BTreeMap<String, String>,
    written: BTreeMap<FileId, Written>,
    sent_tree: VersionVector,
    sent_texts: BTreeMap<FileId, VersionVector>,
    /// How each comment was when we last sent or got it.
    sent_comments: BTreeMap<u64, [u8; 32]>,
    /// Contents to send with the next change.
    pending: Vec<(String, Vec<u8>)>,
    /// Gets rid of a file that someone else deleted.
    pub discard: fn(&Path) -> io::Result<()>,
}

impl Vault {
    /// A new sealed project from what is in `root`.
    pub fn create(root: &Path, state: &Path, key: Key) -> Result<Self> {
        let mut project = ProjectId::default();
        getrandom::fill(&mut project).context("no random numbers")?;
        Self::join(project, root, state, key)
    }

    /// Our copy of someone else's, in `root`, which may have files already.
    pub fn join(project: ProjectId, root: &Path, state: &Path, key: Key) -> Result<Self> {
        let mut me = [0; 8];
        getrandom::fill(&mut me).context("no random numbers")?;
        Ok(Self {
            project,
            root: root.to_path_buf(),
            state: state.to_path_buf(),
            me: u64::from_le_bytes(me),
            count: 0,
            keys: Keyring::new(key),
            tree: Tree::new(),
            texts: BTreeMap::new(),
            seen: BTreeSet::new(),
            unreadable: BTreeMap::new(),
            written: BTreeMap::new(),
            sent_tree: VersionVector::default(),
            sent_texts: BTreeMap::new(),
            sent_comments: BTreeMap::new(),
            pending: Vec::new(),
            discard: manage::move_to_trash,
        })
    }

    /// Goes on from the last time.
    pub fn open(state: &Path) -> Result<Self> {
        let bytes = fs::read(state).with_context(|| state.display().to_string())?;
        let saved: Saved = postcard::from_bytes(&bytes).context("the copy cannot be read")?;
        let texts = saved
            .texts
            .iter()
            .map(|(id, snapshot)| anyhow::Ok((*id, SharedText::from_snapshot(snapshot)?)));
        let versions = |all: Vec<(FileId, Vec<u8>)>| {
            all.into_iter()
                .filter_map(|(id, it)| Some((id, VersionVector::decode(&it).ok()?)))
                .collect()
        };
        Ok(Self {
            project: saved.project,
            root: saved.root,
            state: state.to_path_buf(),
            me: saved.me,
            count: saved.count,
            keys: saved.keys,
            tree: Tree::from_snapshot(&saved.tree)?,
            texts: texts.collect::<Result<_>>()?,
            seen: saved.seen,
            unreadable: BTreeMap::new(),
            written: saved.written,
            sent_tree: VersionVector::decode(&saved.sent_tree).unwrap_or_default(),
            sent_texts: versions(saved.sent_texts),
            sent_comments: saved.sent_comments,
            pending: Vec::new(),
            discard: manage::move_to_trash,
        })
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
            sent_texts: self
                .sent_texts
                .iter()
                .map(|(id, it)| (*id, it.encode()))
                .collect(),
            sent_comments: self.sent_comments.clone(),
        };
        if let Some(folder) = self.state.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.state.with_extension("new");
        write_private(&new, &postcard::to_stdvec(&saved)?)?;
        fs::rename(new, &self.state).context("cannot remember the project")
    }

    pub fn project(&self) -> ProjectId {
        self.project
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn keys(&self) -> &Keyring {
        &self.keys
    }

    /// For people to join, with the newest key.
    pub fn invitation(&self) -> Invitation {
        let name = self.root.file_name().unwrap_or_default();
        Invitation {
            project: self.project,
            name: name.to_string_lossy().into_owned(),
            key: self.keys.newest().clone(),
            server: None,
        }
    }

    /// Takes a newer key from a new invite.
    pub fn add_key(&mut self, key: Key) -> Result<()> {
        self.keys.add(key);
        self.save()
    }

    /// Seals everything again with a new key, for those who have it. Whoever
    /// only has the old ones cannot read what comes from now on.
    pub fn rotate(&mut self, key: Key) -> Result<()> {
        self.keys.add(key);
        self.sent_tree = VersionVector::default();
        self.sent_texts.clear();
        let layout = self.tree.layout();
        for (id, entry) in self.tree.entries() {
            let (Some(blob), Some(path)) = (entry.blob, layout.get(&id)) else {
                continue;
            };
            let Ok(bytes) = fs::read(self.root.join(path)) else {
                continue;
            };
            if crypto::hex(&hash_of(&bytes)) == blob.hash {
                let mut pending = std::mem::take(&mut self.pending);
                let blob = self.blob_for(&bytes, &mut pending);
                self.pending = pending;
                self.tree.set_blob(id, &blob)?;
            }
        }
        self.save()
    }

    /// Exchanges changes with the others: ours go out, theirs come in and are
    /// written to disk.
    pub fn sync(&mut self, store: &dyn Store) -> Result<Synced> {
        self.sync_with(store, Vec::new())
    }

    /// Our number, which names the changes from here.
    pub fn writer(&self) -> u64 {
        self.me
    }

    /// Like [`Vault::sync`], also with sealed changes that others passed
    /// straight to us. They reach the store too, later, and are then known.
    pub fn sync_with(
        &mut self,
        store: &dyn Store,
        arrived: Vec<(String, Vec<u8>)>,
    ) -> Result<Synced> {
        let mut synced = Synced::default();
        let mut blobs = std::mem::take(&mut self.pending);
        blobs.extend(self.look_at_disk()?);
        let key = self.keys.newest().clone();
        for (name, content) in blobs {
            if !store.has_blob(&name)? {
                store.add_blob(&name, &key.seal(&content)?)?;
            }
        }
        // Unreadable comments are left alone, and not sent.
        let mut comments = Comments::load(&self.root).ok();
        if let Some(change) = self.news(comments.as_ref())? {
            self.count += 1;
            let name = format!("{:016x}-{:08}", self.me, self.count);
            let sealed = key.seal(&writer::sign(postcard::to_stdvec(&change)?))?;
            store.add_change(&name, &sealed)?;
            self.seen.insert(name.clone());
            synced.sent = true;
            synced.sent_change = Some((name, sealed));
        }
        // Only after looking at the disk, so that their changes are not
        // taken for ours.
        let arrived = arrived.into_iter().filter(|(name, _)| is_plain(name));
        let stored = store.changes()?.into_iter().map(|name| (name, None));
        let all: Vec<_> = arrived
            .map(|(name, it)| (name, Some(it)))
            .chain(stored)
            .collect();
        for (name, sealed) in all {
            if self.seen.contains(&name) || self.unreadable.contains_key(&name) {
                continue;
            }
            let sealed = match sealed {
                Some(sealed) => sealed,
                None => store.read_change(&name)?,
            };
            // Perhaps from before we were let in, or damaged: others go on.
            if let Ok(plain) = self.keys.open(&sealed) {
                let theirs = match self.take_plain(&plain)? {
                    Read::Taken(theirs) => theirs,
                    Read::Needs(ream) => {
                        self.unreadable.insert(name, ream);
                        continue;
                    }
                };
                if let Some(comments) = &mut comments {
                    // As they will be once merged, so that they do not go back.
                    for comment in comments.merge(theirs.clone()) {
                        self.sent_comments.insert(comment.id, fingerprint(&comment));
                    }
                }
                synced.comments.extend(theirs);
            }
            self.seen.insert(name);
        }
        let keys = self.keys.clone();
        let fetch = |name: &str| -> Result<Option<Vec<u8>>> {
            match store.read_blob(name)? {
                Some(sealed) => Ok(Some(keys.open(&sealed)?)),
                None => Ok(None),
            }
        };
        let (changed, missing) = self.write_disk(fetch)?;
        (synced.changed, synced.missing) = (changed, missing);
        for ream in self.unreadable.values() {
            if !matches!(&synced.needs, Some(it) if !is_newer(ream, it)) {
                synced.needs = Some(ream.clone());
            }
        }

        self.save()?;
        Ok(synced)
    }

    fn take_plain(&mut self, plain: &[u8]) -> Result<Read> {
        let writer = Writer::of(plain);
        let is_ahead = writer.as_ref().is_some_and(Writer::is_ahead);
        let newer = writer.and_then(Writer::newer);
        if let (true, Some(ream)) = (is_ahead, &newer) {
            return Ok(Read::Needs(ream.clone()));
        }
        let Ok(mut change) = postcard::from_bytes::<Change>(plain) else {
            return Ok(newer.map_or(Read::Taken(Vec::new()), Read::Needs));
        };
        let comments = std::mem::take(&mut change.comments);
        match (self.take(change), newer) {
            (Ok(()), _) => Ok(Read::Taken(comments)),
            // What was taken of it does no harm the second time.
            (Err(_), Some(ream)) => Ok(Read::Needs(ream)),
            (Err(error), None) => Err(error),
        }
    }

    fn take(&mut self, change: Change) -> Result<()> {
        if let Some(update) = change.tree {
            self.tree.import(&update)?;
        }
        for (id, update) in change.texts {
            match self.texts.get_mut(&id) {
                Some(text) => drop(text.import(&update)?),
                None => {
                    self.texts.insert(id, SharedText::from_snapshot(&update)?);
                }
            }
        }
        Ok(())
    }

    /// What changed here since the last time, for the others.
    fn news(&mut self, comments: Option<&Comments>) -> Result<Option<Change>> {
        let mut change = Change {
            tree: self.tree.news_for(&self.sent_tree)?,
            texts: Vec::new(),
            comments: Vec::new(),
        };
        for comment in comments.map(Comments::all).unwrap_or_default() {
            let now = fingerprint(comment);
            if self.sent_comments.insert(comment.id, now) != Some(now) {
                change.comments.push(comment.clone());
            }
        }
        self.sent_tree = self.tree.version();
        for (id, text) in &self.texts {
            let sent = self.sent_texts.entry(*id).or_default();
            if let Some(update) = text.news_for(sent)? {
                change.texts.push((*id, update));
                *sent = text.version();
            }
        }
        let is_empty =
            change.tree.is_none() && change.texts.is_empty() && change.comments.is_empty();
        Ok((!is_empty).then_some(change))
    }

    fn name_of(&self, file: &Path) -> Option<String> {
        let parts: Option<Vec<_>> = file
            .strip_prefix(&self.root)
            .ok()?
            .components()
            .map(|part| part.as_os_str().to_str())
            .collect();
        Some(parts?.join("/")).filter(|it| is_safe_path(it))
    }

    fn files_on_disk(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        let mut entries = scan(&self.root);
        while let Some(DiskEntry { path, children, .. }) = entries.pop() {
            match children {
                Some(children) => entries.extend(children),
                None => {
                    let is_plain = fs::symlink_metadata(&path)
                        .is_ok_and(|it| it.is_file() && it.len() <= MAX_FILE);
                    if let Some(name) = self.name_of(&path).filter(|_| is_plain) {
                        files.insert(name, path);
                    }
                }
            }
        }
        files
    }

    /// Takes over what the user did on disk. Returns the new content of files
    /// that are not text, by the names under which they are kept.
    fn look_at_disk(&mut self) -> Result<Vec<(String, Vec<u8>)>> {
        let mut blobs = Vec::new();
        let mut disk = self.files_on_disk();
        let entries = self.tree.entries();
        let mut missing = Vec::new();
        for (id, written) in self.written.clone() {
            let Some(entry) = entries.get(&id).filter(|it| !it.gone) else {
                continue;
            };
            let Some(place) = disk.remove(&written.path) else {
                missing.push((id, written));
                continue;
            };
            let Ok(bytes) = fs::read(&place) else {
                continue;
            };
            let hash = hash_of(&bytes);
            if hash == written.hash {
                continue;
            }
            if entry.blob.is_some() {
                let blob = self.blob_for(&bytes, &mut blobs);
                self.tree.set_blob(id, &blob)?;
            } else if let Some(text) = self.texts.get_mut(&id)
                && let Ok((_, now)) = TextFile::open(&place)
            {
                text.replace(&now)?;
            }
            self.written.insert(id, Written { hash, ..written });
        }
        // A new file with the content of a missing one is that one, renamed.
        let mut new = Vec::new();
        let layout = self.tree.layout();
        for (path, place) in disk {
            if layout.values().any(|it| *it == path)
                && !self.written.values().any(|it| it.path == path)
            {
                // Someone else's, which we have not written yet.
                continue;
            }
            let Ok(bytes) = fs::read(&place) else {
                continue;
            };
            new.push((path, place, bytes));
        }
        let mut moves = Vec::new();
        for (id, written) in missing {
            let index = new.iter().position(|it| hash_of(&it.2) == written.hash);
            match index {
                Some(index) => {
                    let (path, _, _) = new.remove(index);
                    self.tree.set_path(id, &path)?;
                    moves.push((id, written.path.clone(), path.clone()));
                    self.written.insert(id, Written { path, ..written });
                }
                None => {
                    self.tree.remove(id)?;
                    self.written.remove(&id);
                }
            }
        }
        let moves = moves.iter().map(|(id, old, new)| (*id, &**old, &**new));
        for rename in seen_on_disk(&self.root, moves) {
            self.tree.add_rename(&rename)?;
        }
        for (path, place, bytes) in new {
            let mut bytes_id = [0; 8];
            getrandom::fill(&mut bytes_id).context("no random numbers")?;
            let id = FileId::from_le_bytes(bytes_id);
            let text = TextFile::open(&place).ok().map(|it| it.1);
            match text.filter(|it| !it.contains('\0')) {
                Some(text) => {
                    self.texts.insert(id, SharedText::new(&text)?);
                    self.tree.add(id, &path, None)?;
                }
                None => {
                    let blob = self.blob_for(&bytes, &mut blobs);
                    self.tree.add(id, &path, Some(&blob))?;
                }
            }
            let hash = hash_of(&bytes);
            self.written.insert(id, Written { path, hash });
        }
        Ok(blobs)
    }

    fn blob_for(&self, bytes: &[u8], blobs: &mut Vec<(String, Vec<u8>)>) -> Blob {
        let hash = hash_of(bytes);
        let name = self.keys.newest().name_of(&hash);
        blobs.push((name.clone(), bytes.to_vec()));
        Blob {
            hash: crypto::hex(&hash),
            name,
        }
    }

    /// Brings the disk in line with what everyone has. Files that the user
    /// changed meanwhile stay, under another name if they are in the way.
    fn write_disk(
        &mut self,
        fetch: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    ) -> Result<(Vec<PathBuf>, usize)> {
        // Nothing from others reaches outside of the project through a link.
        let is_safe = |path: &str| !is_behind_link(&self.root, path);
        let mut layout = self.tree.layout();
        layout.retain(|_, path| is_safe(path));
        let entries = self.tree.entries();
        let mut changed = Vec::new();
        let mut missing = 0;
        // Gone ones first, so that their names are free.
        for (id, written) in self.written.clone() {
            if layout.contains_key(&id) || !is_safe(&written.path) {
                continue;
            }
            let place = self.root.join(&written.path);
            if fs::read(&place).is_ok_and(|it| hash_of(&it) == written.hash) {
                (self.discard)(&place)?;
                self.tidy_folders(&place);
                changed.push(place);
            }
            self.written.remove(&id);
        }
        // Then the moved ones, out of the way.
        let mut moving = Vec::new();
        let mut moves = Vec::new();
        for (id, path) in &layout {
            let written = self.written.get(id);
            if let Some(written) = written.filter(|it| it.path != *path && is_safe(&it.path)) {
                let from = self.root.join(&written.path);
                if fs::read(&from).is_ok_and(|it| hash_of(&it) == written.hash) {
                    // Hidden, and in nobody's way.
                    let between = self.root.join(format!(".ream-moving-{id:x}"));
                    fs::rename(&from, &between)?;
                    self.tidy_folders(&from);
                    moving.push((*id, between));
                    moves.push((*id, written.path.clone(), path.clone()));
                    changed.push(from);
                } else {
                    // The user changed it; it stays where it is, as theirs.
                    self.written.remove(id);
                }
            }
        }
        for (id, path) in &layout {
            let place = self.root.join(path);
            let mut written = self.written.get(id).cloned();
            let content = match &entries[id].blob {
                None => match self.texts.get(id) {
                    Some(text) => text.text().into_bytes(),
                    None => continue,
                },
                Some(blob) => {
                    let known = written.as_ref().map(|it| crypto::hex(&it.hash));
                    if known.as_deref() == Some(blob.hash.as_str()) {
                        Vec::new()
                    } else {
                        match fetch(&blob.name)? {
                            Some(content) => content,
                            None => {
                                missing += 1;
                                continue;
                            }
                        }
                    }
                }
            };
            if let Some((_, between)) = moving.iter().find(|it| it.0 == *id) {
                make_room(&place)?;
                if let Some(folder) = place.parent() {
                    fs::create_dir_all(folder)?;
                }
                fs::rename(between, &place)?;
                if let Some(written) = &mut written {
                    path.clone_into(&mut written.path);
                    self.written.insert(*id, written.clone());
                }
            }
            let disk = fs::read(&place).ok();
            let is_ours = written.as_ref().is_some_and(|it| it.path == *path);
            let is_same_text = entries[id].blob.is_none()
                && TextFile::open(&place).is_ok_and(|it| it.1.as_bytes() == content);
            let is_same_blob = entries[id].blob.is_some() && content.is_empty();
            if is_same_text || is_same_blob {
                if let Some(disk) = disk {
                    let hash = hash_of(&disk);
                    let path = path.clone();
                    self.written.insert(*id, Written { path, hash });
                }
                continue;
            }
            match disk {
                // Not ours to overwrite: what the user has there stays.
                Some(disk) if !is_ours || written.is_some_and(|it| it.hash != hash_of(&disk)) => {
                    make_room(&place)?;
                }
                _ => {}
            }
            if let Some(folder) = place.parent() {
                fs::create_dir_all(folder)?;
            }
            if entries[id].blob.is_none() {
                let text = String::from_utf8(content).context("text")?;
                match TextFile::open(&place) {
                    Ok((file, _)) => file.save(&text)?,
                    Err(_) => TextFile::missing(place.clone()).save(&text)?,
                }
            } else {
                let new = free_place(&place);
                fs::write(&new, &content)?;
                fs::rename(&new, &place)?;
            }
            let hash = hash_of(&fs::read(&place)?);
            self.written.insert(
                *id,
                Written {
                    path: path.clone(),
                    hash,
                },
            );
            changed.push(place);
        }
        self.bring_what_stayed(&moves, &layout);
        Ok((changed, missing))
    }

    /// Takes along what is not shared in folders that others renamed.
    fn bring_what_stayed(
        &self,
        moves: &[(FileId, String, String)],
        layout: &BTreeMap<FileId, String>,
    ) {
        if moves.is_empty() {
            return;
        }
        let renames = self.tree.renames();
        let all = moves.iter();
        let mut pairs: Vec<_> = all
            .flat_map(|(id, old, new)| renames.of_file(*id, old, new))
            .collect();
        // Those inside others first.
        pairs.sort_by_key(|(from, _)| std::cmp::Reverse(from.matches('/').count()));
        pairs.dedup();
        for (from, to) in pairs {
            let place = self.root.join(&from);
            let is_in_use = |it: &String| self.root.join(it).starts_with(&place);
            if !layout.values().any(is_in_use) {
                bring_rest(&self.root, &from, &to, &|_| false);
                self.tidy_folders(&place.join("gone"));
            }
        }
    }

    fn tidy_folders(&self, gone: &Path) {
        for folder in gone.ancestors().skip(1) {
            if folder == self.root || fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
}

/// Moves what is at `place` to a free name next to it.
fn make_room(place: &Path) -> Result<()> {
    if fs::symlink_metadata(place).is_ok() {
        if fs::symlink_metadata(place)?.is_dir() {
            bail!("{} is a folder", place.display());
        }
        fs::rename(place, free_place(place))?;
    }
    Ok(())
}

fn free_place(place: &Path) -> PathBuf {
    let stem = place.file_stem().unwrap_or_default().to_string_lossy();
    let end = place.extension();
    let end = end.map_or(String::new(), |it| format!(".{}", it.to_string_lossy()));
    (2u64..)
        .map(|number| place.with_file_name(format!("{stem} {number}{end}")))
        .find(|it| fs::symlink_metadata(it).is_err())
        .expect("some number is free")
}

/// What others need to know of a comment. Where it is in the text changes
/// with each person's edits and is found again by each.
fn fingerprint(comment: &Comment) -> [u8; 32] {
    let comment = Comment {
        start: 0,
        ..comment.clone()
    };
    hash_of(&postcard::to_stdvec(&comment).unwrap_or_default())
}

fn hash_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use io::Write as _;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)?;
    Ok(())
}

pub fn mailbox_in(shared: &Path, project: ProjectId) -> PathBuf {
    shared.join(format!("ream-{}", crypto::hex(&project)))
}

#[cfg(test)]
mod tests;
