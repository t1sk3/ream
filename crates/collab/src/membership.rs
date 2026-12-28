//! What a guest remembers about a project that someone else hosts, to go on
//! with it when it is opened again. Like the guestbook of a host, it is kept
//! in the user's own data folder, and is about one folder only.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::{
    Friend, ProjectId,
    guestbook::mark_of,
    memory::name_of,
    private::{remove, write_secret},
};

/// How to get into a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Door {
    Invite(String),
    Friend(Friend),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    root: PathBuf,
    /// Tells the folder from another one that came in its place.
    mark: String,
    pub project: ProjectId,
    pub door: Door,
    /// When the others' changes came last, in seconds since 1970.
    pub heard: u64,
    /// Opening the project does not join again.
    pub only_by_hand: bool,
}

impl Membership {
    /// `None` if the folder cannot be recognized later.
    pub fn new(root: &Path, project: ProjectId, door: Door, heard: u64) -> Option<Self> {
        Some(Self {
            root: root.to_path_buf(),
            mark: mark_of(root)?,
            project,
            door,
            heard,
            only_by_hand: false,
        })
    }

    /// Of the copy in `root`. `None` if there is nothing to go on with, or it
    /// is not certain.
    pub fn load(store: &Path, root: &Path) -> Option<Self> {
        let text = fs::read(file_of(store, root)).ok()?;
        let this: Self = serde_json::from_slice(&text).ok()?;
        let is_same = this.root == root && Some(&this.mark) == mark_of(root).as_ref();
        is_same.then_some(this)
    }

    /// If this fails, nothing is remembered.
    pub fn save(&self, store: &Path) -> Result<()> {
        let file = file_of(store, &self.root);
        let write = || {
            fs::create_dir_all(store)?;
            write_secret(&file, &serde_json::to_vec_pretty(self)?)
        };
        let result = write();
        if result.is_err() {
            remove(&file).ok();
        }
        result
    }

    pub fn forget(store: &Path, root: &Path) -> Result<()> {
        let file = file_of(store, root);
        remove(&file).with_context(|| file.display().to_string())
    }
}

fn file_of(store: &Path, root: &Path) -> PathBuf {
    store.join(format!("{}.json", name_of(root)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_membership_is_for_one_folder() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("joined");
        let root = folder.path().join("thesis");
        fs::create_dir(&root).unwrap();
        assert_eq!(Membership::load(&store, &root), None);
        // Also if there is nothing.
        Membership::forget(&store, &root).unwrap();
        let door = Door::Invite("ream-invite".into());
        let mut member = Membership::new(&root, [3; 16], door, 12).unwrap();
        member.only_by_hand = true;
        member.save(&store).unwrap();
        assert_eq!(Membership::load(&store, &root), Some(member.clone()));

        let copy = folder.path().join("copy");
        fs::create_dir(&copy).unwrap();
        fs::copy(file_of(&store, &root), file_of(&store, &copy)).unwrap();
        assert_eq!(Membership::load(&store, &copy), None);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let about = fs::metadata(file_of(&store, &root)).unwrap();
            assert_eq!(about.permissions().mode() & 0o777, 0o600);
        }
        Membership::forget(&store, &root).unwrap();
        assert_eq!(Membership::load(&store, &root), None);
        member.save(&store).unwrap();
        fs::create_dir_all(file_of(&store, &root).with_extension("new").join("full")).unwrap();
        assert!(member.save(&store).is_err());
        assert_eq!(Membership::load(&store, &root), None);
    }
}
