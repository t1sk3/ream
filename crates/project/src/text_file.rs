use std::{
    borrow::Cow,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::encoding::{self, OldEncoding};
use similar::{Algorithm, capture_diff_slices_deadline};

/// A file on disk whose text is edited as UTF-8 with `\n` line endings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    path: PathBuf,
    endings: Endings,
    /// `None` for UTF-8. Saving keeps it.
    encoding: Option<OldEncoding>,
    /// Whether it may be in an older encoding.
    takes_old: bool,
}

impl TextFile {
    /// Opens `path`, which has to be UTF-8, following symlinks so that saving
    /// keeps them intact.
    pub fn open(path: &Path) -> io::Result<(Self, String)> {
        let mut file = Self::missing(path.canonicalize()?);
        let text = file.read()?;
        Ok((file, text))
    }

    /// Opens `path` as [`Self::open`] does, but a LaTeX file may also be in an
    /// older encoding, such as the `usual` one of its project.
    pub fn open_any(path: &Path, usual: Option<OldEncoding>) -> io::Result<(Self, String)> {
        let mut file = Self::missing(path.canonicalize()?);
        file.takes_old = true;
        let bytes = fs::read(&file.path)?;
        let (text, encoding) = encoding::decode(&file.path, bytes, usual)?;
        file.encoding = encoding;
        let text = file.without_returns(text);
        Ok((file, text))
    }

    /// A file that is missing now; saving creates it.
    pub fn missing(path: PathBuf) -> Self {
        Self {
            path,
            endings: Endings::default(),
            encoding: None,
            takes_old: false,
        }
    }

    /// The same file, to be written in `encoding`, or in UTF-8.
    pub fn in_encoding(mut self, encoding: Option<OldEncoding>) -> Self {
        self.encoding = encoding;
        self.takes_old |= encoding.is_some();
        self
    }

    /// The older encoding that saving writes, or `None` for UTF-8.
    pub fn encoding(&self) -> Option<OldEncoding> {
        self.encoding
    }

    /// Writes UTF-8 from now on if the file on disk is that already, as one
    /// with only plain letters is. Returns whether it does.
    pub fn prefer_utf8(&mut self) -> bool {
        let bytes = fs::read(&self.path).unwrap_or_default();
        if str::from_utf8(&bytes).is_ok() {
            self.encoding = None;
        }
        self.encoding.is_none()
    }

    /// Saves `text` as another file, at `path`, and returns that file. What was
    /// there stays as it is until all of the text is written. The new file gets
    /// the line endings of `from`, the file that the text had until now, and
    /// its encoding if LaTeX reads it.
    pub fn save_as(path: &Path, from: Option<&Self>, text: &str) -> io::Result<Self> {
        let path = target_of(path)?;
        // Replacing a file takes no more than a folder that can be written, so
        // whether the file itself may be changed is asked here.
        if let Ok(metadata) = fs::metadata(&path) {
            if metadata.is_dir() {
                return Err(io::ErrorKind::IsADirectory.into());
            }
            if !metadata.is_file() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            fs::OpenOptions::new().write(true).open(&path)?;
        }
        let encoding = from.and_then(|it| it.encoding);
        let encoding = encoding.filter(|_| encoding::is_latex(&path));
        let mut file = Self::missing(path).in_encoding(encoding);
        if let Some(from) = from {
            file.endings = from.endings.clone();
            file.takes_old = from.takes_old;
        }
        file.save(text)?;
        Ok(file)
    }

    /// Reads the file as it is on disk now.
    pub fn read(&mut self) -> io::Result<String> {
        let bytes = fs::read(&self.path)?;
        let text = if self.takes_old {
            let (text, encoding) = encoding::decode_again(&self.path, bytes, self.encoding)?;
            self.encoding = encoding;
            text
        } else {
            String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData)?
        };
        Ok(self.without_returns(text))
    }

    /// Notes the line endings of `text` and takes them out.
    fn without_returns(&mut self, text: String) -> String {
        self.endings = Endings::of(&text);
        match self.endings {
            Endings::Unix => text,
            Endings::Windows | Endings::Mixed(_) => text.replace("\r\n", "\n"),
        }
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
        let text = self.endings.put_in(text);
        // First, as it fails if the encoding lacks a letter.
        let bytes = match self.encoding {
            Some(encoding) => encoding.encode(&text)?,
            None => text.as_bytes().into(),
        };
        replace(&self.path, |file| file.write_all(&bytes))
    }
}

/// How the lines of a file end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Endings {
    /// `\n`
    #[default]
    Unix,
    /// `\r\n`
    Windows,
    /// Some of both. Has the text as it was read, so that lines that stay the
    /// same can keep their ending.
    Mixed(String),
}

impl Endings {
    fn of(text: &str) -> Self {
        let windows = text.matches("\r\n").count();
        if windows == 0 {
            Self::Unix
        } else if windows == text.matches('\n').count() {
            Self::Windows
        } else {
            Self::Mixed(text.to_string())
        }
    }

