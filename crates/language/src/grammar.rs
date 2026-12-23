//! Checks the grammar of English documents, on this computer, and makes
//! sense of what a checker elsewhere finds in other languages.

use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use harper_core::{
    Dialect, Document, Span, TokenStringExt as _,
    language_detection::is_likely_english,
    linting::{LintGroup, LintKind, Linter as _, Suggestion},
    parsers::PlainEnglish,
    spell::FstDictionary,
};

use crate::prose::{BREAK, CODE, running_text};

/// More only gets in the way.
const MAX_BETTER: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advice {
    pub range: Range<usize>,
    /// What seems to be wrong.
    pub message: String,
    /// What to write in place of the code in `range`.
    pub better: Vec<String>,
    /// Those words with the ones around them, to know the place again.
    pub context: String,
}

pub struct Grammar {
    dialect: Dialect,
    /// Takes a moment to load, so that waits until the first check.
    linter: Mutex<Option<LintGroup>>,
}

impl Grammar {
    /// `None` if we have no rules for the language.
    pub fn for_language(code: &str) -> Option<Self> {
        let dialect = match code {
            "en" => Dialect::American,
            "en-gb" => Dialect::British,
            "en-au" => Dialect::Australian,
            "en-ca" => Dialect::Canadian,
            _ => return None,
        };
        Some(Self {
            dialect,
            linter: Mutex::new(None),
        })
    }

    /// Slow the first time.
    pub fn check(&self, text: &str, language: &str) -> Vec<Advice> {
        let plain = Plain::of(text, language);
        if plain.chars.is_empty() {
            return Vec::new();
        }
        let dictionary = FstDictionary::curated();
        let document = Document::new_from_chars(
            Arc::from(plain.chars.as_slice()),
            &PlainEnglish,
            &dictionary,
        );
        let mut linter = self.linter.lock().unwrap_or_else(PoisonError::into_inner);
        let linter = linter.get_or_insert_with(|| {
            let mut linter = LintGroup::new_curated(dictionary.clone(), self.dialect);
            // Only about unknown words, which are for the spelling.
            linter.config.set_rule_enabled("SplitWords", false);
            linter
        });
        let mut lints = linter.lint(&document);
        // Parts may be in another language, as may documents that do not say
        // theirs.
        let english = document.iter_paragraphs().filter_map(|it| {
            let is_english = is_likely_english(it, &plain.chars, &dictionary);
            is_english.then_some(it.first()?.span.start..it.last()?.span.end)
        });
        let english: Vec<_> = english.collect();
        lints.retain(|it| {
            let is_in = |part: &Range<usize>| part.contains(&it.span.start);
            is_about_grammar(it.lint_kind)
                && !it.message.contains("closed compound")
                && english.iter().any(is_in)
        });
        lints.sort_by_key(|it| (it.span.start, it.span.end, it.priority));
        let mut found = BTreeMap::new();
        for lint in lints {
            let Some((range, is_exact)) = plain.place(lint.span, text) else {
                continue;
            };
            let key = (range.start, range.end);
            let advice = found.entry(key).or_insert_with(|| Advice {
                range: range.clone(),
                message: lint.message.replace('`', "\""),
                better: Vec::new(),
                context: plain.context(lint.span),
            });
            // Other code in between would get lost.
            let suggestions = lint.suggestions.into_iter().filter(|_| is_exact);
            for suggestion in suggestions {
                let better = match suggestion {
                    Suggestion::ReplaceWith(chars) => chars.into_iter().collect(),
                    Suggestion::InsertAfter(chars) => {
                        text[range.clone()].chars().chain(chars).collect()
                    }
                    Suggestion::Remove => String::new(),
                };
                let better: String = better;
                let is_new = !advice.better.iter().any(|it| it.trim() == better.trim());
                if is_new && advice.better.len() < MAX_BETTER {
                    advice.better.push(better);
                }
            }
        }
        one_each(found)
    }
}

/// One remark about the same words is enough.
fn one_each(found: BTreeMap<(usize, usize), Advice>) -> Vec<Advice> {
    let mut end = 0;
    let advice = found.into_values().filter(|it| {
        let is_free = it.range.start >= end;
        end = end.max(it.range.end);
        is_free
    });
    advice.collect()
}

/// A document's text as readers see it, for a checker elsewhere, such as
/// LanguageTool.
pub struct Prose(Plain);

/// What such a checker found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remark {
    /// In UTF-16 units of [`Prose::text`], as Java counts.
    pub offset: usize,
    pub length: usize,
    pub message: String,
    pub better: Vec<String>,
}

impl Prose {
    pub fn of(text: &str, language: &str) -> Self {
        Self(Plain::of(text, language))
    }

    pub fn text(&self) -> String {
        self.0.chars.iter().collect()
    }

