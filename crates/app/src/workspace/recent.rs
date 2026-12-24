//! The folders that were open before, on the start page and under
//! *File → Open Recent*.

use std::path::{Path, PathBuf};

use gpui_kit::{
    Action, App, Context, IntoElement, ParentElement as _, Styled as _,
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
    },
    div, px,
};

use super::Workspace;
use crate::settings::Settings;

const MAX: usize = 8;

/// Opens a folder from *File → Open Recent*.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct OpenRecent {
    pub folder: PathBuf,
}

/// Forgets the folders that were open before.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct ClearRecent;

/// The name of a folder in the menu, with where it is.
pub fn label_of(folder: &Path) -> String {
    let home = dirs::home_dir().map(|it| it.canonicalize().unwrap_or(it));
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    format!(
        "{}  ({})",
        name.to_string_lossy(),
        place_of(folder, home.as_deref())
    )
}

/// Puts a folder at the top of the list.
pub(super) fn remember(folder: &Path, cx: &mut App) {
    if cx
        .global::<Settings>()
        .recent_folders
        .first()
        .map(PathBuf::as_path)
        == Some(folder)
    {
        return;
    }
    Settings::update(cx, |settings| {
        let recent = &mut settings.recent_folders;
        recent.retain(|it| it != folder);
        recent.insert(0, folder.to_path_buf());
        recent.truncate(MAX);
    });
}

/// Without those that are gone or on a disk that is not there now.
pub(super) fn existing(cx: &App) -> Vec<PathBuf> {
    let recent = cx.global::<Settings>().recent_folders.iter();
    recent.filter(|it| it.is_dir()).cloned().collect()
}

/// Where a folder is, short enough for people.
fn place_of(folder: &Path, home: Option<&Path>) -> String {
    let parent = folder.parent().unwrap_or(folder);
    if let Some(rest) = home.and_then(|it| parent.strip_prefix(it).ok()) {
        return Path::new("~").join(rest).display().to_string();
    }
    let text = parent.display().to_string();
    // How Windows writes complete paths.
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

impl Workspace {
    pub(super) fn open_recent(
        &mut self,
        folder: PathBuf,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        if folder.is_dir() {
            self.change_folder(folder, window, cx, |_, _, _| {});
        } else {
            self.status = tr!("{folder} is not there any more", folder = folder.display()).into();
            Settings::update(cx, |it| it.recent_folders.retain(|it| *it != folder));
            self.recent = existing(cx);
            cx.notify();
        }
    }

    pub(super) fn clear_recent(&mut self, cx: &mut Context<Self>) {
        Settings::update(cx, |it| it.recent_folders.clear());
        self.recent.clear();
        cx.notify();
    }

    pub(super) fn render_recent(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.recent.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let home = dirs::home_dir().map(|it| it.canonicalize().unwrap_or(it));
        let rows = self.recent.iter().enumerate().map(|(index, folder)| {
            let name = folder.file_name().unwrap_or(folder.as_os_str());
            let name = name.to_string_lossy().into_owned();
            let place = place_of(folder, home.as_deref());
            let folder = folder.clone();
            Button::new(("recent", index))
                .ghost()
                .w_full()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(div().flex_none().max_w(px(220.)).truncate().child(name))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(muted)
                                .child(place),
                        ),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_recent(folder.clone(), window, cx);
                }))
        });
        Some(
            div()
                .w(px(420.))
                .max_w_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().px_3().text_xs().child(tr!("Recent projects")))
                .children(rows),
        )
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn places_are_short() {
        let home = Some(Path::new("/home/ada"));
        assert_eq!(place_of(Path::new("/home/ada/docs/thesis"), home), "~/docs");
        assert_eq!(place_of(Path::new("/srv/thesis"), home), "/srv");
        assert_eq!(place_of(Path::new("/"), None), "/");
    }
}
