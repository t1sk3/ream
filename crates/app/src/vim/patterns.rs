//! What searches look for: patterns of the `regex` crate. Those take time in
//! proportion to the text, whatever the pattern, and refuse to become too large.
//! Finding all matches can still take its square, so that has a limit too.

use std::time::{Duration, Instant};

use regex::{Regex, RegexBuilder};

/// Of a compiled pattern, in bytes. Enough for what people type.
const LARGEST: usize = 1 << 20;

const LONGEST: Duration = Duration::from_secs(1);

/// It took more time than a user wants to wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong;

/// How long one command may look for matches.
pub struct Deadline(Instant);

impl Deadline {
    pub fn new() -> Self {
        Self(Instant::now() + LONGEST)
    }

    pub fn check(&self) -> Result<(), TooLong> {
        if Instant::now() < self.0 {
            Ok(())
        } else {
            Err(TooLong)
        }
    }
}

/// `None` if it is not a valid pattern, or too large.
pub fn compile(what: &str, any_case: bool) -> Option<Regex> {
    RegexBuilder::new(what)
        .case_insensitive(any_case)
        .multi_line(true)
        .size_limit(LARGEST)
        .build()
        .ok()
}

/// Exactly this text.
pub fn plain(what: &str, any_case: bool) -> Option<Regex> {
    compile(&regex::escape(what), any_case)
}

/// Only capitals make a difference between small letters and capitals. One
/// behind a backslash, as in `\S`, is no such letter.
pub fn has_capitals(what: &str) -> bool {
    let mut letters = what.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' {
            letters.next();
        } else if letter.is_uppercase() {
            return true;
        }
    }
    false
}
