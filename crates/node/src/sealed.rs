//! Sealed projects: the server keeps their changes, but cannot read them.

use std::{fs, path::PathBuf};

use anyhow::{Context as _, Result, bail, ensure};
use rustex_collab::{
    ProjectId, Secret, is_same_secret,
    node::{Reply, Sealed},
    vault::{FolderStore, Store as _},
};
use serde::{Deserialize, Serialize};

use crate::record::write_secret;

/// Who may use a sealed project.
#[derive(Serialize, Deserialize)]
struct Doors {
    /// Comes from the key; replaced when the key changes.
    access: Secret,
    /// Only the one who put it here may change the key.
    owner: Secret,
}

pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn place(&self, project: ProjectId) -> PathBuf {
        let name: String = project.iter().map(|it| format!("{it:02x}")).collect();
        self.folder.join(name)
    }

    pub fn forget(&self, project: ProjectId) -> Result<bool> {
        let place = self.place(project);
        if place.exists() {
            fs::remove_dir_all(&place)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn answer(
        &self,
        project: ProjectId,
        access: Secret,
        op: Sealed,
        is_owner: bool,
    ) -> Result<Reply> {
        let place = self.place(project);
        let doors_file = place.join("doors.json");
        if let Sealed::Create { owner } = op {
            ensure!(is_owner, "only with the server's code");
            if let Ok(doors) = read(&doors_file) {
                ensure!(
                    is_same_secret(&doors.owner, &owner),
                    "this project is here already"
                );
                return Ok(Reply::Done);
            }
            fs::create_dir_all(&place)?;
            let doors = Doors { access, owner };
            write_secret(&doors_file, &serde_json::to_vec(&doors)?)?;
            return Ok(Reply::Done);
        }
        let mut doors = read(&doors_file).context("there is no such project here")?;
        if let Sealed::Rotate { owner, access: new } = op {
            ensure!(
                is_same_secret(&doors.owner, &owner),
                "only its owner may do this"
            );
            doors.access = new;
            write_secret(&doors_file, &serde_json::to_vec(&doors)?)?;
            return Ok(Reply::Done);
        }
        ensure!(
            is_same_secret(&doors.access, &access),
            "no access to this project"
        );
        let store = FolderStore::new(&place);
        Ok(match op {
            Sealed::Changes => Reply::Names(store.changes()?),
            Sealed::ReadChange(name) => Reply::Bytes(Some(store.read_change(&name)?)),
            Sealed::AddChange(name, bytes) => {
                // Nobody may replace what someone else wrote.
                if store.changes()?.contains(&name) {
                    bail!("this change is here already");
                }
                store.add_change(&name, &bytes)?;
                Reply::Done
            }
            Sealed::ReadBlob(name) => Reply::Bytes(store.read_blob(&name)?),
            Sealed::HasBlob(name) => Reply::Yes(store.has_blob(&name)?),
            Sealed::AddBlob(name, bytes) => {
                if !store.has_blob(&name)? {
                    store.add_blob(&name, &bytes)?;
                }
                Reply::Done
            }
            Sealed::Create { .. } | Sealed::Rotate { .. } => unreachable!("handled above"),
        })
    }
}

fn read(path: &std::path::Path) -> Result<Doors> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
