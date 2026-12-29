//! What the caret is in.

use typst_syntax::{LinkedNode, Side, SyntaxKind, SyntaxNode};

use crate::{
    formulas::is_in_formula,
    latex::{self, Mark, Marked},
};

/// Commands of LaTeX whose argument is text, also in a formula.
const TEXTS: [&str; 15] = [
    "text",
    "textrm",
    "textbf",
    "textit",
    "textsf",
    "texttt",
    "textsc",
    "textnormal",
    "emph",
    "mbox",
    "hbox",
    "fbox",
    "tag",
    "intertext",
    "shortintertext",
];

/// Commands of LaTeX in formulas whose argument is a name.
const NAMES: [&str; 9] = [
    "label",
    "ref",
    "eqref",
    "cref",
    "Cref",
    "cite",
    "begin",
    "end",
    "operatorname",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Ordinary text, also in a heading or an argument with text.
    Text,
    Formula,
    /// Code of Typst, such as the arguments of a function. In LaTeX, this is
    /// text.
    Code,
    /// A comment, a string, text that is shown as it is, such as `verbatim`,
    /// or a name, such as that of a label.
    Literal,
}

/// What text typed at `offset` would be. In other languages than Typst and
/// LaTeX, that is always text.
pub fn place_at(text: &str, offset: usize, language: &str) -> Place {
    match language {
        "typst" => in_typst(&typst_syntax::parse(text), offset),
        "latex" => {
            let marks = latex::marks(text);
            let is_literal = marks.iter().any(|it| {
                let is_name = matches!(it.mark, Mark::Begin(_) | Mark::End(_));
                (is_name || matches!(it.mark, Mark::Literal { .. })) && it.is_around(offset)
            });
            if is_literal {
                Place::Literal
            } else {
                in_latex(text, &marks, offset)
            }
        }
        _ => Place::Text,
    }
}

/// Whether a variable of one letter ends at `offset`, as the `d` in `$4 d$`.
/// Typst has a longer name for nearly every letter, but such a letter is
/// complete.
pub fn ends_variable(text: &str, offset: usize, language: &str) -> bool {
    let before = text.get(..offset).filter(|_| language == "typst");
    let mut letters = before.unwrap_or_default().chars().rev();
    let is_letter = letters.next().is_some_and(char::is_alphabetic);
    let mut before = letters.skip_while(char::is_ascii_digit);
    // `x2d` and `#d` are names, and `arrow.r` is a form of a symbol.
    let is_name = |it: char| it.is_alphabetic() || "#@.\\".contains(it);
    is_letter
        && !before.next().is_some_and(is_name)
        && place_at(text, offset, language) == Place::Formula
}

/// Text inside of a formula, such as in `\text{…}`, is no formula.
fn in_latex(text: &str, marks: &[Marked], offset: usize) -> Place {
    let mut open = Vec::new();
    for marked in marks.iter().take_while(|it| it.range.end <= offset) {
        match marked.mark {
            Mark::Open => open.push(marked.range.clone()),
            Mark::Close => {
                open.pop();
            }
            _ => {}
        }
    }
    let command = |at: usize| {
        let before = text[..at].trim_end_matches('*');
        let name = before.trim_end_matches(|it: char| it.is_ascii_alphabetic());
        name.ends_with('\\').then(|| &before[name.len()..])
    };
    if let Some(brace) = open.last()
        && command(brace.start).is_some_and(|it| NAMES.contains(&it))
    {
        return Place::Literal;
    }
    // The innermost counts, which may have a formula of its own again.
    let is_text = |at: usize| command(at).is_some_and(|it| TEXTS.contains(&it));
    let start = open.iter().rfind(|it| is_text(it.start));
    let start = start.map_or(0, |it| it.end);
    if is_in_formula(&text[start..], offset - start, "latex") {
        Place::Formula
    } else {
        Place::Text
    }
}

/// Whether text typed at `offset`, which is not before the start of `node`,
/// would be inside of it.
pub(crate) fn is_around(node: &LinkedNode, offset: usize) -> bool {
    let range = node.range();
    if range.start >= offset {
        return false;
    }
    // Without its end, it goes on.
    let is_open = match node.kind() {
        SyntaxKind::LineComment => true,
        SyntaxKind::BlockComment => !node.leaf_text().ends_with("*/"),
        _ => node.diagnosis().errors,
    };
    offset < range.end || is_open && offset == range.end
}

