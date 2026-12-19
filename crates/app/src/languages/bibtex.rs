//! Finds what to colour in a bibliography. The only published Tree-sitter
//! grammar for BibTeX is abandoned, and the format is small.

use std::ops::Range;

/// Ranges in order, with the name of their style in the colour theme.
pub fn highlight(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(entry) = text[at..].find('@').map(|it| at + it) {
        // BibTeX ignores everything between entries.
        push(text, at..entry, "comment", &mut found);
        let kind = entry + 1..end_of_word(text, entry + 1);
        found.push((entry..kind.end, "keyword"));
        let open = skip_space(text, kind.end);
        at = open;
        let close = match text[open..].chars().next() {
            Some('{') => '}',
            Some('(') => ')',
            _ => continue,
        };
        let kind = text[kind].to_ascii_lowercase();
        at = open + 1;
        if kind == "comment" {
            let end = end_of_braces(text, open);
            push(text, open..end, "comment", &mut found);
            at = end;
            continue;
        }
        if !matches!(kind.as_str(), "string" | "preamble") {
            let key = at..text[at..]
                .find([',', '\n', close])
                .map_or(text.len(), |it| at + it);
            push(text, key.clone(), "label", &mut found);
            at = key.end;
        }
        at = fields(text, at, close, &mut found);
    }
    push(text, at..text.len(), "comment", &mut found);
    found
}

/// Reads up to and including the end of an entry.
fn fields(
    text: &str,
    mut at: usize,
    close: char,
    found: &mut Vec<(Range<usize>, &'static str)>,
) -> usize {
    while let Some(char) = text[at..].chars().next() {
        let end = match char {
            // An entry that is not finished must not swallow the next one.
            '@' => return at,
            _ if char == close => return at + 1,
            '{' => end_of_braces(text, at),
            '"' => end_of_quotes(text, at),
            _ => end_of_word(text, at).max(at + char.len_utf8()),
        };
        let word = &text[at..end];
        let is_name = text[skip_space(text, end)..].starts_with('=');
        match char {
            '{' | '"' => found.push((at..end, "string")),
            '0'..='9' if word.bytes().all(|it| it.is_ascii_digit()) => {
                found.push((at..end, "number"));
            }
            _ if is_word(char) && is_name => found.push((at..end, "property")),
            _ if is_word(char) => found.push((at..end, "constant")),
            _ => {}
        }
        at = end;
    }
    at
}

fn push(
    text: &str,
    range: Range<usize>,
    style: &'static str,
    found: &mut Vec<(Range<usize>, &'static str)>,
) {
    if !text[range.clone()].trim().is_empty() {
        found.push((range, style));
    }
}

fn is_word(char: char) -> bool {
    char.is_alphanumeric() || matches!(char, '_' | '-' | ':' | '.' | '+' | '/')
}

fn end_of_word(text: &str, start: usize) -> usize {
    text[start..]
        .find(|it| !is_word(it))
        .map_or(text.len(), |it| start + it)
}

fn skip_space(text: &str, start: usize) -> usize {
    text.len() - text[start..].trim_start().len()
}

/// The end of a value that starts with a brace, or of the text.
fn end_of_braces(text: &str, start: usize) -> usize {
    let mut depth = 0;
    for (at, byte) in text[start..].bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return start + at + 1;
        }
    }
    text.len()
}

/// Quotes inside braces do not end a quoted value.
fn end_of_quotes(text: &str, start: usize) -> usize {
    let mut depth = 0;
    for (at, byte) in text[start + 1..].bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b'"' if depth <= 0 => return start + at + 2,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(text: &str) -> Vec<(&str, &'static str)> {
        highlight(text)
            .into_iter()
            .map(|(range, style)| (&text[range], style))
            .collect()
    }

    #[test]
    fn colours_an_entry() {
        let text = "note é\n@Book{knuth:84,\n title = \"The {\\\"a} Book\" # pub,\n year=1984, note = {a {b}}\n}\n";
        assert_eq!(
            styles(text),
            [
                ("note é\n", "comment"),
                ("@Book", "keyword"),
                ("knuth:84", "label"),
                ("title", "property"),
                ("\"The {\\\"a} Book\"", "string"),
                ("pub", "constant"),
                ("year", "property"),
                ("1984", "number"),
                ("note", "property"),
                ("{a {b}}", "string"),
            ]
        );
    }

    #[test]
    fn colours_special_entries() {
        assert_eq!(
            styles("@string(pub = {P}) @comment{a @b{c}} x"),
            [
                ("@string", "keyword"),
                ("pub", "property"),
                ("{P}", "string"),
                ("@comment", "keyword"),
                ("{a @b{c}}", "comment"),
                (" x", "comment"),
            ]
        );
    }

    /// People type, so most texts are unfinished at some point.
    #[test]
    fn survives_every_unfinished_text() {
        let text = "@a{ké,\n t = \"x {\"} y\", u = {é}}\n@string{s = 1}@comment{é";
        for end in (0..=text.len()).filter(|it| text.is_char_boundary(*it)) {
            for start in (0..=end).filter(|it| text.is_char_boundary(*it)) {
                let mut last = 0;
                for (range, _) in highlight(&text[start..end]) {
                    assert!(last <= range.start && range.start < range.end);
                    last = range.end;
                }
            }
        }
        // The next entry keeps its colours.
        assert!(styles("@a{k, t = \n@b{l,").contains(&("@b", "keyword")));
    }
}
