//! Finds a word of a finished page in LaTeX source, and the other way round.
//!
//! SyncTeX only knows lines. Within a line, the words around a word tell which
//! of several equal ones it is. Both sides are brought to the same plain form
//! first: small letters, without accents, ligatures and hyphens.

use std::ops::Range;

use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

/// So many words on each side tell equal words apart.
const AROUND: usize = 12;
/// SyncTeX can be off by a paragraph: XeTeX files it under its last line.
const LINES_AROUND: usize = 60;
/// More text than this is not searched, to be done at once.
const MAX_SEARCHED: usize = 512 * 1024;

/// A word in its plain form, for comparing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plain {
    pub text: String,
    /// It ends in a hyphen and the rest is on another page.
    pub is_cut: bool,
}

impl Plain {
    fn is(&self, other: &Self) -> bool {
        self.text == other.text
            || (self.is_cut && other.text.starts_with(&self.text))
            || (other.is_cut && self.text.starts_with(&other.text))
    }
}

/// A word of a page with those around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clicked {
    words: Vec<Plain>,
    index: usize,
}

impl Clicked {
    pub fn new(words: &[Plain], index: usize) -> Self {
        let start = index.saturating_sub(AROUND);
        let end = (index + AROUND + 1).min(words.len());
        Self {
            words: words[start..end].to_vec(),
            index: index - start,
        }
    }

    /// The offset of the word in LaTeX source, near a line counted from 1.
    pub fn find_in(&self, source: &str, line: usize) -> Option<usize> {
        let near = lines_near(source, line)?;
        let (plain, places) = split(&source[near.clone()], near.start);
        // Lines before the line of each word, counted along.
        let mut lines = 0;
        let mut counted = near.start;
        let first = source[..near.start].matches('\n').count() + 1;
        let away = places.iter().map(|place| {
            lines += source[counted..place.start].matches('\n').count();
            counted = place.start;
            (first + lines).abs_diff(line)
        });
        let away: Vec<_> = away.collect();
        let found = same_word(&self.words, self.index, &plain, |it| away[it])?;
        Some(places[found].start)
    }
}

/// The words near an offset in LaTeX source.
pub struct Asked {
    words: Vec<Plain>,
    /// Those to look for, the nearest to the offset first.
    wanted: Vec<usize>,
}

impl Asked {
    pub fn new(source: &str, offset: usize, line: usize) -> Option<Self> {
        /// What stands at the caret may not be on the page as it is, such as
        /// a formula. A word beside it is on the same row, or almost.
        const ATTEMPTS: usize = 5;
        let near = lines_near(source, line)?;
        let (words, places) = split(&source[near.clone()], near.start);
        let offset = source.floor_char_boundary(offset);
        let start = source[..offset].rfind('\n').map_or(0, |it| it + 1);
        let end = source[offset..]
            .find('\n')
            .map_or(source.len(), |it| offset + it);
        let mut wanted: Vec<_> = (0..places.len())
            .filter(|it| places[*it].start >= start && places[*it].end <= end)
            .collect();
        wanted.sort_by_key(|it| {
            let place = &places[*it];
            place.start.saturating_sub(offset) + offset.saturating_sub(place.end)
        });
        wanted.truncate(ATTEMPTS);
        Some(Self { words, wanted })
    }

    /// Which of the words of some pages it is. Of equals, the one with the
    /// least `away`.
    pub fn find_in(&self, page: &[Plain], away: impl Fn(usize) -> usize) -> Option<usize> {
        let mut wanted = self.wanted.iter();
        wanted.find_map(|index| same_word(&self.words, *index, page, &away))
    }
}

