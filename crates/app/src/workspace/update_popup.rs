//! A card in the corner that tells of a new version, once for each. It is no
//! dialog: it takes no focus, and nothing waits for it. The notice in the
//! status bar stays when it is gone.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Task, Window,
    component::{
        ActiveTheme as _, IconName, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        live_region::LiveRegion,
    },
    deferred, div, px,
};
use ream_i18n::tr;
use ream_toolchain::updates::Newer;

use super::{Workspace, about};
use crate::settings::Settings;

/// How often it looks whether it may come.
const LOOK: Duration = Duration::from_secs(1);

/// How the files start that say which version was told of.
const TOLD: &str = "told-of-";

#[derive(Default)]
pub(super) struct UpdatePopup {
    /// Where it is kept which version was told of. `None` keeps nothing.
    pub(super) folder: Option<PathBuf>,
    pub(super) is_shown: bool,
    waiting: Option<Task<()>>,
}

impl Workspace {
    /// Shows the popup as soon as nothing is in its way.
    pub(super) fn tell_of_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_popup.waiting = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let done = this.update_in(cx, |this, window, cx| this.try_to_tell(window, cx));
                if !matches!(done, Ok(false)) {
                    return;
                }
                cx.background_executor().timer(LOOK).await;
            }
        }));
    }

    /// Whether there is nothing left to wait for.
    fn try_to_tell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(newer) = &self.newer else {
            return true;
        };
        let settings = cx.global::<Settings>();
        // Turned off since it was asked for, or being updated already.
        if settings.no_updates || settings.no_update_popup || self.updating.is_some() {
            return true;
        }
        if self.is_something_open(window, cx) {
            return false;
        }
        let is_first = match &self.update_popup.folder {
            Some(folder) => is_first_to_tell(folder, newer),
            None => true,
        };
        self.update_popup.is_shown = is_first;
        cx.notify();
        true
    }

    /// A dialog, a question, a menu, or another window, such as a talk.
    fn is_something_open(&self, window: &mut Window, cx: &mut App) -> bool {
        let is_menu_open = || {
            let contexts = window.context_stack();
            contexts.iter().any(|it| it.contains("PopupMenu"))
        };
        self.asking
            || is_menu_open()
            || window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
            || cx.windows().len() > 1
    }

    fn close_update_popup(&mut self, cx: &mut Context<Self>) {
        self.update_popup.is_shown = false;
        cx.notify();
    }

    pub(super) fn render_update_popup(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let newer = self.newer.as_ref().filter(|_| self.update_popup.is_shown)?;
        // What was opened after it goes before it.
        if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
            return None;
        }
        let title: SharedString = tr!("Ream {version} is out", version = newer.version).into();
        let page = newer.page.clone();
        let close = Button::new("close-update-popup")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip(tr!("Close. The notice in the status bar stays"))
            .on_click(cx.listener(|this, _, _, cx| this.close_update_popup(cx)));
        let how = if self.updates_itself {
            tr!(
                "You have {version}. Ream can update itself.",
                version = about::VERSION
            )
        } else if self.updated_by.is_some() {
            tr!(
                "You have {version}. The new one comes with the updates of your system.",
                version = about::VERSION
            )
        } else {
            tr!(
                "You have {version}. Download the new one from its page, and install it as before.",
                version = about::VERSION
            )
        };
        let open = Button::new("update-popup-page")
            .small()
            .outline()
            .label(tr!("Open its page"))
            .tooltip(tr!(
                "Opens its page, with what changed and the files to download"
            ))
            .on_click(move |_, _, cx| cx.open_url(&page));
        let skip = self.updating.is_none().then(|| {
            Button::new("update-popup-skip")
                .small()
                .ghost()
                .label(tr!("Not this version"))
                .on_click(cx.listener(|this, _, _, cx| this.skip_update(cx)))
        });
        let theme = cx.theme();
        let card = div()
            .id("update-popup")
            .occlude()
            .absolute()
            // Above the status bar.
            .bottom(px(38.))
            .right(px(12.))
            .w(px(380.))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .text_sm()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    // Said aloud, as the focus stays where it is.
                    .child(LiveRegion::new("update-popup-title", title))
                    .child(close),
            )
            .child(div().text_color(theme.muted_foreground).child(how))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(self.render_update_step(true, cx))
                    .child(open)
                    .children(skip),
            );
        Some(deferred(card).into_any_element())
    }
}

/// Notes that this version is told of. Only one Ream can make the file, so
/// that of several that are open, and of each later start, only the first
/// tells.
fn is_first_to_tell(folder: &Path, newer: &Newer) -> bool {
    let name = format!("{TOLD}{}", newer.version);
    let made = fs::create_dir_all(folder).and_then(|()| {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(&name))
    });
    match made {
        Ok(_) => {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let old = entry.file_name();
                let old = old.to_string_lossy();
                if old.starts_with(TOLD) && *old != name {
                    fs::remove_file(entry.path()).ok();
                }
            }
            true
        }
        Err(error) => {
            if error.kind() != io::ErrorKind::AlreadyExists {
                // Better not at all than at every start: the notice is there.
                eprintln!("ream: cannot note that {} is out: {error}", newer.version);
            }
            false
        }
    }
}

#[cfg(test)]
mod tests;