    /// Where the remarks are in `text`, the code that this was made of.
    pub fn advice(&self, text: &str, remarks: Vec<Remark>) -> Vec<Advice> {
        let plain = &self.0;
        // Where each character starts, in UTF-16 units.
        let mut starts = Vec::with_capacity(plain.chars.len() + 1);
        let mut at = 0;
        for char in &plain.chars {
            starts.push(at);
            at += char.len_utf16();
        }
        starts.push(at);
        let index = |unit: usize| starts.binary_search(&unit).ok();
        let mut found = BTreeMap::new();
        for remark in remarks {
            let (Some(start), Some(end)) =
                (index(remark.offset), index(remark.offset + remark.length))
            else {
                continue;
            };
            if start >= end {
                continue;
            }
            let span = Span::new(start, end);
            let Some((range, is_exact)) = plain.place(span, text) else {
                continue;
            };
            let advice = found
                .entry((range.start, range.end))
                .or_insert_with(|| Advice {
                    range,
                    message: remark.message.replace('`', "\""),
                    better: Vec::new(),
                    context: plain.context(span),
                });
            // Other code in between would get lost.
            let better = remark.better.into_iter().filter(|_| is_exact);
            for better in better {
                let is_new = !advice.better.iter().any(|it| it.trim() == better.trim());
                if is_new && advice.better.len() < MAX_BETTER {
                    advice.better.push(better);
                }
            }
        }
        one_each(found)
    }
}

/// Not about style, nor about what our spelling does. Remarks on capitals and
/// punctuation are often wrong between commands.
fn is_about_grammar(kind: LintKind) -> bool {
    matches!(
        kind,
        LintKind::Agreement
            | LintKind::BoundaryError
            | LintKind::Eggcorn
            | LintKind::Grammar
            | LintKind::Malapropism
            | LintKind::Miscellaneous
            | LintKind::Repetition
            | LintKind::Typo
            | LintKind::Usage
            | LintKind::WordChoice
            | LintKind::WordOrder
    )
}

/// The text as readers see it.
#[derive(Default)]
struct Plain {
    chars: Vec<char>,
    /// Where the code of each character is. `None` for what stands in for a
    /// formula or a citation.
    places: Vec<Option<Range<usize>>>,
}

impl Plain {
    fn of(text: &str, language: &str) -> Self {
        let mut plain = Self::default();
        let mut space: Option<Range<usize>> = None;
        let (mut newlines, mut is_break) = (0, false);
        for (range, char) in running_text(text, language) {
            if char == BREAK {
                is_break = true;
                continue;
            }
            if char.is_whitespace() {
                newlines += usize::from(char == '\n');
                space = space.or(Some(range));
                continue;
            }
            if !plain.chars.is_empty() {
                if is_break || newlines > 1 {
                    plain.push('\n', Some(range.start..range.start));
                    plain.push('\n', Some(range.start..range.start));
                } else if space.is_some() {
                    plain.push(' ', space);
                }
            }
            (space, newlines, is_break) = (None, 0, false);
            if char == CODE {
                plain.push('X', None);
            } else {
                plain.push(char, Some(range));
            }
        }
        plain
    }

    fn push(&mut self, char: char, place: Option<Range<usize>>) {
        self.chars.push(char);
        self.places.push(place);
    }

    /// A part with two words on each side.
    fn context(&self, span: Span<char>) -> String {
        let is_same_part = |it: &&char| **it != '\n';
        let before = self.chars[..span.start].iter().rev();
        let before: String = before.take_while(is_same_part).take(80).collect();
        let before: String = before.chars().rev().collect();
        let after = self.chars[span.end..].iter();
        let after: String = after.take_while(is_same_part).take(80).collect();
        let part: String = self.chars[span.start..span.end].iter().collect();
        let mut words: Vec<_> = before.split_whitespace().rev().take(2).collect();
        words.reverse();
        words.extend(part.split_whitespace());
        words.extend(after.split_whitespace().take(2));
        words.join(" ")
    }

    /// Where a part is in the code, and whether the code has nothing else.
    /// `None` if it depends on what we cannot read.
    fn place(&self, span: Span<char>, text: &str) -> Option<(Range<usize>, bool)> {
        let is_space = |it: &usize| self.chars[*it].is_whitespace();
        let before = (0..span.start).rev().find(|it| !is_space(it));
        let after = (span.end..self.chars.len()).find(|it| !is_space(it));
        let near = before.into_iter().chain(after);
        if near
            .chain(span.start..span.end)
            .any(|it| self.places[it].is_none())
        {
            return None;
        }
        let start = self.places.get(span.start)?.clone()?.start;
        let end = self.places.get(span.end.checked_sub(1)?)?.clone()?.end;
        let code = text.get(start..end).filter(|it| !it.is_empty())?;
        let plain: String = self.chars[span.start..span.end].iter().collect();
        let is_exact = code.split_whitespace().eq(plain.split_whitespace());
        Some((start..end, is_exact))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str, language: &str) -> String {
        Plain::of(text, language).chars.into_iter().collect()
    }

