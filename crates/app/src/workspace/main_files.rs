//! Which files of the project are parts that a main file includes, as the
//! last look at the folder found.

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct MainFiles {
    /// The main file of each part.
    of: HashMap<PathBuf, PathBuf>,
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
        true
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
