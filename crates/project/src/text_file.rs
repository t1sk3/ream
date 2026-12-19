use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

/// A UTF-8 file on disk whose text is edited with `\n` line endings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    path: PathBuf,
    crlf: bool,
}

impl TextFile {
    /// Opens `path`, following symlinks so that saving keeps them intact.
    pub fn open(path: &Path) -> io::Result<(Self, String)> {
        let mut file = Self {
            path: path.canonicalize()?,
            crlf: false,
        };
        let text = file.read()?;
        Ok((file, text))
    }

    /// A file that is missing now; saving creates it.
    pub fn missing(path: PathBuf) -> Self {
        Self { path, crlf: false }
    }

    /// Creates an empty file, or empties the one that is there.
    pub fn create(path: &Path) -> io::Result<Self> {
        fs::write(path, "")?;
        Ok(Self::open(path)?.0)
    }

    /// Reads the file as it is on disk now.
    pub fn read(&mut self) -> io::Result<String> {
        let text = fs::read_to_string(&self.path)?;
        self.crlf = text.contains("\r\n");
        Ok(if self.crlf {
            text.replace("\r\n", "\n")
        } else {
            text
        })
    }

    /// The file now has another path.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Replaces the file in one step, so a crash cannot leave half of it.
    pub fn save(&self, text: &str) -> io::Result<()> {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        if self.crlf {
            file.write_all(text.replace('\n', "\r\n").as_bytes())?;
        } else {
            file.write_all(text.as_bytes())?;
        }
        file.as_file().sync_all()?;
        if let Ok(metadata) = fs::metadata(&self.path) {
            fs::set_permissions(file.path(), metadata.permissions())?;
        }
        file.persist(&self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_windows_line_endings() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.tex");
        fs::write(&path, "one\r\ntwo\r\n").unwrap();
        let (file, text) = TextFile::open(&path).unwrap();
        assert_eq!(text, "one\ntwo\n");
        file.save("one\nthree\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\r\nthree\r\n");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
