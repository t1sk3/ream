//! What the caret is in.

use typst_syntax::{LinkedNode, Side, SyntaxKind, SyntaxNode};

use crate::{
    formulas::is_in_formula,
    latex::{self, Mark},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Ordinary text, also in a heading or an argument with text.
    Text,
    Formula,
    /// Code of Typst, such as the arguments of a function. In LaTeX, this is
    /// text.
    Code,
    /// A comment, a string, or text that is shown as it is, such as
    /// `verbatim`.
    Literal,
}

/// What text typed at `offset` would be. In other languages than Typst and
/// LaTeX, that is always text.
pub fn place_at(text: &str, offset: usize, language: &str) -> Place {
    match language {
        "typst" => in_typst(&typst_syntax::parse(text), offset),
        "latex" => {
            let is_literal = latex::marks(text)
                .iter()
                .any(|it| matches!(it.mark, Mark::Literal { .. }) && it.is_around(offset));
            if is_literal {
                Place::Literal
            } else if is_in_formula(text, offset, language) {
                Place::Formula
            } else {
                Place::Text
            }
        }
        _ => Place::Text,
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
