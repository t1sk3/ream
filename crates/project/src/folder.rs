use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

/// A file or folder of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    /// `None` for files.
    pub children: Option<Vec<Entry>>,
}

/// Opening a home folder by accident must not exhaust memory.
const MAX_ENTRIES: usize = 20_000;

/// Lists a project, folders first. Leaves out hidden files and whatever
/// `.gitignore` excludes, and does not follow symlinks.
pub fn scan(root: &Path) -> Vec<Entry> {
    // Folders being filled, outermost first.
    let mut open = vec![Entry {
        path: root.to_path_buf(),
        name: String::new(),
        children: Some(Vec::new()),
    }];
    let walk = WalkBuilder::new(root)
        .require_git(false)
        .sort_by_file_name(Ord::cmp)
        .build();
    for found in walk.flatten().skip(1).take(MAX_ENTRIES) {
        while open.len() > found.depth() {
            close_last(&mut open);
        }
        let entry = Entry {
            path: found.path().to_path_buf(),
            name: found.file_name().to_string_lossy().into_owned(),
            children: found
                .file_type()
                .is_some_and(|kind| kind.is_dir())
                .then(Vec::new),
        };
        if entry.children.is_some() {
            open.push(entry);
        } else {
            add(&mut open, entry);
        }
    }
    while open.len() > 1 {
        close_last(&mut open);
    }
    sorted(open.remove(0).children.unwrap_or_default())
}

fn close_last(open: &mut Vec<Entry>) {
    if let Some(mut folder) = open.pop() {
        folder.children = folder.children.map(sorted);
        add(open, folder);
    }
}

fn add(open: &mut [Entry], entry: Entry) {
    if let Some(children) = open.last_mut().and_then(|it| it.children.as_mut()) {
        children.push(entry);
    }
}

fn sorted(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by_key(|entry| (entry.children.is_none(), entry.name.to_lowercase()));
    entries
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn outline(entries: &[Entry]) -> String {
        entries
            .iter()
            .map(|entry| match &entry.children {
                Some(children) => format!("{}({}) ", entry.name, outline(children).trim()),
                None => format!("{} ", entry.name),
            })
            .collect()
    }

    #[test]
    fn lists_folders_first_without_ignored_files() {
        let root = tempfile::tempdir().unwrap();
        for folder in ["b/deep", "a", "build", ".git"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        for file in [
            "main.tex",
            "B.bib",
            "b/deep/x.tex",
            "b/y.tex",
            "build/out",
            ".git/z",
        ] {
            fs::write(root.path().join(file), "").unwrap();
        }
        fs::write(root.path().join(".gitignore"), "build\n").unwrap();
        assert_eq!(
            outline(&scan(root.path())),
            "a() b(deep(x.tex) y.tex) B.bib main.tex "
        );
    }
}
