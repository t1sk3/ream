//! Reads the commands of LaTeX that say where in a document something is.

use std::ops::Range;

/// Environments whose text is no LaTeX.
const LITERAL: [&str; 8] = [
    "verbatim",
    "verbatim*",
    "Verbatim",
    "lstlisting",
    "minted",
    "comment",
    "filecontents",
    "filecontents*",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark<'a> {
    /// `\begin{…}`
    Begin(&'a str),
    /// `\end{…}`
    End(&'a str),
    /// `\item`, without what follows it.
    Item,
    /// `{`
    Open,
    /// `}`
    Close,
    /// A comment, `\verb|…|` or what is inside of `verbatim`. It may be
    /// closed: then text right behind it is not a part of it.
    Literal { is_closed: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Marked<'a> {
    pub mark: Mark<'a>,
    pub range: Range<usize>,
}

impl Marked<'_> {
    /// Whether text typed at `offset` would be inside of it.
    pub fn is_around(&self, offset: usize) -> bool {
        let is_open = self.mark == Mark::Literal { is_closed: false };
        self.range.start < offset
            && (offset < self.range.end || is_open && offset == self.range.end)
    }
}

/// In the order of the text. None of them is inside of another one.
pub(crate) fn marks(text: &str) -> Vec<Marked<'_>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find(['\\', '%', '{', '}']) {
        let start = at + next;
        let mut add = |mark, end| {
            found.push(Marked {
                mark,
                range: start..end,
            });
            end
        };
        let rest = &text[start + 1..];
        at = match text.as_bytes()[start] {
            b'{' => add(Mark::Open, start + 1),
            b'}' => add(Mark::Close, start + 1),
            b'%' => {
                let end = rest.find('\n').map_or(text.len(), |it| start + 1 + it);
                add(Mark::Literal { is_closed: false }, end)
            }
            _ => {
                let name = rest
                    .find(|it: char| !it.is_ascii_alphabetic())
                    .map_or(rest, |it| &rest[..it]);
                let after = start + 1 + name.len();
                let argument = || {
                    let inside = text[after..].strip_prefix('{')?;
                    let end = inside.find(['}', '\n'])?;
                    let is_closed = inside[end..].starts_with('}');
                    is_closed.then(|| (&inside[..end], after + end + 2))
                };
                match (name, argument()) {
                    // Such as `\%`.
                    ("", _) => after + rest.chars().next().map_or(0, char::len_utf8),
                    ("item", _) => add(Mark::Item, after),
                    ("verb" | "lstinline", _) => match after_verb(text, after) {
                        Some(end) => add(Mark::Literal { is_closed: true }, end),
                        None => after,
                    },
                    ("end", Some((name, end))) => add(Mark::End(name), end),
                    ("begin", Some((name, end))) => {
                        add(Mark::Begin(name), end);
                        if !LITERAL.contains(&name) {
                            end
                        } else {
                            let close = text[end..].find(&format!("\\end{{{name}}}"));
                            let to = close.map_or(text.len(), |it| end + it);
                            found.push(Marked {
                                mark: Mark::Literal {
                                    is_closed: close.is_some(),
                                },
                                range: end..to,
                            });
                            to
                        }
                    }
                    _ => after,
                }
            }
        };
    }
    found
}

/// Behind the second sign of `\verb|…|`, which has to be on the same line.
fn after_verb(text: &str, at: usize) -> Option<usize> {
    let at = at + usize::from(text[at..].starts_with('*'));
    let sign = text[at..].chars().next()?;
    if sign.is_whitespace() || sign == '[' {
        return None;
    }
    let close = if sign == '{' { '}' } else { sign };
    let start = at + sign.len_utf8();
    let end = text[start..].find([close, '\n'])?;
    text[start + end..]
        .starts_with(close)
        .then(|| start + end + close.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_found_outside_of_literal_text() {
        let show = |text| -> Vec<_> {
            let marks = marks(text).into_iter();
            marks.map(|it| (it.mark, &text[it.range])).collect()
        };
        let literal = |is_closed| Mark::Literal { is_closed };
        assert_eq!(
            show("\\begin{a}\\item[é] \\itemsep 5\\% \\verb|\\item %|{x}% \\item\n\\end{a}"),
            [
                (Mark::Begin("a"), "\\begin{a}"),
                (Mark::Item, "\\item"),
                (literal(true), "\\verb|\\item %|"),
                (Mark::Open, "{"),
                (Mark::Close, "}"),
                (literal(false), "% \\item"),
                (Mark::End("a"), "\\end{a}"),
            ]
        );
        assert_eq!(
            show("\\begin{verbatim}\n\\item\n\\end{verbatim}"),
            [
                (Mark::Begin("verbatim"), "\\begin{verbatim}"),
                (literal(true), "\n\\item\n"),
                (Mark::End("verbatim"), "\\end{verbatim}"),
            ]
        );
        // Not complete, or strange.
        assert_eq!(show("\\begin{a\n\\é\\"), [(Mark::Open, "{")]);
        assert_eq!(show("\\verb|a\n|"), []);
    }
}
