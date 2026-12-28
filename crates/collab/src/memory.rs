//! What a computer remembers about a shared project between sessions, so that
//! changes made apart can be merged.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{FileId, FolderRename, project::Hash};

/// Differs between projects, and is the same in all copies of one.
pub type ProjectId = [u8; 16];

const END: &str = "project";

#[derive(Serialize, Deserialize)]
pub(crate) struct Saved {
    pub project: ProjectId,
    pub root: PathBuf,
    /// Whether the session ended in order, with all files written. Otherwise
    /// nobody knows whether this or the disk is newer.
    pub clean: bool,
    pub files: Vec<SavedFile>,
    /// Stands behind the rest, where versions before 0.11 do not look.
    #[serde(skip)]
    pub renames: Vec<FolderRename>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SavedFile {
    pub id: FileId,
    pub path: String,
    pub content: SavedContent,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum SavedContent {
    /// A snapshot with its history.
    Text(Vec<u8>),
    Binary(Hash),
    /// An empty folder, or one that was empty when it was shared.
    Folder,
}

/// The place for one copy. Only one session can have it at a time.
pub(crate) struct Memory {
    file: PathBuf,
    _lock: File,
}

/// The name of the files for the copy in `root`.
pub(crate) fn name_of(root: &Path) -> String {
    let digest = Sha256::digest(root.as_os_str().as_encoded_bytes());
    digest[..16].iter().map(|it| format!("{it:02x}")).collect()
}

/// Whether the folder `root` was in a session on this computer, shared or
/// joined, by what the `store` remembers.
pub fn was_in_session(store: &Path, root: &Path) -> bool {
    let name = name_of(root);
    store.join(format!("{name}.{END}")).exists() || store.join(format!("{name}.lock")).exists()
}

impl Memory {
    /// For the copy in `root`. `None` if a session uses it already.
    pub fn open(store: &Path, root: &Path) -> Result<Option<Self>> {
        fs::create_dir_all(store)?;
        let name = name_of(root);
        let lock = File::create(store.join(format!("{name}.lock")))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                file: store.join(format!("{name}.{END}")),
                _lock: lock,
            })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// For the only copy in a store, also if its folder has moved.
    pub fn open_only(store: &Path, root: &Path) -> Result<Option<Self>> {
        let memory = Self::open(store, root)?;
        if let Some(memory) = &memory
            && !memory.file.exists()
        {
            let files = fs::read_dir(store)?.filter_map(|it| Some(it.ok()?.path()));
            let mut old = files.filter(|it| it.extension().is_some_and(|end| end == END));
            if let Some(old) = old.next() {
                fs::rename(old, &memory.file)?;
            }
        }
        Ok(memory)
    }

    /// What was saved. Something unreadable, perhaps from another version of
    /// Ream, counts as nothing.
    pub fn load(&self) -> Option<Saved> {
        read(&self.file)
    }

    pub fn save(&self, saved: &Saved) -> Result<()> {
        let bytes = postcard::to_extend(&saved.renames, postcard::to_stdvec(saved)?)?;
        let new = self.file.with_extension("new");
        fs::write(&new, bytes)
            .and_then(|()| fs::rename(&new, &self.file))
            .context("cannot remember the session")
    }
}

/// Where this computer has a copy of a project that no session uses now.
pub(crate) fn find(store: &Path, project: ProjectId) -> Option<(Memory, Saved)> {
    let entries = fs::read_dir(store).ok()?;
    let files = entries.filter_map(|it| Some(it.ok()?.path()));
    files
        .filter(|it| it.extension().is_some_and(|end| end == END))
        .filter_map(|it| read(&it))
        .filter(|it| it.project == project && it.root.is_dir())
        .find_map(|it| Some((Memory::open(store, &it.root).ok()??, it)))
}

fn read(file: &Path) -> Option<Saved> {
    let bytes: io::Result<Vec<u8>> = fs::read(file);
    let bytes = bytes.ok()?;
    let (saved, rest) = postcard::take_from_bytes::<Saved>(&bytes).ok()?;
    Some(Saved {
        renames: postcard::from_bytes(rest).unwrap_or_default(),
        ..saved
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_before_and_after_the_renames_read_each_other() {
        let folder = tempfile::tempdir().unwrap();
        let memory = Memory::open(folder.path(), Path::new("/a")).unwrap();
        let memory = memory.unwrap();
        let mut saved = Saved {
            project: [1; 16],
            root: "/a".into(),
            clean: true,
            files: Vec::new(),
            renames: vec![FolderRename::new("a", "b", [1]).unwrap()],
        };
        memory.save(&saved).unwrap();
        assert_eq!(memory.load().unwrap().renames, saved.renames);
        // As an older one reads and writes it.
        let bytes = fs::read(&memory.file).unwrap();
        let old: Saved = postcard::from_bytes(&bytes).unwrap();
        assert_eq!((old.project, old.clean), ([1; 16], true));
        saved.renames.clear();
        fs::write(&memory.file, postcard::to_stdvec(&saved).unwrap()).unwrap();
        assert_eq!(memory.load().unwrap().renames, []);
    }

    #[test]
    fn folders_in_a_session_are_remembered() {
        let store = tempfile::tempdir().unwrap();
        let (shared, other) = (Path::new("/a/shared"), Path::new("/a/other"));
        assert!(!was_in_session(store.path(), shared));
        let memory = Memory::open(store.path(), shared).unwrap().unwrap();
        // Also while the session runs, before anything was saved.
        assert!(was_in_session(store.path(), shared));
        memory
            .save(&Saved {
                project: [1; 16],
                root: shared.to_path_buf(),
                clean: true,
                files: Vec::new(),
                renames: Vec::new(),
            })
            .unwrap();
        drop(memory);
        assert!(was_in_session(store.path(), shared));
        assert!(!was_in_session(store.path(), other));
    }
}
