//! Finds places in a text: where motions go, and what things cover.

use std::ops::Range;

use regex::Regex;

use super::patterns::{Deadline, TooLong};
use crate::text_commands::line_at;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    /// Big words end only at spaces.
    Word {
        big: bool,
    },
    WordBack {
        big: bool,
    },
    WordEnd {
        big: bool,
    },
    WordEndBack {
        big: bool,
    },
    LineStart,
    FirstLetter,
    LineEnd,
    ThisLine,
    NextLine,
    LineBefore,
    FirstLine,
    LastLine,
    Paragraph {
        back: bool,
    },
    Find {
        what: char,
        till: bool,
        back: bool,
    },
    FindAgain {
        reverse: bool,
    },
    /// The other bracket of a pair, or the other end of an environment.
    Partner,
    SearchAgain {
        reverse: bool,
    },
    SearchWord {
        back: bool,
    },
    Mark {
        name: char,
        /// The first letter of its line, for whole lines.
        line: bool,
    },
    Scroll {
        half: bool,
        down: bool,
    },
}

impl Motion {
    /// Operators take whole lines with these.
    pub fn is_for_lines(self) -> bool {
        matches!(
            self,
            Self::Up
                | Self::Down
                | Self::ThisLine
                | Self::NextLine
                | Self::LineBefore
                | Self::FirstLine
                | Self::LastLine
                | Self::Scroll { .. }
                | Self::Mark { line: true, .. }
        )
    }

    /// Far enough that people want to go back.
    pub fn is_jump(self) -> bool {
        matches!(
            self,
            Self::FirstLine
                | Self::LastLine
                | Self::Paragraph { .. }
                | Self::Partner
                | Self::SearchAgain { .. }
                | Self::SearchWord { .. }
                | Self::Mark { .. }
        )
    }

