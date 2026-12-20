//! For people who do not use a mouse or do not see the window.

use gpui_kit::{
    App, Role, SharedString, StatefulInteractiveElement, Styled as _, component::ActiveTheme as _,
};

/// For things to click that are not buttons of the interface library.
pub trait Reachable: StatefulInteractiveElement {
    /// Tab goes there, Enter and Space click it, and screen readers read
    /// `label`.
    fn reachable(self, role: Role, label: impl Into<SharedString>, cx: &App) -> Self {
        let color = cx.theme().ring.opacity(0.35);
        self.role(role)
            .aria_label(label)
            .tab_index(0)
            .focus_visible(move |it| it.bg(color))
            // A click leaves the focus where it is, such as in the text.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
    }
}

impl<T: StatefulInteractiveElement> Reachable for T {}
