//! The files of a shared project, on disk and as documents that merge.
//!
//! Every file has an id that stays the same when it is renamed. The host
//! decides what a file is called: guests change names right away, but take over
//! what the host answers. Everyone hears from the host in the same order, so all
//! end up with the same names.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context as _, Result, ensure};
use rustex_project::{Entry, TextEdit, TextFile, manage, scan};
use sha2::{Digest as _, Sha256};

use crate::{FileId, Message, SharedText};

/// Larger files are left out. They are more likely results than sources.
const MAX_FILE: u64 = 40_000_000;

type Hash = [u8; 32];

struct File {
    /// Relative to the project, with `/` between its parts.
    path: String,
    content: Content,
}

enum Content {
    Text {
        text: SharedText,
        /// The text is newer than the one on disk.
        unwritten: bool,
    },
    Binary {
        hash: Hash,
        /// When the file had this content, to notice changes without reading.
        stamp: Option<Stamp>,
    },
}

type Stamp = (SystemTime, u64);

/// What a message did to our copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A new file, or new content of an image.
    Files,
    /// The text of a file changed. Its editor needs the update as well.
    Text {
        id: FileId,
        update: Vec<u8>,
    },
    Moved {
        from: PathBuf,
        to: PathBuf,
    },
    Removed(PathBuf),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub changes: Vec<Change>,
    /// For everyone but the sender. Only the host has any.
    pub relay: Vec<Message>,
    /// For the sender.
    pub reply: Vec<Message>,
}

/// A project that several people have a copy of.
///
/// It holds every text file. One that is open in an editor is a copy of its
/// own there; the two exchange updates like two computers do.
pub struct SharedProject {
    root: PathBuf,
    is_host: bool,
    files: BTreeMap<FileId, File>,
    /// Deleted by others, but still on disk because that failed.
    leftovers: BTreeSet<PathBuf>,
    /// Gets rid of a file that someone else deleted.
    pub discard: fn(&Path) -> io::Result<()>,
}

impl SharedProject {
    /// Shares what is in a folder. Files that are `open` come with their
    /// [`SharedText::snapshot`], which may have unsaved text.
    pub fn share(root: &Path, open: &[(PathBuf, Vec<u8>)]) -> Result<Self> {
        let mut this = Self::empty(root.to_path_buf());
        this.is_host = true;
        for (path, file) in this.files_on_disk() {
            let snapshot = open.iter().find(|(open, _)| *open == file);
            let content = match snapshot {
                Some((_, snapshot)) => Content::Text {
                    text: SharedText::from_snapshot(snapshot)?,
                    unwritten: false,
                },
                None => match read(&file)? {
                    Some((content, _)) => content,
                    None => continue,
                },
            };
            this.files.insert(new_id()?, File { path, content });
        }
        Ok(this)
    }

