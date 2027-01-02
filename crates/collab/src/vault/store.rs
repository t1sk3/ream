//! Where the sealed changes of a project are kept: a folder that a sync
//! program shares, or a server. Nothing there can be read without the key.

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};

/// Changes are only ever added, each under a name of its own, so that two
/// people can add theirs at the same time.
pub trait Store {
    /// The names of all changes.
    fn changes(&self) -> Result<Vec<String>>;
    fn read_change(&self, name: &str) -> Result<Vec<u8>>;
    fn add_change(&self, name: &str, sealed: &[u8]) -> Result<()>;
    /// `None` if it is not there (yet).
    fn read_blob(&self, name: &str) -> Result<Option<Vec<u8>>>;
    fn has_blob(&self, name: &str) -> Result<bool>;
    fn add_blob(&self, name: &str, sealed: &[u8]) -> Result<()>;
}

/// A folder, such as one that Nextcloud, Syncthing or Dropbox keeps in sync.
pub struct FolderStore {
    root: PathBuf,
}

impl FolderStore {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn changes_folder(&self) -> PathBuf {
        self.root.join("changes")
    }

    fn blobs_folder(&self) -> PathBuf {
        self.root.join("files")
    }

    /// Others may read it while it is being written, so it gets its name only
    /// when it is complete. Sync programs leave out hidden files.
    fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<()> {
        anyhow::ensure!(is_plain(name), "bad name");
        fs::create_dir_all(folder)?;
        let hidden = folder.join(format!(".{name}.part"));
        write_through(fs::File::create(&hidden)?, bytes)?;
        fs::rename(&hidden, folder.join(name)).context("cannot add to the mailbox")
    }
}

/// Writes all of it, also through the power going out: a rename may reach the
/// disk before the content does. Some network folders cannot promise that.
pub(super) fn write_through(mut file: fs::File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    match file.sync_all() {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
            ) =>
        {
            Ok(())
        }
        result => result,
    }
}

/// Names come from others, through the folder.
pub fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 100
        && name
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || it == '-')
}

impl Store for FolderStore {
    fn changes(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(self.changes_folder()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).context("cannot read the mailbox"),
        };
        let mut names = Vec::new();
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if is_plain(&name) {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn read_change(&self, name: &str) -> Result<Vec<u8>> {
        anyhow::ensure!(is_plain(name), "bad name");
        Ok(fs::read(self.changes_folder().join(name))?)
    }

    fn add_change(&self, name: &str, sealed: &[u8]) -> Result<()> {
        Self::write(&self.changes_folder(), name, sealed)
    }

    fn read_blob(&self, name: &str) -> Result<Option<Vec<u8>>> {
        anyhow::ensure!(is_plain(name), "bad name");
        match fs::read(self.blobs_folder().join(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn has_blob(&self, name: &str) -> Result<bool> {
        Ok(is_plain(name) && self.blobs_folder().join(name).is_file())
    }

    fn add_blob(&self, name: &str, sealed: &[u8]) -> Result<()> {
        Self::write(&self.blobs_folder(), name, sealed)
    }
}
