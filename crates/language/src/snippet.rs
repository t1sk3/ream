//! Suggestions with places to fill in, as language servers write them:
//! `frac{${1:a}}{$2}$0`.

use std::{collections::BTreeMap, ops::Range};

use lsp_types::CompletionItem;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub text: String,
    /// The places to visit, in order and in bytes of the text. One that is
    /// written several times has several ranges, to be filled in together.
    pub stops: Vec<Vec<Range<usize>>>,
    /// Changes elsewhere that come along, such as an import at the top: in
    /// bytes of the text before the suggestion went in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<(Range<usize>, String)>,
}

impl Snippet {
    pub fn parse(source: &str) -> Self {
        let mut text = String::new();
        let mut places: BTreeMap<u32, Vec<Range<usize>>> = BTreeMap::new();
        // Those whose closing brace is still to come.
        let mut open: Vec<(Option<u32>, usize)> = Vec::new();
        let mut rest = source;
        while let Some(char) = rest.chars().next() {
            rest = &rest[char.len_utf8()..];
            match char {
                '\\' => match rest.chars().next() {
                    Some(next @ ('$' | '}' | '\\')) => {
                        text.push(next);
                        rest = &rest[1..];
                    }
                    _ => text.push('\\'),
                },
                '$' => {
                    let braced = rest.strip_prefix('{');
                    let inner = braced.unwrap_or(rest);
                    let end = inner
                        .find(|it: char| !it.is_ascii_alphanumeric() && it != '_')
                        .unwrap_or(inner.len());
                    if end == 0 {
                        text.push('$');
                        continue;
                    }
                    // Others are variables such as the name of the file.
                    let number = inner[..end].parse::<u32>().ok();
                    let start = text.len();
                    rest = &inner[end..];
                    if braced.is_some() {
                        if let Some(default) = rest.strip_prefix(':') {
                            rest = default;
                            open.push((number, start));
                            continue;
                        }
                        if let Some(choices) = rest.strip_prefix('|') {
                            let end = choices.find("|}").unwrap_or(choices.len());
                            text.push_str(choices[..end].split(',').next().unwrap_or_default());
                            rest = choices[end..].strip_prefix("|}").unwrap_or_default();
                        } else {
                            rest = rest.strip_prefix('}').unwrap_or(rest);
                        }
                    }
                    if let Some(number) = number {
                        let same = places.entry(number).or_default();
                        if text.len() == start
                            && let Some(first) = same.first().cloned()
                        {
                            let filled = text[first].to_string();
                            text.push_str(&filled);
                        }
                        same.push(start..text.len());
                    }
                }
                '}' if !open.is_empty() => {
                    if let Some((Some(number), start)) = open.pop() {
                        places.entry(number).or_default().push(start..text.len());
                    }
                }
                _ => text.push(char),
            }
        }
        let end = text.len()..text.len();
        let last = places.remove(&0).unwrap_or_else(|| vec![end.clone()]);
        let mut stops: Vec<_> = places.into_values().chain([last]).collect();
        if let [only] = &stops[..]
            && only[..] == [end]
        {
            // The caret goes there anyway.
            stops.clear();
        }
        Self {
            text,
            stops,
            edits: Vec::new(),
        }
    }

    /// For code that starts in a line which is indented like this.
    pub fn parse_indented(source: &str, indent: &str) -> Self {
        let source = source.replace("\r\n", "\n").replace('\t', "  ");
        Self::parse(&source.replace('\n', &format!("\n{indent}")))
    }

    /// Hides the places in a suggestion, which itself only has the text.
    pub(crate) fn attach(&self, item: &mut CompletionItem) {
        item.data = match (&self.stops[..], &self.edits[..]) {
            ([], []) => None,
            _ => serde_json::to_value(self).ok(),
        };
    }

    /// The places of a suggestion by this crate.
    pub fn of(item: &CompletionItem) -> Option<Self> {
        Self::deserialize(item.data.as_ref()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found() {
        for (source, text, stops) in [
            (
                "frac{${1:a}}{$2}$0",
                "frac{a}{}",
                vec![vec![5..6], vec![8..8], vec![9..9]],
            ),
            (
                "${1:outer ${2:inner}} end",
                "outer inner end",
                vec![vec![0..11], vec![6..11], vec![15..15]],
            ),
            ("${1|left,right|}!", "left!", vec![vec![0..4], vec![5..5]]),
            ("cost \\$5 and $ \\}", "cost $5 and $ }", vec![]),
            ("\\\\begin{${1}}", "\\begin{}", vec![vec![7..7], vec![8..8]]),
            (
                "{${1:ab}} $0 {$1}",
                "{ab}  {ab}",
                vec![vec![1..3, 7..9], vec![5..5]],
            ),
            ("a ${TM_NAME} b$0", "a  b", vec![]),
            ("é$1", "é", vec![vec![2..2], vec![2..2]]),
        ] {
            let snippet = Snippet::parse(source);
            assert_eq!(snippet.text, text, "{source}");
            assert_eq!(snippet.stops, stops, "{source}");
        }
        assert_eq!(Snippet::parse_indented("a\n\tb", " ").text, "a\n   b");
    }
}
