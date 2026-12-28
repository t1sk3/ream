//! A project whose changes travel sealed, so that whatever keeps or passes
//! them on cannot read them. There is no host: every copy works out the same
//! names by itself, and changes may arrive in any order.

mod crypto;
pub mod nearby;
mod state;
mod store;
mod tree;
mod writer;

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use loro::VersionVector;
use ream_project::{Entry as DiskEntry, TextEdit, TextFile, encoding::is_latex, manage, scan};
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
    shared_text::end_of,
    version::is_newer,
};

/// Larger files are left out, as in sessions.
const MAX_FILE: u64 = 40_000_000;

/// How many syncs to wait before looking again at a change that is damaged:
/// a sync program may still be busy with it.
const DAMAGED_PAUSE: u32 = 16;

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

/// What goes to disk.
enum Content {
    Text(String, VersionVector),
    Other(Vec<u8>),
}

/// What became of someone's change.
enum Read {
    /// With the comments in it, which are for the editor, and the parts that
    /// build on something which has not come yet.
    Taken(Vec<Comment>, Vec<(Option<FileId>, VersionVector)>),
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
    /// Why some of what came is not on disk yet. The next sync goes on.
    pub problem: Option<String>,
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
    /// Changes that build on ones which have not come yet, with what makes
    /// them complete. Not remembered on disk either: what they bring is only
    /// kept once it has its place.
    waiting: BTreeMap<String, Vec<(Option<FileId>, VersionVector)>>,
    /// Changes under a key that we do not have (yet).
    locked: BTreeSet<String>,
    /// Changes that cannot be opened at all, looked at again now and then.
    damaged: BTreeSet<String>,
    round: u32,
    /// Changes that need a newer Ream, with its version. Not remembered on
    /// disk, so that the newer one takes them.
    unreadable: BTreeMap<String, String>,
    written: BTreeMap<FileId, Written>,
    /// Which version of each text is on disk. Ours may be ahead of it, when a
    /// sync could not finish.
    landed: BTreeMap<FileId, VersionVector>,
    /// What the store has of ours. It moves on only after sending.
    sent_tree: VersionVector,
    sent_texts: BTreeMap<FileId, VersionVector>,
    /// How each comment was when we last sent or got it.
    sent_comments: BTreeMap<u64, [u8; 32]>,
    /// Contents that the store may not have yet, by their names there. They
    /// are read from disk when they go.
    unsent: BTreeSet<String>,
    /// Comments of others that the editor has not saved yet.
    news_for_editor: Vec<Comment>,
    /// Whether we took something since we last saved.
    is_unsaved: bool,
    last_saved: Cell<Option<[u8; 32]>>,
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
            waiting: BTreeMap::new(),
            locked: BTreeSet::new(),
            damaged: BTreeSet::new(),
            round: 0,
            unreadable: BTreeMap::new(),
            written: BTreeMap::new(),
            landed: BTreeMap::new(),
            sent_tree: VersionVector::default(),
            sent_texts: BTreeMap::new(),
            sent_comments: BTreeMap::new(),
            unsent: BTreeSet::new(),
            news_for_editor: Vec::new(),
            is_unsaved: false,
            last_saved: Cell::new(None),
            discard: manage::move_to_trash,
        })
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
        // What we could not open may be under this one.
        self.locked.clear();
        self.save()
    }

    /// Seals everything again with a new key, for those who have it. Whoever
    /// only has the old ones cannot read what comes from now on.
    pub fn rotate(&mut self, key: Key) -> Result<()> {
        self.keys.add(key);
        self.sent_tree = VersionVector::default();
        self.sent_texts.clear();
        self.sent_comments.clear();
        let layout = self.tree.layout();
        for (id, entry) in self.tree.entries() {
            let (Some(blob), Some(path)) = (entry.blob, layout.get(&id)) else {
                continue;
            };
            let Ok(bytes) = fs::read(self.root.join(path)) else {
                continue;
            };
            if crypto::hex(&hash_of(&bytes)) == blob.hash {
                let blob = self.blob_for(&hash_of(&bytes));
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
        self.look_at_disk()?;
        // Unreadable comments are left alone, and not sent.
        let mut comments = Comments::load(&self.root).ok();
        if let Some(comments) = &mut comments {
            // The editor has those that change nothing.
            self.news_for_editor
                .retain(|it| !comments.merge(vec![it.clone()]).is_empty());
        }
        if let Some(change) = self.news(comments.as_ref())? {
            // Before anything leaves. Otherwise, after a stop, we would take
            // the same edits for new ones, and everyone gets them twice.
            self.save()?;
            self.is_unsaved = false;
            self.send_contents(store)?;
            synced.sent_change = Some(self.send(&change, comments.as_ref(), store)?);
            synced.sent = true;
        } else {
            self.send_contents(store)?;
        }
        // Only after looking at the disk, so that their changes are not
        // taken for ours.
        self.take_all(store, arrived, &mut comments)?;
        synced.comments.clone_from(&self.news_for_editor);
        if self.is_unsaved {
            // Before the files change, so that after a stop we know that it
            // was not the user who changed them.
            self.save()?;
            self.is_unsaved = false;
        }
        let keys = self.keys.clone();
        let fetch = |name: &str| -> Result<Option<Vec<u8>>> {
            match store.read_blob(name)? {
                Some(sealed) => Ok(Some(keys.open(&sealed)?)),
                None => Ok(None),
            }
        };
        let result = self.write_disk(fetch, &mut synced);
        for ream in self.unreadable.values() {
            if !matches!(&synced.needs, Some(it) if !is_newer(ream, it)) {
                synced.needs = Some(ream.clone());
            }
        }
        // Files have changed by now, which the editor must hear in any case.
        if let Err(error) = result.and(self.save()) {
            synced.problem = Some(format!("{error:#}"));
        }
        Ok(synced)
    }

    /// Contents that the store does not have yet.
    fn send_contents(&mut self, store: &dyn Store) -> Result<()> {
        if self.unsent.is_empty() {
            return Ok(());
        }
        let entries = self.tree.entries();
        for name in self.unsent.clone() {
            let mut files = entries
                .iter()
                .filter(|(_, it)| !it.gone && it.blob.as_ref().is_some_and(|it| it.name == name))
                .peekable();
            // Without a file, something newer has come in its place.
            if files.peek().is_some() && !store.has_blob(&name)? {
                let content = files.find_map(|(id, entry)| {
                    let place = self.root.join(&self.written.get(id)?.path);
                    let bytes = fs::read(place).ok()?;
                    let hash = crypto::hex(&hash_of(&bytes));
                    (hash == entry.blob.as_ref()?.hash).then_some(bytes)
                });
                // It just changed, so the next sync has a new one.
                let Some(content) = content else { continue };
                store.add_blob(&name, &self.keys.newest().seal(&content)?)?;
            }
            self.unsent.remove(&name);
        }
        Ok(())
    }

    /// Our change counts as sent only once the store has it. Its name depends
    /// on what is in it, so that no two changes ever have the same one, also
    /// when this copy was put back from a backup. The same change has the same
    /// name again.
    fn send(
        &mut self,
        change: &Change,
        comments: Option<&Comments>,
        store: &dyn Store,
    ) -> Result<(String, Vec<u8>)> {
        let plain = writer::sign(postcard::to_stdvec(change)?);
        let key = self.keys.newest();
        let mark = key.name_of(&hash_of(&plain));
        let name = format!("{:016x}-{:08}-{mark}", self.me, self.count + 1);
        let sealed = key.seal(&plain)?;
        if let Err(error) = store.add_change(&name, &sealed) {
            // Perhaps only the answer got lost, and it is there already.
            let Ok(there) = store.read_change(&name) else {
                return Err(error);
            };
            if self.keys.open(&there).ok() != Some(plain) {
                // Damaged. It needs another name to get through.
                self.count += 1;
                return Err(error);
            }
        }
        self.count += 1;
        self.seen.insert(name.clone());
        self.sent_tree = self.tree.version();
        let versions = self.texts.iter().map(|(id, it)| (*id, it.version()));
        self.sent_texts = versions.collect();
        for comment in comments.map(Comments::all).unwrap_or_default() {
            self.sent_comments.insert(comment.id, fingerprint(comment));
        }
        Ok((name, sealed))
    }

    /// Takes the changes of others that are new.
    fn take_all(
        &mut self,
        store: &dyn Store,
        arrived: Vec<(String, Vec<u8>)>,
        comments: &mut Option<Comments>,
    ) -> Result<()> {
        self.round = self.round.wrapping_add(1);
        if self.round.is_multiple_of(DAMAGED_PAUSE) {
            self.damaged.clear();
        }
        let arrived = arrived.into_iter().filter(|(name, _)| is_plain(name));
        let stored = store.changes()?.into_iter().map(|name| (name, None));
        let all: Vec<_> = arrived
            .map(|(name, it)| (name, Some(it)))
            .chain(stored)
            .collect();
        for (name, sealed) in all {
            if self.is_known(&name) {
                continue;
            }
            let sealed = match sealed {
                Some(sealed) => sealed,
                None => store.read_change(&name)?,
            };
            // Perhaps from before we were let in, or damaged: others go on.
            if !self.keys.has_key_of(&sealed) {
                // Half of a file may be too short to say, or empty there.
                let is_damaged = sealed.len() < 64 || sealed.starts_with(&[0; 8]);
                let place = if is_damaged {
                    &mut self.damaged
                } else {
                    self.is_unsaved = true;
                    &mut self.locked
                };
                place.insert(name);
                continue;
            }
            let Ok(plain) = self.keys.open(&sealed) else {
                self.damaged.insert(name);
                continue;
            };
            self.is_unsaved = true;
            let (theirs, gaps) = match self.take_plain(&plain)? {
                Read::Taken(theirs, gaps) => (theirs, gaps),
                Read::Needs(ream) => {
                    self.unreadable.insert(name, ream);
                    continue;
                }
            };
            if let Some(comments) = comments {
                // As they will be once merged, so that they do not go back.
                for comment in comments.merge(theirs.clone()) {
                    self.sent_comments.insert(comment.id, fingerprint(&comment));
                }
            }
            self.news_for_editor.extend(theirs);
            if gaps.is_empty() {
                self.seen.insert(name);
            } else {
                self.waiting.insert(name, gaps);
            }
        }
        // What came may have filled gaps.
        for (name, gaps) in std::mem::take(&mut self.waiting) {
            if gaps.iter().all(|(id, end)| self.has(*id, end)) {
                self.seen.insert(name);
            } else {
                self.waiting.insert(name, gaps);
            }
        }
        Ok(())
    }

    fn is_known(&self, name: &str) -> bool {
        self.seen.contains(name)
            || self.waiting.contains_key(name)
            || self.locked.contains(name)
            || self.damaged.contains(name)
            || self.unreadable.contains_key(name)
    }

    /// Whether everything up to `end` has its place, in a text or in the tree.
    fn has(&self, id: Option<FileId>, end: &VersionVector) -> bool {
        match id {
            None => self.tree.version().includes_vv(end),
            Some(id) => {
                let text = self.texts.get(&id);
                text.is_some_and(|it| it.version().includes_vv(end))
            }
        }
    }

    fn take_plain(&mut self, plain: &[u8]) -> Result<Read> {
        let writer = Writer::of(plain);
        let is_ahead = writer.as_ref().is_some_and(Writer::is_ahead);
        let newer = writer.and_then(Writer::newer);
        if let (true, Some(ream)) = (is_ahead, &newer) {
            return Ok(Read::Needs(ream.clone()));
        }
        let Ok(mut change) = postcard::from_bytes::<Change>(plain) else {
            return Ok(newer.map_or(Read::Taken(Vec::new(), Vec::new()), Read::Needs));
        };
        let comments = std::mem::take(&mut change.comments);
        match (self.take(change), newer) {
            (Ok(gaps), _) => Ok(Read::Taken(comments, gaps)),
            // What was taken of it does no harm the second time.
            (Err(_), Some(ream)) => Ok(Read::Needs(ream)),
            (Err(error), None) => Err(error),
        }
    }

    /// Returns the parts that have to wait for others.
    fn take(&mut self, change: Change) -> Result<Vec<(Option<FileId>, VersionVector)>> {
        let mut ends = Vec::new();
        if let Some(update) = change.tree {
            self.tree.import(&update)?;
            ends.push((None, end_of(&update)?));
        }
        for (id, update) in change.texts {
            match self.texts.get_mut(&id) {
                Some(text) => drop(text.import(&update)?),
                None => {
                    self.texts.insert(id, SharedText::from_snapshot(&update)?);
                }
            }
            ends.push((Some(id), end_of(&update)?));
        }
        ends.retain(|(id, end)| !self.has(*id, end));
        Ok(ends)
    }

    /// What the store does not have from us yet.
    fn news(&self, comments: Option<&Comments>) -> Result<Option<Change>> {
        let mut change = Change {
            tree: self.tree.news_for(&self.sent_tree)?,
            ..Change::default()
        };
        for comment in comments.map(Comments::all).unwrap_or_default() {
            if self.sent_comments.get(&comment.id) != Some(&fingerprint(comment)) {
                change.comments.push(comment.clone());
            }
        }
        let nothing = VersionVector::default();
        for (id, text) in &self.texts {
            let sent = self.sent_texts.get(id).unwrap_or(&nothing);
            if let Some(update) = text.news_for(sent)? {
                change.texts.push((*id, update));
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

    /// Where a file waits while others change places. Hidden, and in nobody's
    /// way.
    fn between(&self, id: FileId) -> PathBuf {
        self.root.join(format!(".ream-moving-{id:x}"))
    }

    /// What is at `place`, if that is this file as it is now. The user may
    /// have added something to a text; then it does not get the hash of what
    /// is there, so that this is taken over.
    fn find(&self, id: FileId, blob: Option<&Blob>, place: &Path) -> Option<[u8; 32]> {
        let hash = hash_of(&fs::read(place).ok()?);
        if let Some(blob) = blob {
            return (blob.hash == crypto::hex(&hash)).then_some(hash);
        }
        let ours = self.texts.get(&id)?.text();
        let (_, there) = TextFile::open(place).ok()?;
        if there == ours {
            return Some(hash);
        }
        let edit = TextEdit::new(0..ours.len(), there).trimmed(&ours);
        (edit.range.is_empty() && !ours.is_empty()).then(|| hash_of(ours.as_bytes()))
    }

    /// Finds the files that we wrote or moved ourselves when a sync stopped
    /// halfway, so that they do not look as if the user had done it.
    fn find_unfinished(&mut self) -> Result<()> {
        let layout = self.tree.layout();
        let entries = self.tree.entries();
        for (id, path) in &layout {
            let is_free = |it: &Written| it.path != *path;
            if self.written.contains_key(id)
                || !self.written.values().all(is_free)
                || is_behind_link(&self.root, path)
            {
                continue;
            }
            let place = self.root.join(path);
            if let Some(hash) = self.find(*id, entries[id].blob.as_ref(), &place) {
                self.has_landed(*id, path, hash);
            }
        }
        for (id, written) in self.written.clone() {
            let Some(path) = layout.get(&id).filter(|it| **it != written.path) else {
                continue;
            };
            if is_behind_link(&self.root, path) || is_behind_link(&self.root, &written.path) {
                continue;
            }
            let (old, new) = (self.root.join(&written.path), self.root.join(path));
            let between = self.between(id);
            if fs::symlink_metadata(&between).is_ok_and(|it| it.is_file()) {
                let is_free = |place: &&PathBuf| fs::symlink_metadata(place).is_err();
                let back = [&old, &new].into_iter().find(is_free).cloned();
                let back = back.unwrap_or_else(|| free_place(&old));
                if let Some(folder) = back.parent() {
                    fs::create_dir_all(folder)?;
                }
                fs::rename(between, back)?;
            }
            let blob = entries[&id].blob.as_ref();
            let is_as_before =
                |place: &Path| fs::read(place).is_ok_and(|it| hash_of(&it) == written.hash);
            if is_as_before(&old) {
                continue;
            }
            if let Some(hash) = self.find(id, blob, &new) {
                self.has_landed(id, path, hash);
            } else if is_as_before(&new) {
                let path = path.clone();
                self.written.insert(id, Written { path, ..written });
            }
        }
        Ok(())
    }

    /// The file is at `path` now, as we have it.
    fn has_landed(&mut self, id: FileId, path: &str, hash: [u8; 32]) {
        let path = path.to_string();
        self.written.insert(id, Written { path, hash });
        if let Some(text) = self.texts.get(&id) {
            self.landed.insert(id, text.version());
        }
    }

    /// Takes over what the user did on disk.
    fn look_at_disk(&mut self) -> Result<()> {
        self.find_unfinished()?;
        let mut disk = self.files_on_disk();
        let entries = self.tree.entries();
        let mut missing = Vec::new();
        for (id, written) in self.written.clone() {
            let Some(entry) = entries.get(&id) else {
                continue;
            };
            if entry.gone {
                // Someone removed it, and it is about to go here. What the
                // user changed stays, as a new file.
                let place = disk.get(&written.path);
                if place.is_some_and(|it| fs::read(it).is_ok_and(|it| hash_of(&it) == written.hash))
                {
                    disk.remove(&written.path);
                }
                continue;
            }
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
            if let Some(blob) = &entry.blob {
                // Otherwise we wrote it, before a stop.
                if blob.hash != crypto::hex(&hash) {
                    if is_latex(&place) && is_text(&bytes) {
                        // It was in an older encoding until now. As a new
                        // file it is a text, which everyone can type in.
                        self.tree.remove(id)?;
                        self.written.remove(&id);
                        disk.insert(written.path, place);
                        continue;
                    }
                    let blob = self.blob_for(&hash);
                    self.tree.set_blob(id, &blob)?;
                }
            } else if let Some(text) = self.texts.get_mut(&id)
                && let Ok((_, now)) = TextFile::open(&place)
            {
                let landed = match self.landed.get(&id) {
                    Some(version) => text.replace_since(version, &now)?,
                    None => {
                        text.replace(&now)?;
                        text.version()
                    }
                };
                self.landed.insert(id, landed);
            } else {
                // Not text any more, so it is another file now.
                self.tree.remove(id)?;
                self.written.remove(&id);
                disk.insert(written.path, place);
                continue;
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
                    let text = SharedText::new(&text)?;
                    self.landed.insert(id, text.version());
                    self.texts.insert(id, text);
                    self.tree.add(id, &path, None)?;
                }
                None => {
                    let blob = self.blob_for(&hash_of(&bytes));
                    self.tree.add(id, &path, Some(&blob))?;
                }
            }
            let hash = hash_of(&bytes);
            self.written.insert(id, Written { path, hash });
        }
        Ok(())
    }

    /// For new content, which is to be sent.
    fn blob_for(&mut self, hash: &[u8; 32]) -> Blob {
        let name = self.keys.newest().name_of(hash);
        self.unsent.insert(name.clone());
        Blob {
            hash: crypto::hex(hash),
            name,
        }
    }

    /// Brings the disk in line with what everyone has. Files that the user
    /// changed meanwhile stay, under another name if they are in the way.
    fn write_disk(
        &mut self,
        fetch: impl Fn(&str) -> Result<Option<Vec<u8>>>,
        synced: &mut Synced,
    ) -> Result<()> {
        // Nothing from others reaches outside of the project through a link.
        let is_safe = |path: &str| !is_behind_link(&self.root, path);
        let mut layout = self.tree.layout();
        layout.retain(|_, path| is_safe(path));
        let entries = self.tree.entries();
        let changed = &mut synced.changed;
        let mut problem = None;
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
                    let between = self.between(*id);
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
            // First of all, as nothing may keep it hidden.
            if let Some((_, between)) = moving.iter().find(|it| it.0 == *id) {
                make_room(&place)?;
                if let Some(folder) = place.parent() {
                    fs::create_dir_all(folder)?;
                }
                fs::rename(between, &place)?;
                if let Some(written) = self.written.get_mut(id) {
                    path.clone_into(&mut written.path);
                }
            }
            let written = self.written.get(id).filter(|it| it.path == *path);
            let written = written.map(|it| it.hash);
            let on_disk = || fs::read(&place).ok().map(|it| hash_of(&it));
            let content = match &entries[id].blob {
                None => {
                    let Some(text) = self.texts.get(id) else {
                        continue;
                    };
                    let content = text.text();
                    let version = text.version();
                    let hash = on_disk();
                    let is_same = TextFile::open(&place).is_ok_and(|it| it.1 == content);
                    if let (true, Some(hash)) = (is_same, hash) {
                        self.has_landed(*id, path, hash);
                        continue;
                    }
                    if written.is_some() && hash != written {
                        // The user saved or removed it just now. The next
                        // sync takes that, and then writes it.
                        continue;
                    }
                    Content::Text(content, version)
                }
                Some(blob) => {
                    let is_it = |hash: [u8; 32]| crypto::hex(&hash) == blob.hash;
                    if let Some(hash) = on_disk().filter(|it| is_it(*it)) {
                        let path = path.clone();
                        self.written.insert(*id, Written { path, hash });
                        continue;
                    }
                    if written.is_some_and(is_it) {
                        // The user changed or removed it just now, which is
                        // for the next sync.
                        continue;
                    }
                    // Once is enough to know that the store does not answer.
                    let fetched = match &problem {
                        None => fetch(&blob.name),
                        Some(_) => Ok(None),
                    };
                    match fetched {
                        Ok(Some(content)) => Content::Other(content),
                        Ok(None) => {
                            synced.missing += 1;
                            continue;
                        }
                        Err(error) => {
                            synced.missing += 1;
                            problem = Some(error);
                            continue;
                        }
                    }
                }
            };
            let disk = on_disk();
            if disk.is_some() && disk != written {
                // Not ours to overwrite: what the user has there stays.
                make_room(&place)?;
            }
            if let Some(folder) = place.parent() {
                fs::create_dir_all(folder)?;
            }
            match content {
                Content::Text(text, version) => {
                    match TextFile::open(&place) {
                        Ok((file, _)) => file.save(&text)?,
                        Err(_) => TextFile::missing(place.clone()).save(&text)?,
                    }
                    self.landed.insert(*id, version);
                }
                Content::Other(content) => {
                    let new = self.root.join(format!(".ream-new-{id:x}"));
                    fs::write(&new, &content)?;
                    fs::rename(&new, &place)?;
                }
            }
            let hash = hash_of(&fs::read(&place)?);
            let path = path.clone();
            self.written.insert(*id, Written { path, hash });
            changed.push(place);
        }
        self.bring_what_stayed(&moves, &layout);
        problem.map_or(Ok(()), Err)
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

fn is_text(bytes: &[u8]) -> bool {
    str::from_utf8(bytes).is_ok() && !bytes.contains(&0)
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

pub fn mailbox_in(shared: &Path, project: ProjectId) -> PathBuf {
    shared.join(format!("ream-{}", crypto::hex(&project)))
}

#[cfg(test)]
mod failing_tests;
#[cfg(test)]
mod tests;
