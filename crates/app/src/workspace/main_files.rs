//! Which files of the project are parts that a main file includes, as the
//! last look at the folder found.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use ream_language::notebook;

#[derive(Default)]
pub(super) struct MainFiles {
    /// The main file of each part.
    of: HashMap<PathBuf, PathBuf>,
    /// Folders with notes of a notebook, which have a date in their names.
    note_folders: Rc<HashSet<PathBuf>>,
    /// Documents may have another preview since the last look.
    changed: bool,
}

impl MainFiles {
    /// Takes what a look at the folder found. Returns whether it differs.
    pub fn update(&mut self, found: HashMap<PathBuf, PathBuf>) -> bool {
        if self.of == found {
            return false;
        }
        self.of = found;
        self.changed = true;
        self.find_note_folders();
        true
    }

    /// A part that was made just now, before the next look at the folder.
    pub fn add(&mut self, part: PathBuf, main: PathBuf) {
        self.of.insert(part, main);
        self.find_note_folders();
    }

    fn find_note_folders(&mut self) {
        let is_note = |it: &&PathBuf| notebook::date_of(&it.to_string_lossy()).is_some();
        let parts = self.of.iter();
        let notes = parts.filter(|(part, main)| part.parent() != main.parent() && is_note(part));
        let folders = notes.filter_map(|(part, _)| Some(part.parent()?.to_path_buf()));
        self.note_folders = Rc::new(folders.collect());
    }

    pub fn note_folders(&self) -> Rc<HashSet<PathBuf>> {
        self.note_folders.clone()
    }

    /// All main files that have parts, always in the same order.
    pub fn mains(&self) -> BTreeSet<&PathBuf> {
        self.of.values().collect()
    }

    /// The main file that includes `part`, if any.
    pub fn of(&self, part: &Path) -> Option<&PathBuf> {
        self.of.get(part)
    }

    /// Whether documents may need another preview, once after each change.
    pub fn take_changed(&mut self) -> bool {
        mem::take(&mut self.changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_with_dated_parts_have_notes() {
        let mut main_files = MainFiles::default();
        main_files.update(HashMap::from([
            ("/p/chapters/one.typ".into(), "/p/main.typ".into()),
            ("/p/2026-01-02.typ".into(), "/p/main.typ".into()),
        ]));
        assert!(main_files.note_folders().is_empty());
        main_files.add("/p/a/2026-01-02-b.typ".into(), "/p/main.typ".into());
        assert_eq!(*main_files.note_folders(), HashSet::from(["/p/a".into()]));
        assert_eq!(main_files.mains().len(), 1);
    }

    #[test]
    fn a_change_is_told_once() {
        let mut main_files = MainFiles::default();
        assert!(!main_files.update(HashMap::new()));
        assert!(!main_files.take_changed());
        let found = HashMap::from([("/p/a.tex".into(), "/p/main.tex".into())]);
        assert!(main_files.update(found.clone()));
        assert_eq!(
            main_files.of(Path::new("/p/a.tex")),
            Some(&PathBuf::from("/p/main.tex"))
        );
        assert!(main_files.take_changed());
        assert!(!main_files.take_changed());
        assert!(!main_files.update(found));
        assert!(!main_files.take_changed());
    }
}
