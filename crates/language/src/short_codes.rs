//! Short codes that Tab expands, such as `def` for a definition and, in a
//! formula, `ff` for a fraction, and those of the user's own.

mod own;

use std::{borrow::Cow, ops::Range};

use crate::{
    Snippet,
    blocks::{Block, Blocks},
    place::{Place, place_at},
    structure::only_code,
};

pub use own::{SIGNS, Where, is_code, shown, with_built_in};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortCode {
    pub code: Cow<'static, str>,
    /// What it gives. Those of Ream are translated when they are shown.
    pub name: Cow<'static, str>,
    pub kind: Kind,
}

/// Where a code works and what it writes. Code has places to fill in, as the
/// source of a [`Snippet`](crate::Snippet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// In text, alone on its line.
    Block(Block),
    /// In a formula, standing alone.
    Formula {
        typst: Cow<'static, str>,
        latex: Cow<'static, str>,
    },
    /// In a formula, right behind what it adds to. `sign` is `^` or `_`. Its
    /// places start at 2, because the first is for what it adds to.
    Script {
        sign: char,
        typst: Cow<'static, str>,
        latex: Cow<'static, str>,
    },
    /// Made by the user, whose texts are written as the settings explain. One
    /// that is empty is not for that language.
    Own {
        place: Where,
        typst: Cow<'static, str>,
        latex: Cow<'static, str>,
    },
}

const fn block(code: &'static str, name: &'static str, block: Block) -> ShortCode {
    ShortCode {
        code: Cow::Borrowed(code),
        name: Cow::Borrowed(name),
        kind: Kind::Block(block),
    }
}

const fn formula(
    code: &'static str,
    name: &'static str,
    typst: &'static str,
    latex: &'static str,
) -> ShortCode {
    ShortCode {
        code: Cow::Borrowed(code),
        name: Cow::Borrowed(name),
        kind: Kind::Formula {
            typst: Cow::Borrowed(typst),
            latex: Cow::Borrowed(latex),
        },
    }
}

const fn script(
    code: &'static str,
    name: &'static str,
    sign: char,
    typst: &'static str,
    latex: &'static str,
) -> ShortCode {
    ShortCode {
        code: Cow::Borrowed(code),
        name: Cow::Borrowed(name),
        kind: Kind::Script {
            sign,
            typst: Cow::Borrowed(typst),
            latex: Cow::Borrowed(latex),
        },
    }
}

/// Those of Ream. Where Typst needs something in a place, there is a letter to
/// type over, so that the preview stays.
pub static BUILT_IN: &[ShortCode] = &[
    block("def", tr_mark!("Definition"), Block::Definition),
    block("thm", tr_mark!("Theorem"), Block::Theorem),
    block("exa", tr_mark!("Example"), Block::Example),
    block("que", tr_mark!("Question"), Block::Question),
    block("todo", tr_mark!("To do"), Block::Todo),
    block("sum", tr_mark!("Summary"), Block::Summary),
    formula(
        "ff",
        tr_mark!("Fraction"),
        "frac(${1:a}, ${2:b})$0",
        "\\frac{${1:a}}{${2:b}}$0",
    ),
    formula(
        "sq",
        tr_mark!("Square root"),
        "sqrt(${1:x})$0",
        "\\sqrt{${1:x}}$0",
    ),
    formula(
        "sum",
        tr_mark!("Sum"),
        "sum_(${1:i = 1})^(${2:n}) $0",
        "\\sum_{${1:i = 1}}^{${2:n}} $0",
    ),
    formula(
        "int",
        tr_mark!("Integral"),
        "integral_(${1:a})^(${2:b}) $3 dif ${4:x} $0",
        "\\int_{${1:a}}^{${2:b}} $3 \\,d${4:x} $0",
    ),
    formula(
        "lim",
        tr_mark!("Limit"),
        "lim_(${1:n} -> ${2:oo}) $0",
        "\\lim_{${1:n} \\to ${2:\\infty}} $0",
    ),
    formula(
        "vv",
        tr_mark!("Vector"),
        "arrow(${1:v})$0",
        "\\vec{${1:v}}$0",
    ),
    script("sr", tr_mark!("Squared"), '^', "^2", "^2"),
    script("cb", tr_mark!("Cubed"), '^', "^3", "^3"),
    script("pw", tr_mark!("Power"), '^', "^($2)$0", "^{$2}$0"),
    script("ix", tr_mark!("Index"), '_', "_($2)$0", "_{$2}$0"),
];