    /// A guest's copy, to be filled by [`Self::take`]. The folder should be new.
    pub fn empty(root: PathBuf) -> Self {
        Self {
            root,
            is_host: false,
            files: BTreeMap::new(),
            leftovers: BTreeSet::new(),
            discard: manage::move_to_trash,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn files_on_disk(&self) -> Vec<(String, PathBuf)> {
        let mut files = Vec::new();
        let mut entries = scan(&self.root);
        while let Some(Entry { path, children, .. }) = entries.pop() {
            match children {
                Some(children) => entries.extend(children),
                None => {
                    // A link could lead out of the project.
                    let is_plain = fs::symlink_metadata(&path)
                        .is_ok_and(|it| it.is_file() && it.len() <= MAX_FILE);
                    if let Some(name) = self.name_of(&path).filter(|_| is_plain) {
                        files.push((name, path));
                    }
                }
            }
        }
        files.sort();
        files
    }

    /// What the others call a file of ours.
    pub fn name_of(&self, file: &Path) -> Option<String> {
        let parts: Option<Vec<_>> = file
            .strip_prefix(&self.root)
            .ok()?
            .components()
            .map(|part| part.as_os_str().to_str())
            .collect();
        Some(parts?.join("/")).filter(|it| is_safe_path(it))
    }

    pub fn id_of(&self, file: &Path) -> Option<FileId> {
        let name = self.name_of(file)?;
        let mut files = self.files.iter();
        files.find(|(_, it)| it.path == name).map(|(id, _)| *id)
    }

    /// Where a shared file is on this computer.
    pub fn location(&self, id: FileId) -> Option<PathBuf> {
        Some(self.root.join(&self.files.get(&id)?.path))
    }

    pub fn text(&self, id: FileId) -> Option<&SharedText> {
        match &self.files.get(&id)?.content {
            Content::Text { text, .. } => Some(text),
            Content::Binary { .. } => None,
        }
    }

    /// All text files, for someone who joins.
    pub fn text_messages(&self) -> Result<Vec<Message>> {
        let mut messages = Vec::new();
        for (id, file) in &self.files {
            if let Content::Text { text, .. } = &file.content {
                messages.push(Message::Text {
                    id: *id,
                    path: file.path.clone(),
                    snapshot: text.snapshot()?,
                });
            }
        }
        Ok(messages)
    }

    /// The other files, to be read without holding up the interface.
    pub fn binaries(&self) -> Vec<FileId> {
        let files = self.files.iter();
        files
            .filter(|(_, it)| matches!(it.content, Content::Binary { .. }))
            .map(|(id, _)| *id)
            .collect()
    }

    /// For someone who joins, with the name that the file has by now. `None` if
    /// this is not the content that the others have.
    pub fn binary_message(&self, id: FileId, content: Vec<u8>) -> Option<Message> {
        let file = self.files.get(&id)?;
        match file.content {
            Content::Binary { hash, .. } if hash == hash_of(&content) => {}
            _ => return None,
        }
        let path = file.path.clone();
        Some(Message::Binary {
            id,
            path,
            base: None,
            content,
        })
    }

    /// Applies what someone else did. Other messages than those about files
    /// do nothing.
    pub fn take(&mut self, message: Message) -> Result<Taken> {
        match message {
            Message::Text { id, path, snapshot } => self.take_text(id, path, snapshot),
            Message::Binary {
                id,
                path,
                base,
                content,
            } => self.take_binary(id, path, base, content),
            Message::Update { id, update } => self.take_update(id, update),
            Message::Moved { id, path } => self.take_move(id, &path),
            Message::Removed { id } => self.take_removal(id),
            _ => Ok(Taken::default()),
        }
    }

    fn take_text(&mut self, id: FileId, path: String, snapshot: Vec<u8>) -> Result<Taken> {
        if self.files.contains_key(&id) {
            return self.take_update(id, snapshot);
        }
        let text = SharedText::from_snapshot(&snapshot)?;
        let mut taken = Taken::default();
        let actual = self.make_room(id, &path, &mut taken)?;
        TextFile::missing(self.root.join(&actual)).save(&text.text())?;
        let content = Content::Text {
            text,
            unwritten: false,
        };
        self.insert(id, actual.clone(), content);
        taken.changes.push(Change::Files);
        self.announce(id, &actual, &mut taken);
        if self.is_host {
            taken.relay.push(Message::Text {
                id,
                path: actual,
                snapshot,
            });
        }
        Ok(taken)
    }

    fn take_binary(
        &mut self,
        id: FileId,
        path: String,
        base: Option<Hash>,
        content: Vec<u8>,
    ) -> Result<Taken> {
        let mut taken = Taken::default();
        let hash = hash_of(&content);
        if let Some(file) = self.files.get(&id) {
            let Content::Binary { hash: known, .. } = file.content else {
                return Ok(taken);
            };
            let place = self.root.join(&file.path);
            self.check_folders(&file.path)?;
            // The disk may have a version that we did not notice yet.
            let disk = fs::read(&place).ok().map(|it| hash_of(&it));
            let is_ours = disk.is_some_and(|disk| disk != known && disk != hash);
            if self.is_host && known != hash && (base != Some(known) || is_ours) {
                // Two people replaced it. Both versions stay.
                let mut other = self.take_binary(new_id()?, path, None, content)?;
                other.reply.clone_from(&other.relay);
                return Ok(other);
            }
            if is_ours {
                fs::rename(&place, free_place(&place, |_| true))?;
            }
            if disk != Some(hash) {
                fs::write(&place, &content)?;
            }
            let path = file.path.clone();
            let stamp = stamp_of(&place);
            self.insert(id, path.clone(), Content::Binary { hash, stamp });
            taken.changes.push(Change::Files);
            if self.is_host {
                taken.relay.push(Message::Binary {
                    id,
                    path,
                    base,
                    content,
                });
            }
            return Ok(taken);
        }
        if base.is_some() {
            // It was deleted meanwhile. The host keeps the new version as
            // another file, and guests hear about that.
            if self.is_host {
                taken = self.take_binary(new_id()?, path, None, content)?;
                taken.reply.clone_from(&taken.relay);
            }
            return Ok(taken);
        }
        let actual = self.make_room(id, &path, &mut taken)?;
        let place = self.root.join(&actual);
        fs::write(&place, &content)?;
        let stamp = stamp_of(&place);
        self.insert(id, actual.clone(), Content::Binary { hash, stamp });
        taken.changes.push(Change::Files);
        self.announce(id, &actual, &mut taken);
        if self.is_host {
            taken.relay.push(Message::Binary {
                id,
                path: actual,
                base: None,
                content,
            });
        }
        Ok(taken)
    }

    fn take_update(&mut self, id: FileId, update: Vec<u8>) -> Result<Taken> {
        let mut taken = Taken::default();
        let file = self.files.get_mut(&id);
        // Deleted files still get changes from those who do not know yet.
        let Some(Content::Text { text, unwritten }) = file.map(|it| &mut it.content) else {
            return Ok(taken);
        };
        let before = text.version();
        text.import(&update)?;
        if text.version() != before {
            *unwritten = true;
            if self.is_host {
                let update = update.clone();
                taken.relay.push(Message::Update { id, update });
            }
            taken.changes.push(Change::Text { id, update });
        }
        Ok(taken)
    }

    fn take_move(&mut self, id: FileId, path: &str) -> Result<Taken> {
        let mut taken = Taken::default();
        let Some(old) = self.files.get(&id).map(|it| it.path.clone()) else {
            return Ok(taken);
        };
        let mut actual = old.clone();
        if old != path {
            actual = self.make_room(id, path, &mut taken)?;
            let (from, to) = (self.root.join(&old), self.root.join(&actual));
            if from.exists() {
                fs::rename(&from, &to)?;
                self.tidy_folders(&from);
            }
            if let Some(file) = self.files.get_mut(&id) {
                file.path.clone_from(&actual);
            }
            taken.changes.push(Change::Moved { from, to });
        }
        if self.is_host {
            // The sender needs it too: others may have renamed it meanwhile.
            let message = Message::Moved { id, path: actual };
            taken.relay.push(message.clone());
            taken.reply.push(message);
        }
        Ok(taken)
    }

    fn take_removal(&mut self, id: FileId) -> Result<Taken> {
        let mut taken = Taken::default();
        // The trash should get the last version.
        self.write_file(id)?;
        let Some(file) = self.files.remove(&id) else {
            return Ok(taken);
        };
        let place = self.root.join(&file.path);
        if self.is_host {
            taken.relay.push(Message::Removed { id });
        }
        if place.exists() {
            if let Err(error) = (self.discard)(&place) {
                // It must not come back as a new file.
                self.leftovers.insert(place);
                let name = file.path;
                return Err(error).context(format!("{name} was deleted, but is still here"));
            }
            self.tidy_folders(&place);
        }
        taken.changes.push(Change::Removed(place));
        Ok(taken)
    }

    fn insert(&mut self, id: FileId, path: String, content: Content) {
        self.leftovers.remove(&self.root.join(&path));
        self.files.insert(id, File { path, content });
    }

    /// Tells the sender what their new file is called. Even if nothing changed:
    /// they may have moved it out of the way of another one meanwhile.
    fn announce(&self, id: FileId, path: &str, taken: &mut Taken) {
        if self.is_host {
            let path = path.to_string();
            taken.reply.push(Message::Moved { id, path });
        }
    }

    /// Makes sure that a file can be written at `path`, or at the free name that
    /// this returns. The host gives out free names; guests obey, and move their
    /// own files out of the way.
    fn make_room(&mut self, id: FileId, path: &str, taken: &mut Taken) -> Result<String> {
        self.check_folders(path)?;
        let place = self.root.join(path);
        let lower = path.to_lowercase();
        let holder = |is_same: &dyn Fn(&str) -> bool| {
            let mut files = self.files.iter();
            files.find(|(_, it)| is_same(&it.path)).map(|(id, _)| *id)
        };
        // Some systems ignore case. The host gives out no names that differ only
        // in that, but may have such files itself.
        let is_taken = fs::symlink_metadata(&place).is_ok();
        let holder = holder(&|it| it == path).or_else(|| {
            let holder = holder(&|it| it.to_lowercase() == lower);
            holder.filter(|holder| *holder == id || self.is_host || is_taken)
        });
        // A file can be in its own way.
        if holder == Some(id) {
            return Ok(path.to_string());
        }
        if holder.is_none() && !is_taken {
            fs::create_dir_all(place.parent().context("no folder")?)?;
            return Ok(path.to_string());
        }
        let free = free_place(&place, |free| {
            let name = self.name_of(free).map(|it| it.to_lowercase());
            let mut files = self.files.values();
            !files.any(|it| Some(it.path.to_lowercase()) == name)
        });
        let name = self.name_of(&free).context("no free name")?;
        if self.is_host {
            return Ok(name);
        }
        if let Some(file) = holder.and_then(|it| self.files.get_mut(&it)) {
            // The host is about to tell its name.
            let from = self.root.join(&file.path);
            if from.exists() {
                fs::rename(&from, &free)?;
            }
            file.path = name;
            taken.changes.push(Change::Moved { from, to: free });
        } else {
            fs::rename(&place, &free)?;
        }
        Ok(path.to_string())
    }

    /// Refuses names that lead out of the project.
    fn check_folders(&self, path: &str) -> Result<()> {
        ensure!(is_safe_path(path), "someone sent an unsafe file name");
        let mut folder = self.root.clone();
        for part in path.split('/') {
            folder.push(part);
            let is_link = fs::symlink_metadata(&folder).is_ok_and(|it| it.is_symlink());
            ensure!(!is_link, "{path} is behind a link, which is not shared");
        }
        Ok(())
    }

    /// Removes folders that have nothing left in them, as they are not shared.
    fn tidy_folders(&self, gone: &Path) {
        for folder in gone.ancestors().skip(1) {
            if folder == self.root || fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }

    /// The user renamed a file or folder, which is done on disk already.
    /// Returns what the others have to know.
    pub fn moved(&mut self, old: &Path, new: &Path) -> Vec<Message> {
        let mut messages = Vec::new();
        for id in self.ids_in(old) {
            let Some(from) = self.location(id) else {
                continue;
            };
            let rest = from.strip_prefix(old).unwrap_or(Path::new(""));
            // Joining an empty path would add a slash.
            let to = if rest.as_os_str().is_empty() {
                new.to_path_buf()
            } else {
                new.join(rest)
            };
            match self.name_of(&to) {
                Some(path) => {
                    if let Some(file) = self.files.get_mut(&id) {
                        file.path.clone_from(&path);
                    }
                    messages.push(Message::Moved { id, path });
                }
                // For example, it is hidden now.
                None => {
                    self.files.remove(&id);
                    messages.push(Message::Removed { id });
                }
            }
        }
        messages
    }

    /// The user deleted a file or folder.
    pub fn removed(&mut self, path: &Path) -> Vec<Message> {
        let ids = self.ids_in(path);
        ids.into_iter()
            .map(|id| {
                self.files.remove(&id);
                Message::Removed { id }
            })
            .collect()
    }

    fn ids_in(&self, path: &Path) -> Vec<FileId> {
        let files = self.files.iter();
        files
            .filter(|(_, it)| self.root.join(&it.path).starts_with(path))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Makes sure that a file gets written, now that no editor does that.
    pub fn closed(&mut self, id: FileId) {
        if let Some(Content::Text { unwritten, .. }) =
            self.files.get_mut(&id).map(|it| &mut it.content)
        {
            *unwritten = true;
        }
    }

    /// Records what was typed in an editor that has a copy of the text.
    /// Returns it for the others, or `None` if it is not new.
    pub fn record(&mut self, id: FileId, editor: &SharedText) -> Result<Option<Message>> {
        let Some(Content::Text { text, .. }) = self.files.get_mut(&id).map(|it| &mut it.content)
        else {
            return Ok(None);
        };
        let Some(update) = editor.news_for(&text.version())? else {
            return Ok(None);
        };
        text.import(&update)?;
        Ok(Some(Message::Update { id, update }))
    }

    /// Writes changed texts, except `open` ones: their editor does that.
    /// Returns whether there were any.
    pub fn write_files(&mut self, open: &BTreeSet<FileId>) -> Result<bool> {
        let ids: Vec<_> = self.files.keys().copied().collect();
        let mut wrote = false;
        for id in ids {
            if !open.contains(&id) {
                wrote |= self.write_file(id)?;
            }
        }
        Ok(wrote)
    }

    fn write_file(&mut self, id: FileId) -> Result<bool> {
        let Some(file) = self.files.get(&id) else {
            return Ok(false);
        };
        let Content::Text {
            text,
            unwritten: true,
        } = &file.content
        else {
            return Ok(false);
        };
        self.check_folders(&file.path)?;
        let place = self.root.join(&file.path);
        // Opening it finds out about its line endings.
        let target = match TextFile::open(&place) {
            Ok((target, _)) => target,
            Err(_) => {
                fs::create_dir_all(place.parent().context("no folder")?)?;
                TextFile::missing(place)
            }
        };
        target.save(&text.text())?;
        if let Some(Content::Text { unwritten, .. }) =
            self.files.get_mut(&id).map(|it| &mut it.content)
        {
            *unwritten = false;
        }
        Ok(true)
    }

    /// Takes over new files, and what other programs did to files that are not
    /// `open`. Returns it for the others.
    ///
    /// A file that another program removed stays in the session: it may be
    /// about to write it again.
    pub fn read_files(&mut self, open: &BTreeSet<FileId>) -> Result<Vec<Message>> {
        let mut messages = Vec::new();
        for (id, file) in &mut self.files {
            let place = self.root.join(&file.path);
            match &mut file.content {
                Content::Text { unwritten, .. } if *unwritten || open.contains(id) => {}
                Content::Text { text, .. } => {
                    let Ok((_, disk)) = TextFile::open(&place) else {
                        continue;
                    };
                    let old = text.text();
                    let edit = TextEdit::new(0..old.len(), disk).trimmed(&old);
                    if !edit.is_empty() {
                        let before = text.version();
                        text.apply_local(&[edit])?;
                        messages.push(Message::Update {
                            id: *id,
                            update: text.updates_since(&before)?,
                        });
                    }
                }
                Content::Binary { hash, stamp } => {
                    let now = stamp_of(&place);
                    if now.is_none() || now == *stamp || now.is_some_and(|it| it.1 > MAX_FILE) {
                        continue;
                    }
                    let Ok(content) = fs::read(&place) else {
                        continue;
                    };
                    *stamp = now;
                    let base = std::mem::replace(hash, hash_of(&content));
                    if *hash != base {
                        messages.push(Message::Binary {
                            id: *id,
                            path: file.path.clone(),
                            base: Some(base),
                            content,
                        });
                    }
                }
            }
        }
        let known: BTreeSet<_> = self.files.values().map(|it| it.path.clone()).collect();
        for (path, place) in self.files_on_disk() {
            if known.contains(&path) || self.leftovers.contains(&place) {
                continue;
            }
            let Some((content, bytes)) = read(&place)? else {
                continue;
            };
            let id = new_id()?;
            messages.push(match &content {
                Content::Text { text, .. } => Message::Text {
                    id,
                    path: path.clone(),
                    snapshot: text.snapshot()?,
                },
                Content::Binary { .. } => Message::Binary {
                    id,
                    path: path.clone(),
                    base: None,
                    content: bytes,
                },
            });
            self.insert(id, path, content);
        }
        Ok(messages)
    }
}

/// Reads a new file, and returns its bytes unless it is text. `None` if it
/// cannot be read.
fn read(file: &Path) -> Result<Option<(Content, Vec<u8>)>> {
    if let Ok((_, text)) = TextFile::open(file)
        && !text.contains('\0')
    {
        let content = Content::Text {
            text: SharedText::new(&text)?,
            unwritten: false,
        };
        return Ok(Some((content, Vec::new())));
    }
    let stamp = stamp_of(file);
    Ok(fs::read(file).ok().map(|bytes| {
        let hash = hash_of(&bytes);
        (Content::Binary { hash, stamp }, bytes)
    }))
}

fn new_id() -> Result<FileId> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).context("no random numbers")?;
    Ok(FileId::from_le_bytes(bytes))
}

fn hash_of(content: &[u8]) -> Hash {
    Sha256::digest(content).into()
}

fn stamp_of(file: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(file).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// `a/plot.png` becomes `a/plot 2.png`, or the next number that is free.
fn free_place(place: &Path, is_free: impl Fn(&Path) -> bool) -> PathBuf {
    let stem = place.file_stem().unwrap_or_default().to_string_lossy();
    let end = place.extension();
    let end = end.map_or(String::new(), |it| format!(".{}", it.to_string_lossy()));
    (2u64..)
        .map(|number| place.with_file_name(format!("{stem} {number}{end}")))
        .find(|it| fs::symlink_metadata(it).is_err() && is_free(it))
        .expect("some number is free")
}

/// Whether a path from someone else stays in the project on every system, and
/// is not one of the hidden files that other programs obey.
pub fn is_safe_path(path: &str) -> bool {
    const RESERVED: &[&str] = &["con", "prn", "aux", "nul"];
    !path.is_empty()
        && path.len() < 1000
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or(part).to_lowercase();
            let is_device = RESERVED.contains(&stem.as_str())
                || (stem.len() == 4
                    && (stem.starts_with("com") || stem.starts_with("lpt"))
                    && stem.ends_with(|it: char| it.is_ascii_digit()));
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.contains(|it: char| it.is_control() || "\\:*?\"<>|".contains(it))
                && !is_device
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_lead_elsewhere_are_refused() {
        for path in ["main.tex", "a b/ü.typ", "img/x.png", "concept.tex"] {
            assert!(is_safe_path(path), "{path}");
        }
        for path in [
            "",
            "/etc/passwd",
            "../a",
            "a/../b",
            "a//b",
            ".git/config",
            "a/.latexmkrc",
            "C:\\a",
            "a\\b",
            "c:a",
            "nul",
            "COM1.txt",
            "a. ",
            "a\n",
        ] {
            assert!(!is_safe_path(path), "{path:?}");
        }
    }

    const NONE: BTreeSet<FileId> = BTreeSet::new();

    fn copy(folder: &Path, is_host: bool) -> SharedProject {
        let mut copy = if is_host {
            SharedProject::share(folder, &[]).unwrap()
        } else {
            SharedProject::empty(folder.to_path_buf())
        };
        copy.discard = |path| fs::remove_file(path);
        copy
    }

    /// A host and two guests, with messages that are under way.
    struct Trio {
        folders: Vec<tempfile::TempDir>,
        copies: Vec<SharedProject>,
        to_host: Vec<(usize, Message)>,
        to_guest: [Vec<Message>; 3],
    }

    impl Trio {
        fn new(fill: impl Fn(&Path)) -> Self {
            let folders: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
            fill(folders[0].path());
            let copies: Vec<_> = (0..3).map(|it| copy(folders[it].path(), it == 0)).collect();
            let mut this = Self {
                folders,
                copies,
                to_host: Vec::new(),
                to_guest: Default::default(),
            };
            let mut all = this.copies[0].text_messages().unwrap();
            for id in this.copies[0].binaries() {
                let content = fs::read(this.copies[0].location(id).unwrap()).unwrap();
                all.extend(this.copies[0].binary_message(id, content));
            }
            this.to_guest = [Vec::new(), all.clone(), all];
            this.settle();
            this
        }

        fn file(&self, who: usize, name: &str) -> PathBuf {
            self.folders[who].path().join(name)
        }

        fn send(&mut self, who: usize, messages: Vec<Message>) {
            if who == 0 {
                self.to_guest[1].extend(messages.clone());
                self.to_guest[2].extend(messages);
            } else {
                let messages = messages.into_iter().map(|it| (who, it));
                self.to_host.extend(messages);
            }
        }

        fn look(&mut self, who: usize) {
            let news = self.copies[who].read_files(&NONE).unwrap();
            self.send(who, news);
        }

        fn rename(&mut self, who: usize, old: &str, new: &str) {
            let (old, new) = (self.file(who, old), self.file(who, new));
            fs::rename(&old, &new).unwrap();
            let news = self.copies[who].moved(&old, &new);
            self.send(who, news);
        }

        fn delete(&mut self, who: usize, name: &str) {
            let file = self.file(who, name);
            fs::remove_file(&file).unwrap();
            let news = self.copies[who].removed(&file);
            self.send(who, news);
        }

        fn deliver_one(&mut self, to: usize) {
            if to == 0 {
                if !self.to_host.is_empty() {
                    let (from, message) = self.to_host.remove(0);
                    let taken = self.copies[0].take(message).unwrap();
                    self.to_guest[from].extend(taken.reply);
                    self.to_guest[3 - from].extend(taken.relay);
                }
            } else if !self.to_guest[to].is_empty() {
                let message = self.to_guest[to].remove(0);
                let taken = self.copies[to].take(message).unwrap();
                assert!(taken.reply.is_empty() && taken.relay.is_empty());
            }
        }

        /// Delivers everything and returns the files, which all must agree on.
        fn settle(&mut self) -> Vec<(String, String)> {
            while !self.to_host.is_empty() || self.to_guest.iter().any(|it| !it.is_empty()) {
                for who in 0..3 {
                    self.deliver_one(who);
                }
            }
            let state = |copy: &mut SharedProject| -> Vec<(String, String)> {
                copy.write_files(&NONE).unwrap();
                assert_eq!(copy.read_files(&NONE).unwrap(), []);
                let files = copy.files_on_disk().into_iter();
                let read = |it: PathBuf| String::from_utf8_lossy(&fs::read(it).unwrap()).into();
                files.map(|(name, place)| (name, read(place))).collect()
            };
            let states: Vec<_> = self.copies.iter_mut().map(state).collect();
            assert_eq!(states[0], states[1]);
            assert_eq!(states[0], states[2]);
            states[0].clone()
        }
    }

    fn files(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let expected = expected.iter();
        expected
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn everyone_can_add_rename_and_delete() {
        let mut trio = Trio::new(|folder| {
            fs::create_dir(folder.join("parts")).unwrap();
            fs::write(folder.join("main.tex"), "main").unwrap();
            fs::write(folder.join("parts/a.tex"), "a").unwrap();
            fs::write(folder.join("parts/b.tex"), "b").unwrap();
            fs::write(folder.join("x.png"), "\0one").unwrap();
            fs::write(folder.join(".secret"), "no").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink("/etc/hostname", folder.join("link.txt")).unwrap();
        });
        assert!(!trio.file(1, ".secret").exists() && !trio.file(1, "link.txt").exists());

        fs::write(trio.file(1, "new.tex"), "new").unwrap();
        fs::write(trio.file(1, "x.png"), "\0two!").unwrap();
        trio.look(1);
        trio.rename(2, "parts", "chapters");
        trio.delete(0, "main.tex");
        let state = trio.settle();
        let expected = [
            ("chapters/a.tex", "a"),
            ("chapters/b.tex", "b"),
            ("new.tex", "new"),
            ("x.png", "\0two!"),
        ];
        assert_eq!(state, files(&expected));
        assert!(!trio.file(0, "parts").exists() && !trio.file(1, "parts").exists());
    }

    #[test]
    fn crossing_changes_end_the_same_for_everyone() {
        let fill = |folder: &Path| {
            fs::write(folder.join("a.tex"), "a").unwrap();
            fs::write(folder.join("b.tex"), "b").unwrap();
            fs::write(folder.join("x.png"), "\0").unwrap();
        };
        // The same file gets three names.
        let mut trio = Trio::new(fill);
        trio.rename(0, "a.tex", "c.tex");
        trio.rename(1, "a.tex", "d.tex");
        trio.rename(2, "a.tex", "e.tex");
        trio.rename(2, "e.tex", "f.tex");
        assert_eq!(trio.settle().len(), 3);

        // Two files get the same name, and one that is deleted gets a new one.
        let mut trio = Trio::new(fill);
        trio.rename(1, "a.tex", "c.tex");
        trio.rename(2, "b.tex", "c.tex");
        trio.delete(0, "x.png");
        trio.rename(2, "x.png", "y.png");
        let state = trio.settle();
        assert_eq!(state, files(&[("c 2.tex", "b"), ("c.tex", "a")]));

        // Everyone makes a file with the same name.
        let mut trio = Trio::new(fill);
        for who in 0..3 {
            fs::write(trio.file(who, "new.tex"), format!("by {who}")).unwrap();
            trio.look(who);
        }
        let state = trio.settle();
        let texts: BTreeSet<_> = state.iter().map(|it| it.1.as_str()).collect();
        assert!(["by 0", "by 1", "by 2"].iter().all(|it| texts.contains(it)));

        // An image is replaced by two people, and typing meets a rename.
        let mut trio = Trio::new(fill);
        for who in 1..3 {
            fs::write(trio.file(who, "x.png"), format!("\0by {who}")).unwrap();
            trio.look(who);
        }
        fs::write(trio.file(1, "a.tex"), "a typed").unwrap();
        trio.look(1);
        trio.rename(0, "a.tex", "z.tex");
        let state = trio.settle();
        let expected = [
            ("b.tex", "b"),
            ("x 2.png", "\0by 2"),
            ("x.png", "\0by 1"),
            ("z.tex", "a typed"),
        ];
        assert_eq!(state, files(&expected));
    }

    #[test]
    fn random_changes_end_the_same_for_everyone() {
        const NAMES: [&str; 6] = ["a.tex", "b.tex", "A.tex", "d/a.tex", "d/x.png", "x.png"];
        for seed in 1..=300u64 {
            let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut random = |below: usize| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 20) as usize % below
            };
            let mut trio = Trio::new(|folder| {
                fs::write(folder.join("a.tex"), "a").unwrap();
                fs::write(folder.join("x.png"), "\0").unwrap();
            });
            for step in 0..60 {
                let who = random(3);
                let (name, other) = (NAMES[random(6)], NAMES[random(6)]);
                let exists = trio.file(who, name).exists();
                match random(8) {
                    0 | 1 => {
                        let start = if name.ends_with("png") { "\0" } else { "" };
                        let file = trio.file(who, name);
                        fs::create_dir_all(file.parent().unwrap()).unwrap();
                        trio.copies[who].write_files(&NONE).unwrap();
                        fs::write(file, format!("{start}{step} by {who}")).unwrap();
                        trio.look(who);
                    }
                    2 if exists && !trio.file(who, other).exists() => {
                        let folder = trio.file(who, other);
                        fs::create_dir_all(folder.parent().unwrap()).unwrap();
                        trio.rename(who, name, other);
                    }
                    3 if exists => trio.delete(who, name),
                    _ => trio.deliver_one(random(3)),
                }
            }
            trio.settle();
        }
    }

    #[test]
    fn hostile_names_change_nothing() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.tex"), "a").unwrap();
        let outside = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), folder.path().join("out")).unwrap();
        let mut host = copy(folder.path(), true);
        let id = host.id_of(&folder.path().join("a.tex")).unwrap();
        for path in ["../evil", ".git/hooks/x", "out/evil"] {
            if path.starts_with("out") && cfg!(not(unix)) {
                continue;
            }
            let path = path.to_string();
            let new = Message::Binary {
                id: 1,
                path: path.clone(),
                base: None,
                content: Vec::new(),
            };
            assert!(host.take(new).is_err());
            assert!(host.take(Message::Moved { id, path }).is_err());
        }
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        assert_eq!(host.files.len(), 1);
    }

    #[test]
    fn a_file_that_cannot_be_deleted_does_not_return() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.tex");
        fs::write(&file, "a").unwrap();
        let mut host = copy(folder.path(), true);
        host.discard = |_| Err(io::ErrorKind::PermissionDenied.into());
        let id = host.id_of(&file).unwrap();
        assert!(host.take(Message::Removed { id }).is_err());
        assert_eq!(host.read_files(&NONE).unwrap(), []);
        assert!(file.exists());
    }

    #[test]
    fn line_endings_and_open_files_are_respected() {
        let (ours, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = ours.path().join("main.tex");
        fs::write(&file, "one\r\ntwo\r\n").unwrap();
        let mut host = copy(ours.path(), true);
        let mut guest = copy(theirs.path(), false);
        for message in host.text_messages().unwrap() {
            guest.take(message).unwrap();
        }
        fs::write(theirs.path().join("main.tex"), "one\ntwo\nthree\n").unwrap();
        let news = guest.read_files(&NONE).unwrap();
        let [update @ Message::Update { id, .. }] = news.as_slice() else {
            panic!("{news:?}");
        };
        assert_eq!(host.take(update.clone()).unwrap().relay.len(), 1);
        assert_eq!(host.take(update.clone()).unwrap(), Taken::default());
        host.write_files(&BTreeSet::from([*id])).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"one\r\ntwo\r\n");
        host.write_files(&NONE).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"one\r\ntwo\r\nthree\r\n");
        assert_eq!(host.read_files(&NONE).unwrap(), []);
    }
}
