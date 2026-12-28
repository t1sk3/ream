//! The user's vimrc: a file in the settings folder, and never one of a project.

use std::{
    fs,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{App, Global};

use crate::{
    settings::Settings,
    vim::{Mistake, Vimrc},
};

/// A file by mistake can be very large.
const LARGEST: u64 = 1 << 20;

#[derive(Default)]
struct Loaded {
    path: Option<PathBuf>,
    text: String,
    vimrc: Rc<Vimrc>,
    /// Why the file could not be read.
    problem: Option<String>,
    /// The user heard about the mistakes in it.
    is_told: bool,
}

impl Global for Loaded {}

pub fn default_path() -> Option<PathBuf> {
    Some(Settings::default_path()?.with_file_name("vimrc"))
}

/// `None` for a path leaves everything as it always is.
pub fn init(path: Option<PathBuf>, cx: &mut App) {
    cx.set_global(Loaded {
        path,
        ..Loaded::default()
    });
    refresh(cx);
}

pub fn current(cx: &App) -> Rc<Vimrc> {
    let loaded = cx.try_global::<Loaded>();
    loaded.map(|it| it.vimrc.clone()).unwrap_or_default()
}

/// Reads the file if it changed.
fn refresh(cx: &mut App) {
    let loaded = cx.default_global::<Loaded>();
    let Some(path) = &loaded.path else { return };
    let (text, problem) = match read(path) {
        Ok(text) => (text, None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (String::new(), None),
        // The last keys that could be read stay.
        Err(error) => (loaded.text.clone(), Some(crate::problem::explain(&error))),
    };
    if problem != loaded.problem {
        loaded.problem = problem;
        loaded.is_told = false;
    }
    if text != loaded.text {
        loaded.vimrc = Rc::new(Vimrc::parse(&text));
        loaded.text = text;
        loaded.is_told = false;
    }
}

fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    fs::File::open(path)?
        .take(LARGEST)
        .read_to_string(&mut text)?;
    Ok(text)
}

/// Reads the file if it changed. Returns what is wrong with it, once.
pub fn news(cx: &mut App) -> Option<String> {
    if !cx.global::<Settings>().vim {
        return None;
    }
    refresh(cx);
    let loaded = cx.default_global::<Loaded>();
    if std::mem::replace(&mut loaded.is_told, true) {
        return None;
    }
    let mut problems = problems(cx);
    let count = problems.len().checked_sub(1)?;
    let first = problems.swap_remove(0);
    Some(if count == 0 {
        tr!("Your vimrc: {problem}", problem = first)
    } else {
        trn!(
            count,
            "Your vimrc: {problem} (and {n} more, see the settings)",
            "Your vimrc: {problem} (and {n} more, see the settings)",
            problem = first
        )
    })
}

/// Everything that is wrong with the file, in the words for the user.
pub fn problems(cx: &App) -> Vec<String> {
    let Some(loaded) = cx.try_global::<Loaded>() else {
        return Vec::new();
    };
    let unread = loaded.problem.iter().cloned();
    let mistakes = loaded.vimrc.mistakes.iter();
    let mistakes = mistakes.map(|Mistake { line, message }| {
        tr!("line {line}: {problem}", line = line, problem = message)
    });
    unread.chain(mistakes).collect()
}

/// The file, with an example if there was none.
pub fn create(cx: &App) -> io::Result<PathBuf> {
    let path = cx.try_global::<Loaded>().and_then(|it| it.path.clone());
    let path = path.ok_or(io::ErrorKind::NotFound)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let about = tr!("Your own keys for Vim keys in Ream. Take the quote away to use a line.");
    let text = format!(
        "\" {about}\n\" inoremap jk <Esc>\n\" let mapleader = \" \"\n\" nnoremap <leader>w :w<CR>\n"
    );
    match fs::File::create_new(&path) {
        Ok(mut file) => file.write_all(text.as_bytes())?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn changes_count_at_once(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ream").join("vimrc");
        cx.update(|cx| {
            cx.set_global(Settings::default());
            cx.global_mut::<Settings>().vim = true;
            init(Some(path.clone()), cx);
            assert_eq!(news(cx), None);
            // The example is there once, and says nothing wrong.
            assert_eq!(create(cx).unwrap(), path);
            assert_eq!(news(cx), None);
            assert!(current(cx).maps.is_empty());

            fs::write(&path, "nmap a b\n!ls\nset x").unwrap();
            create(cx).unwrap();
            let news_now = news(cx).unwrap();
            assert!(news_now.contains("line 2"), "{news_now}");
            assert!(news_now.contains("1 more"), "{news_now}");
            assert_eq!(news(cx), None);
            assert_eq!(problems(cx).len(), 2);
            assert_eq!(current(cx).maps.len(), 1);

            // Not text: the last ones stay.
            fs::write(&path, [0xff, 0xfe]).unwrap();
            assert!(news(cx).is_some());
            assert_eq!(current(cx).maps.len(), 1);
            fs::remove_file(&path).unwrap();
            news(cx);
            assert!(problems(cx).is_empty());
            assert!(current(cx).maps.is_empty());
        });
    }
}
