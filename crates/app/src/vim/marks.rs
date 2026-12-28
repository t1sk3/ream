//! Places with a name, which move along with the text around them.

use std::collections::BTreeMap;

use ream_project::TextEdit;

/// Where the caret was before it went far away.
pub const BEFORE_JUMP: char = '\'';
/// The first and the last letter of the last selection.
pub const SELECTION: [char; 2] = ['<', '>'];
pub const LAST_CHANGE: char = '.';

#[derive(Debug, Default)]
pub struct Marks(BTreeMap<char, usize>);

impl Marks {
    pub fn set(&mut self, name: char, at: usize) {
        self.0.insert(name, at);
    }

    /// The names as they are typed: a backtick is the same as an apostrophe.
    pub fn get(&self, name: char) -> Option<usize> {
        let name = if name == '`' { BEFORE_JUMP } else { name };
        self.0.get(&name).copied()
    }

    pub fn follow(&mut self, edit: &TextEdit) {
        for at in self.0.values_mut() {
            *at = moved(*at, edit);
        }
    }
}

/// Which names a user can give.
pub fn is_name(name: char) -> bool {
    name.is_ascii_lowercase()
}

/// Where the letter at `at` is after an edit. Text that comes right before it
/// moves it along.
pub fn moved(at: usize, edit: &TextEdit) -> usize {
    if at < edit.range.start || at == edit.range.start && !edit.range.is_empty() {
        at
    } else if at >= edit.range.end {
        at - edit.range.len() + edit.new_text.len()
    } else {
        edit.range.start
    }
}