/// What Tab does with the code before the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion<'a> {
    pub short: &'a ShortCode,
    /// What goes away.
    pub range: Range<usize>,
    /// The source of a [`Snippet`](crate::Snippet).
    pub source: String,
}

/// The code that stands right before `offset`, if it works there. The first of
/// `codes` that fits counts. `blocks` is only asked when it is needed.
pub fn expand<'a>(
    codes: impl IntoIterator<Item = &'a ShortCode>,
    text: &str,
    offset: usize,
    language: &str,
    blocks: impl Fn() -> Blocks,
) -> Option<Expansion<'a>> {
    if !matches!(language, "typst" | "latex") {
        return None;
    }
    let (before, after) = text.split_at_checked(offset)?;
    // The text is read only once a code is there, and then once for all.
    let mut place = None;
    let mut place = || *place.get_or_insert_with(|| place_at(text, offset, language));
    for short in codes {
        let Some(rest) = before.strip_suffix(&*short.code) else {
            continue;
        };
        let range = rest.len()..offset;
        match &short.kind {
            Kind::Block(block) => {
                let is_alone =
                    is_blank(rest.rsplit('\n').next()) && is_blank(after.split('\n').next());
                if is_alone && place() == Place::Text && !is_in_preamble(text, offset, language) {
                    let source = blocks().code(*block, language);
                    return Some(Expansion {
                        short,
                        range,
                        source,
                    });
                }
            }
            Kind::Formula { typst, latex } => {
                if stands_alone(rest, after, language) && place() == Place::Formula {
                    let code = pick(language, typst, latex);
                    let source = beside(rest, code, language);
                    return Some(Expansion {
                        short,
                        range,
                        source,
                    });
                }
            }
            Kind::Script { sign, typst, latex } => {
                let base = rest.trim_end_matches([' ', '\t']);
                if !goes_on(after)
                    && takes_script(base, *sign, language)
                    && place() == Place::Formula
                {
                    return Some(Expansion {
                        short,
                        range: base.len()..offset,
                        source: pick(language, typst, latex).to_string(),
                    });
                }
            }
            Kind::Own {
                place: wanted,
                typst,
                latex,
            } => {
                let code = (&*short.code, *wanted);
                let own = pick(language, typst, latex);
                if short.is_for(language)
                    && let Some(source) = own::source(code, own, (rest, after), place(), language)
                {
                    return Some(Expansion {
                        short,
                        range,
                        source,
                    });
                }
            }
        }
    }
    None
}

impl ShortCode {
    /// Its code as people see it in a list.
    fn example(&self, language: &str, blocks: &Blocks) -> String {
        match &self.kind {
            Kind::Block(block) => blocks.code(*block, language),
            Kind::Formula { typst, latex } => pick(language, typst, latex).to_string(),
            Kind::Script { typst, latex, .. } => format!("x{}", pick(language, typst, latex)),
            Kind::Own { typst, latex, .. } => own::snippet(pick(language, typst, latex)),
        }
    }

    /// The text of that, for a list.
    pub fn shown(&self, language: &str, blocks: &Blocks) -> String {
        match &self.kind {
            Kind::Own { typst, latex, .. } => shown(pick(language, typst, latex)),
            _ => Snippet::parse(&self.example(language, blocks)).text,
        }
    }

    /// Its code to put at `offset` in any place, also where typing the short
    /// code would do nothing. A block belongs on lines of its own.
    pub fn insertion(&self, text: &str, offset: usize, language: &str, blocks: &Blocks) -> String {
        let is_formula = place_at(text, offset, language) == Place::Formula;
        let before = &text[..offset];
        let code = match &self.kind {
            Kind::Block(block) => return blocks.code(*block, language),
            Kind::Formula { typst, latex } => pick(language, typst, latex).to_string(),
            Kind::Script { sign, typst, latex } => {
                let code = pick(language, typst, latex);
                if is_formula && takes_script(before, *sign, language) {
                    return code.to_string();
                }
                format!("${{1:x}}{code}")
            }
            Kind::Own {
                place,
                typst,
                latex,
            } => {
                let code = own::snippet(pick(language, typst, latex));
                let is_plain = match place {
                    Where::Text => true,
                    Where::Formula => false,
                    Where::Anywhere => !is_formula,
                };
                if is_plain {
                    return code;
                }
                code
            }
        };
        if !is_formula {
            return format!("\\${code}\\$");
        }
        beside(before, &code, language)
    }
}

