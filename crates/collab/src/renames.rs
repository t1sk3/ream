//! Renames of whole folders, for what only one computer has in them.
//!
//! The others hear of a renamed folder that its files moved, one by one. What
//! is not shared, such as `.gitignore`, then stays in the old folder, as this
//! looks just like someone moving the last file out. So a rename also travels
//! as such, and says nothing but the two names and which shared files moved.
//! Each copy then finds out by itself where the folder was here, since people
//! may rename the same one at the same time, and takes the rest along.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{FileId, is_safe_path};

/// How many are remembered, for those who are not there.
const MAX_RENAMES: usize = 100;
/// The files in all of them together.
const MAX_FILES: usize = 20_000;
/// Names to look at for one file. More than a few means that someone sends
/// nonsense.
const MAX_WAYS: usize = 200;

/// A folder that someone renamed or moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderRename {
    pub from: String,
    pub to: String,
    /// The shared files that went along.
    pub files: Vec<FileId>,
}

impl FolderRename {
    /// `None` if these are no names that others may use.
    pub(crate) fn new(
        from: &str,
        to: &str,
        files: impl IntoIterator<Item = FileId>,
    ) -> Option<Self> {
        let files: BTreeSet<_> = files.into_iter().collect();
        let is_in = |one: &str, other| moved(one, (other, "")).is_some();
        // No folder goes into itself, or in the place of one that it is in.
        let is_one = is_safe_path(from) && is_safe_path(to) && !is_in(from, to) && !is_in(to, from);
        is_one.then(|| Self {
            from: from.to_string(),
            to: to.to_string(),
            files: files.into_iter().collect(),
        })
    }
}

/// The last ones, oldest first.
#[derive(Debug, Default, Clone)]
pub(crate) struct Renames(Vec<FolderRename>);

impl Renames {
    /// From others or from disk, so nothing about them is certain.
    pub fn from_all(all: impl IntoIterator<Item = FolderRename>) -> Self {
        let mut this = Self::default();
        for rename in all {
            this.add(rename);
        }
        this
    }

    pub fn all(&self) -> &[FolderRename] {
        &self.0
    }

    /// Whether it can be one. The newest is kept, whatever its size.
    pub fn add(&mut self, rename: FolderRename) -> bool {
        let FolderRename { from, to, files } = rename;
        let Some(rename) = FolderRename::new(&from, &to, files) else {
            return false;
        };
        // Everyone tells it again to those who come back.
        self.0.retain(|it| *it != rename);
        self.0.push(rename);
        let count = |all: &[FolderRename]| all.iter().map(|it| it.files.len()).sum::<usize>();
        while self.0.len() > MAX_RENAMES || self.0.len() > 1 && count(&self.0) > MAX_FILES {
            self.0.remove(0);
        }
        true
    }

    /// The folders that were renamed when a file went from `old` to `new`,
    /// the innermost first. Empty if renames of folders do not explain it.
    pub fn of_file(&self, id: FileId, old: &str, new: &str) -> Vec<(String, String)> {
        let renames = self.0.iter();
        let renames: Vec<_> = renames
            .filter(|it| it.files.binary_search(&id).is_ok())
            .collect();
        // Not the file itself, which may have got a free name there.
        let (Some((old, _)), Some((new, _))) = (old.rsplit_once('/'), new.rsplit_once('/')) else {
            return Vec::new();
        };
        let steps = explain(&renames, old, &|it| it == new);
        steps.map_or(Vec::new(), |it| folders_on(&it, old))
    }

    /// The same for a folder that is shared itself, which is now one for
    /// which `is_there` holds.
    pub fn of_folder(&self, old: &str, is_there: &dyn Fn(&str) -> bool) -> Vec<(String, String)> {
        let renames: Vec<_> = self.0.iter().collect();
        let steps = explain(&renames, old, is_there);
        steps.map_or(Vec::new(), |it| folders_on(&it, old))
    }
}

/// One rename, or undoing one: from the first name to the second.
type Step<'a> = (&'a str, &'a str);

/// The way from `old` to a path that `is_goal`. When two people rename a folder
/// at the same time, one copy has it under a name that the rest never saw, so
/// the way may first lead back. But it ends with a rename: going back alone is
/// what moving single files looks like.
fn explain<'a>(
    renames: &[&'a FolderRename],
    old: &str,
    is_goal: &dyn Fn(&str) -> bool,
) -> Option<Vec<Step<'a>>> {
    let mut seen = BTreeSet::from([(old.to_string(), false)]);
    let mut open = VecDeque::from([(old.to_string(), Vec::new())]);
    while let Some((path, steps)) = open.pop_front() {
        for rename in renames {
            let (from, to) = (rename.from.as_str(), rename.to.as_str());
            for (step, is_forward) in [((from, to), true), ((to, from), false)] {
                let Some(next) = moved(&path, step) else {
                    continue;
                };
                let mut steps = steps.clone();
                steps.push(step);
                if is_forward && next != old && is_goal(&next) {
                    return Some(steps);
                }
                if seen.len() < MAX_WAYS && seen.insert((next.clone(), is_forward)) {
                    open.push_back((next, steps));
                }
            }
        }
    }
    None
}

/// Where `path` is after a step, if that concerns it.
fn moved(path: &str, (from, to): Step) -> Option<String> {
    let rest = path.strip_prefix(from)?;
    (rest.is_empty() || rest.starts_with('/')).then(|| format!("{to}{rest}"))
}

