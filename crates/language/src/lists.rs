//! What Enter does in a list: it starts the next item, and ends the list if
//! the item is empty.

use std::ops::Range;

use ream_project::TextEdit;
use typst_syntax::{LinkedNode, Side, SyntaxKind, SyntaxNode};

use crate::{
    formulas::is_in_formula,
    latex::{Mark, Marked, marks},
    place::{self, Place},
};

/// What Enter does at one caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// In order, and all in terms of the text before. The caret is inside or at
    /// the edge of one of them.
    pub edits: Vec<TextEdit>,
    /// Where the caret goes: this far behind a place in the text before.
    /// Text put at that place itself is behind it.
    pub caret: (usize, usize),
}

/// A document, read once for all carets.
pub struct Lists<'a> {
    text: &'a str,
    read: Read<'a>,
}

enum Read<'a> {
    Typst(SyntaxNode),
    Latex(Vec<Marked<'a>>),
}

impl<'a> Lists<'a> {
    pub fn read(text: &'a str, language: &str) -> Option<Self> {
        let read = match language {
            "typst" => Read::Typst(typst_syntax::parse(text)),
            "latex" => Read::Latex(marks(text)),
            _ => return None,
        };
        Some(Self { text, read })
    }

    /// `None` if Enter is only a new line there.
    pub fn enter(&self, at: usize) -> Option<Step> {
        let text = self.text;
        // Before the marker, or on a line of its own inside of an item.
        if is_blank(&text[line_at(text, at).start..at]) {
            return None;
        }
        match &self.read {
            Read::Typst(root) => in_typst(text, root, at),
            Read::Latex(marks) => in_latex(text, marks, at),
        }
    }
}

fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |it| it + 1);
    let end = text[offset..].find('\n');
    start..end.map_or(text.len(), |it| offset + it)
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Behind the spaces at `at`, on the same line.
fn after_spaces(text: &str, at: usize) -> usize {
    text.len() - text[at..].trim_start_matches([' ', '\t']).len()
}

/// The space at the start of the line around `offset`.
fn indent_at(text: &str, offset: usize) -> &str {
    let line = &text[line_at(text, offset)];
    &line[..line.len() - line.trim_start().len()]
}

/// One edit, with the caret this far in its text.
fn single(range: Range<usize>, new: String, caret: usize) -> Step {
    Step {
        caret: (range.start, caret),
        edits: vec![TextEdit::new(range, new)],
    }
}

fn is_item(node: &LinkedNode) -> bool {
    use SyntaxKind::{EnumItem, ListItem, TermItem};
    matches!(node.kind(), ListItem | EnumItem | TermItem)
}

fn in_typst(text: &str, root: &SyntaxNode, at: usize) -> Option<Step> {
    if place::in_typst(root, at) != Place::Text {
        return None;
    }
    let line = line_at(text, at);
    // Spaces at the end are not a part of the item.
    let probe = line.start + text[line.start..at].trim_end().len();
    let mut node = LinkedNode::new(root).leaf_at(probe, Side::Before)?;
    while !is_item(&node) {
        use SyntaxKind::{Markup, SmartQuote, Space, Text};
        // Such as bold text, which would lose its end.
        let is_whole = !matches!(node.kind(), Markup | Text | Space | SmartQuote);
        if is_whole && place::is_around(&node, probe) {
            return None;
        }
        node = node.parent()?.clone();
    }
    let item = node;
    let marker = item.children().next()?.range();
    if at < marker.end {
        return None;
    }
    if is_blank(&text[marker.end..line.end]) {
        // What it says may be on the next lines.
        let is_empty = is_blank(&text[marker.end..item.range().end.max(marker.end)]);
        return is_empty.then(|| end_typst(text, &item, marker.start, line));
    }
    if item.kind() == SyntaxKind::TermItem {
        // Not in the term itself.
        let colon = item.children().find(|it| it.kind() == SyntaxKind::Colon)?;
        if at < colon.range().end {
            return None;
        }
    }
    let new = format!("\n{}", next_typst(text, &item)?);
    let caret = new.len();
    Some(single(at..after_spaces(text, at), new, caret))
}

/// The start of the item after this one.
fn next_typst(text: &str, item: &LinkedNode) -> Option<String> {
    let marker = item.children().next()?;
    let start = marker.range().start;
    // It may be behind something else, such as the marker of another list.
    let before = &text[line_at(text, start).start..start];
    let indent = before.chars().map(|it| if it == '\t' { it } else { ' ' });
    let indent: String = indent.collect();
    let sign = marker.leaf_text();
    let number = sign.strip_suffix('.').and_then(|it| it.parse::<u64>().ok());
    Some(match number.and_then(|it| it.checked_add(1)) {
        Some(next) => format!("{indent}{next}. "),
        None => format!("{indent}{sign} "),
    })
}