/// The one of `others` that is the word at `index`, by the words around it.
/// `None` if there is none, or if what surrounds it is something else.
fn same_word(
    words: &[Plain],
    index: usize,
    others: &[Plain],
    away: impl Fn(usize) -> usize,
) -> Option<usize> {
    let word = &words[index];
    let before = |all: &[Plain], at: usize| {
        let near = all[at.saturating_sub(AROUND)..at].iter();
        near.rev().cloned().collect::<Vec<_>>()
    };
    let after = |all: &[Plain], at: usize| {
        let end = (at + 1 + AROUND).min(all.len());
        all[at + 1..end].to_vec()
    };
    let (left, right) = (before(words, index), after(words, index));
    let candidates = (0..others.len()).filter(|it| word.is(&others[*it]));
    let scored = candidates.filter_map(|it| {
        let sides = [(&left, before(others, it)), (&right, after(others, it))];
        let mut common = 0;
        let mut possible = 0;
        let mut beside = 0;
        for (mine, theirs) in sides {
            common += in_common(mine, &theirs);
            possible += mine.len().min(theirs.len());
            let is_same = matches!((mine.first(), theirs.first()), (Some(a), Some(b)) if a.is(b));
            beside += usize::from(is_same);
        }
        // Some words in common are chance: "the" and "of" are everywhere.
        (common * 3 >= possible).then_some((it, common * 2 + beside))
    });
    scored
        .min_by_key(|(it, score)| (std::cmp::Reverse(*score), away(*it)))
        .map(|(it, _)| it)
}

