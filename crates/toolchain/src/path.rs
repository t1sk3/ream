//! Where installed programs are. An app opened from the Dock or the Finder
//! gets a short `PATH` from macOS, without the folders that a terminal adds.

use std::{
    env::{self, consts},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// Puts the folders where macOS has LaTeX and other programs into the `PATH`
/// of this program, and so of all that it starts: `latexmk` looks there for
/// `pdflatex` and `biber`. Does nothing on other systems.
///
/// Call it first in `main`, while there are no other threads: they could
/// read the environment while it changes.
pub fn complete() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let more = usual_folders(Path::new("/usr/local/texlive"));
    let Some(path) = completed(env::var_os("PATH"), more) else {
        return;
    };
    // The caller sees to it that there are no other threads.
    #[allow(unsafe_code)]
    unsafe {
        env::set_var("PATH", path);
    }
}

/// Where programs are on macOS, beside its own.
fn usual_folders(texlive: &Path) -> Vec<PathBuf> {
    // MacTeX and BasicTeX keep a link to the TeX in use here. It may be
    // installed while Ream runs, so it need not be there yet.
    let mut folders = vec![PathBuf::from("/Library/TeX/texbin")];
    folders.extend(newest_texlive(texlive));
    // Homebrew, on Apple's processors and on Intel's.
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    folders
}

/// The programs of the newest TeX Live that was installed without MacTeX, in
/// a folder for each year.
fn newest_texlive(root: &Path) -> Option<PathBuf> {
    fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|it| {
            let year: u16 = it.file_name().to_str()?.parse().ok()?;
            let programs = it.path().join("bin/universal-darwin");
            programs.is_dir().then_some((year, programs))
        })
        .max()
        .map(|(_, programs)| programs)
}

/// `path` with `more` behind it.
fn completed(path: Option<OsString>, more: Vec<PathBuf>) -> Option<OsString> {
    env::join_paths(folders_in(path, more)).ok()
}

/// The folders of `path` and `more`, each once. Relative ones are left out,
/// as they could start a program from the project.
fn folders_in(path: Option<OsString>, more: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in env::split_paths(&path.unwrap_or_default()).chain(more) {
        if folder.is_absolute() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The folders in which [`on_path`] looks, in this order.
pub fn searched_folders() -> Vec<PathBuf> {
    folders_in(env::var_os("PATH"), Vec::new())
}

/// Finds an installed program by its name without an ending.
pub fn on_path(name: &str) -> Option<PathBuf> {
    searched_folders()
        .iter()
        .find_map(|folder| program_in(folder, name))
}

/// The program with this name, without an ending, in one folder.
pub fn program_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let program = folder.join(format!("{name}{}", consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// What macOS gives to apps opened from the Dock.
    const DOCK: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

    #[test]
    fn the_path_of_the_dock_gets_the_folders_of_latex() {
        let root = tempfile::tempdir().unwrap();
        let more = usual_folders(root.path());
        let path = completed(Some(DOCK.into()), more.clone()).unwrap();
        let wanted = format!("{DOCK}:/Library/TeX/texbin:/opt/homebrew/bin:/usr/local/bin");
        assert_eq!(path, OsString::from(&wanted));
        // Again, as when Ream restarts itself.
        assert_eq!(completed(Some(path), more).unwrap(), OsString::from(wanted));
    }

    #[test]
    fn relative_folders_are_left_out() {
        let more = vec!["also/relative".into(), "/more".into()];
        let path = completed(Some(".:/usr/bin::bin:/usr/bin".into()), more);
        assert_eq!(path.unwrap(), "/usr/bin:/more");
        assert_eq!(completed(None, vec!["/more".into()]).unwrap(), "/more");
    }

    #[test]
    fn the_newest_texlive_is_taken() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(newest_texlive(&root.path().join("missing")), None);
        for year in ["2024", "2026", "2025", "texmf-local"] {
            fs::create_dir_all(root.path().join(year).join("bin/universal-darwin")).unwrap();
        }
        // Without programs for macOS, as after half an installation.
        fs::create_dir_all(root.path().join("2027")).unwrap();
        let newest = root.path().join("2026/bin/universal-darwin");
        assert_eq!(newest_texlive(root.path()), Some(newest.clone()));
        assert!(usual_folders(root.path()).contains(&newest));
    }
}
