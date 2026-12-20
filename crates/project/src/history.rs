//! Versions of a project that the user keeps, to compare with and go back
//! to. They are in the project, in `.rustex/history`, so they move with it.
//! Each content is kept only once, however many versions have it.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{Entry, manage, scan};

/// Larger files are left out: they are more likely results than sources.
const MAX_FILE: u64 = 40_000_000;
/// Older automatic versions are let go.
const AUTOMATIC: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970.
    pub time: u64,
    /// Made by Rustex, not by the user.
    pub automatic: bool,
    /// Path, with `/`, and the hash of the content.
    pub files: BTreeMap<String, String>,
}

/// How a file differs from a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difference {
    /// Only now.
    Added,
    /// Only in the version.
    Removed,
    Changed,
}

pub struct History {
    root: PathBuf,
}

impl History {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn folder(&self) -> PathBuf {
        self.root.join(".rustex").join("history")
    }

    fn objects(&self) -> PathBuf {
        self.folder().join("objects")
    }

    fn versions_folder(&self) -> PathBuf {
        self.folder().join("versions")
    }

    /// The newest first.
    pub fn versions(&self) -> io::Result<Vec<Version>> {
        let entries = match fs::read_dir(self.versions_folder()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut versions = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|it| it == "json")
                && let Ok(bytes) = fs::read(&path)
                && let Ok(version) = serde_json::from_slice::<Version>(&bytes)
            {
                versions.push(version);
            }
        }
        versions.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
        Ok(versions)
    }

    /// What is in the project now, as names and hashes. Stores contents that
    /// are not kept yet.
    fn take_stock(&self) -> io::Result<BTreeMap<String, String>> {
        let mut files = BTreeMap::new();
        for (name, path) in self.files_now() {
            let Ok(bytes) = fs::read(&path) else { continue };
            let hash = hash_of(&bytes);
            let object = self.objects().join(&hash);
            if !object.exists() {
                fs::create_dir_all(self.objects())?;
                write_whole(&object, &bytes)?;
            }
            files.insert(name, hash);
        }
        Ok(files)
    }

    fn files_now(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        let mut entries = scan(&self.root);
        while let Some(Entry { path, children, .. }) = entries.pop() {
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

    fn name_of(&self, path: &Path) -> Option<String> {
        let parts: Option<Vec<_>> = path
            .strip_prefix(&self.root)
            .ok()?
            .components()
            .map(|it| it.as_os_str().to_str())
            .collect();
        Some(parts?.join("/"))
    }

    /// Keeps how the project is now. An automatic version is only kept if
    /// something changed since the last version.
    pub fn keep(&self, name: &str, automatic: bool) -> io::Result<Option<Version>> {
        let files = self.take_stock()?;
        let versions = self.versions()?;
        if automatic && versions.first().is_some_and(|it| it.files == files) {
            return Ok(None);
        }
        let time = now();
        let version = Version {
            id: self.free_id(time),
            name: name.trim().to_string(),
            time,
            automatic,
            files,
        };
        self.write(&version)?;
        if automatic {
            let old = versions
                .iter()
                .filter(|it| it.automatic)
                .skip(AUTOMATIC - 1);
            for version in old {
                fs::remove_file(self.version_file(&version.id)).ok();
            }
            self.tidy()?;
        }
        Ok(Some(version))
    }

    /// Names sort by time; two versions in one millisecond still differ.
    fn free_id(&self, time: u64) -> String {
        (0..)
            .map(|n: u32| format!("{time:013}-{n:04}"))
            .find(|id| !self.version_file(id).exists())
            .unwrap_or_default()
    }

    fn version_file(&self, id: &str) -> PathBuf {
        self.versions_folder().join(format!("{id}.json"))
    }

    fn write(&self, version: &Version) -> io::Result<()> {
        fs::create_dir_all(self.versions_folder())?;
        let bytes = serde_json::to_vec_pretty(version)?;
        write_whole(&self.version_file(&version.id), &bytes)
    }

    /// Keeps a version under another name; a named one stays.
    pub fn rename(&self, id: &str, name: &str) -> io::Result<()> {
        let mut version = self.find(id)?;
        version.name = name.trim().to_string();
        version.automatic = false;
        self.write(&version)
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.version_file(id))?;
        self.tidy()
    }

    fn find(&self, id: &str) -> io::Result<Version> {
        let bytes = fs::read(self.version_file(id))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Lets go of contents that no version has any more.
    fn tidy(&self) -> io::Result<()> {
        let versions = self.versions()?;
        let Ok(objects) = fs::read_dir(self.objects()) else {
            return Ok(());
        };
        for object in objects {
            let path = object?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let is_used = versions
                .iter()
                .any(|it| it.files.values().any(|hash| *hash == name));
            if !is_used {
                fs::remove_file(path).ok();
            }
        }
        Ok(())
    }

    /// A file as it was in a version.
    pub fn content(&self, version: &Version, name: &str) -> io::Result<Vec<u8>> {
        let hash = version.files.get(name).ok_or(io::ErrorKind::NotFound)?;
        fs::read(self.objects().join(hash))
    }

    /// What is different now, by file.
    pub fn compare(&self, version: &Version) -> Vec<(String, Difference)> {
        let now = self.files_now();
        let mut differences = Vec::new();
        for (name, hash) in &version.files {
            match now.get(name) {
                None => differences.push((name.clone(), Difference::Removed)),
                Some(path) => {
                    let same = fs::read(path).is_ok_and(|it| hash_of(&it) == *hash);
                    if !same {
                        differences.push((name.clone(), Difference::Changed));
                    }
                }
            }
        }
        for name in now.keys() {
            if !version.files.contains_key(name) {
                differences.push((name.clone(), Difference::Added));
            }
        }
        differences.sort();
        differences
    }

    /// Brings back one file as it was. Returns where it is.
    pub fn restore_file(&self, version: &Version, name: &str) -> io::Result<PathBuf> {
        let content = self.content(version, name)?;
        let place = self.root.join(name);
        if let Some(folder) = place.parent() {
            fs::create_dir_all(folder)?;
        }
        write_whole(&place, &content)?;
        Ok(place)
    }

    /// Makes the project as it was. How it is now is kept first, and files
    /// that were not there go to the trash. Returns the files that changed.
    pub fn restore(&self, version: &Version) -> io::Result<Vec<PathBuf>> {
        let before = format!("Before going back to “{}”", version.name);
        self.keep(&before, true)?;
        let mut changed = Vec::new();
        for (name, difference) in self.compare(version) {
            let place = self.root.join(&name);
            match difference {
                Difference::Added => manage::move_to_trash(&place)?,
                Difference::Removed | Difference::Changed => {
                    self.restore_file(version, &name)?;
                }
            }
            changed.push(place);
        }
        Ok(changed)
    }

    /// Writes the whole project into a zip file, with its comments but
    /// without its versions.
    pub fn export(&self, target: &Path) -> io::Result<()> {
        let file = fs::File::create(target)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut files = self.files_now();
        let comments = self.root.join(".rustex").join("comments.json");
        if comments.is_file() {
            files.insert(".rustex/comments.json".into(), comments);
        }
        let top = self.root.file_name().unwrap_or_default().to_string_lossy();
        for (name, path) in files {
            if path == target {
                continue;
            }
            zip.start_file(format!("{top}/{name}"), options)
                .map_err(io::Error::other)?;
            zip.write_all(&fs::read(&path)?)?;
        }
        zip.finish().map_err(io::Error::other)?;
        Ok(())
    }
}

fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|it| format!("{it:02x}"))
        .collect()
}

fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.persist(path).map_err(|it| it.error)?;
    Ok(())
}

pub fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |it| u64::try_from(it.as_millis()).unwrap_or(u64::MAX))
}

/// Such as "5 minutes ago" or "2026-12-20".
pub fn describe_time(time: u64, now: u64) -> String {
    let minutes = now.saturating_sub(time) / 60_000;
    match minutes {
        0 => "just now".into(),
        1 => "a minute ago".into(),
        2..60 => format!("{minutes} minutes ago"),
        60..120 => "an hour ago".into(),
        120..1440 => format!("{} hours ago", minutes / 60),
        1440..2880 => "yesterday".into(),
        2880..10080 => format!("{} days ago", minutes / 1440),
        _ => {
            let (year, month, day) = civil_from_days((time / 86_400_000) as i64);
            format!("{year}-{month:02}-{day:02}")
        }
    }
}

/// Days since 1970 as a date, by Howard Hinnant's method.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::write(root.join("main.tex"), "one").unwrap();
        fs::create_dir(root.join("fig")).unwrap();
        fs::write(root.join("fig/a.png"), [0, 1]).unwrap();
        let history = History::new(root);
        let first = history.keep("First draft", false).unwrap().unwrap();
        assert_eq!(first.files.len(), 2);
        // Nothing changed, so there is no automatic one.
        assert!(history.keep("", true).unwrap().is_none());

        fs::write(root.join("main.tex"), "two").unwrap();
        fs::write(root.join("new.tex"), "new").unwrap();
        fs::remove_file(root.join("fig/a.png")).unwrap();
        let differences = history.compare(&first);
        assert_eq!(
            differences,
            [
                ("fig/a.png".to_string(), Difference::Removed),
                ("main.tex".to_string(), Difference::Changed),
                ("new.tex".to_string(), Difference::Added),
            ]
        );
        assert_eq!(history.content(&first, "main.tex").unwrap(), b"one");
        let second = history.keep("Second", false).unwrap().unwrap();
        assert_eq!(history.versions().unwrap()[0], second);

        history.restore_file(&first, "fig/a.png").unwrap();
        assert_eq!(fs::read(root.join("fig/a.png")).unwrap(), [0, 1]);
        let changed = history.restore(&first).unwrap();
        assert_eq!(changed.len(), 2);
        assert_eq!(fs::read_to_string(root.join("main.tex")).unwrap(), "one");
        // How it was is kept first.
        let versions = history.versions().unwrap();
        assert_eq!(versions.len(), 3);
        assert!(versions[0].automatic && versions[0].files.contains_key("new.tex"));

        // The content of "two" goes when no version has it.
        history.remove(&versions[0].id).unwrap();
        history.remove(&second.id).unwrap();
        let objects = fs::read_dir(root.join(".rustex/history/objects")).unwrap();
        assert_eq!(objects.count(), 2);

        let zip_file = folder.path().join("backup.zip");
        history.export(&zip_file).unwrap();
        let archive = zip::ZipArchive::new(fs::File::open(&zip_file).unwrap()).unwrap();
        let mut names: Vec<_> = archive
            .file_names()
            .map(|it| it.unwrap().into_owned())
            .collect();
        names.sort();
        let top = root.file_name().unwrap().to_string_lossy();
        assert_eq!(
            names,
            [format!("{top}/fig/a.png"), format!("{top}/main.tex")]
        );
    }

    #[test]
    fn times_read_well() {
        let day = 86_400_000;
        assert_eq!(describe_time(1000, 1000 + 30_000), "just now");
        assert_eq!(describe_time(0, 5 * 60_000), "5 minutes ago");
        assert_eq!(describe_time(0, day + 1), "yesterday");
        assert_eq!(describe_time(20_442 * day, 20_500 * day), "2025-12-20");
    }
}
