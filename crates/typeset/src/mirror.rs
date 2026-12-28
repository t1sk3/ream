//! A copy of a project with the unsaved text of open documents, for LaTeX,
//! which only reads files. Kept between builds and brought up to date, so
//! that only what changed is copied again. On Linux and macOS, files are
//! links to the project's own.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Result, ensure};

/// More files than a document project has; a home folder opened by mistake.
pub const MAX_FILES: usize = 20_000;

pub struct Mirror {
    folder: tempfile::TempDir,
    place: Place,
    /// What each copied file was when it was copied: size and time.
    copied: HashMap<PathBuf, (u64, Option<SystemTime>)>,
    /// Files that hold unsaved text instead of the project's.
    written: HashSet<PathBuf>,
}

/// Where a mirror is, to know its paths also while a build uses it.
#[derive(Clone)]
pub struct Place {
    folder: PathBuf,
    /// The path with links resolved, as LaTeX and SyncTeX report it.
    real: PathBuf,
}

impl Place {
    /// A path in the mirror as the path in the project, if it is one.
    pub fn to_project(&self, path: &Path, root: &Path) -> Option<PathBuf> {
        let inside = path
            .strip_prefix(&self.real)
            .or_else(|_| path.strip_prefix(&self.folder))
            .ok()?;
        Some(root.join(inside))
    }
}

impl Mirror {
    pub fn new() -> Result<Self> {
        let folder = crate::scratch::new_folder("mirror-")?;
        let place = Place {
            folder: folder.path().to_path_buf(),
            real: folder.path().canonicalize()?,
        };
        Ok(Self {
            folder,
            place,
            copied: HashMap::new(),
            written: HashSet::new(),
        })
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    /// Makes the mirror match `root`, with `unsaved` texts, by their path in
    /// the project, in place of the files.
    pub fn update(&mut self, root: &Path, unsaved: &HashMap<PathBuf, Cow<'_, [u8]>>) -> Result<()> {
        let mut seen = HashSet::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(inside) = folders.pop() {
            for entry in fs::read_dir(root.join(&inside))? {
                let entry = entry?;
                let name = entry.file_name();
                let path = inside.join(&name);
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    // Hidden folders such as .git are not for LaTeX; hidden
                    // files such as .latexmkrc may be.
                    if name.to_string_lossy().starts_with('.') {
                        continue;
                    }
                    fs::create_dir_all(self.path().join(&path))?;
                    folders.push(path);
                    continue;
                }
                ensure!(
                    seen.len() < MAX_FILES,
                    "the project has too many files to build it"
                );
                seen.insert(path.clone());
                match unsaved.get(&path) {
                    Some(text) => self.write(&path, text)?,
                    None => self.copy(root, &path)?,
                }
            }
        }
        // Files that are gone from the project go here too.
        let gone: Vec<_> = (self.copied.keys())
            .chain(&self.written)
            .filter(|it| !seen.contains(*it))
            .cloned()
            .collect();
        for path in gone {
            remove(&self.path().join(&path))?;
            self.copied.remove(&path);
            self.written.remove(&path);
        }
        Ok(())
    }

    /// Puts a text in place of a file, or beside the files, until the next
    /// update.
    pub fn write(&mut self, path: &Path, text: &[u8]) -> Result<()> {
        let place = self.path().join(path);
        // Never through a link, into the project.
        remove(&place)?;
        fs::write(&place, text)?;
        self.copied.remove(path);
        self.written.insert(path.to_path_buf());
        Ok(())
    }

    fn copy(&mut self, root: &Path, path: &Path) -> Result<()> {
        let source = root.join(path);
        let place = self.path().join(path);
        let metadata = fs::metadata(&source);
        let stamp = metadata
            .as_ref()
            .map(|it| (it.len(), it.modified().ok()))
            .unwrap_or_default();
        let is_current = !self.written.contains(path)
            && self.copied.get(path) == Some(&stamp)
            && place.symlink_metadata().is_ok();
        if is_current {
            return Ok(());
        }
        remove(&place)?;
        self.written.remove(path);
        link_or_copy(&source, &place)?;
        self.copied.insert(path.to_path_buf(), stamp);
        Ok(())
    }
}

/// A link costs nothing and follows the project; Windows needs rights for
/// links, so it gets a copy.
#[cfg(unix)]
fn link_or_copy(source: &Path, place: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, place)
}

#[cfg(windows)]
fn link_or_copy(source: &Path, place: &Path) -> io::Result<()> {
    fs::copy(source, place).map(|_| ())
}

fn remove(place: &Path) -> io::Result<()> {
    match fs::remove_file(place) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_project_with_unsaved_text() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("chapters")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join("main.tex"), "saved main").unwrap();
        fs::write(root.join("chapters/one.tex"), "saved one").unwrap();
        fs::write(root.join(".git/config"), "x").unwrap();
        fs::write(root.join(".latexmkrc"), "rc").unwrap();
        let mut mirror = Mirror::new().unwrap();
        let read =
            |mirror: &Mirror, path: &str| fs::read_to_string(mirror.path().join(path)).unwrap();

        let unsaved = HashMap::from([(
            PathBuf::from("chapters/one.tex"),
            Cow::from(&b"unsaved one"[..]),
        )]);
        mirror.update(&root, &unsaved).unwrap();
        assert_eq!(read(&mirror, "main.tex"), "saved main");
        assert_eq!(read(&mirror, "chapters/one.tex"), "unsaved one");
        assert!(!mirror.path().join(".git").exists());
        assert_eq!(read(&mirror, ".latexmkrc"), "rc");
        // The project is untouched.
        assert_eq!(
            fs::read_to_string(root.join("chapters/one.tex")).unwrap(),
            "saved one"
        );

        // Saved again, and a file gone and one new.
        fs::write(root.join("chapters/one.tex"), "saved again").unwrap();
        fs::remove_file(root.join("main.tex")).unwrap();
        fs::write(root.join("new.tex"), "new").unwrap();
        mirror.update(&root, &HashMap::new()).unwrap();
        assert_eq!(read(&mirror, "chapters/one.tex"), "saved again");
        assert_eq!(read(&mirror, "new.tex"), "new");
        assert!(mirror.path().join("main.tex").symlink_metadata().is_err());

        let inside = mirror
            .path()
            .canonicalize()
            .unwrap()
            .join("chapters/one.tex");
        assert_eq!(
            mirror.place().to_project(&inside, &root),
            Some(root.join("chapters/one.tex"))
        );
        assert_eq!(mirror.place().to_project(&root.join("x"), &root), None);
    }
}
