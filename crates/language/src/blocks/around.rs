//! Where the code of a block goes: on lines of its own, and around the text
//! that is selected.

use std::ops::Range;

use ream_project::TextEdit;

use crate::{
    Snippet,
    place::{Place, place_at},
    short_codes::is_in_preamble,
};

/// The code of a block at its place in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// In order, and all in terms of the text before. Selected text is not a
    /// part of them, so carets and comments of others stay in it.
    pub edits: Vec<TextEdit>,
    /// What stands there afterwards, from the start of the first edit to the
    /// end of the last one.
    pub snippet: Snippet,
}

/// Puts `code`, the source of a [`Snippet`] that ends with `$0`, at a caret or
/// around a selection. A caret in a formula or in code gets it below its line.
/// `None` if a block makes no sense there.
pub fn place(text: &str, selection: Range<usize>, language: &str, code: &str) -> Option<Placed> {
    let fits = |at: usize| {
        place_at(text, at, language) == Place::Text && !is_in_preamble(text, at, language)
    };
    let selected = &text[selection.clone()];
    let words = selected.trim();
    let mut inner = selection;
    if words.is_empty() {
        if inner.is_empty() && !fits(inner.start) {
            let end = line_end(text, inner.start);
            inner = end..end;
        }
    } else {
        // Line breaks and spaces at its ends stay outside.
        inner.start += selected.len() - selected.trim_start().len();
        inner.end = inner.start + words.len();
    }
    if !fits(inner.start) || !fits(inner.end) {
        return None;
    }
    let line = line_start(text, inner.start);
    let before = &text[line..inner.start];
    let indent = &before[..space(before)];
    let after = &text[inner.end..line_end(text, inner.end)];
    let mut outer = inner.clone();
    let (mut lead, mut trail) = (String::new(), String::new());
    if !before.trim().is_empty() {
        lead = format!("\n{indent}");
        outer.start = line + before.trim_end().len();
    }
    if !after.trim().is_empty() {
        trail = format!("\n{indent}");
        outer.end += space(after);
    }

    let snippet = Snippet::parse_indented(code, indent);
    let body = snippet.stops.last().and_then(|it| it.first());
    let body = body.map_or(snippet.text.len(), |it| it.start);
    let (head, tail) = snippet.text.split_at(body);
    let (head, tail) = (format!("{lead}{head}"), format!("{tail}{trail}"));

    let (mut edits, mut inside) = (Vec::new(), String::new());
    if words.is_empty() {
        edits.push(TextEdit::new(outer, format!("{head}{tail}")));
    } else {
        let deeper = match head.rsplit_once('\n') {
            Some((_, last)) => &last[..space(last)],
            None => indent,
        };
        let lines = indent_lines(text, &inner, language, indent, deeper);
        let mut at = inner.start;
        for edit in &lines {
            inside += &text[at..edit.range.start];
            inside += &edit.new_text;
            at = edit.range.end;
        }
        inside += &text[at..inner.end];
        edits.push(TextEdit::new(outer.start..inner.start, head.as_str()));
        edits.extend(lines);
        edits.push(TextEdit::new(inner.end..outer.end, tail.as_str()));
    }
    let caret = head.len() + inside.len();
    let titles = snippet.stops.len().saturating_sub(1);
    let moved = |it: &Range<usize>| it.start + lead.len()..it.end + lead.len();
    let titles = snippet.stops[..titles].iter();
    let mut stops: Vec<Vec<_>> = titles.map(|it| it.iter().map(moved).collect()).collect();
    stops.push(std::iter::once(caret..caret).collect());
    Some(Placed {
        edits,
        snippet: Snippet {
            text: format!("{head}{inside}{tail}"),
            stops,
            edits: Vec::new(),
        },
    })
}

/// Moves the lines of a selection after its first one from `old` to `new`.
/// Those that start in text which is shown as it is, such as `verbatim`, stay.
fn indent_lines(
    text: &str,
    inner: &Range<usize>,
    language: &str,
    old: &str,
    new: &str,
) -> Vec<TextEdit> {
    let selected = &text[inner.clone()];
    // Looking at each line takes time, and most selections have no such text.
    let signs: &[&str] = match language {
        "typst" => &["`", "\"", "/*"],
        _ => &["\\begin{"],
    };
    let may_be_literal = signs.iter().any(|it| selected.contains(it));
    let breaks = selected.match_indices('\n');
    let starts = breaks.map(|(at, _)| inner.start + at + 1);
    let change = |start: usize| {
        let line = &text[start..line_end(text, start).min(inner.end)];
        let is_inside = |at: usize| place_at(text, at, language) == Place::Literal;
        // Space before `\end{verbatim}` would be shown as well.
        let ends = line.trim_start().starts_with("\\end{");
        let is_literal = || may_be_literal && (is_inside(start) || ends && is_inside(start - 1));
        if line.trim().is_empty() || is_literal() {
            return None;
        }
        let have = &line[..space(line)];
        let more = have.strip_prefix(old).unwrap_or_default();
        let wanted = format!("{new}{more}");
        (wanted != have).then(|| TextEdit::new(start..start + have.len(), wanted))
    };
    starts.filter_map(change).collect()
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |it| it + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |it| at + it)
}

