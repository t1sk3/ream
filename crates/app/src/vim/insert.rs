//! Typing: what goes in with insert mode, and what replace mode writes over.

use std::ops::Range;

use ream_project::TextEdit;

use super::{
    INDENT, Key, Mode, Run, Vim,
    block::{one_back, one_on},
    macros::letter_of,
    marks::moved,
    places::{after, before},
};
use crate::text_commands::line_at;

/// What is typed in insert mode, while it is typed.
pub struct Inserting {
    /// The new text.
    pub range: Range<usize>,
    pub count: usize,
    /// Where in the other lines of a block it goes afterwards, and after how
    /// many spaces.
    pub rows: Vec<(usize, usize)>,
    /// From here on, the user typed it, and no macro.
    typed_from: Option<usize>,
    /// The letters before it that the user took away.
    erased: usize,
    /// The caret went elsewhere.
    has_moved: bool,
}

impl Inserting {
    /// An edit of the user or the editor itself. Returns false if it is
    /// somewhere else.
    pub fn follow_own(&mut self, edit: &TextEdit, old: &str) -> bool {
        let Range { start, end } = edit.range;
        if self.has_moved || start > self.range.end || end < self.range.start {
            return false;
        }
        let from = self.typed_from.unwrap_or(self.range.start);
        if start < from {
            let erased = old.get(start..end.min(from)).unwrap_or_default();
            self.erased += erased.chars().count();
        }
        self.typed_from = self.typed_from.map(|it| it.min(start));
        self.range.start = self.range.start.min(start);
        self.range.end = if end >= self.range.end {
            start + edit.new_text.len()
        } else {
            self.range.end - edit.range.len() + edit.new_text.len()
        };
        for (at, _) in &mut self.rows {
            *at = edit.map_offset(*at);
        }
        true
    }

    fn follow_others(&mut self, edit: &TextEdit) {
        let was_empty = self.range.is_empty();
        self.range.start = moved(self.range.start, edit);
        self.range.end = if was_empty {
            self.range.start
        } else {
            edit.map_offset(self.range.end).max(self.range.start)
        };
        self.typed_from = self.typed_from.map(|it| moved(it, edit));
        for (at, _) in &mut self.rows {
            *at = edit.map_offset(*at);
        }
    }
}

/// What replace mode wrote, with what was there before.
#[derive(Default)]
pub struct Replacing {
    pub letters: Vec<(char, Option<char>)>,
    pub count: usize,
}

impl Vim {
    pub(super) fn start_insert(&mut self, run: &Run, count: usize) {
        self.mode = Mode::Insert;
        self.inserting = Some(Inserting {
            range: run.caret..run.caret,
            count,
            rows: Vec::new(),
            typed_from: None,
            erased: 0,
            has_moved: false,
        });
    }

    /// The user goes on typing.
    pub(super) fn hand_over(&mut self) {
        if let Some(it) = &mut self.inserting
            && it.typed_from.is_none()
        {
            it.typed_from = Some(it.range.end);
        }
    }

    /// An edit of the text that did not come from here, before it happens to
    /// `old`: typed in the editor, or by someone else.
    pub fn follow(&mut self, edit: &TextEdit, is_own: bool, old: impl FnOnce() -> String) {
        self.marks.follow(edit);
        if !is_own {
            for (range, _) in &mut self.shown {
                *range = edit.map_offset(range.start)..edit.map_offset(range.end);
            }
            self.visual = (moved(self.visual.0, edit), moved(self.visual.1, edit));
            if let Some(it) = &mut self.inserting {
                it.follow_others(edit);
            }
            return;
        }
        self.marks.set(super::marks::LAST_CHANGE, edit.range.start);
        let Some(inserting) = &mut self.inserting else {
            return;
        };
        let old = old();
        if inserting.follow_own(edit, &old) {
            return;
        }
        // Elsewhere, something new starts.
        self.record_typed(&old);
        let at = edit.range.start;
        self.inserting = Some(Inserting {
            range: at..at + edit.new_text.len(),
            count: 1,
            rows: Vec::new(),
            typed_from: Some(at),
            erased: 0,
            has_moved: false,
        });
    }

    /// Keys that only move the caret in insert mode are for the editor.
    pub(super) fn note_move(&mut self, key: Key, text: &str) {
        let moves = matches!(
            key,
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
        );
        if !moves {
            return;
        }
        self.record_typed(text);
        if let Some(it) = &mut self.inserting {
            it.has_moved = true;
            it.typed_from = None;
        }
        if let Some((_, keys)) = &mut self.recording {
            keys.extend(letter_of(key));
        }
    }

    /// Text goes into a macro as it became, with what completion made of it.
    pub(super) fn record_typed(&mut self, text: &str) {
        let Some(inserting) = &mut self.inserting else {
            return;
        };
        let Some(from) = inserting.typed_from.take() else {
            return;
        };
        let typed = text.get(from..inserting.range.end).unwrap_or_default();
        if let Some((_, keys)) = &mut self.recording {
            let back = letter_of(Key::Backspace).unwrap_or_default();
            keys.extend(std::iter::repeat_n(back, inserting.erased));
            keys.push_str(typed);
        }
        inserting.erased = 0;
    }

