//! Positions and text in the forms that servers and the editor use.

use lsp_types::Position;

/// Servers count columns in UTF-16 units.
pub fn to_server(text: &str, offset: usize) -> Position {
    let before = &text[..text.floor_char_boundary(offset)];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    Position::new(
        before.matches('\n').count() as u32,
        before[line_start..].encode_utf16().count() as u32,
    )
}

/// The byte offset of a server's position. Places outside the text move to its
/// nearest end, because servers may answer about an older version.
pub fn from_server(text: &str, position: Position) -> usize {
    let mut start = 0;
    for _ in 0..position.line {
        match text[start..].find('\n') {
            Some(end) => start += end + 1,
            None => return text.len(),
        }
    }
    let mut units = 0;
    for (at, char) in text[start..].char_indices() {
        if units >= position.character || char == '\n' {
            return start + at;
        }
        units += char.len_utf16() as u32;
    }
    text.len()
}

/// The editor counts columns in characters.
pub fn to_editor(text: &str, offset: usize) -> Position {
    let before = &text[..text.floor_char_boundary(offset)];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    Position::new(
        before.matches('\n').count() as u32,
        before[line_start..].chars().count() as u32,
    )
}

/// Plain text of a snippet: `frac{${1:a}}$0` becomes `frac{a}`.
pub fn without_placeholders(snippet: &str) -> String {
    let mut plain = String::new();
    let mut open = 0; // placeholders whose closing brace is still to come
    let mut rest = snippet;
    while let Some(char) = rest.chars().next() {
        rest = &rest[char.len_utf8()..];
        match char {
            '\\' => {
                let escaped = rest.chars().next();
                match escaped {
                    Some(next @ ('$' | '}' | '\\')) => {
                        plain.push(next);
                        rest = &rest[1..];
                    }
                    _ => plain.push('\\'),
                }
            }
            '$' => {
                let braced = rest.strip_prefix('{');
                let inner = braced.unwrap_or(rest);
                let name = inner
                    .find(|it: char| !it.is_ascii_alphanumeric() && it != '_')
                    .unwrap_or(inner.len());
                if name == 0 {
                    plain.push('$');
                    continue;
                }
                rest = &inner[name..];
                if braced.is_none() {
                    continue;
                }
                if let Some(default) = rest.strip_prefix(':') {
                    rest = default;
                    open += 1;
                } else if let Some(choices) = rest.strip_prefix('|') {
                    let end = choices.find("|}").unwrap_or(choices.len());
                    plain.push_str(choices[..end].split(',').next().unwrap_or_default());
                    rest = choices[end..].strip_prefix("|}").unwrap_or_default();
                } else {
                    rest = rest.strip_prefix('}').unwrap_or(rest);
                }
            }
            '}' if open > 0 => open -= 1,
            _ => plain.push(char),
        }
    }
    plain
}

/// How well a candidate fits what was typed; lower is better. `None` if the
/// typed letters do not appear in order.
pub fn rank(typed: &str, candidate: &str) -> Option<u8> {
    // Servers differ in whether `\`, `#` and `@` belong to the name.
    let name = |text: &str| {
        text.trim_start_matches(|it: char| !it.is_alphanumeric())
            .to_lowercase()
    };
    let (typed, candidate) = (name(typed), name(candidate));
    if candidate.starts_with(&typed) {
        return Some(0);
    }
    if candidate.contains(&typed) {
        return Some(1);
    }
    let mut letters = candidate.chars();
    typed
        .chars()
        .all(|wanted| letters.any(|it| it == wanted))
        .then_some(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_columns_after_wide_characters() {
        let text = "é\n😀x\n";
        let x = text.find('x').unwrap();
        assert_eq!(to_server(text, x), Position::new(1, 2));
        assert_eq!(to_editor(text, x), Position::new(1, 1));
        assert_eq!(from_server(text, Position::new(1, 2)), x);
        assert_eq!(from_server(text, Position::new(0, 99)), 2);
        assert_eq!(from_server(text, Position::new(9, 0)), text.len());
    }

    #[test]
    fn strips_placeholders() {
        for (snippet, plain) in [
            ("frac{${1:a}}{$2}$0", "frac{a}{}"),
            ("${1:outer ${2:inner}} end", "outer inner end"),
            ("${1|left,right|}!", "left!"),
            ("cost \\$5 and $ \\}", "cost $5 and $ }"),
            ("\\\\begin{${1}}", "\\begin{}"),
        ] {
            assert_eq!(without_placeholders(snippet), plain, "{snippet}");
        }
    }

    #[test]
    fn ranks_candidates() {
        assert_eq!(rank("\\sec", "section"), Some(0));
        assert_eq!(rank("Sec", "subsection"), Some(1));
        assert_eq!(rank("sct", "section"), Some(2));
        assert_eq!(rank("xyz", "section"), None);
        assert_eq!(rank("", "section"), Some(0));
    }
}
