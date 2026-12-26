//! The details that help to solve a problem, for a report on GitHub.
//!
//! This is a list of what may go in, not of what must be left out: something
//! new is not in a report until someone adds it here. Text of documents,
//! names of files, folders, projects and people, addresses, keys, and the
//! output of other programs never go in. What comes from outside, such as
//! the path of a program, is compared with names that are written here, and
//! only the name written here goes in. `docs/security.md` has the same list
//! for users.
//!
//! Reports are in English, for those who read them.

mod computer;
mod programs;

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    env::consts,
    fmt::Write as _,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, Global, Window,
    component::{ActiveTheme as _, ThemeMode},
};
use ream_i18n::kind_of;
use ream_project::Entry;
use ream_toolchain::self_update::Installation;
use ream_typeset::sandbox::{Strength, strength};

use crate::{
    crash,
    settings::{Appearance, Settings},
    themes,
};
#[allow(unused_imports, reason = "for the window that shows a report")]
pub use programs::look_up_versions;

/// How many messages of Ream are remembered.
const MESSAGES: usize = 12;

/// Endings of files that go in by name. Any other could say something.
const ENDINGS: &[&str] = &[
    "bbx", "bib", "bst", "cbx", "cls", "csv", "dtx", "eps", "gif", "ins", "jpeg", "jpg", "json",
    "lua", "md", "mp3", "mp4", "ods", "otf", "pdf", "png", "py", "r", "sty", "svg", "tex", "toml",
    "tsv", "ttf", "txt", "typ", "webp", "xlsx", "yaml", "yml",
];

/// What the window shows, noted while it is drawn. The workspace itself
/// cannot be asked, as it may be the one that asks for a report.
#[derive(Default)]
struct Seen(RefCell<Shown>);

impl Global for Seen {}

#[derive(Default)]
struct Shown {
    screen: Option<Screen>,
    folder: Option<PathBuf>,
    /// The files in this folder, by their endings.
    files: Option<(PathBuf, BTreeMap<&'static str, usize>)>,
    sharing: Option<Sharing>,
    /// As they were shown, the last one at the end. Only their kinds go in.
    messages: VecDeque<String>,
}

#[derive(Clone, Copy)]
struct Screen {
    size: Option<(f32, f32)>,
    window: (f32, f32),
    scale: f32,
}

/// How a project is shared, without who takes part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    Host,
    Guest,
    /// In a session that a server hosts.
    OnServer,
    /// On a server, without a connection now.
    ServerAway,
    SealedFolder,
    SealedServer,
}

impl Sharing {
    fn describe(self) -> &'static str {
        match self {
            Self::Host => "host of a live session",
            Self::Guest => "guest in a live session",
            Self::OnServer => "on a server",
            Self::ServerAway => "on a server, not connected",
            Self::SealedFolder => "sealed, through a shared folder",
            Self::SealedServer => "sealed, on a server",
        }
    }
}

pub fn init(cx: &mut App) {
    cx.set_global(Seen::default());
}

/// Notes what the window shows. Called for each frame.
pub fn note_window(folder: Option<&Path>, sharing: Option<Sharing>, window: &Window, cx: &App) {
    let mut shown = cx.global::<Seen>().0.borrow_mut();
    let window_size = window.viewport_size();
    let size = window.display(cx).map(|it| it.bounds().size);
    shown.screen = Some(Screen {
        size: size.map(|it| (it.width.into(), it.height.into())),
        window: (window_size.width.into(), window_size.height.into()),
        scale: window.scale_factor(),
    });
    if shown.folder.as_deref() != folder {
        shown.folder = folder.map(Path::to_path_buf);
    }
    shown.sharing = sharing;
}

/// Notes a message in the status bar. Called for each frame.
pub fn note_message(message: &str, cx: &App) {
    let messages = &mut cx.global::<Seen>().0.borrow_mut().messages;
    if message.is_empty() || messages.back().is_some_and(|it| it == message) {
        return;
    }
    if messages.len() == MESSAGES {
        messages.pop_front();
    }
    messages.push_back(message.to_string());
}

/// Notes which kinds of files a project has.
pub fn note_files(folder: &Path, entries: &[Entry], cx: &App) {
    let mut endings = BTreeMap::new();
    count(entries, &mut endings);
    cx.global::<Seen>().0.borrow_mut().files = Some((folder.to_path_buf(), endings));
}

