//! Creating, renaming and deleting files. Nothing here overwrites anything.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Creates an empty file in `folder`.
pub fn create_file(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let path = folder.join(checked(name)?);
    fs::File::create_new(&path).map_err(describe)?;
    Ok(path)
}

pub fn create_folder(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let path = folder.join(checked(name)?);
    fs::create_dir(&path).map_err(describe)?;
    Ok(path)
}

/// Renames a file or folder within its folder.
pub fn rename(path: &Path, name: &str) -> io::Result<PathBuf> {
    let target = path.with_file_name(checked(name)?);
    // On systems that ignore case, `a.tex` is found when renaming it to
    // `A.tex`. That must stay possible.
    let is_itself = || {
        let same_letters = |path: &Path| path.to_string_lossy().to_lowercase();
        same_letters(path) == same_letters(&target)
            && path.canonicalize().ok() == target.canonicalize().ok()
    };
    if fs::symlink_metadata(&target).is_ok() && !is_itself() {
        return Err(describe(io::ErrorKind::AlreadyExists.into()));
    }
    fs::rename(path, &target)?;
    Ok(target)
}

/// Moves a file or folder to the system's trash.
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    trash::delete(path).map_err(io::Error::other)
}

fn checked(name: &str) -> io::Result<&str> {
    let name = name.trim();
    let problem = if name.is_empty() {
        "the name is empty"
    } else if matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        "a name cannot contain slashes or be only dots"
    } else {
        return Ok(name);
    };
    Err(io::Error::new(io::ErrorKind::InvalidInput, problem))
}

fn describe(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        io::Error::new(error.kind(), "that name is already taken")
    } else {
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let first = create_file(folder, " a.tex ").unwrap();
        assert_eq!(first, folder.join("a.tex"));
        fs::write(&first, "text").unwrap();
        let second = create_file(folder, "b.tex").unwrap();
        let parts = create_folder(folder, "parts").unwrap();

        assert!(create_file(folder, "a.tex").is_err());
        assert!(create_folder(folder, "a.tex").is_err());
        assert!(rename(&second, "a.tex").is_err());
        assert!(rename(&second, "parts").is_err());
        assert_eq!(fs::read_to_string(&first).unwrap(), "text");

        let renamed = rename(&first, "A.tex").unwrap();
        assert_eq!(fs::read_to_string(&renamed).unwrap(), "text");
        assert_eq!(rename(&parts, "chapters").unwrap(), folder.join("chapters"));
    }

    #[test]
    fn names_stay_inside_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["", " ", ".", "..", "../a", "a/b", "a\\b", "/etc/a"] {
            assert!(create_file(folder.path(), name).is_err(), "{name:?}");
        }
    }
}
