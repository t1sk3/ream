#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate ream_i18n;
mod access;
mod assets;
mod chat;
mod chats;
mod component_texts;
mod crash;
mod dates;
mod document;
mod first_place;
mod insert;
mod language_server;
mod languages;
mod logo;
mod menu_bar;
mod menus;
mod player;
mod preview;
mod print;
mod problem;
mod prompt;
mod report;
mod session;
mod settings;
mod shared_editor;
mod shortcuts;
mod spelling;
mod table;
mod templates;
mod terminal;
mod text_commands;
mod themes;
mod tools;
mod viewer;
mod vim;
mod vimrc;
mod workbook;
mod workspace;

use std::{env, io, path::PathBuf, process::ExitCode, sync::Arc, time::Duration};

use futures_util::StreamExt as _;
use gpui_kit::{
    App, AppContext as _, KeyBinding, NoAction, TaskExt as _, TitlebarOptions, WindowOptions,
    base::input::{Redo, ShowCompletions},
};
use ream_agents::tools::{ARGUMENT, connect};
use ream_project::{Recovery, Unsaved};

use crate::{
    document::Backups,
    settings::Settings,
    shared_editor::{
        Bold, DeleteLine, DuplicateLineDown, DuplicateLineUp, Formula, InsertLineBelow, Italic,
        MoveLineDown, MoveLineUp, SelectLine, SelectNextOccurrence, ToggleLineComment, Underline,
    },
    spelling::Spelling,
    tools::Tools,
    workspace::{
        AddComment, BuildNow, CloseTab, ExportPdf, FitPreview, Format, GoToHeading, GoToLine,
        InsertCitation, InsertDefinition, InsertEquation, InsertExample, InsertQuestion,
        InsertReference, InsertSummary, InsertSymbol, InsertTable, InsertTheorem, InsertTodo,
        NewDocument, NewFromTemplate, NewNote, NextMistake, NextPart, NextProblem, NextTab,
        OpenFile, OpenFolder, Present, PreviousPart, PreviousProblem, PreviousTab, Print, Quit,
        Rename, RestartWith, Save, SaveAs, ShowCommands, ShowInPreview, ShowSettings, Start,
        ToggleAppearance, ToggleChat, ToggleGit, Workspace, ZoomIn, ZoomOut,
    },
};

fn main() -> ExitCode {
    if env::args_os().nth(1).is_some_and(|it| it == ARGUMENT) {
        return match connect() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("ream: cannot reach the window: {error}");
                ExitCode::FAILURE
            }
        };
    }
    // Before anything starts a thread, and before a report says what is found.
    ream_toolchain::path::complete();
    match env::args_os().nth(1).as_ref().and_then(|it| it.to_str()) {
        Some("--version" | "-V") => {
            println!("ream {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("--report") => {
            print!("{}", report::without_window());
            return ExitCode::SUCCESS;
        }
        Some("--help" | "-h") => {
            println!(
                "Ream {}, an editor for LaTeX and Typst\n\n\
                 Usage: ream [FILE OR FOLDER]\n\n\
                 Opens the file or folder, or the start page without one.\n\n\
                 Options:\n  -h, --help     Show this\n  -V, --version  Show the version\n      \
                 --report   Show the details that help to solve a problem",
                env!("CARGO_PKG_VERSION")
            );
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let crashes = crash::folder();
    let crashed = crashes.as_deref().and_then(crash::left_behind);
    if let Some(folder) = crashes {
        crash::watch(folder);
    }
    let start = match env::args_os().nth(1).map(PathBuf::from) {
        None => Start::Welcome,
        Some(path) if path.is_dir() => Start::Folder(path),
        // The window says so if it cannot be opened.
        Some(path) => Start::File(path),
    };
    // Files opened from the Finder arrive this way, also while running.
    let (opened, mut to_open) = futures_channel::mpsc::unbounded::<Vec<String>>();
    let app = gpui_kit::application().with_assets(assets::AppAssets);
    app.on_open_urls(move |urls| {
        opened.unbounded_send(urls).ok();
    });
    app.run(move |cx: &mut App| {
        let (settings, trouble) = Settings::load(Settings::default_path());
        cx.set_global(settings::Troubles(trouble));
        // Before any text is shown.
        ream_i18n::set_language(Some(settings.language.as_str()).filter(|it| !it.is_empty()));
        settings::follow_language();
        init(settings, cx);
        themes::own::init(themes::own::default_folder(), cx);
        vimrc::init(vimrc::default_path(), cx);
        if cfg!(target_os = "linux") {
            prompt::use_own_prompts(cx);
        }
        let (recovery, unsaved) = match start_recovery() {
            Ok((recovery, unsaved)) => (Some(recovery), unsaved),
            Err(error) => {
                eprintln!("ream: cannot keep copies of unsaved text: {error}");
                (None, Vec::new())
            }
        };
        cx.set_global(Backups(recovery));
        let data = dirs::data_local_dir();
        let data = data.map(|it| it.join("ream"));
        Spelling::init(data.as_ref().map(|it| it.join("dictionaries")), cx);
        Tools::init(data.map(|it| it.join("tools")), cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // Builds stop with Ream, and nothing of them stays behind; what an
        // earlier Ream left after a crash goes too.
        cx.on_app_quit(|cx| {
            ream_typeset::stop_all(Duration::from_secs(2));
            ream_typeset::scratch::remove_own();
            // A new version that was put in place.
            let then = cx
                .try_global::<RestartWith>()
                .and_then(|it| it.0.lock().ok()?.take());
            if let Some(then) = then
                && let Err(error) = then.start()
            {
                eprintln!("ream: cannot start the new version: {error}");
            }
            async {}
        })
        .detach();
        cx.background_spawn(async {
            ream_typeset::scratch::clean_up();
            ream_toolchain::self_update::clean_up();
        })
        .detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(tr!("Ream").into()),
                ..Default::default()
            }),
            app_id: Some("ream".into()),
            icon: window_icon(),
            window_bounds: first_place::first_place(cx),
            ..Default::default()
        };
        let window = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| {
                let mut workspace = Workspace::new(start, unsaved, window, cx);
                workspace.crash = crashed;
                workspace.look_for_updates(window, cx);
                workspace
            })
        });
        cx.spawn(async move |cx| {
            let (window, workspace) = window.await?;
            while let Some(urls) = to_open.next().await {
                let paths = urls
                    .iter()
                    .filter_map(|it| url::Url::parse(it).ok()?.to_file_path().ok());
                for path in paths {
                    window.update(cx, |_, window, cx| {
                        workspace.update(cx, |it, cx| it.open_given(&path, window, cx));
                    })?;
                }
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    });
    ExitCode::SUCCESS
}

