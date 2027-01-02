//! The settings file, which several running Reams share. Each writes only what
//! was changed in it, and leaves the rest as the file has it by then.

use std::{
    fs::{self, File, TryLockError},
    io::{self, Write as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Map, Value};

/// Another Ream holds the lock only while it writes. One that hangs must not
/// make this one hang as well.
const PATIENCE: Duration = Duration::from_millis(300);

/// What was found in the file.
pub enum Found {
    Nothing,
    Settings(Value),
    /// It is no settings file any more, and was put aside here.
    Damaged(PathBuf),
}

/// Reads the file when Ream starts. `is_right` says whether it has settings
/// in it.
pub fn load(path: &Path, is_right: impl Fn(&Value) -> bool) -> io::Result<Found> {
    if fs::symlink_metadata(path).is_err() {
        // Nor is there a folder for the lock, perhaps.
        return Ok(Found::Nothing);
    }
    let _lock = Lock::take(path, PATIENCE);
    read(path, is_right)
}

/// Puts the file aside if it is damaged. Only under the lock, as another Ream
/// may have written a good one since.
fn read(path: &Path, is_right: impl Fn(&Value) -> bool) -> io::Result<Found> {
    let look = || match fs::read(path) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .filter(|it| it.is_object() && is_right(it)),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    match look()? {
        None => return Ok(Found::Nothing),
        Some(Some(settings)) => return Ok(Found::Settings(settings)),
        Some(None) => {}
    }
    let aside = (1..)
        .map(|number| match number {
            1 => path.with_extension("json.bad"),
            _ => path.with_extension(format!("json.bad{number}")),
        })
        .find(|it| fs::symlink_metadata(it).is_err())
        .expect("some number is free");
    fs::rename(path, &aside)?;
    Ok(Found::Damaged(aside))
}

/// Keeps other Reams from the file while this is there.
pub struct Lock {
    _file: Option<File>,
}

impl Lock {
    /// Goes on without it when it takes too long, or where files cannot be
    /// locked, as in some network folders.
    pub fn take(path: &Path, patience: Duration) -> Self {
        let file = path.with_extension("json.lock");
        let Ok(file) = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(file)
        else {
            return Self { _file: None };
        };
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Self { _file: Some(file) },
                Err(TryLockError::WouldBlock) if start.elapsed() < patience => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return Self { _file: None },
            }
        }
    }
}

/// Puts what changed between `before` and `after` into the file. Returns all
/// that it has now, and where a damaged one was put.
pub fn save(path: &Path, before: &Value, after: &Value) -> io::Result<(Value, Option<PathBuf>)> {
    save_within(PATIENCE, path, before, after)
}