    /// Gives `text`, which has only `\n`, these endings.
    fn put_in<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self {
            Self::Unix => text.into(),
            Self::Windows => text.replace('\n', "\r\n").into(),
            Self::Mixed(before) => put_mixed_endings_in(text, before).into(),
        }
    }
}

/// Lines that were in `before` keep their ending. New ones get the ending that
/// most lines have.
fn put_mixed_endings_in(text: &str, before: &str) -> String {
    let (old, is_windows): (Vec<_>, Vec<_>) = before
        .split_inclusive('\n')
        .map(|line| match line.strip_suffix("\r\n") {
            Some(line) => (line, true),
            None => (line.strip_suffix('\n').unwrap_or(line), false),
        })
        .unzip();
    let new: Vec<_> = text.split('\n').collect();
    let mostly_windows = 2 * before.matches("\r\n").count() > before.matches('\n').count();
    let mut endings = vec![mostly_windows; new.len()];
    // A long text of which nothing is the same would take very long to compare.
    let deadline = Instant::now() + Duration::from_secs(1);
    let steps = capture_diff_slices_deadline(Algorithm::Myers, &old, &new, Some(deadline));
    for step in steps {
        // A line that was changed also keeps its ending.
        for (old, new) in step.old_range().zip(step.new_range()) {
            // The last line may have had none.
            if old + 1 < is_windows.len() || before.ends_with('\n') {
                endings[new] = is_windows[old];
            }
        }
    }
    let mut result = String::with_capacity(before.len().max(text.len()));
    for (index, line) in new.iter().enumerate() {
        if index > 0 {
            let is_windows = endings[index - 1];
            result.push_str(if is_windows { "\r\n" } else { "\n" });
        }
        result.push_str(line);
    }
    result
}

