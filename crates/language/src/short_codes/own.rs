//! Short codes that the user made: how their texts are written, and where
//! they work.

use std::{borrow::Cow, cmp::Reverse};

use serde::{Deserialize, Serialize};

use super::{BUILT_IN, Kind, ShortCode, beside, ends_with_backslash, goes_on, pick};
use crate::{Snippet, place::Place};

/// Signs that a code may have. Others mean something in Typst or LaTeX, so
/// what is typed would be no code any more.
pub const SIGNS: &str = ".,;:!?+-=/<>|";

/// Where a code of the user's own works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Where {
    #[default]
    Text,
    Formula,
    /// Also in code of Typst, but not in comments, strings and names.
    Anywhere,
}

impl Where {
    fn has(self, place: Place) -> bool {
        match self {
            Self::Text => place == Place::Text,
            Self::Formula => place == Place::Formula,
            Self::Anywhere => place != Place::Literal,
        }
    }
}

/// Whether Tab can find this code.
pub fn is_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|it| it.is_alphanumeric() || SIGNS.contains(it))
}

/// The user's own codes and those of Ream, in the order in which they count.
pub fn with_built_in(own: impl IntoIterator<Item = ShortCode>) -> Vec<ShortCode> {
    let mut codes: Vec<_> = own.into_iter().filter(|it| is_code(&it.code)).collect();
    // `>` is also the end of `->`.
    codes.sort_by_key(|it| Reverse(it.code.len()));
    codes.extend(BUILT_IN.iter().cloned());
    codes
}

impl ShortCode {
    pub fn own(code: &str, name: &str, place: Where, typst: &str, latex: &str) -> Self {
        let text = |it: &str| Cow::Owned(it.to_owned());
        Self {
            code: text(code),
            name: text(name),
            kind: Kind::Own {
                place,
                typst: text(typst),
                latex: text(latex),
            },
        }
    }

    /// Whether this one of the user's own does something in `language`.
    pub fn is_for(&self, language: &str) -> bool {
        match &self.kind {
            Kind::Own { typst, latex, .. } => !pick(language, typst, latex).trim().is_empty(),
            _ => true,
        }
    }

    /// Those of Ream that this one replaces in `language`.
    pub fn hidden(&self, language: &str) -> impl Iterator<Item = &'static ShortCode> {
        let place = match self.kind {
            Kind::Own { place, .. } if self.is_for(language) => Some(place),
            _ => None,
        };
        BUILT_IN.iter().filter(move |it| {
            let theirs = match it.kind {
                Kind::Block(_) => Place::Text,
                _ => Place::Formula,
            };
            it.code == self.code && place.is_some_and(|it| it.has(theirs))
        })
    }
}

/// The snippet for a code that stands between `before` and `after`, if it
/// works there. It is a word of its own, also in the middle of a line.
pub(super) fn source(
    (code, place): (&str, Where),
    text: &str,
    (before, after): (&str, &str),
    here: Place,
    language: &str,
) -> Option<String> {
    let first = code.chars().next()?;
    let is_formula = here == Place::Formula;
    let is_part = if first.is_alphabetic() || first.is_numeric() {
        let is_name = match language {
            "typst" => before.ends_with(['#', '.', '\\']) || is_reference(before),
            _ => ends_with_backslash(before),
        };
        is_name
            || before.ends_with(char::is_alphabetic)
            // `2x` in a formula is two things, but `12` is one.
            || (!is_formula || first.is_numeric()) && before.ends_with(char::is_numeric)
            || !is_formula && before.ends_with(['.', '-', '_'])
    } else {
        ends_with_backslash(before) || before.ends_with(first)
    };
    let goes_on = code.ends_with(char::is_alphanumeric)
        && if is_formula {
            goes_on(after)
        } else {
            after.starts_with(|it: char| it.is_alphanumeric() || it == '_')
        };
    if is_part || goes_on || !place.has(here) {
        return None;
    }
    let source = snippet(text);
    Some(if is_formula {
        beside(before, &source, language)
    } else {
        source
    })
}

/// Whether a word that goes on behind this is a reference, such as `@sec:one`.
fn is_reference(before: &str) -> bool {
    let is_name = |it: char| it.is_alphanumeric() || "-_.:".contains(it);
    before.trim_end_matches(is_name).ends_with('@')
}

/// What the user wrote, as the source of a [`Snippet`]. Only `$1`, `${1}` and
/// `${1:text}` are places: formulas are full of other dollars. `\$1` is a
/// dollar and a one, and all other backslashes are what they are.
pub(super) fn snippet(text: &str) -> String {
    let mut source = String::new();
    let mut rest = text;
    while let Some(char) = rest.chars().next() {
        if char == '\\' {
            let after = rest.trim_start_matches('\\');
            let count = rest.len() - after.len();
            let is_dollar = count % 2 == 1 && place(after).is_some();
            source += &"\\\\".repeat(count - usize::from(is_dollar));
            rest = after;
            if is_dollar {
                source += "\\$";
                rest = &rest[1..];
            }
            continue;
        }
        if let Some((number, filled, after)) = place(rest) {
            source += &match filled {
                Some(filled) => format!("${{{number}:{}}}", snippet(filled)),
                None => format!("${{{number}}}"),
            };
            rest = after;
            continue;
        }
        if matches!(char, '$' | '}') {
            source.push('\\');
        }
        source.push(char);
        rest = &rest[char.len_utf8()..];
    }
    source
}

/// The place to fill in that `text` starts with: its number, what is in it,
/// and the text behind it.
fn place(text: &str) -> Option<(u32, Option<&str>, &str)> {
    let text = text.strip_prefix('$')?;
    let inner = text.strip_prefix('{');
    let digits = inner.unwrap_or(text);
    let rest = digits.trim_start_matches(|it: char| it.is_ascii_digit());
    let number = digits[..digits.len() - rest.len()].parse().ok()?;
    if inner.is_none() {
        return Some((number, None, rest));
    }
    if let Some(rest) = rest.strip_prefix('}') {
        return Some((number, None, rest));
    }
    let filled = rest.strip_prefix(':')?;
    let mut depth = 0;
    let mut is_escaped = false;
    for (at, char) in filled.char_indices() {
        match char {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '{' => depth += 1,
            '}' if depth == 0 => return Some((number, Some(&filled[..at]), &filled[at + 1..])),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// What a text of the user gives, with `…` in the empty places.
pub fn shown(text: &str) -> String {
    let Snippet {
        mut text, stops, ..
    } = Snippet::parse(&snippet(text));
    // The last one is where the caret ends.
    let places = stops.iter().rev().skip(1).flatten();
    let mut empty: Vec<_> = places
        .filter(|it| it.is_empty())
        .map(|it| it.start)
        .collect();
    empty.sort_unstable();
    empty.dedup();
    for at in empty.into_iter().rev() {
        text.insert(at, '…');
    }
    text
}
