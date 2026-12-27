//! Files that only the user may read, such as those with secrets.

use std::{
    fs,
    io::{self, Write as _},
    path::Path,
};

use anyhow::{Context as _, Result};

/// Writes a file in one step, so that a crash leaves the old one or the new
/// one, and only for the user. It is on the disk when this returns.
pub fn write_secret(path: &Path, content: &[u8]) -> Result<()> {
    let new = path.with_extension("new");
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let write = || {
        // One from before a crash may be there, perhaps with other rights.
        remove(&new)?;
        let mut file = options.open(&new)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&new, path)?;
        settle(path)
    };
    write().with_context(|| path.display().to_string())
}

/// Deletes a file for good, if it is there.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => settle(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Without this, a renamed or deleted file may be back after a power cut.
/// Windows cannot do it for folders.
fn settle(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        // Some file systems do not know this for folders.
        fs::File::open(folder)?.sync_all().ok();
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