/// Takes an empty item away, or moves it to the list around its own.
fn end_typst(text: &str, item: &LinkedNode, start: usize, line: Range<usize>) -> Step {
    if !is_blank(&text[line.start..start]) {
        // What is before it, such as `- `, is an item already.
        return single(start..line.end, String::new(), 0);
    }
    let mut around = item.parent();
    while let Some(node) = around.filter(|it| it.kind() == SyntaxKind::Markup) {
        around = node.parent();
    }
    let outer = around.filter(|it| is_item(it));
    let new = outer
        .and_then(|it| next_typst(text, it))
        .unwrap_or_else(|| text[line.start..start].to_string());
    let caret = new.len();
    single(line, new, caret)
}

/// An environment that is open at the caret.
struct Environment<'a> {
    name: &'a str,
    begin: Range<usize>,
    /// How many `\item` it has so far, and where the last one is.
    items: usize,
    item: Range<usize>,
}

impl Environment<'_> {
    /// Any environment with items is a list, also one of a package.
    fn is_list(&self) -> bool {
        self.items > 0 && self.name != "document"
    }

    /// The next `\item`, and where in it the caret goes.
    fn next_item(&self, text: &str) -> (String, usize) {
        let has_label = || Marker::read(text, self.item.end).is_some_and(|it| it.label.is_some());
        let is_described = match self.name.trim_end_matches('*') {
            "itemize" | "enumerate" => false,
            name => name.contains("desc") || has_label(),
        };
        let code = if is_described { "\\item[]" } else { "\\item " };
        let new = format!("{}{code}", indent_at(text, self.item.start));
        let caret = new.len() - usize::from(is_described);
        (new, caret)
    }
}

/// What belongs to an `\item` itself: `<1->` of Beamer and `[label]`.
struct Marker {
    /// The inside of the brackets.
    label: Option<Range<usize>>,
    end: usize,
}

impl Marker {
    /// `None` if it is not complete.
    fn read(text: &str, mut at: usize) -> Option<Self> {
        if text[at..].starts_with('<') {
            at += text[at..line_at(text, at).end].find('>')? + 1;
        }
        let open = after_spaces(text, at);
        if !text[open..].starts_with('[') {
            return Some(Self {
                label: None,
                end: at,
            });
        }
        let mut depth = 0;
        for (index, sign) in text[open..line_at(text, open).end].char_indices() {
            match sign {
                '{' => depth += 1,
                '}' => depth -= 1,
                ']' if depth == 0 => {
                    let end = open + index;
                    return Some(Self {
                        label: Some(open + 1..end),
                        end: end + 1,
                    });
                }
                _ => {}
            }
        }
        None
    }
}

/// What is open at `at`, the innermost last. `None` stands for a brace.
fn open_at<'a>(marks: &[Marked<'a>], at: usize) -> Vec<Option<Environment<'a>>> {
    let mut open: Vec<Option<Environment>> = Vec::new();
    for Marked { mark, range } in marks.iter().take_while(|it| it.range.end <= at) {
        match mark {
            Mark::Open => open.push(None),
            Mark::Close => {
                if let Some(brace) = open.iter().rposition(Option::is_none) {
                    open.truncate(brace);
                }
            }
            Mark::Begin(name) => open.push(Some(Environment {
                name,
                begin: range.clone(),
                items: 0,
                item: 0..0,
            })),
            Mark::End(name) => {
                let is_it =
                    |it: &Option<Environment>| it.as_ref().is_some_and(|it| it.name == *name);
                if let Some(begin) = open.iter().rposition(is_it) {
                    open.truncate(begin);
                }
            }
            Mark::Item => {
                if let Some(Some(list)) = open.last_mut() {
                    list.items += 1;
                    list.item = range.clone();
                }
            }
            Mark::Literal { .. } => {}
        }
    }
    open
}

/// How the list goes on behind an item.
enum After {
    Item,
    /// The `\end{…}` of the list.
    End(Range<usize>),
    /// There is none, and it should be before this place.
    Missing(usize),
}

fn after_item(text: &str, marks: &[Marked], at: usize, open: &[Option<Environment>]) -> After {
    let (list, around) = match open {
        [around @ .., Some(list)] => (list.name, around),
        _ => return After::Missing(at),
    };
    let mut inside: Vec<Option<&str>> = Vec::new();
    for Marked { mark, range } in marks.iter().skip_while(|it| it.range.start < at) {
        match mark {
            Mark::Item if inside.is_empty() => return After::Item,
            Mark::Begin(name) => inside.push(Some(name)),
            Mark::Open => inside.push(None),
            Mark::Close => match inside.iter().rposition(Option::is_none) {
                Some(brace) => inside.truncate(brace),
                None => return After::Missing(range.start),
            },
            Mark::End(name) => {
                if let Some(begin) = inside.iter().rposition(|it| *it == Some(name)) {
                    inside.truncate(begin);
                } else if *name == list {
                    return After::End(range.clone());
                } else if around.iter().flatten().any(|it| it.name == *name) {
                    return After::Missing(range.start);
                }
            }
            Mark::Item | Mark::Literal { .. } => {}
        }
    }
    After::Missing(text.len())
}

