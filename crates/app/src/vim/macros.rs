//! Keys that are played again, from a register or a mapping.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use super::Key;

/// More is a macro that plays itself, or a mistake in a count.
const MOST_KEYS: usize = 100_000;
const LONGEST: Duration = Duration::from_secs(3);
/// How much larger the text may become, in bytes.
pub const MOST_TEXT: usize = 20_000_000;
/// Macros that play others, which play others…
const DEEPEST: usize = 1000;

/// What one key of the user may set in motion, so that nothing hangs Ream.
pub struct Limits {
    keys: usize,
    until: Instant,
    text: usize,
}

impl Limits {
    pub fn new(text: usize) -> Self {
        Self {
            keys: MOST_KEYS,
            until: Instant::now() + LONGEST,
            text: text + MOST_TEXT,
        }
    }

    /// Whether there may be one more key.
    pub fn allow(&mut self, text: usize) -> bool {
        self.keys = self.keys.saturating_sub(1);
        self.keys > 0 && text <= self.text && Instant::now() < self.until
    }
}

/// Where keys come from that the user does not press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Macro,
    /// `again` if they can stand for others once more.
    Vimrc {
        again: bool,
    },
}

struct Playing {
    origin: Origin,
    keys: Rc<[Key]>,
    at: usize,
    times: usize,
}

/// The keys that come before those of the user, the next ones last.
#[derive(Default)]
pub struct Queue(Vec<Playing>);

impl Queue {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Returns whether there was room for them.
    pub fn play(&mut self, keys: Rc<[Key]>, times: usize, origin: Origin) -> bool {
        self.drop_finished();
        if self.0.len() >= DEEPEST {
            return false;
        }
        if !keys.is_empty() && times > 0 {
            self.0.push(Playing {
                origin,
                keys,
                at: 0,
                times,
            });
        }
        true
    }

    /// Whether keys of a macro are left.
    pub fn has_macro(&self) -> bool {
        self.0.iter().any(|it| it.origin == Origin::Macro)
    }

    pub fn next(&mut self) -> Option<(Key, Origin)> {
        let playing = self.0.last_mut()?;
        let key = (playing.keys[playing.at], playing.origin);
        playing.at += 1;
        if playing.at == playing.keys.len() {
            playing.at = 0;
            playing.times -= 1;
        }
        self.drop_finished();
        Some(key)
    }

    /// So that a macro that ends with itself does not pile up.
    fn drop_finished(&mut self) {
        while self.0.last().is_some_and(|it| it.times == 0) {
            self.0.pop();
        }
    }
}

/// Registers hold keys as text, so that they can be pasted, changed and
/// copied back. These are the letters that a terminal sends, or for the others
/// those that macOS uses.
const NAMED: [(Key, char); 9] = [
    (Key::Escape, '\u{1b}'),
    (Key::Enter, '\r'),
    (Key::Backspace, '\u{8}'),
    (Key::Delete, '\u{f728}'),
    (Key::Left, '\u{f702}'),
    (Key::Right, '\u{f703}'),
    (Key::Up, '\u{f700}'),
    (Key::Down, '\u{f701}'),
    (Key::Home, '\u{f729}'),
];
const END: char = '\u{f72b}';

pub fn letter_of(key: Key) -> Option<char> {
    match key {
        Key::Char(it) => Some(it),
        Key::End => Some(END),
        Key::Ctrl(it) if it.is_ascii_lowercase() => Some(super::control(it)),
        _ => NAMED.iter().find(|it| it.0 == key).map(|it| it.1),
    }
}

pub fn keys_of(text: &str) -> Rc<[Key]> {
    let key = |letter: char| match letter {
        '\n' => Key::Enter,
        '\t' => Key::Char(letter),
        END => Key::End,
        _ => match NAMED.iter().find(|it| it.1 == letter) {
            Some((key, _)) => *key,
            None if ('\u{1}'..='\u{1a}').contains(&letter) => {
                Key::Ctrl((letter as u8 - 1 + b'a') as char)
            }
            None => Key::Char(letter),
        },
    };
    text.chars().map(key).collect()
}