fn count(entries: &[Entry], endings: &mut BTreeMap<&'static str, usize>) {
    for entry in entries {
        if let Some(children) = &entry.children {
            count(children, endings);
            continue;
        }
        let ending = entry.path.extension().unwrap_or_default().to_string_lossy();
        let known = ENDINGS.iter().find(|it| it.eq_ignore_ascii_case(&ending));
        *endings.entry(known.copied().unwrap_or("")).or_default() += 1;
    }
}

/// All details, for a window that shows them before the user sends them.
/// Works anywhere, also while the workspace is being updated.
///
/// The first time, it asks programs for their versions, which can take
/// seconds. Run [`look_up_versions`] in the background before, and this
/// returns at once.
#[allow(dead_code, reason = "for the window that shows a report")]
pub fn details(cx: &App) -> String {
    let mut text = String::new();
    describe_ream(&mut text);
    describe_looks(&mut text, cx);
    let settings = cx.global::<Settings>();
    programs::describe(&mut text, &settings.latex_folder);
    describe_settings(&mut text, settings);
    programs::describe_own_agents(&mut text, settings);
    describe_project(&mut text, &cx.global::<Seen>().0.borrow());
    describe_crash(&mut text, crash::folder().as_deref());
    text
}

/// What the last crash said. It can quote a document, so it is no part of
/// the details, and only goes along if the user chooses that.
#[allow(dead_code, reason = "for the window that shows a report")]
pub fn crash_message() -> Option<String> {
    crash::last(&crash::folder()?)?.message()
}

/// What is known without a window, for `ream --report`. Changes nothing on
/// disk, as something there may be what keeps Ream from starting.
pub fn without_window() -> String {
    let mut text = String::new();
    describe_ream(&mut text);
    let settings = Settings::default_path().map(|it| Settings::peek(&it));
    match settings {
        Some(Ok(settings)) => {
            let language = Some(settings.language.as_str()).filter(|it| !it.is_empty());
            ream_i18n::set_language(language);
            describe_language(&mut text, &settings);
            programs::describe(&mut text, &settings.latex_folder);
            describe_settings(&mut text, &settings);
            programs::describe_own_agents(&mut text, &settings);
        }
        _ => {
            programs::describe(&mut text, "");
            text.push_str("Settings: the file cannot be read\n");
        }
    }
    describe_crash(&mut text, crash::folder().as_deref());
    text
}

fn describe_ream(text: &mut String) {
    let installed = match Installation::current() {
        Installation::AppImage(_) => "AppImage",
        Installation::Tarball(_) => "tarball",
        Installation::MacApp(_) => "app for macOS",
        Installation::Windows {
            all_users: true, ..
        } => "installer for Windows, for all users",
        Installation::Windows { .. } => "installer for Windows",
        Installation::Other => "package of the system, or built from source",
    };
    let version = env!("CARGO_PKG_VERSION");
    writeln!(text, "Ream {version} ({installed})").ok();
    writeln!(text, "System: {}, {}", computer::system(), consts::ARCH).ok();
}

fn describe_language(text: &mut String, settings: &Settings) {
    let language = ream_i18n::language().unwrap_or("en");
    let from = if settings.language.is_empty() {
        "as the system"
    } else {
        "chosen"
    };
    writeln!(text, "Language: {language}, {from}").ok();
}

fn describe_looks(text: &mut String, cx: &App) {
    let settings = cx.global::<Settings>();
    describe_language(text, settings);
    let is_dark = cx.theme().is_dark();
    let (mode, chosen) = if is_dark {
        (ThemeMode::Dark, &settings.dark_theme)
    } else {
        (ThemeMode::Light, &settings.light_theme)
    };
    let names = themes::names(mode);
    let name = match names.iter().find(|it| *it == chosen) {
        Some(name) => name.as_ref(),
        None if chosen.is_empty() => "the usual one",
        None => "another one",
    };
    let shade = if is_dark { "dark" } else { "light" };
    let from = match settings.appearance {
        Appearance::System => "as the system",
        Appearance::Light | Appearance::Dark => "chosen",
    };
    writeln!(text, "Theme: {name}, {shade} {from}").ok();
    if let Some(Screen {
        size,
        window,
        scale,
    }) = cx.global::<Seen>().0.borrow().screen
    {
        let of = |(width, height): (f32, f32)| format!("{width:.0} × {height:.0}");
        let size = size.map_or_else(|| "unknown size".into(), of);
        let window = of(window);
        writeln!(text, "Screen: {size}, scale {scale}; window {window}").ok();
    }
}

