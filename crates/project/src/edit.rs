use std::{fmt, ops::Range};

/// Replaces a byte range of a UTF-8 document.
///
/// Every change to a document is expressed this way, whether it was typed,
/// made by an agent or received from a collaborator. In a list, each edit's
/// range refers to the text as left by the edits before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub new_text: String,
}

impl TextEdit {
    pub fn new(range: Range<usize>, new_text: impl Into<String>) -> Self {
        Self {
            range,
            new_text: new_text.into(),
        }
    }

    /// Leaves out text at both ends that the edit replaces with itself.
    /// `replaced` is the text currently in [`Self::range`].
    ///
    /// Editors may report a small change as a replacement of the whole
    /// document, which would discard what others are doing inside it.
    pub fn trimmed(mut self, replaced: &str) -> Self {
        debug_assert_eq!(self.range.len(), replaced.len());
        let same = |(a, b): &(char, char)| a == b;
        let prefix: usize = replaced
            .chars()
            .zip(self.new_text.chars())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let suffix: usize = replaced[prefix..]
            .chars()
            .rev()
            .zip(self.new_text[prefix..].chars().rev())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        self.range = self.range.start + prefix..self.range.end - suffix;
        self.new_text.truncate(self.new_text.len() - suffix);
        self.new_text.drain(..prefix);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.range.is_empty() && self.new_text.is_empty()
    }

    /// Where a caret at `offset` belongs once this edit has been applied.
    /// Text inserted exactly at the caret ends up behind it.
    pub fn map_offset(&self, offset: usize) -> usize {
        if offset <= self.range.start {
            offset
        } else if offset >= self.range.end {
            offset - self.range.len() + self.new_text.len()
        } else {
            self.range.start
        }
    }
}

/// The range is out of bounds, reversed, or splits a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditError {
    pub range: Range<usize>,
    pub text_len: usize,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid edit range {:?} for a text of {} bytes",
            self.range, self.text_len
        )
    }
}

impl std::error::Error for EditError {}

/// Applies `edits` in order. On error, `text` keeps the edits that succeeded.
pub fn apply_edits(text: &mut String, edits: &[TextEdit]) -> Result<(), EditError> {
    for edit in edits {
        if text.get(edit.range.clone()).is_none() {
            return Err(EditError {
                range: edit.range.clone(),
                text_len: text.len(),
            });
        }
        text.replace_range(edit.range.clone(), &edit.new_text);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_edits_see_earlier_ones() {
        let mut text = "héllo".to_string();
        apply_edits(
            &mut text,
            &[TextEdit::new(0..1, "J"), TextEdit::new(6..6, "!")],
        )
        .unwrap();
        assert_eq!(text, "Jéllo!");
    }

    #[test]
    fn trims_unchanged_text() {
        let trim = |old: &str, new: &str| TextEdit::new(3..3 + old.len(), new).trimmed(old);
        assert_eq!(trim("één twee", "één, twee"), TextEdit::new(8..8, ","));
        // The two characters share their first byte.
        assert_eq!(trim("aéb", "aèb"), TextEdit::new(4..6, "è"));
        assert_eq!(trim("aa", "a"), TextEdit::new(4..5, ""));
        assert!(trim("same", "same").is_empty());
    }

    #[test]
    fn carets_follow_the_text_around_them() {
        let edit = TextEdit::new(2..4, "xyz");
        let mapped = [0, 2, 3, 4, 6].map(|offset| edit.map_offset(offset));
        assert_eq!(mapped, [0, 2, 2, 5, 7]);
    }

    #[test]
    fn rejects_bad_ranges() {
        for range in [2..3, 0..9] {
            let mut text = "héllo".to_string();
            assert!(apply_edits(&mut text, &[TextEdit::new(range, "")]).is_err());
            assert_eq!(text, "héllo");
        }
    }
}