/// For Linux without Wayland. Elsewhere the system knows the icon of a program.
fn window_icon() -> Option<Arc<image::RgbaImage>> {
    let icon = include_bytes!("../icon/ream-256.png");
    Some(Arc::new(image::load_from_memory(icon).ok()?.into_rgba8()))
}

fn start_recovery() -> io::Result<(Recovery, Vec<(u64, Unsaved)>)> {
    let data = dirs::data_local_dir().ok_or_else(|| io::Error::other(tr!("no data folder")))?;
    Recovery::start(&data.join("ream").join("recovery"))
}

/// A key with Command on macOS and Control elsewhere.
macro_rules! key {
    ($rest:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $rest)
        } else {
            concat!("ctrl-", $rest)
        }
    };
}
#[cfg(test)]
use key;

const EDITOR: Option<&str> = Some(shortcuts::EDITOR);
const DIAGRAM: Option<&str> = Some(workspace::DIAGRAM_CONTEXT);
// On Linux, the shorter one adds a caret.
const DUPLICATE_UP: &str = if cfg!(target_os = "linux") {
    "ctrl-shift-alt-up"
} else {
    "shift-alt-up"
};
const DUPLICATE_DOWN: &str = if cfg!(target_os = "linux") {
    "ctrl-shift-alt-down"
} else {
    "shift-alt-down"
};

fn init(settings: Settings, cx: &mut App) {
    gpui_kit::init(cx);
    languages::register();
    settings::init(settings, cx);
    report::init(cx);
    cx.set_global(Backups::default());
    Spelling::init(None, cx);
    Tools::init(None, cx);
    shortcuts::init(usual_keys(), cx);
    // For all of Ream, not in the workspace: a dialog has the focus outside it.
    cx.on_action(|_: &Quit, cx| workspace::quit_all(cx));
}

