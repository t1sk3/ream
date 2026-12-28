//! Brings the keys of Vim to the editor.

use std::ops::Range;

use gpui_kit::{
    App, ClipboardItem, Context, Focusable as _, Global, Hsla, Keystroke, Subscription, Window,
    base::input::{MoveDown, MoveUp},
    component::ActiveTheme as _,
};

use super::{SharedEditor, SharedText, apply_edit};
use crate::{
    settings::Settings,
    shortcuts,
    vim::{Around, Command, Key, Mode, Outcome, Register, Registers},
    workspace::{CloseTab, Save, SaveAndClose},
};

/// The same for all files.
#[derive(Default)]
struct Kept(Registers);

impl Global for Kept {}

fn key_of(pressed: &Keystroke) -> Option<Key> {
    let modifiers = &pressed.modifiers;
    if modifiers.platform {
        return None;
    }
    // Some letters need Alt or both, so what they type comes first.
    let typed = pressed.key_char.as_deref().and_then(|it| {
        let mut letters = it.chars();
        let letter = letters.next().filter(|it| !it.is_control())?;
        letters.next().is_none().then_some(letter)
    });
    let is_plain = !modifiers.control && !modifiers.alt;
    let named = match pressed.key.as_str() {
        "escape" => Some(Key::Escape),
        "enter" => Some(Key::Enter),
        "backspace" => Some(Key::Backspace),
        "delete" => Some(Key::Delete),
        "left" => Some(Key::Left),
        "right" => Some(Key::Right),
        "up" => Some(Key::Up),
        "down" => Some(Key::Down),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        _ => None,
    };
    if named.is_some() {
        return named.filter(|_| is_plain && !modifiers.shift);
    }
    if modifiers.control && !modifiers.alt {
        let mut letters = pressed.key.chars();
        let letter = letters.next()?;
        return letters.next().is_none().then_some(Key::Ctrl(letter));
    }
    typed.map(Key::Char)
}

impl SharedEditor {
    pub(super) fn listen_for_vim(_: &mut Window, cx: &mut Context<Self>) -> Subscription {
        let this = cx.weak_entity();
        // Before the shortcuts and before the editor gets any text.
        cx.intercept_keystrokes(move |event, window, cx| {
            if !cx.global::<Settings>().vim {
                return;
            }
            let pressed = &event.keystroke;
            if shortcuts::continues(pressed, window, cx) {
                return;
            }
            let is_ours = this.update(cx, |this, cx| {
                this.state.focus_handle(cx).is_focused(window)
                    && this.press_for_vim(pressed, window, cx)
            });
            if is_ours.unwrap_or(false) {
                shortcuts::cancel(window, cx);
                cx.stop_propagation();
            }
        })
    }

    /// Whether keys are commands now, instead of text.
    pub(super) fn commands_text(&self, cx: &App) -> bool {
        cx.global::<Settings>().vim && self.vim.mode() != Mode::Insert
    }

    /// For the bar below the text.
    pub fn vim_status(&self, cx: &App) -> Option<String> {
        cx.global::<Settings>().vim.then(|| self.vim.status())
    }

    pub(super) fn block_caret(&self, window: &Window, cx: &App) -> Option<(Range<usize>, Hsla)> {
        let state = self.state.read(cx);
        if !self.commands_text(cx) || !state.focus_handle(cx).is_focused(window) {
            return None;
        }
        let selection = state.selections().into_iter().next()?;
        let range = self.vim.block(&state.text().to_string(), &selection)?;
        Some((range, cx.theme().caret.opacity(0.45)))
    }

    /// Returns whether the key has done its work.
    fn press_for_vim(
        &mut self,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let state = self.state.read(cx);
        if state.is_composing() {
            return false;
        }
        let Some(key) = key_of(pressed) else {
            return false;
        };
        let is_typing = self.vim.mode() == Mode::Insert;
        let has_menu = state.completion_menu_state().open;
        let text = state.text().to_string();
        let selection = state.selections().into_iter().next().unwrap_or_default();
        let rows = state.visible_row_range().map_or(20, |it| it.len());
        let mut kept = std::mem::take(&mut cx.default_global::<Kept>().0);
        // Asking other programs for it may take a while.
        let clipboard = self.vim.uses_clipboard().then(|| {
            let text = cx.read_from_clipboard().and_then(|it| it.text());
            let text = text.unwrap_or_default();
            let is_lines = text.ends_with('\n');
            Register { text, is_lines }
        });
        if let Some(it) = &clipboard {
            kept.insert('+', it.clone());
        }
        let around = Around {
            text: &text,
            selection,
            page: rows,
            read_only: self.read_only,
        };
        let outcome = self.vim.press(key, around, &mut kept);
        let new = clipboard.and_then(|old| kept.get(&'+').filter(|it| **it != old));
        if let Some(new) = new {
            cx.write_to_clipboard(ClipboardItem::new_string(new.text.clone()));
        }
        cx.global_mut::<Kept>().0 = kept;
        let Some(outcome) = outcome else {
            return false;
        };
        self.follow_vim(outcome, window, cx);
        // Escape also closes the suggestions.
        !(is_typing && has_menu)
    }

    fn follow_vim(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        let Outcome {
            edits,
            selection,
            commands,
        } = outcome;
        if !edits.is_empty() {
            self.doc.start_undo_step();
        }
        self.state.update(cx, |state, cx| {
            for edit in &edits {
                apply_edit(state, edit, window, cx);
            }
            let has_moved = state.selections() != [selection.clone()];
            if has_moved {
                state.set_selections(vec![selection], cx);
            }
        });
        for command in commands {
            match command {
                Command::Undo => self.go_back(SharedText::undo, window, cx),
                Command::Redo => self.go_back(SharedText::redo, window, cx),
                Command::Rows(rows) => {
                    for _ in 0..rows.unsigned_abs() {
                        if rows > 0 {
                            window.dispatch_action(Box::new(MoveDown), cx);
                        } else {
                            window.dispatch_action(Box::new(MoveUp), cx);
                        }
                    }
                }
                Command::Center => {
                    let caret = self.state.read(cx).cursor();
                    self.show_offset(caret, window, cx);
                }
                Command::Save => window.dispatch_action(Box::new(Save), cx),
                Command::Close => window.dispatch_action(Box::new(CloseTab), cx),
                Command::SaveAndClose => window.dispatch_action(Box::new(SaveAndClose), cx),
            }
        }
        cx.notify();
    }

    /// Undoes or redoes, with the caret where the change starts.
    fn go_back(&mut self, step: super::Step, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(start) = self.step_history(step, window, cx) {
            self.state.update(cx, |state, cx| {
                let start = crate::vim::on_a_letter(&state.text().to_string(), start);
                state.set_selected_range(start..start, cx);
            });
        }
    }
}
