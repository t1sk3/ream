//! Creating, renaming and deleting files. Nothing here overwrites anything.

use std::{
    fs,
    io::{self, BufRead as _},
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

/// Moves a file or folder into another folder, under the same name.
pub fn move_into(folder: &Path, path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("it has no name"))?;
    let target = folder.join(name);
    if folder.canonicalize()?.starts_with(path.canonicalize()?) {
        return Err(io::Error::other("a folder cannot go into itself"));
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err(describe(io::ErrorKind::AlreadyExists.into()));
    }
    fs::rename(path, &target)?;
    Ok(target)
}

/// Copies a file or folder into a folder, under a free name. An equal file that
/// is there already is used instead.
pub fn copy_into(folder: &Path, source: &Path) -> io::Result<PathBuf> {
    let source = source.canonicalize()?;
    let name = source.file_name();
    let name = name.ok_or_else(|| io::Error::other("it has no name"))?;
    let target = folder.join(name);
    if source.is_dir() {
        if folder.canonicalize()?.starts_with(&source) {
            return Err(io::Error::other("a folder cannot go into itself"));
        }
        let target = free(&target, |it| fs::create_dir(it))?.0;
        for entry in fs::read_dir(&source)? {
            let entry = entry?;
            // Links could lead anywhere, even in a circle.
            if !entry.file_type()?.is_symlink() {
                copy_into(&target, &entry.path())?;
            }
        }
        return Ok(target);
    }
    if is_same(&source, &target)? {
        return Ok(target);
    }
    let (target, mut new) = create_free(&target)?;
    let copied = fs::File::open(&source).and_then(|mut old| io::copy(&mut old, &mut new));
    if let Err(error) = copied {
        fs::remove_file(&target).ok();
        return Err(error);
    }
    Ok(target)
}

/// Creates a file, with a number in its name if the name is taken.
pub fn create_free(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    free(path, |it| fs::File::create_new(it))
}

fn free<T>(path: &Path, create: impl Fn(&Path) -> io::Result<T>) -> io::Result<(PathBuf, T)> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path.extension().map(|it| it.to_string_lossy());
    let ending = ending.map(|it| format!(".{it}")).unwrap_or_default();
    let mut target = path.to_path_buf();
    for number in 2.. {
        match create(&target) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 10_000 => {
                target = path.with_file_name(format!("{stem}-{number}{ending}"));
            }
            result => return result.map(|it| (target, it)),
        }
    }
    unreachable!("the last number returns")
}

fn is_same(one: &Path, other: &Path) -> io::Result<bool> {
    let (Ok(first), Ok(second)) = (fs::metadata(one), fs::metadata(other)) else {
        return Ok(false);
    };
    if !second.is_file() || first.len() != second.len() {
        return Ok(false);
    }
    let [mut one, mut other] = [one, other].map(|it| fs::File::open(it).map(io::BufReader::new));
    let (one, other) = (one.as_mut(), other.as_mut());
    let (Ok(one), Ok(other)) = (one, other) else {
        return Ok(false);
    };
    loop {
        let (left, right) = (one.fill_buf()?, other.fill_buf()?);
        let count = left.len().min(right.len());
        if count == 0 {
            return Ok(left.len() == right.len());
        }
        if left[..count] != right[..count] {
            return Ok(false);
        }
        one.consume(count);
        other.consume(count);
    }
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
    fn moves_into_folders() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("x.tex"), "x").unwrap();
        let moved = move_into(&root.join("a"), &root.join("x.tex")).unwrap();
        assert_eq!(moved, root.join("a/x.tex"));
        assert_eq!(fs::read_to_string(&moved).unwrap(), "x");
        fs::write(root.join("x.tex"), "other").unwrap();
        assert!(
            move_into(&root.join("a"), &root.join("x.tex")).is_err(),
            "taken"
        );
        assert!(
            move_into(&root.join("a/b"), &root.join("a")).is_err(),
            "into itself"
        );
        assert!(move_into(&root.join("a"), &root.join("a")).is_err());
        move_into(root, &root.join("a/b")).unwrap();
        assert!(root.join("b").is_dir());
    }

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
    fn copies_get_free_names() {
        let [from, to] = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let (from, to) = (from.path(), to.path());
        let file = from.join("a.png");
        fs::write(&file, "one").unwrap();
        assert_eq!(copy_into(to, &file).unwrap(), to.join("a.png"));
        assert_eq!(copy_into(to, &file).unwrap(), to.join("a.png"));
        fs::write(&file, "two").unwrap();
        assert_eq!(copy_into(to, &file).unwrap(), to.join("a-2.png"));
        assert_eq!(fs::read_to_string(to.join("a.png")).unwrap(), "one");
        let copy = copy_into(to, from).unwrap();
        assert_eq!(fs::read_to_string(copy.join("a.png")).unwrap(), "two");
        let inner = create_folder(from, "inner").unwrap();
        assert!(copy_into(&inner, from).is_err());
    }

    #[test]
    fn names_stay_inside_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["", " ", ".", "..", "../a", "a/b", "a\\b", "/etc/a"] {
            assert!(create_file(folder.path(), name).is_err(), "{name:?}");
        }
    }
}
