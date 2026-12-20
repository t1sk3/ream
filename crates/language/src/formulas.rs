//! Symbols and parts of formulas to choose from.

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::{Snippet, builtin::open_environments, structure::only_code};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Symbol {
    pub sign: &'static str,
    /// Words to find it with.
    pub name: &'static str,
    /// With `$1` and so on for the places to fill in.
    latex: &'static str,
    typst: &'static str,
    /// What LaTeX needs for it.
    pub package: Option<&'static str>,
}

/// Sign, name, LaTeX, Typst and the LaTeX package.
const TABLE: &str = include_str!("formulas/symbols.txt");

pub fn symbols() -> Vec<Symbol> {
    let lines = TABLE.lines().filter(|it| !it.is_empty());
    let symbols = lines.map(|line| {
        // A sign may be a bar itself, and so may be the start of code.
        let mut parts = line.split(" | ");
        let mut next = || parts.next().unwrap_or_default().trim();
        Symbol {
            sign: next().trim_start_matches("| "),
            name: next(),
            latex: next(),
            typst: next(),
            package: Some(next()).filter(|it| !it.is_empty()),
        }
    });
    symbols.collect()
}

impl Symbol {
    /// Its code with places to fill in, as it is in a formula.
    pub fn code(&self, language: &str) -> &'static str {
        if language == "typst" {
            self.typst
        } else {
            self.latex
        }
    }

    /// Its code as people write it.
    pub fn example(&self, language: &str) -> String {
        Snippet::parse(self.code(language)).text
    }

    /// What to insert at `offset`, which may be outside of a formula.
    pub fn insertion(&self, text: &str, offset: usize, language: &str) -> String {
        let code = self.code(language);
        if !is_in_formula(text, offset, language) {
            return format!("\\${code}\\$");
        }
        let is_word = |it: char| it.is_alphanumeric();
        let before = text[..offset].chars().next_back().is_some_and(is_word);
        let after = text[offset..].chars().next().is_some_and(is_word);
        let starts = code.starts_with(is_word) && before;
        let ends = code.ends_with(is_word) && after;
        let space = |is_needed| if is_needed { " " } else { "" };
        format!("{}{code}{}", space(starts), space(ends))
    }
}

pub fn is_in_formula(text: &str, offset: usize, language: &str) -> bool {
    if language == "typst" {
        let root = typst_syntax::parse(text);
        let leaf = LinkedNode::new(&root).leaf_at(offset, Side::Before);
        let mut node = leaf.as_ref();
        while let Some(here) = node {
            let range = here.range();
            if here.kind() == SyntaxKind::Equation && range.start < offset {
                // Not right behind it.
                return offset < range.end
                    || here
                        .children()
                        .next_back()
                        .is_none_or(|it| it.kind() != SyntaxKind::Dollar);
            }
            node = here.parent();
        }
        return false;
    }
    let code = only_code(text, language);
    let before = &code[..offset];
    let is_formula = |it: &String| {
        let name = it.trim_end_matches('*');
        "equation align alignat flalign gather multline math displaymath eqnarray"
            .split(' ')
            .any(|it| it == name)
    };
    if open_environments(before).iter().any(is_formula) {
        return true;
    }
    // A formula does not go on in the next paragraph.
    let paragraph = before.rfind("\n\n").map_or(before, |at| &before[at..]);
    let mut is_open = false;
    let mut chars = paragraph.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '\\' => match chars.next() {
                Some('[' | '(') => is_open = true,
                Some(']' | ')') => is_open = false,
                _ => {}
            },
            '$' => {
                chars.next_if_eq(&'$');
                is_open = !is_open;
            }
            _ => {}
        }
    }
    is_open
}

