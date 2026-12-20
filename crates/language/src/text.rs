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
    fn ranks_candidates() {
        assert_eq!(rank("\\sec", "section"), Some(0));
        assert_eq!(rank("Sec", "subsection"), Some(1));
        assert_eq!(rank("sct", "section"), Some(2));
        assert_eq!(rank("xyz", "section"), None);
        assert_eq!(rank("", "section"), Some(0));
    }
}
