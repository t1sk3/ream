//! Copies of unsaved text that survive a crash.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// A document with changes that are not in its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsaved {
    /// `None` if it was never saved.
    pub path: Option<PathBuf>,
    /// What the file held before the changes.
    pub saved: String,
    pub text: String,
}

/// This run's folder of unsaved texts. It is locked for as long as the program
/// runs, so whatever an unlocked folder holds was left behind by a crash.
pub struct Recovery {
    folder: PathBuf,
    next_id: u64,
    _lock: File,
}

const LOCK: &str = "lock";

impl Recovery {
    /// Starts a run and takes over what crashed runs left in `root`.
    pub fn start(root: &Path) -> io::Result<(Self, Vec<(u64, Unsaved)>)> {
        create_private_folder(root)?;
        // Only one run at a time may look for leftovers.
        let starting = File::create(root.join(LOCK))?;
        starting.lock()?;
        let leftovers: Vec<_> = fs::read_dir(root)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();

        let folder = tempfile::Builder::new()
            .prefix("run-")
            .tempdir_in(root)?
            .keep();
        let lock = File::create(folder.join(LOCK))?;
        lock.lock()?;
        let mut this = Self {
            folder,
            next_id: 0,
            _lock: lock,
        };
        let mut found = Vec::new();
        for leftover in leftovers {
            this.take_over(&leftover, &mut found)?;
        }
        Ok((this, found))
    }

    fn take_over(&mut self, leftover: &Path, found: &mut Vec<(u64, Unsaved)>) -> io::Result<()> {
        let lock = File::create(leftover.join(LOCK))?;
        if lock.try_lock().is_err() {
            return Ok(()); // still running
        }
        let mut files: Vec<_> = fs::read_dir(leftover)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|it| it == "json"))
            .collect();
        files.sort();
        for file in files {
            let unsaved = fs::read(&file)
                .ok()
                .and_then(|text| serde_json::from_slice::<Unsaved>(&text).ok());
            // Leave what we cannot read for a person to look at.
            let Some(unsaved) = unsaved else { continue };
            let id = self.new_id();
            self.keep(id, &unsaved)?;
            fs::remove_file(&file)?;
            found.push((id, unsaved));
        }
        drop(lock);
        fs::remove_file(leftover.join(LOCK)).ok();
        fs::remove_dir(leftover).ok(); // fails if something is left
        Ok(())
    }

    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn keep(&self, id: u64, unsaved: &Unsaved) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.folder)?;
        file.write_all(&serde_json::to_vec(unsaved)?)?;
        file.persist(self.file(id))?;
        Ok(())
    }

    pub fn forget(&self, id: u64) {
        fs::remove_file(self.file(id)).ok();
    }

    fn file(&self, id: u64) -> PathBuf {
        self.folder.join(format!("{id:06}.json"))
    }
}

/// The texts may be private even if their usual folder is the only place that
/// says so.
fn create_private_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsaved(text: &str) -> Unsaved {
        Unsaved {
            path: None,
            saved: String::new(),
            text: text.into(),
        }
    }

    #[test]
    fn only_texts_of_crashed_runs_come_back() {
        let root = tempfile::tempdir().unwrap();
        let (mut crashed, found) = Recovery::start(root.path()).unwrap();
        assert!(found.is_empty());
        for text in ["one", "two", "closed"] {
            let id = crashed.new_id();
            crashed.keep(id, &unsaved(text)).unwrap();
        }
        crashed.forget(3);

        // Still running, so a second window leaves it alone.
        let (second, found) = Recovery::start(root.path()).unwrap();
        assert!(found.is_empty());
        drop(second);

        drop(crashed); // the system releases the lock of a crashed program
        let (third, found) = Recovery::start(root.path()).unwrap();
        assert_eq!(found, [(1, unsaved("one")), (2, unsaved("two"))]);

        // Another crash right away loses nothing.
        drop(third);
        let (_fourth, found) = Recovery::start(root.path()).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }
}