pub(crate) fn in_typst(root: &SyntaxNode, offset: usize) -> Place {
    let mut node = LinkedNode::new(root).leaf_at(offset, Side::Before);
    while let Some(here) = node {
        if is_around(&here, offset) {
            match here.kind() {
                SyntaxKind::Raw
                | SyntaxKind::LineComment
                | SyntaxKind::BlockComment
                | SyntaxKind::Label
                | SyntaxKind::Str => return Place::Literal,
                // Raw text or a string without an end.
                SyntaxKind::Error if here.leaf_text().starts_with(['`', '"']) => {
                    return Place::Literal;
                }
                SyntaxKind::Equation | SyntaxKind::Math => return Place::Formula,
                SyntaxKind::Code | SyntaxKind::CodeBlock => return Place::Code,
                SyntaxKind::Markup | SyntaxKind::ContentBlock => return Place::Text,
                _ if here.prev_sibling_kind() == Some(SyntaxKind::Hash) => return Place::Code,
                _ => {}
            }
        }
        node = here.parent().cloned();
    }
    Place::Text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(marked: &str, language: &str, expected: Place) {
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        assert_eq!(place_at(&text, offset, language), expected, "{marked}");
    }

    #[test]
    fn variables_of_one_letter() {
        let is_variable = |marked: &str| {
            let offset = marked.find('|').unwrap();
            ends_variable(&marked.replacen('|', "", 1), offset, "typst")
        };
        for marked in ["$x|$", "$ 4 d| $", "$2x|$", "$a_i|$", "$frac(é|, b)$"] {
            assert!(is_variable(marked), "{marked}");
        }
        for marked in [
            "|", "x|", "$|$", "$xi|$", "$x2d|$", "$#x|$", "$dot.o|$", "$2|$", "$\"x|\"$",
        ] {
            assert!(!is_variable(marked), "{marked}");
        }
        assert!(!ends_variable("$x$", 2, "latex"));
    }

    #[test]
    fn places_in_typst() {
        for (text, expected) in [
            ("|", Place::Text),
            ("é|", Place::Text),
            ("= A | b", Place::Text),
            ("*a|*", Place::Text),
            ("$a|$", Place::Formula),
            ("$ frac(a|, b) $", Place::Formula),
            ("$a|", Place::Formula),
            ("$a$|", Place::Text),
            ("$ #f(a|) $", Place::Code),
            ("$ #[a|] $", Place::Text),
            ("`a|`", Place::Literal),
            ("`a`|", Place::Text),
            ("`a|", Place::Literal),
            ("```\n- a|\n```", Place::Literal),
            ("// a|\nb", Place::Literal),
            ("/* a| */", Place::Literal),
            ("= A <a|>", Place::Literal),
            ("= A <a>|", Place::Text),
            ("/* a|", Place::Literal),
            ("/* a */|", Place::Text),
            ("#{ - 1| }", Place::Code),
            ("#f(a|)", Place::Code),
            ("#f(a|", Place::Code),
            ("#f(\"a|\")", Place::Literal),
            ("#f[a|]", Place::Text),
            ("#f(a)|", Place::Text),
            ("#let x = [a|]", Place::Text),
        ] {
            check(text, "typst", expected);
        }
    }

    #[test]
    fn places_in_latex() {
        for (text, expected) in [
            ("|", Place::Text),
            ("\\textbf{é|}", Place::Text),
            ("$a|$", Place::Formula),
            ("\\begin{align}a|\\end{align}", Place::Formula),
            ("5\\% a|", Place::Text),
            ("$\\sqrt{a|}$", Place::Formula),
            ("$\\text{a|}$", Place::Text),
            ("$\\text{a}b|$", Place::Formula),
            ("$\\text{if ${a|}$}$", Place::Formula),
            ("$\\text{if $a$ b|}$", Place::Text),
            ("\\begin{align}\\label{a|}\\end{align}", Place::Literal),
            ("$\\operatorname{a|}$", Place::Literal),
            ("\\begin{a|}", Place::Literal),
            ("\\begin{a}|", Place::Text),
            ("\\label{a|}", Place::Literal),
            ("% a|\nb", Place::Literal),
            ("% a\n|b", Place::Text),
            ("\\verb|a|", Place::Text),
            ("\\begin{verbatim}\n$a|$\n\\end{verbatim}", Place::Literal),
            ("\\begin{verbatim}\n\\end{verbatim} a|", Place::Text),
        ] {
            check(text, "latex", expected);
        }
        check("$a|$", "text", Place::Text);
    }
}