fn describe_settings(text: &mut String, settings: &Settings) {
    let sandbox = match strength(false) {
        Strength::Full => "files and network",
        Strength::Files => "files",
        Strength::Partial => "partly",
        Strength::None => "none",
    };
    writeln!(text, "Sandbox for LaTeX: {sandbox}").ok();
    let on = |it: bool| if it { "on" } else { "off" };
    let list = [
        ("saving by itself", settings.autosave),
        ("Vim keys", settings.vim),
        ("spelling", !settings.no_spelling),
        ("grammar", !settings.no_grammar),
        ("LanguageTool", !settings.languagetool.is_empty()),
        ("looking for updates", !settings.no_updates),
    ];
    let list = list.map(|(name, it)| format!("{name} {}", on(it)));
    writeln!(text, "Settings: {}", list.join(", ")).ok();
    let trust = |list: [bool; 3]| {
        let names = ["shell escape", "latexmkrc", "LuaLaTeX and Tectonic"];
        let allowed: Vec<_> = (names.iter().zip(list))
            .filter_map(|(name, it)| it.then_some(*name))
            .collect();
        if allowed.is_empty() {
            "nothing".to_string()
        } else {
            allowed.join(", ")
        }
    };
    let own = trust([
        settings.own_shell_escape,
        settings.own_latexmkrc,
        !settings.no_own_lualatex,
    ]);
    let shared = trust([
        settings.shared_shell_escape,
        settings.shared_latexmkrc,
        settings.shared_lualatex,
    ]);
    writeln!(text, "Allowed in own projects: {own}").ok();
    writeln!(text, "Allowed in shared projects: {shared}").ok();
}

fn describe_project(text: &mut String, shown: &Shown) {
    let project = match (&shown.folder, &shown.files) {
        (None, _) => "no folder open".to_string(),
        (Some(folder), Some((counted, endings))) if folder == counted => describe_files(endings),
        _ => "files not counted yet".to_string(),
    };
    writeln!(text, "Project: {project}").ok();
    let sharing = shown.sharing.map_or("not shared now", Sharing::describe);
    writeln!(text, "Sharing: {sharing}").ok();
    if shown.messages.is_empty() {
        return;
    }
    text.push_str("Last messages, without what was filled in:\n");
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for message in &shown.messages {
        let kind = kind_of(message).unwrap_or("(another message)");
        match kinds.last_mut() {
            Some((last, times)) if *last == kind => *times += 1,
            _ => kinds.push((kind, 1)),
        }
    }
    for (kind, times) in kinds {
        let times = if times > 1 {
            format!(" ({times} times)")
        } else {
            String::new()
        };
        writeln!(text, "- {}{times}", kind.replace('\n', " ")).ok();
    }
}

fn describe_files(endings: &BTreeMap<&'static str, usize>) -> String {
    let has = |it: &str| endings.contains_key(it);
    let kind = match (has("tex"), has("typ")) {
        (true, true) => "LaTeX and Typst",
        (true, false) => "LaTeX",
        (false, true) => "Typst",
        (false, false) => "neither LaTeX nor Typst",
    };
    let list: Vec<_> = endings
        .iter()
        .filter(|(ending, _)| !ending.is_empty())
        .map(|(ending, count)| format!("{count} .{ending}"))
        .chain(endings.get("").map(|count| format!("{count} other")))
        .collect();
    let total: usize = endings.values().sum();
    format!("{kind}, files: {total} ({})", list.join(", "))
}

fn describe_crash(text: &mut String, folder: Option<&Path>) {
    let Some(outline) = folder.and_then(crash::last).and_then(|it| it.outline()) else {
        return;
    };
    writeln!(text, "\nLast crash, without its message:\n{outline}").ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_endings_go_in() {
        let file = |name: &str| Entry {
            path: name.into(),
            name: name.into(),
            children: None,
        };
        let folder = Entry {
            children: Some(vec![file("a.PNG"), file("b.zebra"), file("zebra")]),
            ..file("zebra")
        };
        let mut endings = BTreeMap::new();
        count(&[folder, file("zebra.tex"), file("b.tex")], &mut endings);
        assert_eq!(
            describe_files(&endings),
            "LaTeX, files: 5 (1 .png, 2 .tex, 2 other)"
        );
    }
}
