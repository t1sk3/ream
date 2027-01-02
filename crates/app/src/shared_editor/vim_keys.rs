//! Brings the keys of Vim to the editor.

use std::{ops::Range, time::Instant};

use gpui_kit::{
    App, ClipboardItem, Context, Focusable as _, Global, Hsla, Keystroke, Subscription, Window,
    base::input::{MoveDown, MoveUp},
    component::ActiveTheme as _,
};

use ream_project::TextEdit;

use super::{SharedEditor, SharedText, apply_edit, line_edits};
use crate::{
    settings::Settings,
    shortcuts,
    vim::{Around, Command, Key, Mode, Outcome, Register, Registers, Shape, Vim},
    vimrc,
    workspace::{CloseTab, Save, SaveAndClose},
};

/// More edits go into the editor as the difference that they make, or else they
/// would take long.
const MOST_EDITS: usize = 200;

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
        let is_typing = matches!(self.vim.mode(), Mode::Insert | Mode::Replace);
        cx.global::<Settings>().vim && !is_typing
    }

    /// For the bar below the text.
    pub fn vim_status(&self, cx: &App) -> Option<String> {
        cx.global::<Settings>().vim.then(|| self.vim.status())
    }

    pub(super) fn block_caret(&self, window: &Window, cx: &App) -> Option<(Range<usize>, Hsla)> {
        let state = self.state.read(cx);
        if !cx.global::<Settings>().vim || !state.focus_handle(cx).is_focused(window) {
            return None;
        }
        if self.vim.mode() == Mode::Insert {
            return None;
        }
        let selections = state.selections();
        let range = self.vim.block(&state.text().to_string(), &selections)?;
        Some((range, cx.theme().caret.opacity(0.45)))
    }

    /// Leaves what Vim was doing for insert mode, because Ream put something
    /// in the text to type in.
    pub(super) fn start_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.global::<Settings>().vim || self.vim.mode() == Mode::Insert {
            return;
        }
        let was_in_one_step = self.vim.is_in_one_step();
        let outcome = self.with_vim(cx, Vim::start_typing);
        self.follow_vim(outcome, was_in_one_step, window, cx);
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
        // The editor would put spaces between the letters.
        let is_tab = pressed.key == "tab" && !pressed.modifiers.modified();
        let is_replacing = self.vim.mode() == Mode::Replace;
        let key = if is_tab && is_replacing {
            Some(Key::Char('\t'))
        } else {
            key_of(pressed)
        };
        let Some(key) = key else {
            return false;
        };
        let is_typing = self.vim.mode() == Mode::Insert;
        let has_menu = state.completion_menu_state().open;
        let is_escape = key == Key::Escape;
        let was_in_one_step = self.vim.is_in_one_step();
        let outcome = self.with_vim(cx, |vim, around, kept| vim.press(key, around, kept));
        let Some(outcome) = outcome else {
            return false;
        };
        self.follow_vim(outcome, was_in_one_step, window, cx);
        if !(is_typing && has_menu) {
            return true;
        }
        if !is_escape {
            // The keys stand for something else, which is not for the menu.
            self.state
                .update(cx, |state, cx| state.dismiss_lsp_overlays(cx));
        }
        // Escape also closes the suggestions.
        !is_escape
    }

    /// With the text, the registers and the clipboard as they are now.
    fn with_vim<R>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Vim, Around, &mut Registers) -> R,
    ) -> R {
        let state = self.state.read(cx);
        let text = state.text().to_string();
        let selections = state.selections();
        let rows = state.visible_row_range().map_or(20, |it| it.len());
        self.vim.configure(&vimrc::current(cx));
        let mut kept = std::mem::take(&mut cx.default_global::<Kept>().0);
        // Asking other programs for it may take a while.
        let uses_clipboard = self.vim.uses_clipboard();
        if uses_clipboard {
            let text = cx.read_from_clipboard().and_then(|it| it.text());
            let text = text.unwrap_or_default();
            // What we copied ourselves may be a block.
            if kept.get(&'+').is_none_or(|it| it.text != text) {
                let is_lines = text.ends_with('\n');
                let shape = if is_lines {
                    Shape::Lines
                } else {
                    Shape::Letters
                };
                kept.insert('+', Register { text, shape });
            }
        }
        let clipboard = kept.get(&'+').cloned();
        let around = Around {
            text: &text,
            selections,
            page: rows,
            read_only: self.read_only,
            now: Instant::now(),
        };
        let result = act(&mut self.vim, around, &mut kept);
        let new = kept.get(&'+').filter(|it| Some(*it) != clipboard.as_ref());
        if let Some(new) = new {
            cx.write_to_clipboard(ClipboardItem::new_string(new.text.clone()));
        }
        cx.global_mut::<Kept>().0 = kept;
        result
    }

    /// What Vim changed goes into the editor, and from there into the document
    /// once this update is over.
    fn follow_vim(
        &mut self,
        outcome: Outcome,
        was_in_one_step: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Outcome {
            edits,
            selections,
            commands,
            goes_on,
        } = outcome;
        self.wait_for_keys(window, cx);
        let is_in_one_step = was_in_one_step || self.vim.is_in_one_step();
        if goes_on {
            // It is undone with what was typed.
        } else if is_in_one_step || edits.len() > 1 {
            self.doc.start_undo_group();
        } else if !edits.is_empty() {
            self.doc.start_undo_step();
        }
        let has_edits = !edits.is_empty();
        self.apply_from_vim(edits, window, cx);
        self.state.update(cx, |state, cx| {
            if state.selections() != selections {
                state.set_selections(selections, cx);
            }
        });
        cx.notify();
        if !has_edits && !self.vim.is_busy() {
            self.carry_out(commands, window, cx);
            self.end_step();
            return;
        }
        // The edits have to reach the document before anything is undone, and
        // the commands have to do their work before the next key of a macro.
        cx.defer_in(window, move |this, window, cx| {
            this.by_vim = 0;
            this.carry_out(commands, window, cx);
            if this.vim.is_busy() {
                cx.defer_in(window, |this, window, cx| {
                    let outcome = this.with_vim(cx, Vim::resume);
                    this.follow_vim(outcome, true, window, cx);
                });
            } else {
                this.end_step();
            }
        });
    }

    /// Keys that can stand for others wait for the next one, but not forever.
    fn wait_for_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vim_wait = self.vim.waits().map(|time| {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(time).await;
                this.update_in(cx, |this, window, cx| {
                    let was_in_one_step = this.vim.is_in_one_step();
                    let outcome = this.with_vim(cx, Vim::time_is_up);
                    this.follow_vim(outcome, was_in_one_step, window, cx);
                })
                .ok();
            })
        });
    }

    pub(super) fn end_step(&mut self) {
        if !self.vim.is_in_one_step() {
            self.doc.end_undo_group();
        }
    }

    fn apply_from_vim(
        &mut self,
        mut edits: Vec<TextEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if edits.len() > MOST_EDITS {
            let old = self.state.read(cx).text().to_string();
            let mut new = old.clone();
            for edit in &edits {
                new.replace_range(edit.range.clone(), &edit.new_text);
            }
            edits = line_edits(&old, &new);
            // From the back, so that the places of the others stay right.
            edits.reverse();
            if edits.len() > 10 * MOST_EDITS {
                edits = vec![TextEdit::new(0..old.len(), new).trimmed(&old)];
            }
        }
        self.by_vim += edits.len();
        self.state.update(cx, |state, cx| {
            for edit in &edits {
                apply_edit(state, edit, window, cx);
            }
        });
    }

    fn carry_out(&mut self, commands: Vec<Command>, window: &mut Window, cx: &mut Context<Self>) {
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