fn save_within(
    patience: Duration,
    path: &Path,
    before: &Value,
    after: &Value,
) -> io::Result<(Value, Option<PathBuf>)> {
    // The file may be a link to one that is kept elsewhere, which stays.
    let path = &match fs::symlink_metadata(path) {
        Ok(it) if it.is_symlink() => fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let _lock = Lock::take(path, patience);
    // What only a newer Ream understands stays as it is.
    let (now, damaged) = match read(path, |_| true)? {
        Found::Settings(there) => (merge(Some(before), Some(after), Some(&there)), None),
        Found::Nothing => (Some(after.clone()), None),
        Found::Damaged(aside) => (Some(after.clone()), Some(aside)),
    };
    let now = now.unwrap_or_else(|| after.clone());
    // Only the user may read it, from the start: it has codes and invites.
    let mut file = tempfile::Builder::new()
        .prefix(".settings-")
        .tempfile_in(folder)?;
    file.write_all(&serde_json::to_vec_pretty(&now)?)?;
    file.as_file().sync_all()?;
    replace(file, path)?;
    Ok((now, damaged))
}

/// On Windows this is refused while some other program reads the old file,
/// which takes a moment.
fn replace(mut file: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    let mut tries = if cfg!(windows) { 20 } else { 1 };
    loop {
        match file.persist(path) {
            Ok(_) => return Ok(()),
            Err(error) => {
                tries -= 1;
                if tries == 0 || error.error.kind() != io::ErrorKind::PermissionDenied {
                    return Err(error.error);
                }
                file = error.file;
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// `theirs` with what changed between `before` and `after`. `None` is
/// something that is not there.
fn merge(before: Option<&Value>, after: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
    if before == after || after == theirs {
        return theirs.cloned();
    }
    if before == theirs {
        return after.cloned();
    }
    match (after, theirs) {
        (Some(Value::Object(after)), Some(Value::Object(theirs))) => {
            let nothing = Map::new();
            let before = before.and_then(Value::as_object).unwrap_or(&nothing);
            let mut merged = Map::new();
            for name in theirs
                .keys()
                .chain(after.keys().filter(|it| !theirs.contains_key(*it)))
            {
                let value = merge(before.get(name), after.get(name), theirs.get(name));
                merged.extend(value.map(|it| (name.clone(), it)));
            }
            Some(Value::Object(merged))
        }
        (Some(Value::Array(after)), Some(Value::Array(theirs))) => {
            let nothing = Vec::new();
            let before = before.and_then(Value::as_array).unwrap_or(&nothing);
            Some(Value::Array(
                merge_lists(before, after, theirs).unwrap_or_else(|| after.clone()),
            ))
        }
        // Both changed the same thing: the last one counts.
        _ => after.cloned(),
    }
}

/// What tells the things in a list apart: a friend by the key, a project by
/// its folder, an agent by the name, and texts by themselves.
fn identity(value: &Value) -> Option<&Value> {
    match value {
        Value::Object(fields) => ["key", "folder", "name"]
            .iter()
            .find_map(|it| fields.get(*it)),
        Value::String(_) => Some(value),
        _ => None,
    }
}

/// `None` for lists that are one value, such as three times yes or no.
fn merge_lists(before: &[Value], after: &[Value], theirs: &[Value]) -> Option<Vec<Value>> {
    fn find<'a>(list: &'a [Value], id: &Value) -> Option<&'a Value> {
        list.iter().find(|it| identity(it) == Some(id))
    }
    for list in [before, after, theirs] {
        for (at, value) in list.iter().enumerate() {
            if find(&list[..at], identity(value)?).is_some() {
                return None;
            }
        }
    }
    // In our order, without what they took away.
    let mut merged: Vec<Value> = after
        .iter()
        .filter_map(|it| {
            let id = identity(it)?;
            merge(find(before, id), Some(it), find(theirs, id))
        })
        .collect();
    // What they added goes before what it stands before in theirs.
    for (at, value) in theirs.iter().enumerate().rev() {
        let id = identity(value)?;
        if find(before, id).is_some() || find(after, id).is_some() {
            continue;
        }
        let next = theirs[at + 1..].iter().find_map(|it| {
            let id = identity(it);
            merged.iter().position(|it| identity(it) == id)
        });
        merged.insert(next.unwrap_or(merged.len()), value.clone());
    }
    Some(merged)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn merged(before: Value, after: Value, theirs: Value) -> Value {
        merge(Some(&before), Some(&after), Some(&theirs)).unwrap()
    }

    #[test]
    fn only_what_changed_is_taken() {
        // The other one has a field that we do not know.
        assert_eq!(
            merged(
                json!({ "vim": false, "name": "", "size": null }),
                json!({ "vim": true, "name": "", "size": null }),
                json!({ "vim": false, "name": "Ada", "size": 3, "new": [1] }),
            ),
            json!({ "vim": true, "name": "Ada", "size": 3, "new": [1] })
        );
        // By name in a map, also what goes away.
        assert_eq!(
            merged(
                json!({ "a": 1, "b": 2 }),
                json!({ "b": 2, "c": 3 }),
                json!({ "a": 1, "b": 5, "d": 4 }),
            ),
            json!({ "b": 5, "c": 3, "d": 4 })
        );
        // Not a list of things, but one value.
        assert_eq!(
            merged(
                json!([true, false, true]),
                json!([true, true, true]),
                json!([false, false, true]),
            ),
            json!([true, true, true])
        );
    }

    #[test]
    fn lists_keep_what_both_added() {
        // Folders that were open, the last one first.
        assert_eq!(
            merged(
                json!(["a", "b", "x"]),
                json!(["c", "a", "b"]),
                json!(["d", "a", "b", "x"]),
            ),
            json!(["c", "d", "a", "b"])
        );
        // They took one away that we did not change.
        assert_eq!(
            merged(json!(["a", "b"]), json!(["a", "b", "c"]), json!(["b"])),
            json!(["b", "c"])
        );
        // Both changed another thing about one project, and one of them a new
        // one.
        let project = |folder: &str, nearby: bool, server: &str| json!({ "folder": folder, "nearby": nearby, "server": server });
        assert_eq!(
            merged(
                json!([project("a", false, "")]),
                json!([project("a", true, "")]),
                json!([project("a", false, "s"), project("b", false, "")]),
            ),
            json!([project("a", true, "s"), project("b", false, "")])
        );
    }

    #[test]
    fn a_stuck_ream_holds_nobody_up() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let stuck = Lock::take(&path, Duration::ZERO);
        assert!(stuck._file.is_some());
        // It would never end if it waited for the lock.
        save(&path, &json!({}), &json!({ "vim": true })).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("vim"));
        drop(stuck);
        assert!(Lock::take(&path, Duration::ZERO)._file.is_some());
    }

    #[test]
    fn many_at_once_lose_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = &folder.path().join("settings.json");
        let long = Duration::from_secs(600);
        save(path, &json!({}), &json!({ "words": [] })).unwrap();
        thread::scope(|scope| {
            for writer in 0..4 {
                scope.spawn(move || {
                    for number in 0..5 {
                        let word = format!("{writer}-{number}");
                        let (before, after) = (json!({ "words": [] }), json!({ "words": [word] }));
                        save_within(long, path, &before, &after).unwrap();
                    }
                });
            }
        });
        let Found::Settings(all) = read(path, |_| true).unwrap() else {
            panic!("no settings");
        };
        assert_eq!(all["words"].as_array().unwrap().len(), 20);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_rights_stay() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let folder = tempfile::tempdir().unwrap();
        let (path, kept) = (folder.path().join("settings.json"), folder.path().join("k"));
        fs::write(&kept, "{}").unwrap();
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o644)).unwrap();
        symlink(&kept, &path).unwrap();
        save(&path, &json!({}), &json!({ "vim": true })).unwrap();
        assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
        assert!(fs::read_to_string(&kept).unwrap().contains("vim"));
        let mode = fs::metadata(&kept).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