    #[test]
    fn reads_sentences() {
        assert_eq!(
            plain(
                "\\section*{One} Some \\emph{good} text~\\cite{a},\nwith $x$ in 5\\%.\\footnote{A \
                 note.} On.\n\n\\begin{itemize}\\item It\\end{itemize}",
                "latex"
            ),
            "One\n\nSome good text X, with X in 5%.\n\nA note.\n\nOn.\n\nIt"
        );
        assert_eq!(
            plain(
                "= One\nSome *good* text @a,\nwith $x$ in.#footnote[A note.] On\n- It\n",
                "typst"
            ),
            "One\n\nSome good text X, with X in.\n\nA note.\n\nOn\n\nIt"
        );
    }

    #[test]
    fn remarks_from_elsewhere_find_their_code() {
        let text = "\\section{Één} Dit zijn een \\emph{fout} 😀 zin.";
        let prose = Prose::of(text, "latex");
        assert_eq!(prose.text(), "Één\n\nDit zijn een fout 😀 zin.");
        // The emoji is two units in Java.
        let unit = |part: &str| {
            prose.text()[..prose.text().find(part).unwrap()]
                .encode_utf16()
                .count()
        };
        let remark = |part: &str, better: &[&str]| Remark {
            offset: unit(part),
            length: part.encode_utf16().count(),
            message: "Look at `this`".into(),
            better: better.iter().map(|it| it.to_string()).collect(),
        };
        let advice = prose.advice(
            text,
            vec![
                remark("zijn", &["is"]),
                remark("zin", &["zinnen"]),
                remark("een fout", &["één fout"]),
            ],
        );
        let found: Vec<_> = advice
            .iter()
            .map(|it| (&text[it.range.clone()], it.better.clone()))
            .collect();
        // Not the exact code, so no change that could lose \\emph.
        assert_eq!(
            found,
            [
                ("zijn", vec!["is".to_string()]),
                ("een \\emph{fout", vec![]),
                ("zin", vec!["zinnen".to_string()])
            ]
        );
        assert_eq!(advice[0].message, "Look at \"this\"");
    }

    #[test]
    fn finds_mistakes() {
        let grammar = Grammar::for_language("en-gb").unwrap();
        let check = |text: &str, language: &str| {
            let advice = grammar.check(text, language).into_iter();
            let advice = advice.map(|it| {
                assert!(!it.message.is_empty());
                assert!(it.context.split(' ').count() >= 3, "{it:?}");
                (text[it.range].to_string(), it.better)
            });
            advice.collect::<Vec<_>>()
        };
        let found = |code: &str, better: &[&str]| {
            let better = better.iter().map(|it| it.to_string()).collect();
            vec![(code.to_string(), better)]
        };
        for language in ["latex", "typst"] {
            assert_eq!(check("This is an test.", language), found("an", &["a"]));
            assert_eq!(check("This is a test of $x$.", language), []);
            // It may be spoken as "en".
            assert_eq!(check("We take an $n$ here.", language), []);
        }
        assert_eq!(
            check("This is the \\emph{the} test.", "latex"),
            found("the \\emph{the", &[])
        );
        // Another language in between.
        let dutch = "Dit is een zin in het Nederlands, en die hoort er the the niet bij.";
        assert_eq!(check(dutch, "latex"), []);
        let both = format!("{dutch}\n\nThis is an test.");
        assert_eq!(check(&both, "latex"), found("an", &["a"]));
        assert!(Grammar::for_language("nl").is_none());
    }

    /// Prints all advice about a file, to look for wrong ones.
    #[test]
    #[ignore = "needs REAM_PROSE, a file"]
    fn looks_at_a_file() {
        let path = std::env::var("REAM_PROSE").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let language = if path.ends_with(".tex") {
            "latex"
        } else {
            "typst"
        };
        let start = std::time::Instant::now();
        let found = Grammar::for_language("en").unwrap().check(&text, language);
        println!("{} in {:?}", found.len(), start.elapsed());
        for advice in found {
            let Range { start, end } = advice.range;
            let from = text[..start]
                .char_indices()
                .rev()
                .nth(30)
                .map_or(0, |it| it.0);
            let to = text[end..]
                .char_indices()
                .nth(30)
                .map_or(text.len(), |it| end + it.0);
            let (before, code, after) = (&text[from..start], &text[start..end], &text[end..to]);
            println!(
                "{before}[{code}]{after} | {} | {:?}",
                advice.message, advice.better
            );
        }
    }
}