fn usual_keys() -> Vec<KeyBinding> {
    vec![
        // Enter would close the window instead of pressing what has the focus.
        KeyBinding::new("enter", NoAction {}, Some(workspace::PREFERENCES_CONTEXT)),
        KeyBinding::new(
            "tab",
            workspace::NextPlace,
            Some(workspace::EQUATION_CONTEXT),
        ),
        KeyBinding::new(
            key!("enter"),
            workspace::InsertCreated,
            Some(workspace::CREATOR_CONTEXT),
        ),
        KeyBinding::new("delete", workspace::RemoveSelected, DIAGRAM),
        KeyBinding::new("backspace", workspace::RemoveSelected, DIAGRAM),
        KeyBinding::new("escape", workspace::Deselect, DIAGRAM),
        KeyBinding::new("left", workspace::NudgeLeft, DIAGRAM),
        KeyBinding::new("right", workspace::NudgeRight, DIAGRAM),
        KeyBinding::new("up", workspace::NudgeUp, DIAGRAM),
        KeyBinding::new("down", workspace::NudgeDown, DIAGRAM),
        KeyBinding::new("tab", workspace::NextShape, DIAGRAM),
        KeyBinding::new("shift-tab", workspace::PreviousShape, DIAGRAM),
        KeyBinding::new("enter", workspace::EditText, DIAGRAM),
        KeyBinding::new(key!("d"), workspace::Duplicate, DIAGRAM),
        KeyBinding::new(key!("z"), workspace::UndoChange, DIAGRAM),
        KeyBinding::new(key!("shift-z"), workspace::RedoChange, DIAGRAM),
        KeyBinding::new("ctrl-y", workspace::RedoChange, DIAGRAM),
        KeyBinding::new(key!("shift-p"), ShowCommands, None),
        KeyBinding::new(key!(","), ShowSettings, None),
        KeyBinding::new(key!("n"), NewDocument, None),
        KeyBinding::new(key!("shift-n"), NewFromTemplate, None),
        KeyBinding::new(key!("shift-s"), SaveAs, None),
        KeyBinding::new(key!("shift-b"), BuildNow, None),
        KeyBinding::new(key!("s"), Save, None),
        KeyBinding::new(key!("o"), OpenFile, None),
        KeyBinding::new(key!("shift-o"), OpenFolder, None),
        KeyBinding::new(key!("e"), ExportPdf, None),
        KeyBinding::new(key!("p"), Print, None),
        KeyBinding::new(key!("shift-j"), ShowInPreview, None),
        KeyBinding::new(key!("w"), CloseTab, None),
        KeyBinding::new(key!("q"), Quit, None),
        // Command-space belongs to macOS itself.
        KeyBinding::new("ctrl-space", ShowCompletions, EDITOR),
        KeyBinding::new(key!("/"), ToggleLineComment, EDITOR),
        KeyBinding::new(key!("d"), SelectNextOccurrence, EDITOR),
        KeyBinding::new(key!("l"), SelectLine, EDITOR),
        KeyBinding::new(key!("shift-k"), DeleteLine, EDITOR),
        KeyBinding::new(key!("enter"), InsertLineBelow, EDITOR),
        KeyBinding::new("alt-up", MoveLineUp, EDITOR),
        KeyBinding::new("alt-down", MoveLineDown, EDITOR),
        KeyBinding::new(DUPLICATE_UP, DuplicateLineUp, EDITOR),
        KeyBinding::new(DUPLICATE_DOWN, DuplicateLineDown, EDITOR),
        KeyBinding::new(key!("b"), Bold, EDITOR),
        KeyBinding::new(key!("i"), Italic, EDITOR),
        KeyBinding::new(key!("u"), Underline, EDITOR),
        KeyBinding::new(key!("shift-m"), Formula, EDITOR),
        KeyBinding::new(key!("shift-z"), Redo, EDITOR),
        // For notes. The first key is free on every system: on macOS, the one
        // that deletes to the end of the line has Control.
        KeyBinding::new(key!("k d"), InsertDefinition, EDITOR),
        // T is for the to-do.
        KeyBinding::new(key!("k h"), InsertTheorem, EDITOR),
        KeyBinding::new(key!("k e"), InsertExample, EDITOR),
        KeyBinding::new(key!("k q"), InsertQuestion, EDITOR),
        KeyBinding::new(key!("k t"), InsertTodo, EDITOR),
        KeyBinding::new(key!("k s"), InsertSummary, EDITOR),
        KeyBinding::new(key!("k n"), NewNote, None),
        KeyBinding::new("ctrl-g", GoToLine, None),
        KeyBinding::new(key!("shift-g"), GoToHeading, None),
        KeyBinding::new(key!("shift-c"), InsertCitation, None),
        KeyBinding::new(key!("shift-r"), InsertReference, None),
        KeyBinding::new(key!("shift-y"), InsertSymbol, None),
        KeyBinding::new(key!("shift-t"), InsertTable, None),
        KeyBinding::new(key!("shift-e"), InsertEquation, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-pageup", PreviousTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("f5", Present, None),
        KeyBinding::new("f6", NextPart, None),
        KeyBinding::new("shift-f6", PreviousPart, None),
        KeyBinding::new("f2", Rename, None),
        KeyBinding::new("shift-alt-f", Format, None),
        KeyBinding::new("f7", NextMistake, None),
        KeyBinding::new("f8", NextProblem, None),
        KeyBinding::new("shift-f8", PreviousProblem, None),
        KeyBinding::new(key!("shift-d"), ToggleAppearance, None),
        KeyBinding::new(key!("shift-a"), ToggleChat, None),
        KeyBinding::new(key!("alt-m"), AddComment, None),
        KeyBinding::new(key!("alt-g"), ToggleGit, None),
        KeyBinding::new(key!("="), ZoomIn, None),
        // Where the plus sign is depends on the keyboard. Menus show the last.
        KeyBinding::new(key!("shift-="), ZoomIn, None),
        KeyBinding::new(key!("+"), ZoomIn, None),
        KeyBinding::new(key!("-"), ZoomOut, None),
        KeyBinding::new(key!("0"), FitPreview, None),
    ]
}
