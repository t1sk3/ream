#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod languages;
mod shared_editor;
mod workspace;

use std::{env, path::PathBuf, process::ExitCode};

use gpui_kit::{App, AppContext as _, KeyBinding, TaskExt as _, TitlebarOptions, WindowOptions};
use rustex_project::TextFile;

use crate::workspace::{Save, Workspace};

fn main() -> ExitCode {
    let document = match env::args_os().nth(1).map(PathBuf::from) {
        None => None,
        Some(path) => match TextFile::open(&path) {
            Ok(document) => Some(document),
            Err(error) => {
                eprintln!("rustex: cannot open {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
    };
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            init(cx);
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
                cx.new(|cx| Workspace::new(document, window, cx))
            })
            .detach_and_log_err(cx);
        });
    ExitCode::SUCCESS
}

#[cfg(target_os = "macos")]
const SAVE_KEY: &str = "cmd-s";
#[cfg(not(target_os = "macos"))]
const SAVE_KEY: &str = "ctrl-s";

fn init(cx: &mut App) {
    gpui_kit::init(cx);
    languages::register();
    cx.bind_keys([KeyBinding::new(SAVE_KEY, Save, None)]);
}