    pub(super) fn leave_insert(&mut self, run: &mut Run) {
        self.mode = Mode::Normal;
        self.record_typed(&run.text);
        let Some(it) = self.inserting.take() else {
            run.caret = one_back(&run.text, run.caret);
            return;
        };
        let typed = run.text.get(it.range.clone()).unwrap_or_default();
        let typed = typed.to_string();
        if it.count > 1 && !it.has_moved && run.caret == it.range.end {
            let Some(more) = run.repeated(&typed, it.count - 1) else {
                return;
            };
            run.replace(run.caret..run.caret, &more);
            run.caret += more.len();
        }
        if let Some(last) = &mut self.last {
            last.1.clone_from(&typed);
        }
        if it.rows.is_empty() {
            run.caret = one_back(&run.text, run.caret);
            return;
        }
        run.caret = it.range.start;
        // Only a part of a line fits in the other lines.
        if typed.is_empty() || typed.contains('\n') {
            return;
        }
        for (at, spaces) in it.rows.iter().rev() {
            if run.text.is_char_boundary(*at) {
                run.replace(*at..*at, &format!("{}{typed}", " ".repeat(*spaces)));
            }
        }
    }

    /// A key of a macro in insert mode. Without the help of the editor, such
    /// as completion and the space at the start of a new line.
    pub(super) fn type_key(&mut self, key: Key, run: &mut Run) {
        let line = line_at(&run.text, run.caret);
        let (range, new) = match key {
            Key::Char(it) => (run.caret..run.caret, it.to_string()),
            Key::Enter => (run.caret..run.caret, "\n".to_string()),
            Key::Backspace => {
                let start = before(&run.text, run.caret).unwrap_or(0);
                (start..run.caret, String::new())
            }
            Key::Delete => (run.caret..after(&run.text, run.caret), String::new()),
            _ => {
                run.caret = match key {
                    Key::Left => one_back(&run.text, run.caret),
                    Key::Right => one_on(&run.text, run.caret),
                    Key::Home => line.start,
                    Key::End => line.end,
                    Key::Up | Key::Down => {
                        let down = key == Key::Down;
                        self.line_beside(run, down).unwrap_or(run.caret)
                    }
                    _ => run.caret,
                };
                if let Some(it) = &mut self.inserting {
                    it.has_moved = true;
                }
                return;
            }
        };
        let edit = TextEdit::new(range.clone(), new.clone());
        let follows = self
            .inserting
            .as_mut()
            .is_some_and(|it| it.follow_own(&edit, &run.text));
        run.replace(range.clone(), &new);
        run.caret = range.start + new.len();
        if !follows {
            let at = range.start;
            let typed_from = None;
            self.inserting = Some(Inserting {
                range: at..run.caret,
                count: 1,
                rows: Vec::new(),
                typed_from,
                erased: 0,
                has_moved: false,
            });
        }
    }

    pub(super) fn start_replace(&mut self, count: usize) {
        self.mode = Mode::Replace;
        self.replacing = Replacing {
            letters: Vec::new(),
            count,
        };
    }

    /// Returns whether the key is for replace mode.
    pub(super) fn type_over(&mut self, key: Key, run: &mut Run) -> bool {
        match key {
            Key::Char('\t') => {
                for letter in INDENT.chars() {
                    self.write_over(letter, run);
                }
            }
            Key::Char(it) => self.write_over(it, run),
            Key::Enter => self.write_over('\n', run),
            Key::Backspace => self.take_back(run),
            Key::Escape | Key::Ctrl('[') => self.leave_replace(run),
            Key::Ctrl(_) => return false,
            Key::Delete => {
                let end = one_on(&run.text, run.caret);
                run.replace(run.caret..end, "");
                self.replacing.letters.clear();
            }
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End => {
                let line = line_at(&run.text, run.caret);
                run.caret = match key {
                    Key::Left => one_back(&run.text, run.caret),
                    Key::Right => one_on(&run.text, run.caret),
                    Key::Home => line.start,
                    Key::End => line.end,
                    _ => {
                        let down = key == Key::Down;
                        self.line_beside(run, down).unwrap_or(run.caret)
                    }
                };
                self.replacing.letters.clear();
                self.replacing.count = 1;
            }
        }
        true
    }

    fn write_over(&mut self, new: char, run: &mut Run) {
        let old = run.text[run.caret..].chars().next();
        // A new line goes between, and at the end of a line there is nothing.
        let old = old.filter(|it| *it != '\n' && new != '\n');
        let end = run.caret + old.map_or(0, char::len_utf8);
        run.replace(run.caret..end, new.encode_utf8(&mut [0; 4]));
        run.caret += new.len_utf8();
        self.replacing.letters.push((new, old));
    }

    fn take_back(&mut self, run: &mut Run) {
        let Some((new, old)) = self.replacing.letters.pop() else {
            run.caret = one_back(&run.text, run.caret);
            return;
        };
        if !run.text[..run.caret].ends_with(new) {
            // Someone else was here.
            self.replacing.letters.clear();
            return;
        }
        let start = run.caret - new.len_utf8();
        let old = old.map(String::from).unwrap_or_default();
        run.replace(start..run.caret, &old);
        run.caret = start;
    }

    fn leave_replace(&mut self, run: &mut Run) {
        self.mode = Mode::Normal;
        let Replacing { letters, count } = std::mem::take(&mut self.replacing);
        let typed: String = letters.iter().map(|it| it.0).collect();
        if let Some(more) = run.repeated(&typed, count.saturating_sub(1)) {
            self.write_all_over(&more, run);
        }
        self.replacing.letters.clear();
        if let Some(last) = &mut self.last {
            last.1 = typed;
        }
        run.caret = one_back(&run.text, run.caret);
    }

    /// The same text again.
    pub(super) fn write_all_over(&mut self, text: &str, run: &mut Run) {
        let mut at = run.caret;
        for letter in text.chars() {
            if letter != '\n' {
                at = one_on(&run.text, at);
            }
        }
        run.replace(run.caret..at, text);
        run.caret += text.len();
    }
}