fn pick<'a>(language: &str, typst: &'a str, latex: &'a str) -> &'a str {
    if language == "typst" { typst } else { latex }
}

fn is_blank(line: Option<&str>) -> bool {
    line.is_none_or(|it| it.trim().is_empty())
}

/// Text there would be loaded before the document starts.
pub(crate) fn is_in_preamble(text: &str, offset: usize, language: &str) -> bool {
    if language != "latex" {
        return false;
    }
    let code = only_code(text, language);
    code.contains("\\documentclass") && !code[..offset].contains("\\begin{document}")
}

/// Whether what is behind the caret belongs to the word or to the code.
fn goes_on(after: &str) -> bool {
    after.starts_with(|it: char| it.is_alphanumeric() || "_^({".contains(it))
}

/// Whether a code between these is not a part of a longer name. A number may be
/// in front of it, as in `2ff`.
fn stands_alone(before: &str, after: &str, language: &str) -> bool {
    let is_name = match language {
        // `#ff` is code, and `arrow.ff` a form of a symbol.
        "typst" => before.ends_with(|it: char| "#@.\\".contains(it)),
        _ => ends_with_backslash(before),
    };
    !is_name && !before.ends_with(char::is_alphabetic) && !goes_on(after)
}

/// Not `\\`, which starts a line in LaTeX.
fn ends_with_backslash(text: &str) -> bool {
    let rest = text.trim_end_matches('\\');
    (text.len() - rest.len()) % 2 == 1
}

/// What stands alone, behind `before`.
fn beside(before: &str, code: &str, language: &str) -> String {
    if before.ends_with(['^', '_']) {
        // Only the first part of it would be raised or lowered. The caret ends
        // behind it, unless a code of the user says where.
        let end = code.strip_suffix("$0").filter(|it| !it.ends_with('\\'));
        let code = end.unwrap_or(code).trim_end();
        return match language {
            "typst" => format!("({code})"),
            _ => format!("{{{code}}}"),
        };
    }
    // In Typst, `x2frac` would be a name.
    let space = if language == "typst" && before.ends_with(char::is_alphanumeric) {
        " "
    } else {
        ""
    };
    format!("{space}{code}")
}

/// Whether a formula that ends like this can get a power or an index. It cannot
/// have two of the same.
fn takes_script(before: &str, sign: char, language: &str) -> bool {
    let is_base =
        |text: &str| text.ends_with(|it: char| it.is_alphanumeric() || ")]}|'".contains(it));
    let mut rest = before;
    if !is_base(rest) {
        return false;
    }
    loop {
        rest = &rest[..base_start(rest, language)];
        match rest.chars().next_back() {
            Some(it) if it == sign => return false,
            // Such as `x_1`, which can still get a power.
            Some('^' | '_') => rest = &rest[..rest.len() - 1],
            _ => return true,
        }
    }
}

/// Where the last thing in a part of a formula starts: a letter, a name with
/// its arguments, or something in brackets.
fn base_start(text: &str, language: &str) -> usize {
    let mut rest = text.trim_end_matches('\'');
    while let Some(close) = rest.chars().next_back() {
        let open = match close {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ => break,
        };
        let mut depth = 0;
        let start = rest.char_indices().rev().find(|(_, it)| {
            if *it == close {
                depth += 1;
            } else if *it == open {
                depth -= 1;
            }
            depth == 0
        });
        let Some((start, _)) = start else { break };
        rest = &rest[..start];
        // Only commands have several.
        if language == "typst" {
            let name = rest.trim_end_matches(|it: char| it.is_alphanumeric() || it == '.');
            return name.len();
        }
        if !rest.ends_with([']', '}']) {
            return command_start(rest).unwrap_or(rest.len());
        }
    }
    if language == "typst" {
        let name = rest.trim_end_matches(|it: char| it.is_alphanumeric() || it == '.');
        if name.len() < rest.len() {
            return name.len();
        }
    } else if let Some(start) = command_start(rest) {
        return start;
    }
    rest.char_indices().next_back().map_or(0, |it| it.0)
}

/// Where the command of LaTeX starts that a text ends with.
fn command_start(text: &str) -> Option<usize> {
    let before = text.trim_end_matches(|it: char| it.is_ascii_alphabetic());
    (before.len() < text.len() && ends_with_backslash(before)).then(|| before.len() - 1)
}

#[cfg(test)]
mod tests;