/// What the steps did to `folder` and those above it.
fn folders_on(steps: &[Step], folder: &str) -> Vec<(String, String)> {
    let above = folder.rmatch_indices('/').map(|(at, _)| &folder[..at]);
    let mut pairs = Vec::new();
    for old in std::iter::once(folder).chain(above) {
        let mut new = old.to_string();
        for step in steps {
            new = moved(&new, *step).unwrap_or(new);
        }
        if new != old {
            pairs.push((old.to_string(), new));
        }
    }
    pairs
}

/// Renames of folders that only show in how their files moved. A folder that
/// lost its last file is still there, but one that was renamed is not.
pub(crate) fn seen_on_disk<'a>(
    root: &Path,
    moves: impl IntoIterator<Item = (FileId, &'a str, &'a str)>,
) -> Vec<FolderRename> {
    let mut folders = BTreeMap::<_, Vec<_>>::new();
    for (id, old, new) in moves {
        if let Some(pair) = differing(old, new) {
            folders.entry(pair).or_default().push(id);
        }
    }
    let renamed = folders.into_iter().filter(|((from, to), _)| {
        fs::symlink_metadata(root.join(from)).is_err() && root.join(to).is_dir()
    });
    renamed
        .filter_map(|((from, to), files)| FolderRename::new(from, to, files))
        .collect()
}

/// The folders whose names make the difference, if there are two.
fn differing<'a>(old: &'a str, new: &'a str) -> Option<(&'a str, &'a str)> {
    let (mut from, mut to) = (old.rsplit_once('/')?, new.rsplit_once('/')?);
    if from.1 != to.1 {
        return None;
    }
    while let (Some(above), Some(below)) = (from.0.rsplit_once('/'), to.0.rsplit_once('/'))
        && above.1 == below.1
    {
        (from, to) = (above, below);
    }
    (from.0 != to.0).then_some((from.0, to.0))
}

/// Takes what is left in the folder `from` along to `to`, in the project at
/// `root`. The caller made sure that nothing shared is in `from` any more.
/// What has the same name there already stays where it is, as does anything
/// that `stays`, or that the system does not let go. Returns what moved.
pub(crate) fn bring_rest(
    root: &Path,
    from: &str,
    to: &str,
    stays: &dyn Fn(&Path) -> bool,
) -> Vec<(PathBuf, PathBuf)> {
    let is_ours = |it: &str| is_safe_path(it) && !is_behind_link(root, it);
    let (old, new) = (root.join(from), root.join(to));
    if !is_ours(from) || !is_ours(to) || !old.is_dir() {
        return Vec::new();
    }
    // Where it fails, all stays, and nothing below finds a way.
    fs::create_dir_all(&new).ok();
    if from.to_lowercase() == to.to_lowercase()
        && let (Ok(one), Ok(other)) = (fs::canonicalize(&old), fs::canonicalize(&new))
        && one == other
    {
        // One folder, where the system ignores case.
        if old.file_name() == new.file_name() {
            return Vec::new();
        }
        return match change_case(&old, &new) {
            Ok(()) => vec![(old, new)],
            Err(_) => Vec::new(),
        };
    }
    let mut moved = Vec::new();
    bring(&old, &new, stays, &mut moved);
    moved
}

/// Some systems do nothing when only the case of a name changes, so it gets
/// another one in between.
fn change_case(old: &Path, new: &Path) -> io::Result<()> {
    let name = old.file_name().unwrap_or_default().to_string_lossy();
    let between = (2u64..)
        .map(|number| old.with_file_name(format!("{name} {number}")))
        .find(|it| fs::symlink_metadata(it).is_err())
        .expect("some number is free");
    fs::rename(old, &between)?;
    fs::rename(&between, new).or_else(|error| {
        fs::rename(&between, old)?;
        Err(error)
    })
}

fn bring(
    from: &Path,
    to: &Path,
    stays: &dyn Fn(&Path) -> bool,
    moved: &mut Vec<(PathBuf, PathBuf)>,
) {
    // All of them first: some systems lose count when files go meanwhile.
    let entries: Vec<_> = fs::read_dir(from).into_iter().flatten().flatten().collect();
    for entry in entries {
        let (place, target) = (entry.path(), to.join(entry.file_name()));
        // The new folder may be in the old one.
        if stays(&place) || to.starts_with(&place) {
            continue;
        }
        let is_folder = |it: &Path| fs::symlink_metadata(it).is_ok_and(|it| it.is_dir());
        if fs::symlink_metadata(&target).is_err_and(|it| it.kind() == io::ErrorKind::NotFound) {
            // One that is in use on Windows stays, and the others go.
            if fs::rename(&place, &target).is_ok() {
                moved.push((place, target));
            }
        } else if is_folder(&place) && is_folder(&target) {
            bring(&place, &target, stays, moved);
            // Only if nothing is left.
            fs::remove_dir(&place).ok();
        }
    }
}

/// Whether the file, or a folder on the way to it, is a link, which may lead
/// out of the project.
pub(crate) fn is_behind_link(root: &Path, path: &str) -> bool {
    let mut place = root.to_path_buf();
    path.split('/').any(|part| {
        place.push(part);
        fs::symlink_metadata(&place).is_ok_and(|it| it.is_symlink())
    })
}

#[cfg(test)]
mod tests;
