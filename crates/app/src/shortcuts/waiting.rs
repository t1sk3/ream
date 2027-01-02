//! The time between the keys of a shortcut of several keys.

use gpui_kit::{App, Keystroke, Window};

use super::display;

pub(super) fn init(cx: &mut App) {
    // Before the commands of Escape, and before the text gets anything.
    cx.intercept_keystrokes(|event, window, cx| {
        if !window.has_pending_keystrokes() {
            return;
        }
        let pressed = &event.keystroke;
        // Shift alone is on its way to the next key.
        if pressed.is_modifier_key() {
            cx.stop_propagation();
        } else if is_escape(pressed) {
            cx.stop_propagation();
            // Others that look at keys can still see that this one is taken.
            window.defer(cx, cancel);
        }
    })
    .detach();
}

fn is_escape(pressed: &Keystroke) -> bool {
    pressed.key == "escape" && !pressed.modifiers.modified()
}

/// The keys that were pressed so far, while more can follow.
pub fn waiting(window: &Window) -> Option<String> {
    window.pending_input_keystrokes().map(display)
}

/// Whether this key is for the shortcut that Ream waits for, also to stop
/// waiting.
pub fn continues(pressed: &Keystroke, window: &Window, cx: &App) -> bool {
    let Some(before) = window.pending_input_keystrokes() else {
        return false;
    };
    if is_escape(pressed) || pressed.is_modifier_key() {
        return true;
    }
    let mut keys = before.to_vec();
    keys.push(pressed.clone());
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap
        .bindings()
        .any(|it| it.match_keystrokes(&keys).is_some())
}

/// Stops waiting. The keys so far do nothing.
pub fn cancel(window: &mut Window, cx: &mut App) {
    if !window.has_pending_keystrokes() {
        return;
    }
    // The interface forgets them only when something else gets the focus.
    let focused = window.focused(cx);
    window.blur(cx);
    if let Some(focused) = focused {
        window.focus(&focused, cx);
    }
}