/// How many words two texts share in the same order, whatever is between.
fn in_common(a: &[Plain], b: &[Plain]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for word in a {
        let mut diagonal = 0;
        for (index, other) in b.iter().enumerate() {
            let above = row[index + 1];
            row[index + 1] = if word.is(other) {
                diagonal + 1
            } else {
                above.max(row[index])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

/// The part of a text around a line counted from 1.
fn lines_near(source: &str, line: usize) -> Option<Range<usize>> {
    let first = line.saturating_sub(LINES_AROUND + 1);
    let mut starts = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .skip(first);
    let start = starts.next()?;
    let end = starts.nth(2 * LINES_AROUND).unwrap_or(source.len());
    (end - start <= MAX_SEARCHED).then_some(start..end)
}

/// Puts words in their plain form together from the characters of a text.
#[derive(Default)]
pub(crate) struct Joiner {
    word: String,
    /// A hyphen that the word goes on after, perhaps.
    has_hyphen: bool,
}

/// What a character does to the word before it.
pub(crate) enum Next {
    /// It belongs to it.
    Same,
    /// It starts another; this one was finished, if there was one.
    New(Option<String>),
    /// It ends it.
    End(Option<String>),
}

impl Joiner {
    pub fn push(&mut self, letter: char) -> Next {
        if is_mark(letter) {
            return Next::Same;
        }
        if matches!(letter, '-' | '\u{ad}' | '\u{2010}' | '\u{2011}') {
            // Two are a dash.
            if self.word.is_empty() || self.has_hyphen {
                return Next::End(self.finish());
            }
            self.has_hyphen = true;
            return Next::Same;
        }
        if !letter.is_alphanumeric() {
            return Next::End(self.finish());
        }
        let is_alone = is_ideograph(letter);
        let is_new = self.word.is_empty() || is_alone || self.word.chars().all(is_ideograph);
        let old = if is_new { self.finish() } else { None };
        self.has_hyphen = false;
        push_plain(letter, &mut self.word);
        if is_new { Next::New(old) } else { Next::Same }
    }

    /// The last thing was a hyphen after a word.
    pub fn is_open(&self) -> bool {
        self.has_hyphen
    }

    pub fn finish(&mut self) -> Option<String> {
        self.has_hyphen = false;
        let word = std::mem::take(&mut self.word);
        (!word.is_empty()).then_some(word)
    }
}

/// Written without spaces, so every character is taken for a word.
fn is_ideograph(letter: char) -> bool {
    matches!(letter, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Apostrophes, which look different on the page, and accents, which some
/// fonts of TeX draw apart from their letter.
fn is_mark(letter: char) -> bool {
    is_combining_mark(letter)
        || matches!(
            letter,
            '\'' | '’' | '‘' | '`' | '´' | '¨' | '¯' | '¸' | '˘'..='˝' | 'ˆ' | 'ˇ'
        )
}

fn push_plain(letter: char, word: &mut String) {
    let letters = match letter {
        'ø' | 'Ø' => "o",
        'ł' | 'Ł' => "l",
        'đ' | 'Đ' | 'ð' | 'Ð' => "d",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'ß' | 'ẞ' => "ss",
        'ı' => "i",
        'ȷ' => "j",
        _ => {
            let parts = std::iter::once(letter).nfkd();
            let letters = parts.filter(|it| !is_combining_mark(*it));
            word.extend(letters.flat_map(char::to_lowercase));
            return;
        }
    };
    word.push_str(letters);
}

/// The words of LaTeX source that end up on the page, as far as that can be
/// told without running it, and where they are, moved by `base`.
fn split(source: &str, base: usize) -> (Vec<Plain>, Vec<Range<usize>>) {
    let mut words = Splitter::default();
    words.read(source);
    let places = words.places.iter();
    let places = places.map(|it| it.start + base..it.end + base).collect();
    (words.words, places)
}

#[derive(Default)]
struct Splitter {
    joiner: Joiner,
    place: Range<usize>,
    words: Vec<Plain>,
    places: Vec<Range<usize>>,
}

impl Splitter {
    fn read(&mut self, source: &str) {
        // Whether each open brace belongs to a command.
        let mut braces = Vec::new();
        let mut after_command = false;
        let mut at = 0;
        while let Some(letter) = source[at..].chars().next() {
            let next = at + letter.len_utf8();
            let was_command = std::mem::take(&mut after_command);
            match letter {
                '%' => {
                    // The line goes on in the next one, without a space.
                    let rest = &source[next..];
                    let end = rest.find('\n').map_or(source.len(), |it| next + it + 1);
                    let more = &source[end..];
                    at = end + (more.len() - more.trim_start_matches([' ', '\t']).len());
                    continue;
                }
                '{' => {
                    if was_command {
                        self.end();
                    }
                    braces.push(was_command);
                }
                '}' => {
                    if braces.pop() == Some(true) {
                        self.end();
                        // Another argument may follow.
                        after_command = true;
                    }
                }
                '\\' => {
                    let (end, is_command) = self.command(source, at);
                    after_command = is_command;
                    at = end;
                    continue;
                }
                _ => self.push(letter, at..next),
            }
            at = next;
        }
        self.end();
    }

    /// Reads what a backslash starts and returns where it ends, and whether
    /// that is a command whose arguments follow.
    fn command(&mut self, source: &str, start: usize) -> (usize, bool) {
        let rest = &source[start + 1..];
        let length = rest
            .find(|it: char| !it.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let name = &rest[..length];
        let end = start + 1 + length;
        if name.is_empty() {
            let Some(sign) = rest.chars().next() else {
                return (end, false);
            };
            let end = end + sign.len_utf8();
            match sign {
                // Where the word may be broken, and accents.
                '-' | '/' | '\'' | '`' | '"' | '^' | '~' | '=' | '.' => {}
                _ => self.end(),
            }
            return (end, false);
        }
        // A space after a name only ends the name.
        let after = &source[end..];
        let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
        let letter = match name {
            "ss" => "ß",
            "o" => "ø",
            "O" => "Ø",
            "l" => "ł",
            "L" => "Ł",
            "ae" => "æ",
            "AE" => "Æ",
            "oe" => "œ",
            "OE" => "Œ",
            "aa" => "å",
            "AA" => "Å",
            "dj" => "đ",
            "DJ" => "Đ",
            "i" => "i",
            "j" => "j",
            // An accent on the letter that follows.
            "c" | "v" | "u" | "H" | "k" | "r" | "d" | "b" | "t" => "",
            _ => {
                self.end();
                return (skip_hidden(name, source, end), true);
            }
        };
        for letter in letter.chars() {
            self.push(letter, start..end);
        }
        (end + spaces, false)
    }

    fn push(&mut self, letter: char, place: Range<usize>) {
        match self.joiner.push(letter) {
            Next::Same => {
                if !self.place.is_empty() && letter.is_alphanumeric() {
                    self.place.end = place.end;
                }
            }
            Next::New(old) => {
                self.add(old);
                self.place = place;
            }
            Next::End(old) => self.add(old),
        }
    }

    fn end(&mut self) {
        let old = self.joiner.finish();
        self.add(old);
    }

    fn add(&mut self, word: Option<String>) {
        if let Some(text) = word {
            self.words.push(Plain {
                text,
                is_cut: false,
            });
            self.places.push(self.place.clone());
        }
    }
}

/// Skips the argument of a command that does not print it.
fn skip_hidden(name: &str, source: &str, end: usize) -> usize {
    let is_hidden = matches!(
        name,
        "begin"
            | "end"
            | "label"
            | "input"
            | "include"
            | "includegraphics"
            | "usepackage"
            | "documentclass"
            | "bibliography"
            | "bibliographystyle"
            | "addbibresource"
            | "vspace"
            | "hspace"
            | "textcolor"
            | "color"
            | "href"
            | "hyperref"
            | "index"
    ) || name.ends_with("ref")
        || name.to_ascii_lowercase().contains("cite");
    if !is_hidden {
        return end;
    }
    let mut at = end;
    if source[at..].starts_with('*') {
        at += 1;
    }
    loop {
        let rest = &source[at..];
        let close = match rest.chars().next() {
            Some('[') => ']',
            Some('{') => '}',
            _ => return at,
        };
        // Not closed: it is still being typed.
        let Some(length) = rest
            .find([close, '\n'])
            .filter(|it| rest[*it..].starts_with(close))
        else {
            return at;
        };
        at += length + 1;
        if close == '}' {
            return at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<Plain> {
        split(text, 0).0
    }

    fn texts(source: &str) -> Vec<String> {
        plain(source).into_iter().map(|it| it.text).collect()
    }

    /// Clicks on a word of a page, `|` in front of it, and returns the source
    /// from where the caret goes.
    fn click<'a>(page: &str, source: &'a str, line: usize) -> Option<&'a str> {
        let (before, after) = page.split_once('|').unwrap();
        let words = plain(&format!("{before}{after}"));
        let clicked = Clicked::new(&words, plain(before).len());
        clicked.find_in(source, line).map(|at| &source[at..])
    }

    #[test]
    fn the_source_is_split_into_what_it_prints() {
        for (source, words) in [
            ("One, two  three.", "one two three"),
            (r"A \emph{big} \textbf{b}old cat", "a big b old cat"),
            (r"caf\'e na\\ve", "cafe na ve"),
            (
                r#"caf\'{e} na{\"i}ve {\ss}a \o re \c{c}a \v{s}"#,
                "cafe naive ssa ore ca s",
            ),
            ("café naïve ﬁne", "cafe naive fine"),
            (r"well-known hy\-phen it's 3--4", "wellknown hyphen its 3 4"),
            (r"see~\cite[p.~3]{knuth} and \ref{fig:a}~b", "see and b"),
            (r"word\footnote{A note} next", "word a note next"),
            (
                r"\textcolor{red}{word} \href{https://a.b}{link}",
                "word link",
            ),
            ("one % not this\ntwo 5\\% off", "one two 5 off"),
            ("split%\n  ted", "splitted"),
            (r"where $x^2$ is \alpha", "where x 2 is"),
            (r"\begin{itemize}\item One\end{itemize}", "one"),
            ("漢字 かな", "漢 字 か な"),
            (r"\", ""),
            (r"\cite{open", "open"),
            (r"}}{{\label", ""),
        ] {
            assert_eq!(texts(source).join(" "), words, "{source}");
        }
    }

    #[test]
    fn a_word_knows_its_place() {
        let source = r"The \emph{caf\'e} on Stra\ss e.";
        let (_, places) = split(source, 0);
        let words: Vec<_> = places.into_iter().map(|it| &source[it]).collect();
        assert_eq!(words, ["The", r"caf\'e", "on", r"Stra\ss e"]);
    }

    #[test]
    fn a_click_finds_the_word_in_a_long_line() {
        let source = "Intro.\n\nThe cat saw the dog, and the dog saw the bird.\n\nEnd.";
        let page = "Intro. The cat saw the dog, and |the dog saw the bird. End.";
        assert_eq!(
            click(page, source, 3).unwrap(),
            "the dog saw the bird.\n\nEnd."
        );
        let page = "Intro. The cat saw |the dog, and the dog saw the bird. End.";
        assert!(click(page, source, 3).unwrap().starts_with("the dog, and"));
        let page = "Intro. The cat saw the dog, and the dog saw the |bird. End.";
        assert!(click(page, source, 3).unwrap().starts_with("bird"));
    }

    #[test]
    fn a_click_finds_words_that_look_different() {
        let source = r#"An \emph{efficient} caf\'e with well-known \textbf{na\"ive} ideas"#;
        let page = "An eﬃcient café with well-known naïve ideas 1";
        for (word, found) in [
            ("eﬃ", "effi"),
            ("café", "caf"),
            ("well", "well"),
            ("naï", "na"),
        ] {
            let page = page.replace(word, &format!("|{word}"));
            let at = click(&page, source, 1).unwrap();
            assert!(at.starts_with(found), "{word}: {at}");
        }
    }

    #[test]
    fn of_equal_paragraphs_the_nearest_is_taken() {
        let line = "All of this is the same.";
        let source = format!("{line}\n\n{line}\n\n{line}");
        let clicked = Clicked::new(&plain(line), 3);
        for line in [1, 3, 5] {
            let at = clicked.find_in(&source, line).unwrap();
            assert_eq!(source[..at].matches('\n').count() + 1, line);
        }
    }

    #[test]
    fn what_is_not_in_the_source_is_not_found() {
        // From a macro, though the source has the word elsewhere: at most the
        // one right beside the macro is taken for it.
        let source = r"The \company{} makes the best of all things for you and me.";
        let page = "The Acme Works of |the North makes the best of all things for you and me.";
        let found = click(page, source, 1);
        assert!(found.is_none_or(|it| it.starts_with(r"The \company")));
        let page = "Lorem ipsum dolor sit amet and |the consectetur elit sed do of eiusmod";
        assert_eq!(click(page, source, 1), None);
        assert_eq!(click("The |Acme makes the best", source, 1), None);
        assert_eq!(click("some |word", "", 1), None);
        assert_eq!(click("some |word", "word", 99), None);
    }

    #[test]
    fn a_word_cut_by_the_end_of_a_page_is_found() {
        let mut page = plain("this is a hyphen 7 ated word");
        page[3].is_cut = true;
        let source = "Now this is a hyphenated word";
        let clicked = Clicked::new(&page, 3);
        assert_eq!(clicked.find_in(source, 1), source.find("hyphenated"));
        let asked = Asked::new(source, source.find("nated").unwrap(), 1).unwrap();
        assert_eq!(asked.find_in(&page, |_| 0), Some(3));
    }

    #[test]
    fn a_caret_finds_its_word_on_the_page() {
        let source = r"Before.

The value of $\alpha$ is the value of \emph{caf\'e} things.";
        let page = plain("Before. The value of α is the value of café things. 1");
        let find = |text: &str| {
            let offset = source.find(text).unwrap();
            let line = source[..offset].matches('\n').count() + 1;
            let asked = Asked::new(source, offset, line).unwrap();
            asked.find_in(&page, |_| 0).map(|it| page[it].text.clone())
        };
        assert_eq!(find("things").unwrap(), "things");
        assert_eq!(find(r"\'e").unwrap(), "cafe");
        // Beside the formula.
        assert_eq!(find("alpha").unwrap(), "of");
        let second = source.rfind("value").unwrap();
        let asked = Asked::new(source, second, 3).unwrap();
        assert_eq!(asked.find_in(&page, |_| 0), Some(7));
        // An empty line has no words.
        let asked = Asked::new(source, 8, 2).unwrap();
        assert_eq!(asked.find_in(&page, |_| 0), None);
    }

    #[test]
    fn a_huge_line_is_left_alone() {
        let source = "word ".repeat(MAX_SEARCHED);
        assert_eq!(click("one |word", &source, 1), None);
        assert!(Asked::new(&source, 7, 1).is_none());
    }
}
