//! The details that help to solve a problem, for a report on GitHub.
//!
//! This is a list of what may go in, not of what must be left out: something
//! new is not in a report until someone adds it here. Text of documents,
//! names of files, folders and people, addresses, keys, and the output of
//! other programs never go in. Reports are in English, for those who read
//! them.

use std::env::consts;

use gpui_kit::App;
use ream_toolchain::self_update::Installation;

use crate::settings::Settings;

/// All details, for a window that shows them before the user sends them.
/// Works anywhere, also while the workspace is being updated.
#[allow(dead_code, reason = "the window that shows a report calls it")]
pub fn details(cx: &App) -> String {
    describe(cx.global::<Settings>())
}

/// What is known without a window, for `ream --report`.
pub fn without_window() -> String {
    describe(&Settings::load(Settings::default_path()))
}

/// The parts that both have.
fn describe(settings: &Settings) -> String {
    let installed = match Installation::current() {
        Installation::AppImage(_) => "AppImage",
        Installation::Tarball(_) => "tarball",
        Installation::MacApp(_) => "app for macOS",
        Installation::Windows {
            all_users: true, ..
        } => "installer for Windows, for all users",
        Installation::Windows { .. } => "installer for Windows",
        Installation::Other => "package manager or built from source",
    };
    let on = |it: bool| if it { "on" } else { "off" };
    format!(
        "Ream {} ({installed})\nSystem: {} {}\nSaving by itself: {}\n",
        env!("CARGO_PKG_VERSION"),
        consts::OS,
        consts::ARCH,
        on(settings.autosave),
    )
}