/// A table to fill in, with a caption and a label.
pub fn table(rows: usize, columns: usize, language: &str) -> String {
    let mut number = 2;
    let mut cells = |before: &str, after: &str, between: &str| {
        let cells = (0..columns).map(|_| {
            number += 1;
            format!("{before}${number}{after}")
        });
        cells.collect::<Vec<_>>().join(between)
    };
    if language == "typst" {
        let mut code = format!(
            "#figure(\n  caption: [$1],\n  table(\n    columns: {columns},\n    table.header({}),\n",
            cells("[", "]", ", ")
        );
        for _ in 1..rows {
            code += &format!("    {},\n", cells("[", "]", ", "));
        }
        return code + "  ),\n) <${2:tab:name}>";
    }
    let mut code = format!(
        "\\begin{{table}}[ht]\n  \\centering\n  \\caption{{$1}}\\label{{${{2:tab:name}}}}\n  \
         \\begin{{tabular}}{{{}}}\n    \\hline\n",
        "l".repeat(columns)
    );
    for row in 0..rows {
        code += &format!("    {} \\\\\\\\\n", cells("", "", " & "));
        if row == 0 {
            code += "    \\hline\n";
        }
    }
    code + "    \\hline\n  \\end{tabular}\n\\end{table}"
}

/// A numbered formula on its own line.
pub fn equation(language: &str) -> &'static str {
    if language == "typst" {
        "\\$ $1 \\$ <${2:eq:name}>"
    } else {
        "\\begin{equation}\\label{${2:eq:name}}\n  $1\n\\end{equation}"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_is_complete() {
        let symbols = symbols();
        assert!(symbols.len() > 140);
        for symbol in symbols {
            let Symbol {
                sign,
                name,
                latex,
                typst,
                package,
            } = symbol;
            for part in [sign, name, latex, typst] {
                assert!(!part.is_empty(), "{symbol:?}");
            }
            assert!(
                matches!(package, None | Some("amsmath" | "amssymb")),
                "{symbol:?}"
            );
            let stops = |it| Snippet::parse(it).stops.len();
            assert_eq!(stops(latex), stops(typst), "{symbol:?}");
        }
    }

    #[test]
    fn knows_formulas() {
        let check = |marked: &str, language, expected| {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            assert_eq!(is_in_formula(&text, offset, language), expected, "{marked}");
        };
        for (text, expected) in [
            ("a |", false),
            ("$a |$", true),
            ("$a$ |", false),
            ("$$ a | $$", true),
            ("5\\$ |", false),
            ("\\[ | \\]", true),
            ("\\[ \\] |", false),
            ("$a\n\n|", false),
            ("\\begin{align*} a | \\end{align*}", true),
            ("\\begin{align} a \\end{align} |", false),
        ] {
            check(text, "latex", expected);
        }
        for (text, expected) in [
            ("a |", false),
            ("$a |$", true),
            ("$|$", true),
            ("$a$|", false),
            ("$a$ |", false),
            ("$ x + | y $", true),
            ("$ \"a|\" $", true),
        ] {
            check(text, "typst", expected);
        }
    }

    #[test]
    fn symbols_fit_their_place() {
        let alpha = symbols().into_iter().find(|it| it.sign == "α").unwrap();
        let insert = |text: &str, language| {
            let offset = text.find('|').unwrap();
            let text = text.replacen('|', "", 1);
            Snippet::parse(&alpha.insertion(&text, offset, language)).text
        };
        assert_eq!(insert("a |", "latex"), "$\\alpha$");
        assert_eq!(insert("$2|x$", "latex"), "\\alpha ");
        assert_eq!(insert("$2|x$", "typst"), " alpha ");
        assert_eq!(insert("$2 | x$", "typst"), "alpha");
    }

    #[test]
    fn tables_are_complete() {
        let text = |language| Snippet::parse(&table(2, 2, language)).text;
        assert_eq!(
            text("latex"),
            "\\begin{table}[ht]\n  \\centering\n  \\caption{}\\label{tab:name}\n  \
             \\begin{tabular}{ll}\n    \\hline\n     &  \\\\\n    \\hline\n     &  \\\\\n    \
             \\hline\n  \\end{tabular}\n\\end{table}"
        );
        assert_eq!(
            text("typst"),
            "#figure(\n  caption: [],\n  table(\n    columns: 2,\n    table.header([], []),\n    \
             [], [],\n  ),\n) <tab:name>"
        );
    }
}