fn in_latex(text: &str, marks: &[Marked], at: usize) -> Option<Step> {
    if marks.iter().any(|it| it.is_around(at)) {
        return None;
    }
    let open = open_at(marks, at);
    let list = open.last()?.as_ref().filter(|it| it.is_list())?;
    if is_in_formula(text, at, "latex") {
        return None;
    }
    let marker = Marker::read(text, list.item.end)?;
    let has_label = match &marker.label {
        Some(label) => !is_blank(&text[label.clone()]),
        None => false,
    };
    let is_in_label = marker
        .label
        .as_ref()
        .is_some_and(|it| (it.start..=it.end).contains(&at));
    if at < marker.end && (has_label || !is_in_label) {
        return None;
    }
    let after = after_item(text, marks, at, &open);
    let line = line_at(text, at);
    // The list may end on the same line.
    let end = match &after {
        After::Item => line.end,
        After::End(end) => line.end.min(end.start),
        After::Missing(limit) => line.end.min(*limit),
    };
    if has_label || !is_blank(&text[marker.end..end.max(marker.end)]) {
        if at < marker.end {
            return None;
        }
        let (item, caret) = list.next_item(text);
        let rest = after_spaces(text, at);
        let space = if item.ends_with(']') && rest < line.end {
            " "
        } else {
            ""
        };
        return Some(single(at..rest, format!("\n{item}{space}"), caret + 1));
    }
    end_latex(text, &open, list, &after, marker.end, end)
}

/// Ends a list at its empty item, whose line has nothing between `item_end` and
/// `line_end`.
fn end_latex(
    text: &str,
    open: &[Option<Environment>],
    list: &Environment,
    after: &After,
    item_end: usize,
    line_end: usize,
) -> Option<Step> {
    let (end, is_last) = match after {
        // Below the list would be too far.
        After::Item => return None,
        After::End(end) => (Some(end), is_blank(&text[item_end..end.start])),
        After::Missing(limit) => {
            let next = &text[line_end..];
            let next = next.strip_prefix('\n').unwrap_or(next);
            let is_free = is_blank(next.lines().next().unwrap_or_default());
            (None, is_free || is_blank(&text[line_end..*limit]))
        }
    };
    if !is_last {
        return None;
    }
    let is_first_on_line =
        |at: usize| is_blank(&text[line_at(text, at).start..at]).then(|| line_at(text, at).start);

    // The list around this one goes on with an item of its own.
    let outer = open.iter().rev().nth(1).and_then(Option::as_ref);
    let outer = outer.filter(|it| it.is_list());
    let begin_indent = indent_at(text, list.begin.start);
    let (next, caret) = match outer {
        Some(outer) => outer.next_item(text),
        None => (begin_indent.to_string(), begin_indent.len()),
    };

    if list.items == 1 {
        // LaTeX does not build a list without items.
        let options = text[list.begin.end..list.item.start].trim();
        let is_plain = options.is_empty() || options.starts_with('[') && options.ends_with(']');
        let start = is_first_on_line(list.begin.start).filter(|_| is_plain)?;
        let last = end.map_or(line_end, |it| it.end);
        let to = line_at(text, last).end;
        return is_blank(&text[last..to]).then(|| single(start..to, next, caret));
    }

    let own_line = is_first_on_line(list.item.start);
    let Some(end) = end else {
        let break_before = if own_line.is_some() { "" } else { "\n" };
        let close = format!("{break_before}{begin_indent}\\end{{{}}}\n", list.name);
        let caret = close.len() + caret;
        let start = own_line.unwrap_or(list.item.start);
        return Some(single(start..line_end, close + &next, caret));
    };
    let end_line = line_at(text, end.start);
    let removed = if end_line.contains(&list.item.start) {
        list.item.start..end.start
    } else if let Some(start) = own_line {
        start..end_line.start
    } else {
        list.item.start..end_line.start - 1
    };
    let mut edits = vec![TextEdit::new(removed, "")];
    let rest = text[end.end..end_line.end].trim_start();
    let is_free = rest.is_empty() || rest.starts_with('%');
    if is_free
        && outer.is_none()
        && let Some(at) = free_line_below(text, end_line.end)
    {
        return Some(Step {
            edits,
            caret: (at, 0),
        });
    }
    let below = if is_free {
        end_line.end..end_line.end
    } else {
        end.end..after_spaces(text, end.end)
    };
    let caret = (below.start, caret + 1);
    edits.push(TextEdit::new(below, format!("\n{next}")));
    Some(Step { edits, caret })
}

/// The end of the empty line below, unless text typed there would be in one
/// paragraph with what follows.
fn free_line_below(text: &str, line_end: usize) -> Option<usize> {
    let line = line_at(text, Some(line_end + 1).filter(|it| *it <= text.len())?);
    let next = text[line.end..].strip_prefix('\n').unwrap_or_default();
    let is_free =
        is_blank(&text[line.clone()]) && is_blank(next.lines().next().unwrap_or_default());
    is_free.then_some(line.end)
}

#[cfg(test)]
mod tests;
