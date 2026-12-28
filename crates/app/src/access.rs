//! For people who do not use a mouse or do not see the window.

use std::rc::Rc;

use gpui_kit::{
    AccessibleAction, App, ClickEvent, Role, SharedString, StatefulInteractiveElement, Styled as _,
    Window, component::ActiveTheme as _,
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

    /// For a click, and for a screen reader that presses this. Without the
    /// second, that becomes a click in the middle of it, which goes elsewhere
    /// if that part is scrolled out of sight.
    fn on_press(self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        let press = Rc::new(press);
        let pressed = press.clone();
        self.on_click(move |event, window, cx| press(event, window, cx))
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                pressed(&ClickEvent::default(), window, cx);
            })
    }
}

impl<T: StatefulInteractiveElement> Reachable for T {}
