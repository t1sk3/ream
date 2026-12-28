//! What the editor's shortcuts do to a text. Nothing here knows the editor.

use std::ops::Range;

use ream_language::lists::{Lists, Step};
use ream_project::TextEdit;

/// A selection and whether its caret is at the start.
pub type Selection = (Range<usize>, bool);

#[derive(Debug, Default, PartialEq)]
pub struct Change {
    /// In order, and all in terms of the text before.
    pub edits: Vec<TextEdit>,
    /// In the text after. The first one is the active one.
    pub selections: Vec<Selection>,
}

fn caret(at: usize) -> Selection {
    (at..at, false)
}

/// The line around an offset, without its end.
pub fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |it| it + 1);
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |it| offset + it);
    start..end
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The lines that a selection touches. One that ends at the start of a line
/// does not touch that line.
fn lines_of(text: &str, selection: &Range<usize>) -> Range<usize> {
    let mut end = selection.end;
    if !selection.is_empty() && text[..end].ends_with('\n') {
        end -= 1;
    }
    line_at(text, selection.start).start..line_at(text, end.max(selection.start)).end
}

/// Where an offset ends up. Text inserted right there goes before it.
fn moved(edits: &[TextEdit], offset: usize) -> usize {
    let mut result = offset;
    for edit in edits.iter().filter(|it| it.range.start <= offset) {
        if edit.range.end <= offset {
            result = result + edit.new_text.len() - edit.range.len();
        } else {
            result -= offset - edit.range.start;
        }
    }
    result
}

fn keeping(edits: Vec<TextEdit>, selections: &[Selection]) -> Change {
    let selections = selections.iter().map(|(range, reversed)| {
        let range = moved(&edits, range.start)..moved(&edits, range.end);
        (range, *reversed)
    });
    Change {
        selections: selections.collect(),
        edits,
    }
}

/// Makes the selected lines comments, or text again if they all are comments.
pub fn toggle_comment(text: &str, selections: &[Selection], sign: &str) -> Change {
    let mut lines: Vec<Range<usize>> = Vec::new();
    for (selection, _) in selections {
        let block = lines_of(text, selection);
        let mut start = block.start;
        for line in text[block].split('\n') {
            lines.push(start..start + line.len());
            start += line.len() + 1;
        }
    }
    lines.sort_by_key(|it| it.start);
    lines.dedup();
    let is_blank = |line: &Range<usize>| text[line.clone()].trim().is_empty();
    if !lines.iter().all(is_blank) {
        lines.retain(|it| !is_blank(it));
    }
    let indents = || lines.iter().map(|it| indent_of(&text[it.clone()]));
    let is_comment = |line: &Range<usize>| text[line.clone()].trim_start().starts_with(sign);
    let edits = if lines.iter().all(is_comment) {
        let remove = lines.iter().zip(indents()).map(|(line, indent)| {
            let start = line.start + indent;
            let mut end = start + sign.len();
            end += usize::from(text[end..].starts_with(' '));
            TextEdit::new(start..end, "")
        });
        remove.collect()
    } else {
        let column = indents().min().unwrap_or(0);
        let insert = lines.iter().map(|line| {
            let at = line.start + column;
            TextEdit::new(at..at, format!("{sign} "))
        });
        insert.collect()
    };
    keeping(edits, selections)
}

/// Swaps the selected lines with the one above or below.
pub fn move_lines(text: &str, selection: &Selection, down: bool) -> Option<Change> {
    let block = lines_of(text, &selection.0);
    let edits = if down {
        let next = line_at(text, Some(block.end + 1).filter(|it| *it <= text.len())?);
        vec![
            TextEdit::new(
                block.start..block.start,
                format!("{}\n", &text[next.clone()]),
            ),
            TextEdit::new(block.end..next.end, ""),
        ]
    } else {
        let last = line_at(text, block.start.checked_sub(1)?);
        vec![
            TextEdit::new(last.start..block.start, ""),
            TextEdit::new(block.end..block.end, format!("\n{}", &text[last])),
        ]
    };
    // Only the first edit is before the block, or removes what is.
    let (range, reversed) = selection;
    let by = |at: usize| moved(&edits[..1], at);
    let selections = vec![(by(range.start)..by(range.end), *reversed)];
    Some(Change { edits, selections })
}

