//! The fonts that Typst documents can use.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::SystemTime,
};

use crate::catalog::{end_of_imports, with_line_end};
use typst::text::{Font, FontInfo};
use typst_kit::fonts::{self, FontPath, FontStore};

/// Fonts in this folder of a project are used without installing them.
pub const FOLDER: &str = "fonts";

/// Where a font family comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Project,
    /// Part of Typst, so it is the same everywhere.
    Typst,
    System,
}

/// Scanning system fonts is slow and the result never changes while running.
fn system() -> &'static [(FontPath, FontInfo)] {
    static FONTS: OnceLock<Vec<(FontPath, FontInfo)>> = OnceLock::new();
    FONTS.get_or_init(|| fonts::system().collect())
}

fn embedded() -> &'static [(Font, FontInfo)] {
    static FONTS: OnceLock<Vec<(Font, FontInfo)>> = OnceLock::new();
    FONTS.get_or_init(|| fonts::embedded().collect())
}

fn store(project: Vec<(FontPath, FontInfo)>) -> FontStore {
    let mut store = FontStore::new();
    // The first of several equal fonts is used.
    store.extend(project);
    store.extend(system().iter().map(|(font, info)| {
        let font = FontPath {
            path: font.path.clone(),
            index: font.index,
        };
        (font, info.clone())
    }));
    store.extend(embedded().iter().cloned());
    store
}

fn shared() -> Arc<FontStore> {
    static STORE: OnceLock<Arc<FontStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(store(Vec::new()))).clone()
}

/// The fonts for one project.
pub(crate) struct ProjectFonts {
    folder: PathBuf,
    /// What the folder had when its fonts were read.
    files: Vec<(PathBuf, u64, SystemTime)>,
    pub store: Arc<FontStore>,
}

impl ProjectFonts {
    pub fn new(root: &Path) -> Self {
        Self {
            folder: root.join(FOLDER),
            files: Vec::new(),
            store: shared(),
        }
    }

    /// Looks whether fonts came or went.
    pub fn update(&mut self) {
        let mut files = Vec::new();
        find_files(&self.folder, 0, &mut files);
        files.sort();
        if files != self.files {
            self.store = if files.is_empty() {
                shared()
            } else {
                Arc::new(store(fonts::scan(&self.folder).collect()))
            };
            self.files = files;
        }
    }
}

fn find_files(folder: &Path, depth: usize, files: &mut Vec<(PathBuf, u64, SystemTime)>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        // Does not follow links, which could lead out of the project.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() && depth < 5 {
            find_files(&entry.path(), depth + 1, files);
        } else if metadata.is_file() {
            let time = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((entry.path(), metadata.len(), time));
        }
    }
}

/// The names of all font families, sorted, with the origin of each.
pub fn families(project: Option<&Path>) -> Vec<(String, Origin)> {
    let own: Vec<_> = project
        .map(|root| fonts::scan(&root.join(FOLDER)).collect())
        .unwrap_or_default();
    let mut families = BTreeMap::new();
    let mut add = |info: &FontInfo, origin: Origin| {
        let known = families.entry(info.family.clone()).or_insert(origin);
        *known = origin.min(*known);
    };
    own.iter().for_each(|it| add(&it.1, Origin::Project));
    embedded().iter().for_each(|it| add(&it.1, Origin::Typst));
    system().iter().for_each(|it| add(&it.1, Origin::System));
    families.into_iter().collect()
}

/// Sets the font of a document below its imports, or changes the one that was
/// set like this before. `None` if nothing has to change.
pub fn with_font(text: &str, family: &str) -> Option<String> {
    const START: &str = "#set text(font: \"";
    const END: &str = "\")";
    let family = family.replace('\\', "\\\\").replace('"', "\\\"");
    let line = format!("{START}{family}{END}");
    let is_ours = |it: &&str| {
        let name = it.strip_prefix(START).and_then(|it| it.strip_suffix(END));
        name.is_some_and(|name| !name.contains('"'))
    };
    if let Some(old) = text.lines().find(is_ours) {
        return (old != line).then(|| text.replacen(old, &line, 1));
    }
    let (before, after) = text.split_at(end_of_imports(text));
    Some(format!("{}{line}\n{after}", with_line_end(before)))
}

/// Whether Typst can use a file of this name as a font.
pub fn is_font(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str());
    let ending = ending.map(str::to_ascii_lowercase);
    matches!(ending.as_deref(), Some("ttf" | "otf" | "ttc" | "otc"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_the_font_once() {
        let text = "#import \"a.typ\"\n= Title\n";
        let one = with_font(text, "One").unwrap();
        assert_eq!(
            one,
            "#import \"a.typ\"\n#set text(font: \"One\")\n= Title\n"
        );
        let two = with_font(&one, "Two").unwrap();
        assert_eq!(two, one.replace("One", "Two"));
        assert_eq!(with_font(&two, "Two"), None);
    }

    #[test]
    fn projects_bring_their_fonts() {
        let root = tempfile::tempdir().unwrap();
        let mut fonts = ProjectFonts::new(root.path());
        fonts.update();
        assert!(Arc::ptr_eq(&fonts.store, &shared()));
        let has_project_font = |root: &Path| {
            let families = families(Some(root));
            families.iter().any(|it| it.1 == Origin::Project)
        };
        assert!(!has_project_font(root.path()));

        let folder = root.path().join(FOLDER).join("more");
        fs::create_dir_all(&folder).unwrap();
        let data = embedded()[0].0.data();
        fs::write(folder.join("a.otf"), data).unwrap();
        fonts.update();
        let store = fonts.store.clone();
        assert!(!Arc::ptr_eq(&store, &shared()));
        assert!(has_project_font(root.path()));
        fonts.update();
        assert!(Arc::ptr_eq(&store, &fonts.store));

        fs::remove_dir_all(folder).unwrap();
        fonts.update();
        assert!(Arc::ptr_eq(&fonts.store, &shared()));
    }
}
