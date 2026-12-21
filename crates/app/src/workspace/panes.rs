//! Goes around the parts of the window with the keyboard. In the text, Tab
//! indents, so there has to be another way out.

use gpui_kit::{
    App, Context, Div, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, Stateful, StatefulInteractiveElement as _, Window, div,
};

use super::Workspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Files,
    Outline,
    Text,
    Preview,
    Comments,
    Git,
    Chat,
    SessionChat,
    Problems,
    Tabs,
    Menus,
}

/// In the order of the window, with what is above the text at the end.
const ALL: [Pane; 11] = [
    Pane::Files,
    Pane::Outline,
    Pane::Text,
    Pane::Preview,
    Pane::Comments,
    Pane::Git,
    Pane::Chat,
    Pane::SessionChat,
    Pane::Problems,
    Pane::Tabs,
    Pane::Menus,
];

impl Pane {
    fn name(self) -> &'static str {
        match self {
            Self::Files => tr!("Files"),
            Self::Outline => tr!("Outline"),
            Self::Text => tr!("Text"),
            Self::Preview => tr!("Preview"),
            Self::Comments => tr!("Comments"),
            Self::Git => tr!("Versions with Git"),
            Self::Chat => tr!("AI chat"),
            Self::SessionChat => tr!("Chat with the others"),
            Self::Problems => tr!("Problems"),
            Self::Tabs => tr!("Open files and tools"),
            Self::Menus => tr!("Menus"),
        }
    }
}

pub(super) struct Panes([FocusHandle; ALL.len()]);

impl Panes {
    pub(super) fn new(cx: &App) -> Self {
        Self(ALL.map(|_| cx.focus_handle()))
    }

    fn handle(&self, pane: Pane) -> &FocusHandle {
        &self.0[pane as usize]
    }

    /// Around everything that belongs to a part.
    pub(super) fn wrap(&self, pane: Pane, content: impl IntoElement) -> Stateful<Div> {
        div()
            .id(pane.name())
            .role(Role::Region)
            .aria_label(pane.name())
            .track_focus(self.handle(pane))
            // A click leaves the focus where it is.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .child(content)
    }

    #[cfg(test)]
    pub(super) fn focused(&self, window: &Window, cx: &App) -> Option<Pane> {
        let here = |it: &Pane| self.handle(*it).contains_focused(window, cx);
        ALL.into_iter().find(here)
    }
}

impl Workspace {
    pub(super) fn go_to_pane(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = ALL.len();
        let here = |it: &Pane| self.panes.handle(*it).contains_focused(window, cx);
        // From nowhere, either way leads to the text first.
        let next_to_text = if back { Pane::Preview } else { Pane::Outline };
        let current = ALL.iter().position(here).unwrap_or(next_to_text as usize);
        let before = window.focused(cx);
        for step in 1..=count {
            let step = if back { count - step } else { step };
            if self.enter(ALL[(current + step) % count], window, cx) {
                return;
            }
        }
        if let Some(before) = before {
            window.focus(&before, cx);
        }
    }

    /// Returns whether the part is there and has anything to focus.
    fn enter(&self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let handle = self.panes.handle(pane);
        match self.active_document() {
            Some(document) if pane == Pane::Text && self.shown_viewer().is_none() => {
                window.focus(&document.read(cx).editor.focus_handle(cx), cx);
            }
            _ if pane == Pane::Files => self.files.update(cx, |files, cx| {
                if files.selected_index().is_none() {
                    files.set_selected_index(Some(0), cx);
                }
                files.focus(window, cx);
            }),
            _ => {
                window.focus(handle, cx);
                window.focus_next(cx);
            }
        }
        handle.contains_focused(window, cx) && !handle.is_focused(window)
    }
}
