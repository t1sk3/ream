//! What the server writes down about a project, next to its files.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use rustex_collab::{PersonKey, ProjectId, Remark, Role, Secret, new_secret};
use serde::{Deserialize, Serialize};

/// Someone who was here before and can be recognized.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub key: PersonKey,
    pub name: String,
    pub rank: Rank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rank {
    /// Also decides about the others.
    Owner,
    Editor,
    Viewer,
}

impl Rank {
    pub fn role(self) -> Role {
        match self {
            Self::Owner | Self::Editor => Role::Editor,
            Self::Viewer => Role::Viewer,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub name: String,
    /// The file to build.
    pub main: Option<String>,
    owner: Secret,
    editor: Secret,
    viewer: Secret,
    pub members: Vec<Member>,
    /// Who was removed.
    pub blocked: Vec<PersonKey>,
    #[serde(default)]
    pub remarks: Vec<Remark>,
}

impl Record {
    pub fn new(name: &str, main: Option<String>) -> Result<Self> {
        Ok(Self {
            name: name.to_string(),
            main,
            owner: new_secret()?,
            editor: new_secret()?,
            viewer: new_secret()?,
            members: Vec::new(),
            blocked: Vec::new(),
            remarks: Vec::new(),
        })
    }

    /// In the order of [`Self::rank_of`].
    pub fn secrets(&self) -> Vec<Secret> {
        vec![self.owner, self.editor, self.viewer]
    }

    pub fn rank_of(secret: usize) -> Rank {
        match secret {
            0 => Rank::Owner,
            1 => Rank::Editor,
            _ => Rank::Viewer,
        }
    }

    /// `None` if they may not come in. People are who they were last time, and
    /// an invite can only make them the owner.
    pub fn admit(
        &mut self,
        name: &str,
        key: Option<PersonKey>,
        secret: Option<usize>,
    ) -> Option<Rank> {
        let invited = secret.map(Self::rank_of);
        let Some(key) = key else { return invited };
        // The owner can undo having removed themselves from another computer.
        if self.blocked.contains(&key) && invited != Some(Rank::Owner) {
            return None;
        }
        self.blocked.retain(|it| *it != key);
        if let Some(member) = self.members.iter_mut().find(|it| it.key == key) {
            name.clone_into(&mut member.name);
            if invited == Some(Rank::Owner) {
                member.rank = Rank::Owner;
            }
            return Some(member.rank);
        }
        let rank = invited?;
        self.members.push(Member {
            key,
            name: name.to_string(),
            rank,
        });
        Some(rank)
    }

    pub fn set_role(&mut self, key: PersonKey, role: Role) {
        if let Some(member) = self.members.iter_mut().find(|it| it.key == key) {
            member.rank = match role {
                Role::Editor => Rank::Editor,
                Role::Viewer => Rank::Viewer,
            };
        }
    }

    /// Their invite must not work any more either. The others are recognized
    /// without one.
    pub fn remove(&mut self, key: Option<PersonKey>) -> Result<()> {
        if let Some(key) = key {
            self.members.retain(|it| it.key != key);
            self.blocked.push(key);
        }
        self.editor = new_secret()?;
        self.viewer = new_secret()?;
        Ok(())
    }
}

/// The folder of one project:
/// `files` is the project itself, `record.json` this, `identity` its key,
/// `session` how the files came about, and `deleted` what people deleted.
#[derive(Debug, Clone)]
pub struct Place(PathBuf);

impl Place {
    pub fn new(projects: &Path, id: ProjectId) -> Self {
        let name: String = id.iter().map(|it| format!("{it:02x}")).collect();
        Self(projects.join(name))
    }

    /// Those that are complete.
    pub fn all(projects: &Path) -> io::Result<Vec<(ProjectId, Self)>> {
        let mut all = Vec::new();
        for entry in fs::read_dir(projects)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let Some(id) = id_from(&name) else { continue };
            let place = Self(path);
            if place.record().exists() {
                all.push((id, place));
            }
        }
        Ok(all)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn files(&self) -> PathBuf {
        self.0.join("files")
    }

    pub fn store(&self) -> PathBuf {
        self.0.join("session")
    }

    pub fn identity(&self) -> PathBuf {
        self.0.join("identity")
    }

    fn record(&self) -> PathBuf {
        self.0.join("record.json")
    }

    pub fn load(&self) -> Result<Record> {
        let path = self.record();
        let about = || path.display().to_string();
        let text = fs::read(&path).with_context(about)?;
        serde_json::from_slice(&text).with_context(about)
    }

    pub fn save(&self, record: &Record) -> Result<()> {
        write_secret(&self.record(), &serde_json::to_vec_pretty(record)?)
    }
}

fn id_from(name: &str) -> Option<ProjectId> {
    let bytes: Option<Vec<u8>> = (0..name.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(name.get(at..at + 2)?, 16).ok())
        .collect();
    bytes?.try_into().ok()
}

/// In one step, and only for the user of the server.
pub fn write_secret(path: &Path, content: &[u8]) -> Result<()> {
    use io::Write as _;
    let new = path.with_extension("new");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let write = || {
        let mut file = options.open(&new)?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&new, path)
    };
    write().with_context(|| path.display().to_string())
}

/// Puts a file that someone deleted beside the project, from `files` to
/// `deleted`.
pub fn set_aside(path: &Path) -> io::Result<()> {
    let mut above = path.ancestors().skip(1);
    let files = above.find(|it| it.ends_with("files") && it.with_file_name("record.json").exists());
    let files = files.ok_or(io::ErrorKind::NotFound)?;
    let name = path.strip_prefix(files).map_err(io::Error::other)?;
    let target = files
        .with_file_name("deleted")
        .join(rustex_collab::comments::now().to_string())
        .join(name);
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(path, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(number: u8) -> PersonKey {
        // Not every number is a key, but these are.
        let keys = [
            "0000000000000000000000000000000000000000000000000000000000000000",
            "5866666666666666666666666666666666666666666666666666666666666666",
        ];
        keys[number as usize].parse().unwrap()
    }

    #[test]
    fn people_keep_their_rank() {
        let mut record = Record::new("Thesis", None).unwrap();
        assert_eq!(record.admit("Eve", None, None), None);
        assert_eq!(record.admit("Eve", Some(key(0)), None), None);
        assert_eq!(
            record.admit("Ada", Some(key(0)), Some(1)),
            Some(Rank::Editor)
        );
        record.set_role(key(0), Role::Viewer);
        // An invite to edit does not undo that.
        assert_eq!(
            record.admit("Ada", Some(key(0)), Some(1)),
            Some(Rank::Viewer)
        );
        // Nor do they need one any more.
        assert_eq!(
            record.admit("Ada L", Some(key(0)), None),
            Some(Rank::Viewer)
        );
        assert_eq!(record.members[0].name, "Ada L");

        let before = record.secrets();
        record.remove(Some(key(0))).unwrap();
        assert_eq!(record.admit("Ada", Some(key(0)), Some(1)), None);
        let after = record.secrets();
        assert_eq!(before[0], after[0]);
        assert!(before[1] != after[1] && before[2] != after[2]);
        assert_eq!(
            record.admit("Ada", Some(key(0)), Some(0)),
            Some(Rank::Owner)
        );
        assert_eq!(
            record.admit("Bob", Some(key(1)), Some(2)),
            Some(Rank::Viewer)
        );
    }

    #[test]
    fn projects_are_found_again() {
        let folder = tempfile::tempdir().unwrap();
        let id = [0xab; 16];
        let place = Place::new(folder.path(), id);
        fs::create_dir_all(place.files().join("a")).unwrap();
        fs::create_dir(folder.path().join("other")).unwrap();
        assert!(Place::all(folder.path()).unwrap().is_empty());
        let record = Record::new("Thesis", Some("main.tex".into())).unwrap();
        place.save(&record).unwrap();
        let all = Place::all(folder.path()).unwrap();
        assert_eq!(all[0].0, id);
        assert_eq!(all[0].1.load().unwrap(), record);

        let file = place.files().join("a").join("b.tex");
        fs::write(&file, "text").unwrap();
        set_aside(&file).unwrap();
        assert!(!file.exists());
        let deleted = fs::read_dir(place.path().join("deleted")).unwrap();
        let time = deleted.into_iter().next().unwrap().unwrap().path();
        assert!(time.join("a").join("b.tex").is_file());
    }
}