/// Repeats the selected lines. The caret goes to the copy in that direction.
pub fn duplicate_lines(text: &str, selection: &Selection, down: bool) -> Change {
    let block = lines_of(text, &selection.0);
    let copy = format!("\n{}", &text[block.clone()]);
    let by = if down { copy.len() } else { 0 };
    let (range, reversed) = selection;
    Change {
        edits: vec![TextEdit::new(block.end..block.end, copy)],
        selections: vec![(range.start + by..range.end + by, *reversed)],
    }
}

pub fn delete_lines(text: &str, selections: &[Selection]) -> Change {
    let mut blocks: Vec<_> = selections.iter().map(|it| lines_of(text, &it.0)).collect();
    blocks.sort_by_key(|it| it.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for block in blocks {
        // With the end of the line.
        let end = (block.end + 1).min(text.len());
        match merged.last_mut() {
            Some(last) if block.start <= last.end => last.end = last.end.max(end),
            _ => merged.push(block.start..end),
        }
    }
    if let Some(last) = merged.last_mut()
        && last.end == text.len()
        && !text[last.clone()].ends_with('\n')
    {
        // The last line has none, so the one before goes.
        last.start = last.start.saturating_sub(1);
    }
    let edits = merged.into_iter().map(|it| TextEdit::new(it, ""));
    let mut change = keeping(edits.collect(), selections);
    for (range, _) in &mut change.selections {
        range.end = range.start;
    }
    change
}

/// Extends every selection to whole lines, and by a line if it has that.
pub fn select_lines(text: &str, selections: &[Selection]) -> Vec<Selection> {
    let whole = |(selection, _): &Selection| {
        let start = line_at(text, selection.start).start;
        let end = line_at(text, selection.end).end;
        (start..(end + 1).min(text.len()), false)
    };
    selections.iter().map(whole).collect()
}

/// Starts a line below the one with the caret, with the same indentation.
pub fn line_below(text: &str, at: usize) -> Change {
    let line = line_at(text, at);
    let indent = indent_of(&text[line.clone()]);
    let new = format!("\n{}", &text[line.start..line.start + indent]);
    Change {
        selections: vec![caret(line.end + new.len())],
        edits: vec![TextEdit::new(line.end..line.end, new)],
    }
}

/// Puts text around the selections, or removes it if it is there.
pub fn wrap(text: &str, selections: &[Selection], before: &str, after: &str) -> Change {
    let mut order: Vec<_> = (0..selections.len()).collect();
    order.sort_by_key(|it| selections[*it].0.start);
    let mut edits: Vec<TextEdit> = Vec::new();
    let mut result = vec![caret(0); selections.len()];
    for index in order {
        let (range, reversed) = &selections[index];
        let (start, end) = (range.start, range.end);
        let is_inside = text[..start].ends_with(before) && text[end..].starts_with(after);
        let gone = edits.iter().map(|it| it.range.len()).sum::<usize>();
        let offset = edits.iter().map(|it| it.new_text.len()).sum::<usize>();
        let shift = |at: usize| at + offset - gone;
        let inner = text[range.clone()]
            .strip_prefix(before)
            .and_then(|it| it.strip_suffix(after));
        let (new, length) = if is_inside {
            edits.push(TextEdit::new(start - before.len()..start, ""));
            edits.push(TextEdit::new(end..end + after.len(), ""));
            (shift(start) - before.len(), range.len())
        } else if let Some(inner) = inner {
            edits.push(TextEdit::new(start..start + before.len(), ""));
            edits.push(TextEdit::new(end - after.len()..end, ""));
            (shift(start), inner.len())
        } else {
            edits.push(TextEdit::new(start..start, before));
            edits.push(TextEdit::new(end..end, after));
            (shift(start) + before.len(), range.len())
        };
        result[index] = (new..new + length, *reversed);
    }
    Change {
        edits,
        selections: result,
    }
}

fn is_word(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

/// Selects the word at the caret, and after that its next occurrence as well.
pub fn select_next(text: &str, selections: &[Selection]) -> Option<Vec<Selection>> {
    let (active, _) = selections.first()?;
    if active.is_empty() {
        let before = text[..active.start]
            .chars()
            .rev()
            .take_while(|it| is_word(*it));
        let start = active.start - before.map(char::len_utf8).sum::<usize>();
        let after = text[active.start..].chars().take_while(|it| is_word(*it));
        let end = active.start + after.map(char::len_utf8).sum::<usize>();
        let mut all = selections.to_vec();
        all[0] = (start..end, false);
        return (start < end).then_some(all);
    }
    let wanted = &text[active.clone()];
    let is_new = |at: &usize| {
        !selections
            .iter()
            .any(|(it, _)| it.start < at + wanted.len() && *at < it.end)
    };
    let places = || text.match_indices(wanted).map(|it| it.0).filter(is_new);
    let next = places()
        .find(|it| *it >= active.end)
        .or_else(|| places().next())?;
    let mut all = vec![(next..next + wanted.len(), false)];
    all.extend_from_slice(selections);
    Some(all)
}

/// After Enter behind `\begin{name}`: a line to type in, and `\end{name}`
/// unless it is there.
pub fn close_environment(text: &str, at: usize) -> Option<Change> {
    let line = line_at(text, at);
    let before = text[line.start..at].trim_end();
    if !text[at..line.end].trim().is_empty() || before.trim_start().starts_with('%') {
        return None;
    }
    let begin = before.rfind("\\begin{")?;
    let (name, arguments) = before[begin + 7..].split_once('}')?;
    let is_argument = arguments.is_empty()
        || (arguments.starts_with(['[', '{']) && arguments.ends_with([']', '}']));
    if name.is_empty() || !is_argument {
        return None;
    }
    let count = |what: &str| text.matches(&format!("\\{what}{{{name}}}")).count();
    if count("begin") <= count("end") {
        return None;
    }
    let indent = &before[..indent_of(before)];
    let item = match name.trim_end_matches('*') {
        "itemize" | "enumerate" => "\\item ",
        "description" => "\\item[",
        _ => "",
    };
    let body = format!("\n{indent}  {item}");
    let rest = if item.ends_with('[') { "]" } else { "" };
    Some(Change {
        selections: vec![caret(at + body.len())],
        edits: vec![TextEdit::new(
            at..at,
            format!("{body}{rest}\n{indent}\\end{{{name}}}"),
        )],
    })
}

/// Enter in a list: starts the next item, or ends the list. A selection is
/// replaced. `None` if no caret is in a list; next to one that is, the others
/// get their new line here as well.
pub fn go_on_with_lists(text: &str, selections: &[Selection], language: &str) -> Option<Change> {
    let mut order: Vec<_> = selections.iter().map(|it| it.0.clone()).collect();
    order.sort_by_key(|it| it.start);
    // What is selected goes first, so everything is about the text without it.
    let mut rest = String::with_capacity(text.len());
    let mut end = 0;
    for range in &order {
        rest += text.get(end..range.start)?;
        end = range.end;
    }
    rest += &text[end..];
    let caret_of = |range: &Range<usize>| {
        let before = order.iter().take_while(|it| it.start < range.start);
        range.start - before.map(Range::len).sum::<usize>()
    };
    let lists = Lists::read(&rest, language)?;
    let found: Vec<_> = selections
        .iter()
        .map(|(range, _)| (caret_of(range), lists.enter(caret_of(range))))
        .collect();
    if found.iter().all(|(_, step)| step.is_none()) {
        return None;
    }
    let steps = found.into_iter().map(|(at, step)| {
        step.unwrap_or_else(|| {
            let before = &rest[line_at(&rest, at).start..at];
            let new = format!("\n{}", &before[..indent_of(before)]);
            Step {
                caret: (at, new.len()),
                edits: vec![TextEdit::new(at..at, new)],
            }
        })
    });
    let steps: Vec<_> = steps.collect();
    let mut edits: Vec<_> = steps.iter().flat_map(|it| it.edits.clone()).collect();
    edits.sort_by_key(|it| (it.range.start, it.range.end));
    // Such as two carets in one empty item.
    if edits
        .windows(2)
        .any(|it| it[0].range.end > it[1].range.start || it[0].range == it[1].range)
    {
        return None;
    }
    let selections = steps.iter().map(|step| {
        let (at, more) = step.caret;
        let before = || edits.iter().filter(|it| it.range.start < at);
        let new: usize = before().map(|it| it.new_text.len()).sum();
        let old: usize = before().map(|it| it.range.len()).sum();
        caret(at + new - old + more)
    });
    let selections = selections.collect();
    // Back to the text as it is, with what was selected inside of the edits.
    let place = |at: usize, is_end: bool| {
        let mut place = at;
        for range in &order {
            if range.start < place || is_end && range.start == place {
                place += range.len();
            }
        }
        place
    };
    for edit in &mut edits {
        edit.range = place(edit.range.start, false)..place(edit.range.end, true);
    }
    Some(Change { edits, selections })
}

#[cfg(test)]
mod tests {
    use ream_project::apply_edits;

    use super::*;

    /// `⟦` and `⟧` stand for a selection, `|` for a caret.
    fn read(marked: &str) -> (String, Vec<Selection>) {
        let (mut text, mut selections, mut start) = (String::new(), Vec::new(), 0);
        for char in marked.chars() {
            match char {
                '|' => selections.push(caret(text.len())),
                '⟦' => start = text.len(),
                '⟧' => selections.push((start..text.len(), false)),
                _ => text.push(char),
            }
        }
        (text, selections)
    }

    fn check(before: &str, after: &str, act: impl Fn(&str, &[Selection]) -> Option<Change>) {
        let (mut text, selections) = read(before);
        let change = act(&text, &selections).expect(before);
        for edit in change.edits.iter().rev() {
            apply_edits(&mut text, std::slice::from_ref(edit)).unwrap();
        }
        assert_eq!((text, change.selections), read(after), "{before}");
    }

    #[test]
    fn comments_are_toggled() {
        let latex = |text: &str, it: &[Selection]| Some(toggle_comment(text, it, "%"));
        check("a|b", "% a|b", latex);
        check("% a|b", "a|b", latex);
        check("%ab|", "ab|", latex);
        check("|", "% |", latex);
        check("  ⟦one\n\n    two\n⟧x", "  % ⟦one\n\n  %   two\n⟧x", latex);
        check("  % ⟦one\n\n  %   two\n⟧x", "  ⟦one\n\n    two\n⟧x", latex);
        // One that is a comment already gets a second sign, to come back later.
        check("⟦a\n% b⟧", "% ⟦a\n% % b⟧", latex);
        check("a|\nb\nc|", "% a|\nb\n% c|", latex);
        let typst = |text: &str, it: &[Selection]| Some(toggle_comment(text, it, "//"));
        check("é|", "// é|", typst);
    }

    #[test]
    fn lines_move_and_multiply() {
        let shift = |down| move |text: &str, it: &[Selection]| move_lines(text, &it[0], down);
        check("a\n⟦b\nc⟧\nd", "a\nd\n⟦b\nc⟧", shift(true));
        check("a\n⟦b\nc⟧\nd", "⟦b\nc⟧\na\nd", shift(false));
        check("|a\n", "\n|a", shift(true));
        let (text, selections) = read("a|\nb");
        assert!(move_lines(&text, &selections[0], false).is_none());
        let (text, selections) = read("a\nb|");
        assert!(move_lines(&text, &selections[0], true).is_none());

        let copy =
            |down| move |text: &str, it: &[Selection]| Some(duplicate_lines(text, &it[0], down));
        check("a|b\nc", "ab\na|b\nc", copy(true));
        check("a|b\nc", "a|b\nab\nc", copy(false));

        let delete = |text: &str, it: &[Selection]| Some(delete_lines(text, it));
        check("a\nb|b\nc", "a\n|c", delete);
        check("a\nb|b", "a|", delete);
        check("a|", "|", delete);
        check("⟦a\nb⟧\nc", "|c", delete);

        let below = |text: &str, it: &[Selection]| Some(line_below(text, it[0].0.end));
        check("  a|b\nc", "  ab\n  |\nc", below);
    }

    #[test]
    fn text_is_wrapped_and_unwrapped() {
        let bold = |text: &str, it: &[Selection]| Some(wrap(text, it, "\\textbf{", "}"));
        check("a ⟦b⟧ c", "a \\textbf{⟦b⟧} c", bold);
        check("a \\textbf{⟦b⟧} c", "a ⟦b⟧ c", bold);
        check("a ⟦\\textbf{b}⟧ c", "a ⟦b⟧ c", bold);
        check("|", "\\textbf{|}", bold);
        check("⟦a⟧ ⟦b⟧", "\\textbf{⟦a⟧} \\textbf{⟦b⟧}", bold);
    }

    #[test]
    fn occurrences_are_added() {
        let (text, selections) = read("on|e two one one");
        let first = select_next(&text, &selections).unwrap();
        assert_eq!(first, [(0..3, false)]);
        let second = select_next(&text, &first).unwrap();
        assert_eq!(second, [(8..11, false), (0..3, false)]);
        let third = select_next(&text, &second).unwrap();
        assert_eq!(third.len(), 3);
        assert!(select_next(&text, &third).is_none());
        assert!(select_next(" ", &[caret(0)]).is_none());
        assert_eq!(select_lines("a\nb\nc", &[caret(2)]), [(2..4, false)]);
        assert_eq!(select_lines("a\nb\nc", &[(2..4, false)]), [(2..5, false)]);
    }

    #[test]
    fn lists_go_on() {
        let typst = |text: &str, it: &[Selection]| go_on_with_lists(text, it, "typst");
        check("- é|", "- é\n- |", typst);
        check("- a⟦b⟧ c", "- a\n- |c", typst);
        check("- a⟦b\n- c⟧d\n- e", "- a\n- |d\n- e", typst);
        check("- a\n- ⟦b⟧", "- a\n|", typst);
        check("⟦x⟧- a|", "\n|- a\n- |", typst);
        // Several carets, also outside of the list.
        check(
            "- a|\n- ⟦bc⟧d\n\nx\n  e|",
            "- a\n- |\n- \n- |d\n\nx\n  e\n  |",
            typst,
        );
        check("- a\n- |\n\nb\n\n+ c|", "- a\n|\n\nb\n\n+ c\n+ |", typst);
        let latex = |text: &str, it: &[Selection]| go_on_with_lists(text, it, "latex");
        check(
            "\\begin{itemize}\n\\item a\n\\item ⟦b⟧\n\\end{itemize}\n\nc|",
            "\\begin{itemize}\n\\item a\n\\end{itemize}\n|\n\nc\n|",
            latex,
        );
        for (text, language) in [("a|", "typst"), ("- a|", "text"), ("- a\n- | | ", "typst")] {
            let (text, selections) = read(text);
            assert_eq!(go_on_with_lists(&text, &selections, language), None);
        }
    }

    #[test]
    fn environments_are_closed() {
        let close = |text: &str, it: &[Selection]| close_environment(text, it[0].0.end);
        check(
            "  \\begin{table}[ht]|\nx",
            "  \\begin{table}[ht]\n    |\n  \\end{table}\nx",
            close,
        );
        check(
            "\\begin{itemize}|",
            "\\begin{itemize}\n  \\item |\n\\end{itemize}",
            close,
        );
        for text in [
            "\\begin{a}|\n\\end{a}",
            "\\begin{a}| b",
            "% \\begin{a}|",
            "\\begin{a}\\label|",
            "text|",
        ] {
            let (text, selections) = read(text);
            assert_eq!(
                close_environment(&text, selections[0].0.end),
                None,
                "{text}"
            );
        }
    }
}