    /// Operators take the letter it goes to as well.
    pub fn is_inclusive(self) -> bool {
        match self {
            Self::WordEnd { .. } | Self::WordEndBack { .. } | Self::Partner => true,
            Self::Find { back, .. } => !back,
            // Close enough for the rare way back.
            Self::FindAgain { reverse } => !reverse,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Word { big: bool },
    Paragraph,
    Quoted(char),
    Block(char, char),
    Environment,
}

pub fn char_at(text: &str, at: usize) -> Option<char> {
    text[at..].chars().next()
}

pub fn after(text: &str, at: usize) -> usize {
    at + char_at(text, at).map_or(0, char::len_utf8)
}

pub fn before(text: &str, at: usize) -> Option<usize> {
    text[..at].char_indices().next_back().map(|it| it.0)
}

/// Outside of inserting, the caret is on a letter, not behind the last one.
pub fn on_a_letter(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let line = line_at(text, at);
    if at == line.end && at > line.start {
        before(text, at).unwrap_or(0)
    } else {
        at
    }
}

pub fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

pub fn first_letter(text: &str, at: usize) -> usize {
    let line = line_at(text, at);
    line.start + indent_of(&text[line])
}

/// The start of a line that is so many lines away, or as far as there are. `None`
/// if there is none in that direction.
pub fn lines_away(text: &str, at: usize, lines: usize, down: bool) -> Option<usize> {
    let mut line = line_at(text, at);
    for step in 0..lines {
        let next = if down {
            Some(line.end + 1).filter(|it| *it <= text.len())
        } else {
            line.start.checked_sub(1)
        };
        match next {
            Some(next) => line = line_at(text, next),
            None if step == 0 => return None,
            None => break,
        }
    }
    Some(line.start)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Sign,
}

fn class(letter: char, big: bool) -> Class {
    if letter.is_whitespace() {
        Class::Space
    } else if big || letter.is_alphanumeric() || letter == '_' {
        Class::Word
    } else {
        Class::Sign
    }
}

fn class_at(text: &str, at: usize, big: bool) -> Class {
    char_at(text, at).map_or(Class::Space, |it| class(it, big))
}

/// Lines without anything count as words.
fn is_empty_line(text: &str, at: usize) -> bool {
    line_at(text, at).is_empty()
}

fn word(text: &str, mut at: usize, big: bool) -> usize {
    let here = class_at(text, at, big);
    let start = at;
    while at < text.len() && here != Class::Space && class_at(text, at, big) == here {
        at = after(text, at);
    }
    while at < text.len() && class_at(text, at, big) == Class::Space {
        if at > start && is_empty_line(text, at) {
            break;
        }
        at = after(text, at);
    }
    at
}

fn word_back(text: &str, at: usize, big: bool) -> Option<usize> {
    let mut at = before(text, at)?;
    while class_at(text, at, big) == Class::Space && !is_empty_line(text, at) {
        at = before(text, at)?;
    }
    let here = class_at(text, at, big);
    while here != Class::Space
        && let Some(last) = before(text, at)
        && class_at(text, last, big) == here
    {
        at = last;
    }
    Some(at)
}

/// The last letter of the word at this place.
pub fn run_end(text: &str, mut at: usize, big: bool) -> usize {
    let here = class_at(text, at, big);
    loop {
        let next = after(text, at);
        if next == at || next >= text.len() || class_at(text, next, big) != here {
            return at;
        }
        at = next;
    }
}

fn word_end(text: &str, at: usize, big: bool) -> Option<usize> {
    let mut at = after(text, at);
    while class_at(text, at, big) == Class::Space {
        if at >= text.len() {
            return None;
        }
        at = after(text, at);
    }
    Some(run_end(text, at, big))
}

fn word_end_back(text: &str, mut at: usize, big: bool) -> Option<usize> {
    let here = class_at(text, at, big);
    while here != Class::Space && class_at(text, at, big) == here {
        at = before(text, at)?;
    }
    while class_at(text, at, big) == Class::Space {
        at = before(text, at)?;
    }
    Some(at)
}

/// The word at a place or after it in the line.
pub fn word_near(text: &str, at: usize) -> Option<Range<usize>> {
    let line = line_at(text, at);
    let mut start = at;
    while start < line.end && class_at(text, start, false) != Class::Word {
        start = after(text, start);
    }
    if start >= line.end {
        return None;
    }
    while let Some(last) = before(text, start)
        && class_at(text, last, false) == Class::Word
    {
        start = last;
    }
    Some(start..after(text, run_end(text, start, false)))
}

/// Where a pattern matches, the given number of times further. Goes around the
/// end of the text if it `wraps`.
pub fn search(
    text: &str,
    what: &Regex,
    at: usize,
    back: bool,
    times: usize,
    wraps: bool,
) -> Result<Option<usize>, TooLong> {
    // The end of a line is where the caret can be, on its last letter.
    let place = |at: usize| {
        let is_end = at == text.len() || text.as_bytes()[at] == b'\n';
        match before(text, at) {
            Some(last) if is_end && !text[..at].ends_with('\n') => last,
            _ => at,
        }
    };
    let deadline = Deadline::new();
    let mut all = Vec::new();
    for found in what.find_iter(text) {
        all.push(place(found.start()));
        deadline.check()?;
    }
    all.dedup();
    let steps = times.max(1) - 1;
    let count = all.len();
    if count == 0 {
        return Ok(None);
    }
    if !wraps {
        let index = if back {
            all.partition_point(|it| *it < at).checked_sub(steps + 1)
        } else {
            Some(all.partition_point(|it| *it <= at) + steps)
        };
        return Ok(index.and_then(|it| all.get(it).copied()));
    }
    let index = if back {
        let first = all.partition_point(|it| *it < at) + count - 1;
        (first + count - steps % count) % count
    } else {
        (all.partition_point(|it| *it <= at) + steps) % count
    };
    Ok(Some(all[index]))
}

fn repeated(
    at: usize,
    times: usize,
    mut step: impl FnMut(usize) -> Option<usize>,
) -> Option<usize> {
    let mut now = at;
    for _ in 0..times {
        match step(now) {
            Some(next) if next != now => now = next,
            _ => break,
        }
    }
    Some(now).filter(|it| *it != at)
}

/// Those that need more than the text are elsewhere.
pub fn go(motion: Motion, count: Option<usize>, text: &str, at: usize) -> Option<usize> {
    let times = count.unwrap_or(1);
    let line = line_at(text, at);
    match motion {
        Motion::Left => repeated(at, times, |it| {
            before(text, it).filter(|it| *it >= line.start)
        }),
        Motion::Right => repeated(at, times, |it| {
            Some(after(text, it)).filter(|it| *it <= line.end)
        }),
        Motion::Word { big } => repeated(at, times, |it| Some(word(text, it, big))),
        Motion::WordBack { big } => {
            repeated(at, times, |it| Some(word_back(text, it, big).unwrap_or(0)))
        }
        Motion::WordEnd { big } => repeated(at, times, |it| word_end(text, it, big)),
        Motion::WordEndBack { big } => repeated(at, times, |it| word_end_back(text, it, big)),
        Motion::LineStart => Some(line.start),
        Motion::FirstLetter => Some(first_letter(text, at)),
        Motion::LineEnd => {
            let start = lines_away(text, at, times - 1, true)?;
            Some(line_at(text, start).end)
        }
        Motion::ThisLine => Some(first_letter(text, lines_away(text, at, times - 1, true)?)),
        Motion::NextLine => Some(first_letter(text, lines_away(text, at, times, true)?)),
        Motion::LineBefore => Some(first_letter(text, lines_away(text, at, times, false)?)),
        Motion::FirstLine => {
            let start = lines_away(text, 0, times - 1, true).unwrap_or(0);
            Some(first_letter(text, start))
        }
        Motion::LastLine => match count {
            Some(_) => go(Motion::FirstLine, count, text, at),
            None => Some(first_letter(text, text.len())),
        },
        Motion::Paragraph { back } => repeated(at, times, |it| Some(paragraph(text, it, back))),
        Motion::Find { what, till, back } => find(text, at, what, till, back, times),
        Motion::Partner => partner(text, at),
        _ => None,
    }
}

/// The next empty line after some text.
fn paragraph(text: &str, at: usize, back: bool) -> usize {
    let mut line = line_at(text, at);
    let mut had_text = !line.is_empty();
    loop {
        let Some(next) = lines_away(text, line.start, 1, !back) else {
            return if back { 0 } else { text.len() };
        };
        line = line_at(text, next);
        if line.is_empty() && had_text {
            return line.start;
        }
        had_text |= !line.is_empty();
    }
}

fn find(text: &str, at: usize, what: char, till: bool, back: bool, times: usize) -> Option<usize> {
    let line = line_at(text, at);
    if back {
        let found = text[line.start..at].rmatch_indices(what).nth(times - 1)?;
        let found = line.start + found.0;
        return Some(if till { after(text, found) } else { found });
    }
    let start = after(text, at);
    let rest = text.get(start..line.end)?;
    let found = start + rest.match_indices(what).nth(times - 1)?.0;
    if till {
        before(text, found)
    } else {
        Some(found)
    }
}

const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// Brackets with a backslash before them are text.
fn is_escaped(text: &str, at: usize) -> bool {
    let slashes = text[..at].bytes().rev().take_while(|it| *it == b'\\');
    slashes.count() % 2 == 1
}

fn closing(text: &str, at: usize, (open, close): (char, char)) -> Option<usize> {
    let mut depth = 0;
    for (index, letter) in text[at..].char_indices() {
        if letter != open && letter != close || is_escaped(text, at + index) {
            continue;
        }
        depth += if letter == open { 1 } else { -1 };
        if depth == 0 {
            return Some(at + index);
        }
    }
    None
}

/// The bracket around a place, or at it.
fn opening(text: &str, at: usize, (open, close): (char, char)) -> Option<usize> {
    let mut depth = 0;
    for (index, letter) in text[..after(text, at)].char_indices().rev() {
        if letter != open && letter != close || is_escaped(text, index) {
            continue;
        }
        if letter == open {
            if depth == 0 {
                return Some(index);
            }
            depth -= 1;
        } else if index != at {
            depth += 1;
        }
    }
    None
}

fn partner(text: &str, at: usize) -> Option<usize> {
    for (begin, end) in environments(text) {
        if begin.contains(&at) {
            return Some(end.start);
        }
        if end.contains(&at) {
            return Some(begin.start);
        }
    }
    let line = line_at(text, at);
    for (index, letter) in text[at..line.end].char_indices() {
        let here = at + index;
        if let Some(pair) = PAIRS.iter().find(|it| it.0 == letter) {
            return closing(text, here, *pair);
        }
        if let Some(pair) = PAIRS.iter().find(|it| it.1 == letter) {
            return opening(text, here, *pair);
        }
    }
    None
}

/// Where each `\begin{…}` and its `\end{…}` are, inner ones first.
fn environments(text: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let mut open = Vec::new();
    let mut found = Vec::new();
    for (at, _) in text.match_indices('\\') {
        let is_begin = text[at..].starts_with("\\begin{");
        if !is_begin && !text[at..].starts_with("\\end{") {
            continue;
        }
        let Some(length) = text[at..].find('}') else {
            continue;
        };
        let range = at..at + length + 1;
        if is_begin {
            open.push(range);
        } else if let Some(begin) = open.pop() {
            found.push((begin, range));
        }
    }
    found
}

/// What an object covers, and whether that is whole lines.
pub fn object(text: &str, at: usize, object: Object, around: bool) -> Option<(Range<usize>, bool)> {
    match object {
        Object::Word { big } => {
            let line = line_at(text, at);
            let here = class_at(text, at, big);
            let mut start = at;
            while start > line.start
                && let Some(last) = before(text, start)
                && class_at(text, last, big) == here
            {
                start = last;
            }
            let run = |from: usize| {
                let end = after(text, run_end(text, from, big));
                end.min(line.end).max(from)
            };
            let mut end = run(at);
            if around {
                let has_more = end < line.end;
                let is_space = |it| class_at(text, it, big) == Class::Space;
                if here == Class::Space || has_more && is_space(end) {
                    end = if has_more { run(end) } else { end };
                } else {
                    let word = &text[line.start..start];
                    start = line.start + word.trim_end().len();
                }
            }
            Some((start..end, false))
        }
        Object::Paragraph => {
            let is_blank = |it: &Range<usize>| text[it.clone()].trim().is_empty();
            let mut first = line_at(text, at);
            let kind = is_blank(&first);
            let mut last = first.clone();
            while let Some(before) = lines_away(text, first.start, 1, false) {
                let line = line_at(text, before);
                if is_blank(&line) != kind {
                    break;
                }
                first = line;
            }
            let mut wants = kind;
            let mut may_change = around;
            while let Some(next) = lines_away(text, last.start, 1, true) {
                let line = line_at(text, next);
                if is_blank(&line) != wants {
                    if !may_change {
                        break;
                    }
                    may_change = false;
                    wants = !wants;
                }
                last = line;
            }
            Some((first.start..last.end, true))
        }
        Object::Quoted(sign) => {
            // Formulas may go on in the next line, but not in the next
            // paragraph.
            let place = if sign == '$' {
                let start = text[..at].rfind("\n\n").map_or(0, |it| it + 2);
                let end = text[at..].find("\n\n").map_or(text.len(), |it| at + it);
                start..end
            } else {
                line_at(text, at)
            };
            let signs = text[place.clone()].match_indices(sign);
            let signs = signs.map(|it| place.start + it.0);
            let signs: Vec<_> = signs.filter(|it| !is_escaped(text, *it)).collect();
            let pair = signs.as_chunks::<2>().0.iter().find(|it| at <= it[1])?;
            Some(if around {
                (pair[0]..pair[1] + 1, false)
            } else {
                (pair[0] + 1..pair[1], false)
            })
        }
        Object::Block(open, close) => {
            let start = opening(text, at, (open, close))?;
            let end = closing(text, start, (open, close))?;
            Some(if around {
                (start..end + 1, false)
            } else {
                (start + 1..end, false)
            })
        }
        Object::Environment => {
            let all = environments(text);
            let around_us = |it: &&(Range<usize>, Range<usize>)| it.0.start <= at && at < it.1.end;
            let (begin, end) = all.iter().find(around_us)?;
            let (first, last) = (line_at(text, begin.start), line_at(text, end.start));
            let is_alone = text[first.start..begin.start].trim().is_empty()
                && text[last.start..end.start].trim().is_empty()
                && first.end < last.start;
            Some(match (around, is_alone) {
                (true, true) => (first.start..last.end, true),
                (true, false) => (begin.start..end.end, false),
                (false, true) if first.end + 1 < last.start => {
                    (first.end + 1..last.start - 1, true)
                }
                (false, _) => (begin.end..end.start, false),
            })
        }
    }
}
