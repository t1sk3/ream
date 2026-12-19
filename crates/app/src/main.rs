#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod document;
mod languages;
mod preview;
mod settings;
mod shared_editor;
mod workspace;

use std::{env, path::PathBuf, process::ExitCode};

use gpui_kit::{App, AppContext as _, KeyBinding, TaskExt as _, TitlebarOptions, WindowOptions};
use rustex_project::TextFile;

use crate::{
    settings::Settings,
    workspace::{CloseTab, OpenFile, OpenFolder, Quit, Save, Start, ToggleAppearance, Workspace},
};

fn main() -> ExitCode {
    let start = match env::args_os().nth(1).map(PathBuf::from) {
        None => Start::Welcome,
        Some(path) if path.is_dir() => Start::Folder(path),
        Some(path) => match TextFile::open(&path) {
            Ok((file, text)) => Start::File(file, text),
            Err(error) => {
                eprintln!("rustex: cannot open {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
    };
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(move |cx: &mut App| {
            init(Settings::load(Settings::default_path()), cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Rustex".into()),
                    ..Default::default()
                }),
                app_id: Some("rustex".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Workspace::new(start, window, cx))
            })
            .detach_and_log_err(cx);
        });
    ExitCode::SUCCESS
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

fn init(settings: Settings, cx: &mut App) {
    gpui_kit::init(cx);
    languages::register();
    cx.set_global(settings);
    cx.bind_keys([
        KeyBinding::new(key!("s"), Save, None),
        KeyBinding::new(key!("o"), OpenFile, None),
        KeyBinding::new(key!("shift-o"), OpenFolder, None),
        KeyBinding::new(key!("w"), CloseTab, None),
        KeyBinding::new(key!("q"), Quit, None),
        KeyBinding::new(key!("shift-d"), ToggleAppearance, None),
    ]);
}
