//! Ream's temporary folders. Each running Ream keeps them in one session
//! folder and holds a lock on a file in it, so that a later Ream can tell
//! folders that were left behind, after a crash, from those still in use.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, SystemTime},
};

const PREFIX: &str = "ream-session-";
const LOCK: &str = "in-use";

struct Session {
    folder: PathBuf,
    /// Locked as long as this Ream runs; the system lets go of it when the
    /// program ends in any way.
    _lock: File,
}

static SESSION: OnceLock<Option<Session>> = OnceLock::new();

/// Where this Ream keeps its temporary folders: its session folder, or the
/// system's folder if that cannot be made.
pub fn folder() -> PathBuf {
    let session = SESSION.get_or_init(|| start_in(&std::env::temp_dir()).ok());
    session
        .as_ref()
        .map_or_else(std::env::temp_dir, |it| it.folder.clone())
}

/// A new temporary folder in this Ream's session folder, removed when it is
/// dropped.
pub fn new_folder(prefix: &str) -> io::Result<tempfile::TempDir> {
    let parent = folder();
    // The session folder may have been removed while quitting.
    fs::create_dir_all(&parent)?;
    tempfile::Builder::new().prefix(prefix).tempdir_in(parent)
}

fn start_in(root: &Path) -> io::Result<Session> {
    let folder = tempfile::Builder::new()
        .prefix(PREFIX)
        .tempdir_in(root)?
        .keep();
    let lock = File::create(folder.join(LOCK))?;
    lock.try_lock().map_err(io::Error::other)?;
    Ok(Session {
        folder,
        _lock: lock,
    })
}

/// Removes this Ream's session folder; call when quitting, after the builds
/// have stopped.
pub fn remove_own() {
    if let Some(Some(session)) = SESSION.get() {
        fs::remove_dir_all(&session.folder).ok();
    }
}

/// Removes what Ream left in the system's temporary folder after a crash or
/// a forced end. Returns how many folders it removed.
pub fn clean_up() -> usize {
    clean_up_in(&std::env::temp_dir(), SystemTime::now())
}

fn clean_up_in(root: &Path, now: SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let own = SESSION.get().and_then(Option::as_ref).map(|it| &it.folder);
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if own == Some(&path) || !entry.file_type().is_ok_and(|it| it.is_dir()) {
            continue;
        }
        let is_left = if name.starts_with(PREFIX) {
            is_unused(&path)
        } else {
            // Ream 1.0 put its folders straight in here, without a lock.
            // Those untouched for days are left from a run long gone.
            is_from_ream_1_0(&name) && is_older(&path, now, Duration::from_secs(3 * 24 * 3600))
        };
        if is_left && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Nobody holds the lock. A folder without one is half made, or empty.
fn is_unused(folder: &Path) -> bool {
    match File::options().write(true).open(folder.join(LOCK)) {
        Ok(file) => file.try_lock().is_ok(),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// `ream-` and six random letters or digits, as the `tempfile` crate names
/// them.
fn is_from_ream_1_0(name: &str) -> bool {
    name.strip_prefix("ream-")
        .is_some_and(|rest| rest.len() == 6 && rest.chars().all(|it| it.is_ascii_alphanumeric()))
}

fn is_older(path: &Path, now: SystemTime, age: Duration) -> bool {
    let modified = fs::metadata(path).and_then(|it| it.modified());
    modified.is_ok_and(|it| now.duration_since(it).is_ok_and(|it| it > age))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_in_use_stay_and_those_left_go() {
        let root = tempfile::tempdir().unwrap();
        let running = start_in(root.path()).unwrap();
        let crashed = start_in(root.path()).unwrap();
        let crashed_folder = crashed.folder.clone();
        // The system lets go of the lock when a program ends.
        drop(crashed);
        fs::create_dir(root.path().join("ream-ab12CD")).unwrap();
        fs::create_dir(root.path().join("ream-print")).unwrap();
        fs::create_dir(root.path().join("someone-else")).unwrap();

        let now = SystemTime::now();
        // A program that another test starts at this moment may still hold
        // the lock it inherited, until it has started.
        let mut removed = 0;
        for _ in 0..50 {
            removed += clean_up_in(root.path(), now);
            if removed > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(removed, 1);
        assert!(running.folder.exists());
        assert!(!crashed_folder.exists());
        // Folders of Ream 1.0 only once they are old.
        assert!(root.path().join("ream-ab12CD").exists());
        let later = now + Duration::from_secs(4 * 24 * 3600);
        assert_eq!(clean_up_in(root.path(), later), 1);
        assert!(!root.path().join("ream-ab12CD").exists());
        assert!(root.path().join("ream-print").exists());
        assert!(root.path().join("someone-else").exists());
        assert!(running.folder.exists());
    }
}
