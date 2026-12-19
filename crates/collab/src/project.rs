//! The files of a shared project, on disk and as documents that merge.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, ensure};
use rustex_project::{Entry, TextEdit, TextFile, scan};

use crate::{Message, SharedText};

/// Larger files are left out. They are more likely results than sources.
const MAX_FILE: u64 = 40_000_000;

/// A project that several people have a copy of.
///
/// It holds every text file. One that is open in an editor is a copy of its
/// own there; the two exchange updates like two computers do.
pub struct SharedProject {
    root: PathBuf,
    texts: BTreeMap<String, SharedText>,
    /// Files whose text is newer than the one on disk.
    unwritten: BTreeSet<String>,
}

impl SharedProject {
    /// Shares what is in a folder. Files that are `open` come with their
    /// [`SharedText::snapshot`], which may have unsaved text.
    pub fn share(root: &Path, open: &[(PathBuf, Vec<u8>)]) -> Result<Self> {
        let mut this = Self::empty(root.to_path_buf());
        for (path, file) in this.files() {
            let text = match open.iter().find(|(open, _)| *open == file) {
                Some((_, snapshot)) => SharedText::from_snapshot(snapshot)?,
                None => match TextFile::open(&file) {
                    Ok((_, text)) if !text.contains('\0') => SharedText::new(&text)?,
                    _ => continue,
                },
            };
            this.texts.insert(path, text);
        }
        Ok(this)
    }