/// How much space a line starts with.
fn space(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` is the caret, or both ends of the selection. Gives the text after,
    /// with the places to fill in.
    fn put(code: &str, language: &str, marked: &str) -> Option<String> {
        let start = marked.find('|').unwrap();
        let end = marked.rfind('|').unwrap();
        let text = marked.replace('|', "");
        let selection = start..if end > start { end - 1 } else { end };
        let placed = place(&text, selection, language, code)?;
        let mut new = text.clone();
        for edit in placed.edits.iter().rev() {
            new.replace_range(edit.range.clone(), &edit.new_text);
        }
        let from = placed.edits[0].range.start;
        let to = from + placed.snippet.text.len();
        assert_eq!(new[from..to], placed.snippet.text, "{marked}");
        for stop in placed.snippet.stops.iter().rev() {
            new.insert(from + stop[0].start, '|');
        }
        Some(new)
    }

    const TYPST: &str = "#example[\n  $0\n]";
    const TITLE: &str = "\\begin{theorem}[$1]\n  $0\n\\end{theorem}";

    #[test]
    fn blocks_get_lines_of_their_own() {
        for (marked, wanted) in [
            ("|", "#example[\n  |\n]"),
            ("é|", "é\n#example[\n  |\n]"),
            ("one | two", "one\n#example[\n  |\n]\ntwo"),
            ("  |\nb", "  #example[\n    |\n  ]\nb"),
            ("  a| b", "  a\n  #example[\n    |\n  ]\n  b"),
            // Below the line.
            ("a $x| + 1$ b\nc", "a $x + 1$ b\n#example[\n  |\n]\nc"),
            ("#f(a|)", "#f(a)\n#example[\n  |\n]"),
        ] {
            assert_eq!(put(TYPST, "typst", marked).as_deref(), Some(wanted));
        }
        assert_eq!(
            put("*Example.* $0", "typst", "a|").unwrap(),
            "a\n*Example.* |"
        );
        for marked in [
            "$ a|\n b $",
            "#{\n  a|\n}",
            "// a|",
            "```\na|\n```",
            "|a $b| c$",
            "$a |b$ c|",
        ] {
            assert_eq!(put(TYPST, "typst", marked), None, "{marked}");
        }
        for marked in [
            "\\documentclass{article}\n|\n\\begin{document}\n\\end{document}",
            "\\begin{align}\n  a|\n\\end{align}",
            "\\begin{verbatim}\na|\n\\end{verbatim}",
        ] {
            assert_eq!(put(TITLE, "latex", marked), None, "{marked}");
        }
    }

    #[test]
    fn blocks_go_around_a_selection() {
        for (marked, wanted) in [
            ("|a|", "#example[\n  a|\n]"),
            ("one |two| three", "one\n#example[\n  two|\n]\nthree"),
            ("|a\nb\n|c", "#example[\n  a\n  b|\n]\nc"),
            // What was indented more still is.
            (
                "|  - a\n    - b\n\n  c|",
                "  #example[\n    - a\n      - b\n\n    c|\n  ]",
            ),
            ("|a $x$|", "#example[\n  a $x$|\n]"),
            // Signs of snippets are only text here.
            ("|\\$1 } \\ a|", "#example[\n  \\$1 } \\ a|\n]"),
            (
                "|a\n```\nb\n```\nc|",
                "#example[\n  a\n  ```\nb\n```\n  c|\n]",
            ),
            ("a |  | b", "a\n#example[\n  |\n]\nb"),
        ] {
            assert_eq!(put(TYPST, "typst", marked).as_deref(), Some(wanted));
        }
        let marked = "|a\n\\begin{verbatim}\nb\n\\end{verbatim}|";
        assert_eq!(
            put(TITLE, "latex", marked).unwrap(),
            "\\begin{theorem}[|]\n  a\n  \\begin{verbatim}\nb\n\\end{verbatim}|\n\\end{theorem}"
        );
        assert_eq!(
            put("\\textbf{Example.} $0", "latex", "|a\nb|").unwrap(),
            "\\textbf{Example.} a\nb|"
        );
    }
}