/// Puts a new file at `path` in one step, so that a crash, an error or a full
/// disk leaves the old one as it is.
fn replace(path: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let permissions = fs::metadata(path).ok().map(|it| it.permissions());
    let builder = &mut tempfile::Builder::new();
    #[cfg(unix)]
    if permissions.is_none() {
        // As any new file, and not only for this user.
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    // It is removed again when something fails.
    let mut file = builder.tempfile_in(folder)?;
    write(file.as_file_mut())?;
    file.as_file().sync_all()?;
    if let Some(permissions) = permissions {
        fs::set_permissions(file.path(), permissions)?;
    }
    file.persist(path)?;
    Ok(())
}

/// Where a file saved at `path` really goes: a symlink stays, also when the
/// file that it points to is not there yet.
fn target_of(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    // Links that lead in a circle are an error of `canonicalize`.
    loop {
        match path.canonicalize() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            found => return found,
        }
        let folder = path.parent().filter(|it| !it.as_os_str().is_empty());
        let folder = folder.unwrap_or(Path::new(".")).canonicalize()?;
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let place = folder.join(name);
        match fs::read_link(&place) {
            Ok(target) => path = folder.join(target),
            Err(_) => return Ok(place),
        }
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

    fn saved(before: &str, change: impl Fn(&str) -> String) -> String {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.tex");
        fs::write(&path, before).unwrap();
        let (file, text) = TextFile::open(&path).unwrap();
        file.save(&change(&text)).unwrap();
        fs::read_to_string(&path).unwrap()
    }

    #[test]
    fn mixed_line_endings_stay_where_nothing_changed() {
        let same = str::to_string;
        for mixed in [
            "one\r\ntwo\nthree\nfour\n",
            "one\ntwo\r\nthree\r\nfour",
            "\r\n\n\r\n\n",
            "a\r\r\nb\rc\nd\r",
        ] {
            assert_eq!(saved(mixed, same), mixed);
        }
        let mixed = "one\r\ntwo\nthree\nfour\r\nfive\n";
        // Two places at once, with a new line and a changed one.
        assert_eq!(
            saved(mixed, |it| it
                .replace("one\n", "zero\none\n")
                .replace("four", "4")),
            "zero\none\r\ntwo\nthree\n4\r\nfive\n"
        );
        assert_eq!(
            saved(mixed, |it| it.replace("two\nthree\n", "")),
            "one\r\nfour\r\nfive\n"
        );
        assert_eq!(saved(mixed, |_| String::new()), "");
        // New lines are as most lines are.
        assert_eq!(
            saved("one\r\ntwo\r\nthree\nlast", |it| format!("{it}\nnew\n")),
            "one\r\ntwo\r\nthree\nlast\r\nnew\r\n"
        );
    }

    #[test]
    fn saving_as_replaces_a_file_and_keeps_the_line_endings() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.tex"), folder.path().join("b.tex"));
        fs::write(&from, "one\r\ntwo\r\n").unwrap();
        fs::write(&to, "old\n").unwrap();
        let (from, text) = TextFile::open(&from).unwrap();
        let file = TextFile::save_as(&to, Some(&from), &text).unwrap();
        assert_eq!(file.path(), to.canonicalize().unwrap());
        assert_eq!(fs::read_to_string(&to).unwrap(), "one\r\ntwo\r\n");
        // Into a new file, of a text that had none.
        let new = folder.path().join("c.tex");
        let file = TextFile::save_as(&new, None, "new\n").unwrap();
        assert_eq!(file.path(), new.canonicalize().unwrap());
        assert_eq!(fs::read_to_string(&new).unwrap(), "new\n");
    }

    #[test]
    fn a_save_that_fails_leaves_the_old_file_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.tex");
        let count = || fs::read_dir(folder.path()).unwrap().count();
        // The disk is full halfway.
        let fill = |file: &mut fs::File| {
            file.write_all(b"ne")?;
            Err(io::ErrorKind::StorageFull.into())
        };
        assert!(replace(&path, fill).is_err());
        assert_eq!(count(), 0);
        fs::write(&path, "old").unwrap();
        assert!(replace(&path, fill).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(count(), 1);
        // Not on top of a folder, or in one that is not there.
        assert!(TextFile::save_as(folder.path(), None, "new").is_err());
        assert!(TextFile::save_as(&folder.path().join("no/a.tex"), None, "new").is_err());
        assert_eq!(count(), 1);
    }

    #[test]
    fn saving_as_leaves_a_file_that_may_not_be_changed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.tex");
        fs::write(&path, "old").unwrap();
        let before = fs::metadata(&path).unwrap().permissions();
        let mut permissions = before.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        // An administrator may change it all the same.
        if fs::OpenOptions::new().write(true).open(&path).is_err() {
            assert!(TextFile::save_as(&path, None, "new").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        }
        // Windows does not remove it otherwise.
        fs::set_permissions(&path, before).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn saving_as_keeps_permissions_and_symlinks() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let mode = |name: &str| fs::metadata(root.join(name)).unwrap().permissions().mode() & 0o777;
        let is_link = |name: &str| root.join(name).symlink_metadata().unwrap().is_symlink();

        fs::write(root.join("a.tex"), "old").unwrap();
        fs::set_permissions(root.join("a.tex"), fs::Permissions::from_mode(0o640)).unwrap();
        symlink("a.tex", root.join("link.tex")).unwrap();
        let file = TextFile::save_as(&root.join("link.tex"), None, "new").unwrap();
        assert_eq!(file.path(), root.join("a.tex"));
        assert_eq!(fs::read_to_string(root.join("a.tex")).unwrap(), "new");
        assert!(is_link("link.tex"));
        assert_eq!(mode("a.tex"), 0o640);

        // The file of the link is not there yet.
        fs::create_dir(root.join("sub")).unwrap();
        symlink("sub/b.tex", root.join("first.tex")).unwrap();
        let file = TextFile::save_as(&root.join("first.tex"), None, "new").unwrap();
        assert_eq!(file.path(), root.join("sub/b.tex"));
        assert!(is_link("first.tex"));

        // A new file is like one that any other program makes.
        fs::write(root.join("other"), "").unwrap();
        assert_eq!(mode("sub/b.tex"), mode("other"));
        symlink("circle", root.join("circle")).unwrap();
        assert!(TextFile::save_as(&root.join("circle"), None, "new").is_err());
    }

    #[test]
    fn older_encodings_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.tex");
        fs::write(&path, b"caf\xe9\r\n").unwrap();
        assert!(TextFile::open(&path).is_err());
        let (mut file, text) = TextFile::open_any(&path, None).unwrap();
        assert_eq!(text, "café\n");
        file.save("cafés\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"caf\xe9s\r\n");

        // A letter that it lacks: the file stays as it is.
        let error = file.save("cafés →\n").unwrap_err().to_string();
        assert!(error.contains('→'), "{error}");
        assert_eq!(fs::read(&path).unwrap(), b"caf\xe9s\r\n");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);

        // Also when no letter tells for a while.
        file.save("cafe\n").unwrap();
        assert_eq!(file.read().unwrap(), "cafe\n");
        file.save("\\inputencoding{latin2} é\n").unwrap();
        assert!(fs::read(&path).unwrap().ends_with(b" \xe9\r\n"));
        assert!(file.read().unwrap().ends_with(" é\n"));
        assert_eq!(file.encoding(), Some(OldEncoding::WINDOWS_1252));

        // Another file for LaTeX gets it too; Typst only reads UTF-8.
        TextFile::save_as(&folder.path().join("b.tex"), Some(&file), "é").unwrap();
        assert_eq!(fs::read(folder.path().join("b.tex")).unwrap(), b"\xe9");
        TextFile::save_as(&folder.path().join("b.typ"), Some(&file), "é").unwrap();
        assert_eq!(
            fs::read(folder.path().join("b.typ")).unwrap(),
            "é".as_bytes()
        );

        // Another program may convert it.
        assert!(!file.prefer_utf8());
        fs::write(&path, "é").unwrap();
        assert_eq!(file.read().unwrap(), "é");
        assert_eq!(file.encoding(), None);
    }
}