    /// A copy to fill with [`Self::add`]. The folder should be new.
    pub fn empty(root: PathBuf) -> Self {
        Self {
            root,
            texts: BTreeMap::new(),
            unwritten: BTreeSet::new(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn files(&self) -> Vec<(String, PathBuf)> {
        let mut files = Vec::new();
        let mut entries = scan(&self.root);
        while let Some(Entry { path, children, .. }) = entries.pop() {
            match children {
                Some(children) => entries.extend(children),
                None => {
                    // A link could lead out of the project.
                    let is_plain = fs::symlink_metadata(&path)
                        .is_ok_and(|it| it.is_file() && it.len() <= MAX_FILE);
                    if let Some(name) = self.name_of(&path).filter(|_| is_plain) {
                        files.push((name, path));
                    }
                }
            }
        }
        files.sort();
        files
    }

    /// What the others call a file of ours.
    pub fn name_of(&self, file: &Path) -> Option<String> {
        let parts: Option<Vec<_>> = file
            .strip_prefix(&self.root)
            .ok()?
            .components()
            .map(|part| part.as_os_str().to_str())
            .collect();
        Some(parts?.join("/")).filter(|it| is_safe_path(it))
    }

    pub fn text(&self, path: &str) -> Option<&SharedText> {
        self.texts.get(path)
    }

    /// All text files, for someone who joins.
    pub fn text_messages(&self) -> Result<Vec<Message>> {
        self.texts
            .iter()
            .map(|(path, text)| {
                Ok(Message::Text {
                    path: path.clone(),
                    snapshot: text.snapshot()?,
                })
            })
            .collect()
    }

    /// The other files, to be read without holding up the interface.
    pub fn other_files(&self) -> Vec<(String, PathBuf)> {
        let mut files = self.files();
        files.retain(|(path, _)| !self.texts.contains_key(path));
        files
    }

    /// Takes a file that the host sent, in a [`Self::empty`] copy.
    pub fn add(&mut self, message: Message) -> Result<()> {
        match message {
            Message::Text { path, snapshot } => {
                let file = self.place_for(&path)?;
                let text = SharedText::from_snapshot(&snapshot)?;
                TextFile::missing(file).save(&text.text())?;
                self.texts.insert(path, text);
            }
            Message::Binary { path, content } => fs::write(self.place_for(&path)?, content)?,
            _ => {}
        }
        Ok(())
    }

    fn place_for(&self, path: &str) -> Result<PathBuf> {
        ensure!(is_safe_path(path), "the host sent an unsafe file name");
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().context("no folder")?)?;
        Ok(file)
    }

    /// Merges a change. Returns whether there was anything new in it.
    pub fn merge(&mut self, path: &str, update: &[u8]) -> Result<bool> {
        let text = self.texts.get_mut(path);
        let text = text.context("a change to an unknown file")?;
        let before = text.version();
        text.import(update)?;
        let is_news = text.version() != before;
        if is_news {
            self.unwritten.insert(path.to_string());
        }
        Ok(is_news)
    }

    /// Writes changed files, except `open` ones: their editor does that.
    pub fn write_files(&mut self, open: &BTreeSet<String>) -> io::Result<()> {
        for path in std::mem::take(&mut self.unwritten) {
            if open.contains(&path) {
                continue;
            }
            if let Some(text) = self.texts.get(&path) {
                let file = self.root.join(&path);
                // Opening it finds out about its line endings.
                let file = match TextFile::open(&file) {
                    Ok((file, _)) => file,
                    Err(_) => TextFile::missing(file),
                };
                file.save(&text.text())?;
            }
        }
        Ok(())
    }

    /// Takes over what other programs did to files that are not `open`, and
    /// returns it for the others.
    pub fn read_files(&mut self, open: &BTreeSet<String>) -> Result<Vec<Message>> {
        let mut messages = Vec::new();
        for (path, text) in &mut self.texts {
            if open.contains(path) || self.unwritten.contains(path) {
                continue;
            }
            // A missing file stays in the session.
            let Ok((_, disk)) = TextFile::open(&self.root.join(path)) else {
                continue;
            };
            let old = text.text();
            let edit = TextEdit::new(0..old.len(), disk).trimmed(&old);
            if !edit.is_empty() {
                let before = text.version();
                text.apply_local(&[edit])?;
                messages.push(Message::Update {
                    path: path.clone(),
                    update: text.updates_since(&before)?,
                });
            }
        }
        Ok(messages)
    }
}

/// Whether a path from someone else stays in the project on every system, and
/// is not one of the hidden files that other programs obey.
pub fn is_safe_path(path: &str) -> bool {
    const RESERVED: &[&str] = &["con", "prn", "aux", "nul"];
    !path.is_empty()
        && path.len() < 1000
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or(part).to_lowercase();
            let is_device = RESERVED.contains(&stem.as_str())
                || (stem.len() == 4
                    && (stem.starts_with("com") || stem.starts_with("lpt"))
                    && stem.ends_with(|it: char| it.is_ascii_digit()));
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.contains(|it: char| it.is_control() || "\\:*?\"<>|".contains(it))
                && !is_device
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_lead_elsewhere_are_refused() {
        for path in ["main.tex", "a b/ü.typ", "img/x.png", "concept.tex"] {
            assert!(is_safe_path(path), "{path}");
        }
        for path in [
            "",
            "/etc/passwd",
            "../a",
            "a/../b",
            "a//b",
            ".git/config",
            "a/.latexmkrc",
            "C:\\a",
            "a\\b",
            "c:a",
            "nul",
            "COM1.txt",
            "a. ",
            "a\n",
        ] {
            assert!(!is_safe_path(path), "{path:?}");
        }
    }

    #[test]
    fn copies_follow_each_other_and_the_disk() {
        let (ours, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = |name: &str| ours.path().join(name);
        fs::create_dir(file("img")).unwrap();
        fs::write(file("main.tex"), "one\r\ntwo\r\n").unwrap();
        fs::write(file("img/x.png"), b"\x89PNG\0\xff").unwrap();
        fs::write(file(".secret"), "no").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hostname", file("link.txt")).unwrap();

        let mut host = SharedProject::share(ours.path(), &[]).unwrap();
        let mut guest = SharedProject::empty(theirs.path().to_path_buf());
        for message in host.text_messages().unwrap() {
            guest.add(message).unwrap();
        }
        let others = host.other_files();
        assert_eq!(others, [("img/x.png".to_string(), file("img/x.png"))]);
        assert_eq!(host.texts.len(), 1);
        let evil = Message::Binary {
            path: "../evil".into(),
            content: Vec::new(),
        };
        assert!(guest.add(evil).is_err());

        let none = BTreeSet::new();
        fs::write(theirs.path().join("main.tex"), "one\ntwo\nthree\n").unwrap();
        let news = guest.read_files(&none).unwrap();
        let [Message::Update { path, update }] = news.as_slice() else {
            panic!("{news:?}");
        };
        assert!(host.merge(path, update).unwrap());
        assert!(!host.merge(path, update).unwrap());
        assert!(host.merge("other.tex", update).is_err());
        // An open file is left to its editor.
        host.write_files(&BTreeSet::from(["main.tex".to_string()]))
            .unwrap();
        assert_eq!(fs::read(file("main.tex")).unwrap(), b"one\r\ntwo\r\n");
        host.merge(path, update).unwrap();
        host.unwritten.insert(path.clone());
        host.write_files(&none).unwrap();
        assert_eq!(
            fs::read(file("main.tex")).unwrap(),
            b"one\r\ntwo\r\nthree\r\n"
        );
        assert_eq!(host.read_files(&none).unwrap(), []);
    }
}
