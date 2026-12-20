use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, Global, Window,
    component::{ActiveTheme as _, Theme, ThemeMode},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the desktop.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    /// Darken preview pages in dark mode.
    pub dim_pages: bool,
    /// Save shortly after each change.
    pub autosave: bool,
    pub hide_outline: bool,
    pub no_spelling: bool,
    pub no_grammar: bool,
    /// The language of documents that do not say theirs, such as `en-gb`.
    pub spelling: String,
    /// Words that the user knows to be right, in small letters.
    pub words: BTreeSet<String>,
    /// Text without grammar mistakes, whatever we think.
    pub accepted: BTreeSet<String>,
    /// Do not offer language servers any more.
    pub no_server_offer: bool,
    /// Folders that were open before, the last one first.
    pub recent_folders: Vec<PathBuf>,
    /// The chosen main file of each project folder.
    pub main_files: BTreeMap<PathBuf, PathBuf>,
    /// Project folders in which agents may edit without asking.
    pub accept_edits: BTreeSet<PathBuf>,
    /// What others in a shared project see.
    pub name: String,
    /// The relay for projects that the user shares, instead of public ones.
    pub relay: String,
    /// People the user worked with before.
    pub friends: Vec<rustex_collab::Friend>,
    /// More AI agents than the ones we know.
    pub agents: Vec<rustex_agents::Command>,
    /// `None` keeps the settings in memory.
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Global for Settings {}

impl Settings {
    /// The file in the user's configuration folder.
    pub fn default_path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("rustex").join("settings.json"))
    }

    pub fn load(path: Option<PathBuf>) -> Self {
        let mut settings = path.as_deref().map_or_else(Self::default, Self::read);
        settings.path = path;
        settings
    }

    fn read(path: &Path) -> Self {
        let text = match fs::read(path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("rustex: cannot read {}: {error}", path.display());
                }
                return Self::default();
            }
        };
        serde_json::from_slice(&text).unwrap_or_else(|error| {
            // Keep the damaged file; the next change writes a new one.
            let backup = path.with_extension("json.bad");
            eprintln!("rustex: {} is damaged: {error}", path.display());
            fs::rename(path, backup).ok();
            Self::default()
        })
    }

    fn write(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)
    }

    /// Changes the settings and saves them.
    pub fn update(cx: &mut App, change: impl FnOnce(&mut Self)) {
        let settings = cx.global_mut::<Self>();
        change(settings);
        if let Err(error) = settings.write() {
            eprintln!("rustex: cannot save the settings: {error}");
        }
    }
}

/// Colours the interface and the source text as the settings say.
pub fn apply_appearance(window: &mut Window, cx: &mut App) {
    match cx.global::<Settings>().appearance {
        Appearance::System => Theme::sync_system_appearance(Some(window), cx),
        Appearance::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        Appearance::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    window.refresh();
}

pub fn set_appearance(appearance: Appearance, window: &mut Window, cx: &mut App) {
    Settings::update(cx, |settings| settings.appearance = appearance);
    apply_appearance(window, cx);
}

pub fn toggle_appearance(window: &mut Window, cx: &mut App) {
    let next = if cx.theme().is_dark() {
        Appearance::Light
    } else {
        Appearance::Dark
    };
    set_appearance(next, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart_and_damage() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("settings.json");
        let mut settings = Settings::load(Some(path.clone()));
        assert_eq!(settings.appearance, Appearance::System);
        settings.appearance = Appearance::Dark;
        settings.write().unwrap();
        assert_eq!(Settings::load(Some(path.clone())), settings);

        fs::write(&path, "{ nonsense").unwrap();
        assert_eq!(
            Settings::load(Some(path.clone())).appearance,
            Appearance::System
        );
        assert!(path.with_extension("json.bad").exists());
    }
}
