//! Finds the words that readers see, between commands, formulas and code.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};
use unicode_normalization::UnicodeNormalization as _;

use crate::structure::{group, only_code};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// How it reads, such as `Gödel` for `G\"odel`.
    pub text: String,
    /// Where its code is.
    pub range: Range<usize>,
    /// Only a hyphen is between it and the word before.
    pub continues: bool,
}

/// Stands for a formula, a citation or anything else inside a sentence.
pub const CODE: char = '\u{fffc}';
/// A new part of the text, such as a heading, starts here.
pub const BREAK: char = '\u{2029}';

/// The words of a document, in order.
pub fn words(text: &str, language: &str) -> Vec<Word> {
    scan(text, language).words
}

/// Every character that readers see, with the place of its code.
pub fn running_text(text: &str, language: &str) -> Vec<(Range<usize>, char)> {
    scan(text, language).stream
}

fn scan(text: &str, language: &str) -> Words {
    let mut found = Words::default();
    match language {
        "latex" => latex(&only_code(text, language), &mut found),
        "typst" => typst(&typst_syntax::parse(text), &mut found),
        _ => {}
    }
    found.end();
    found
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub words: usize,
    pub characters: usize,
}

impl Count {
    /// Those inside `range`. Parts with hyphens between them are one word.
    pub fn of(words: &[Word], range: Range<usize>) -> Self {
        let mut count = Self::default();
        let inside = |it: &&Word| it.range.start < range.end && it.range.end > range.start;
        for word in words.iter().filter(inside) {
            if !word.continues || count.words == 0 {
                count.words += 1;
            }
            count.characters += word.text.chars().count();
        }
        count
    }

    pub fn all(words: &[Word]) -> Self {
        Self::of(words, 0..usize::MAX)
    }

    pub fn add(&mut self, other: Self) {
        self.words += other.words;
        self.characters += other.characters;
    }
}

#[derive(Default)]
struct Words {
    words: Vec<Word>,
    text: String,
    range: Range<usize>,
    /// The last thing after a word was a hyphen.
    continues: bool,
    stream: Vec<(Range<usize>, char)>,
    /// The argument of the last command is not part of the sentence.
    is_apart: bool,
}

impl Words {
    fn push(&mut self, range: Range<usize>, char: char) {
        if self.text.is_empty() {
            self.range.start = range.start;
        }
        self.range.end = range.end;
        self.text.push(char);
        self.stream.push((range, char));
    }

    fn end(&mut self) {
        if !self.text.is_empty() {
            self.words.push(Word {
                text: self.text.nfc().collect(),
                range: self.range.clone(),
                continues: self.continues,
            });
            self.text.clear();
        }
        self.continues = false;
    }

    /// Not a letter, or something in place of code.
    fn sign(&mut self, range: Range<usize>, char: char) {
        self.end();
        self.stream.push((range, char));
    }

    /// Ordinary text. `next` follows `char`.
    fn read(&mut self, at: usize, char: char, next: Option<char>) {
        let range = at..at + char.len_utf8();
        let is_next_letter = next.is_some_and(char::is_alphanumeric);
        match char {
            '\'' | '’' if !self.text.is_empty() && is_next_letter => self.push(range, '\''),
            '-' if !self.text.is_empty() && is_next_letter => {
                self.sign(range, char);
                self.continues = true;
            }
            // An invisible place to break a word.
            '\u{ad}' => {}
            _ if char.is_alphanumeric() || is_mark(char) => self.push(range, char),
            _ => self.sign(range, char),
        }
    }
}

/// Belongs to the letter before it.
fn is_mark(char: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&char)
}

/// Passes on every visible character with its place, and a space for what is
/// not text.
fn typst_text(node: &SyntaxNode, start: usize, text: &mut Vec<(usize, char)>) {
    match node.kind() {
        SyntaxKind::Equation | SyntaxKind::Raw | SyntaxKind::RefMarker | SyntaxKind::Link => {
            text.push((start, CODE));
        }
        SyntaxKind::Label | SyntaxKind::LineComment | SyntaxKind::BlockComment => {
            text.push((start, ' '));
        }
        SyntaxKind::Parbreak | SyntaxKind::Linebreak => text.push((start, BREAK)),
        SyntaxKind::Shorthand if node.leaf_text().starts_with("--") => text.push((start, '–')),
        SyntaxKind::Shorthand if node.leaf_text() == "-?" => {}
        SyntaxKind::Text | SyntaxKind::SmartQuote => {
            let chars = node.leaf_text().char_indices();
            text.extend(chars.map(|(at, char)| (start + at, char)));
        }
        _ if node.is_empty() => {}
        _ if node.children().len() == 0 => text.push((start, ' ')),
        _ => {
            let is_apart = matches!(
                node.kind(),
                SyntaxKind::Heading
                    | SyntaxKind::ListItem
                    | SyntaxKind::EnumItem
                    | SyntaxKind::TermItem
                    | SyntaxKind::SetRule
                    | SyntaxKind::ShowRule
                    | SyntaxKind::LetBinding
            ) || (node.kind() == SyntaxKind::FuncCall && !is_inline(node));
            if is_apart {
                text.push((start, BREAK));
            }
            let mut at = start;
            for child in node.children() {
                typst_text(child, at, text);
                at += child.len();
            }
            if is_apart {
                text.push((start, BREAK));
            }
        }
    }
}

/// Whether a function only changes how a part of a sentence looks.
fn is_inline(call: &SyntaxNode) -> bool {
    let name = call.children().next().map(|it| it.leaf_text());
    let names = "emph strong text highlight underline overline strike smallcaps sub super link box";
    name.is_some_and(|name| names.split(' ').any(|it| name == it))
}

fn typst(root: &SyntaxNode, words: &mut Words) {
    let mut text = Vec::new();
    typst_text(root, 0, &mut text);
    for (index, (at, char)) in text.iter().enumerate() {
        words.read(*at, *char, text.get(index + 1).map(|it| it.1));
    }
}

/// Environments without prose.
const NOT_PROSE: &str = "equation align alignat flalign gather multline math displaymath eqnarray \
    tikzpicture pgfpicture axis verbatim Verbatim lstlisting minted comment algorithmic \
    thebibliography filecontents IEEEeqnarray tikzcd forest";

/// Commands whose arguments are not prose.
const SKIPPED: &str = "label input include subfile includegraphics includepdf usepackage \
    RequirePackage documentclass bibliography bibliographystyle addbibresource url nolinkurl path \
    texttt lstinline mintinline newcommand renewcommand providecommand newenvironment \
    renewenvironment newtheorem DeclareMathOperator def let setlength addtolength setcounter \
    addtocounter vspace hspace hypersetup geometry color definecolor pagestyle thispagestyle \
    pagenumbering SI si SIrange qty qtyrange unit num numlist numrange ang ce gls Gls glspl Glspl \
    ac acs acl acp acf acrshort acrlong acrfull newacronym newglossaryentry graphicspath \
    selectlanguage usetikzlibrary tikzset pgfplotsset rule ensuremath hyphenation \
    fontsize lstset lstinputlisting inputminted cline cmidrule setmainfont setsansfont \
    setmonofont tikz pgfmathsetmacro numberwithin theoremstyle captionsetup sisetup makeatletter \
    DeclareUnicodeCharacter linespread bibitem enlargethispage addcontentsline";

/// Commands for parts of a sentence.
const INLINE: &str = "emph textbf textit textsl textsc textrm textsf textup textmd textnormal \
    textcolor underline uline enquote mbox hbox text href";

/// Commands whose arguments are not part of the sentence around them.
const APART: &str = "part chapter section subsection subsubsection paragraph subparagraph caption \
    subcaption captionof footnote footnotetext thanks marginpar todo frametitle framesubtitle item \
    title subtitle author date par newline newpage clearpage";

/// Commands with prose only after some arguments.
const PARTLY: [(&str, usize); 12] = [
    ("href", 1),
    // Checked in its own language.
    ("foreignlanguage", 1),
    ("textcolor", 1),
    ("colorbox", 1),
    ("fcolorbox", 2),
    ("multicolumn", 2),
    ("multirow", 2),
    ("parbox", 1),
    ("raisebox", 1),
    ("resizebox", 2),
    ("scalebox", 1),
    ("rotatebox", 1),
];

fn latex(code: &str, words: &mut Words) {
    let begin = "\\begin{document}";
    let Some(start) = code.find(begin) else {
        return latex_part(code, 0..code.len(), words);
    };
    for command in ["\\title", "\\subtitle"] {
        for (at, _) in code[..start].match_indices(command) {
            let open = at + command.len();
            if let Some(title) = group(code, open) {
                latex_part(code, open + 1..open + 1 + title.len(), words);
                words.end();
            }
        }
    }
    let start = start + begin.len();
    let end = code[start..].find("\\end{document}");
    latex_part(code, start..end.map_or(code.len(), |it| start + it), words);
}

fn latex_part(code: &str, part: Range<usize>, words: &mut Words) {
    let code = &code[..part.end];
    let mut at = part.start;
    // Of the open braces, whether they hold the argument of a command.
    let mut braces = Vec::new();
    let mut after_command = false;
    while let Some(char) = code[at..].chars().next() {
        let next = at + char.len_utf8();
        let was_after_command = std::mem::take(&mut after_command);
        match char {
            '\\' => {
                at = latex_command(code, at, words);
                after_command = words.text.is_empty();
                continue;
            }
            '{' => {
                if was_after_command {
                    words.end();
                }
                braces.push((was_after_command, was_after_command && words.is_apart));
            }
            '}' => {
                let (is_argument, is_apart) = braces.pop().unwrap_or((true, false));
                if is_apart {
                    words.sign(at..next, BREAK);
                }
                if is_argument {
                    words.end();
                    // Another argument may follow.
                    after_command = true;
                }
            }
            // Of a command such as `\\section*`.
            '*' if was_after_command => after_command = true,
            '&' => words.sign(at..next, BREAK),
            '~' => words.sign(at..next, ' '),
            '$' => {
                words.sign(at..next, CODE);
                at = after_formula(code, at);
                continue;
            }
            _ => words.read(at, char, code[next..].chars().next()),
        }
        at = next;
    }
}

/// Behind the formula that starts with a dollar sign at `at`. Without an end,
/// it stops at the next paragraph.
fn after_formula(code: &str, at: usize) -> usize {
    let sign = if code[at..].starts_with("$$") {
        "$$"
    } else {
        "$"
    };
    let start = at + sign.len();
    let mut is_escaped = false;
    for (index, char) in code[start..].char_indices() {
        let here = start + index;
        if !is_escaped && code[here..].starts_with(sign) {
            return here + sign.len();
        }
        if code[here..].starts_with("\n\n") {
            return here;
        }
        is_escaped = char == '\\' && !is_escaped;
    }
    code.len()
}

/// Behind up to `count` arguments in braces, with all options.
fn after_arguments(code: &str, mut at: usize, mut count: usize) -> usize {
    loop {
        let rest = code[at..].trim_start_matches([' ', '*']);
        let start = code.len() - rest.len();
        if rest.starts_with('[') {
            let Some(end) = rest.find(']') else { return at };
            at = start + end + 1;
        } else if count > 0 && rest.starts_with('{') {
            let Some(inside) = group(code, start) else {
                return at;
            };
            at = start + inside.len() + 2;
            count -= 1;
        } else {
            return at;
        }
    }
}

/// Reads the command at `at` and returns where the text goes on.
fn latex_command(code: &str, at: usize, words: &mut Words) -> usize {
    let rest = &code[at + 1..];
    let Some(first) = rest.chars().next() else {
        words.end();
        return at + 1;
    };
    if !first.is_ascii_alphabetic() {
        let after = at + 1 + first.len_utf8();
        let close = match first {
            // Places to break a word.
            '-' | '/' => return after,
            '(' => "\\)",
            '[' => "\\]",
            '\\' => {
                words.sign(at..after, BREAK);
                return after_arguments(code, after, 0);
            }
            _ => {
                if let Some(mark) = mark_of(first)
                    && let Some(end) = accent(code, at, after, mark, words)
                {
                    return end;
                }
                let sign = match first {
                    '%' | '&' | '$' | '#' | '_' | '{' | '}' => first,
                    _ => ' ',
                };
                words.sign(at..after, sign);
                return after;
            }
        };
        words.sign(at..after, CODE);
        let end = code[after..].find(close);
        return end.map_or(code.len(), |it| after + it + close.len());
    }
    let length = rest.find(|it: char| !it.is_ascii_alphabetic());
    let name = &rest[..length.unwrap_or(rest.len())];
    let after = at + 1 + name.len();
    if let Some(letter) = letter_of(name) {
        let rest = &code[after..];
        let end = match rest.strip_prefix("{}") {
            Some(_) => after + 2,
            None => after + usize::from(rest.starts_with(' ')),
        };
        for char in letter.chars() {
            words.push(at..end, char);
        }
        return end;
    }
    if name.len() == 1
        && let Some(mark) = mark_of(first)
        && let Some(end) = accent(code, at, after, mark, words)
    {
        return end;
    }
    words.end();
    let has = |list: &str, name: &str| list.split_whitespace().any(|it| it == name);
    words.is_apart = has(APART, name);
    if words.is_apart || matches!(name, "begin" | "end") {
        words.sign(at..after, BREAK);
    } else if name != "label" && !has(INLINE, name) {
        words.sign(at..after, CODE);
    }
    if name == "begin" {
        let Some(environment) = group(code, after) else {
            return after;
        };
        let inside = after + environment.len() + 2;
        if has(NOT_PROSE, environment.trim_end_matches('*')) {
            // A formula belongs to the sentence around it.
            words.stream.pop();
            words.sign(at..after, CODE);
            let close = format!("\\end{{{environment}}}");
            let end = code[inside..].find(&close);
            return end.map_or(code.len(), |it| inside + it + close.len());
        }
        let count = match environment {
            "frame" | "block" | "alertblock" | "exampleblock" => 0,
            _ => usize::MAX,
        };
        return after_arguments(code, inside, count);
    }
    if name == "verb" {
        let start = after + usize::from(code[after..].starts_with('*'));
        let mut chars = code[start..].chars();
        let end = chars.next().and_then(|sign| {
            let start = start + sign.len_utf8();
            Some(start + code[start..].find(sign)? + sign.len_utf8())
        });
        return end.unwrap_or(after);
    }
    let lower = name.to_lowercase();
    if has(SKIPPED, name)
        || name == "end"
        || lower.contains("cite")
        || (lower.ends_with("ref") && name != "href")
    {
        // `\hyperref[label]{text}`
        let count = if name == "hyperref" { 0 } else { usize::MAX };
        return after_arguments(code, after, count);
    }
    if name == "item" {
        return after;
    }
    let skipped = PARTLY.iter().find(|it| it.0 == name).map_or(0, |it| it.1);
    after_arguments(code, after, skipped)
}

fn letter_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "ss" => "ß",
        "o" => "ø",
        "O" => "Ø",
        "l" => "ł",
        "L" => "Ł",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "aa" => "å",
        "AA" => "Å",
        "i" => "i",
        "j" => "j",
        _ => return None,
    })
}

/// The mark that a command such as `\"` puts on a letter.
fn mark_of(command: char) -> Option<char> {
    Some(match command {
        '`' => '\u{300}',
        '\'' => '\u{301}',
        '^' => '\u{302}',
        '~' => '\u{303}',
        '=' => '\u{304}',
        'u' => '\u{306}',
        '.' => '\u{307}',
        '"' => '\u{308}',
        'r' => '\u{30a}',
        'H' => '\u{30b}',
        'v' => '\u{30c}',
        'd' => '\u{323}',
        'c' => '\u{327}',
        'k' => '\u{328}',
        'b' => '\u{331}',
        _ => return None,
    })
}

/// Reads the letter at `start` that gets the mark of the command at `at`.
fn accent(code: &str, at: usize, start: usize, mark: char, words: &mut Words) -> Option<usize> {
    let rest = code[start..].trim_start_matches(' ');
    let from = code.len() - rest.len();
    let (letter, end) = match group(code, from) {
        Some(inside) => (inside.trim(), from + inside.len() + 2),
        None => {
            let length = match rest.strip_prefix('\\') {
                Some(rest) => 1 + rest.chars().next()?.len_utf8(),
                None => rest.chars().next()?.len_utf8(),
            };
            (&rest[..length], from + length)
        }
    };
    let mut letters = letter.trim_start_matches('\\').chars();
    let first = letters.next().filter(|it| it.is_alphabetic())?;
    words.push(at..end, first);
    words.push(at..end, mark);
    for char in letters {
        words.push(at..end, char);
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, language: &str) -> String {
        let words = words(text, language).into_iter();
        let words = words.map(|it| {
            assert!(text.get(it.range.clone()).is_some(), "{it:?}");
            format!("{}{}", if it.continues { "-" } else { "" }, it.text)
        });
        words.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn finds_prose_in_latex() {
        let check = |text, expected| assert_eq!(read(text, "latex"), expected, "{text}");
        check(
            "\\documentclass{article}\\newcommand{\\x}{no}\\title{The Title}\n\\begin{document}\n\
             \\section[no]{Start}\\label{sec:no} Some \\textbf{bold}er text.% no\n\\end{document} no",
            "The Title Start Some bold er text",
        );
        check(
            "G\\\"odel, Erd\\H{o}s, \\'{e}t\\'e, Stra\\ss e, na\\\"{\\i}ve, \\v{S}koda, \\AA ngstr\\\"om",
            "Gödel Erdős été Straße naïve Škoda Ångström",
        );
        check(
            "Don't $x no$ \\(no\\) \\[no\\] $$no$$ a well-known \\cite[p. no]{no} 5\\,\\% \\\\[2pt] fact--yes",
            "Don't a well -known 5 fact yes",
        );
        check(
            "\\begin{align*} no \\end{align*} \\begin{tabular}{lcr} one & two \\end{tabular} \
             \\href{https://no}{link} \\verb|no| \\footnote{Note}s \\begin{figure}[ht]\\includegraphics[width=1cm]{no}\
             \\caption{A cat}\\end{figure}",
            "one two link Note s A cat",
        );
        check("a {b}c \\emph{d}{e} 5 $ open\n\nnext", "a bc d e 5 next");
        check("\\", "");
    }

    #[test]
    fn finds_prose_in_typst() {
        let check = |text, expected| assert_eq!(read(text, "typst"), expected, "{text}");
        check(
            "#set text(lang: \"en\")\n= The Title <no>\nDon't *bold*, $no$ `no` @no[page] well-known // no\n",
            "The Title Don't bold page well -known",
        );
        check(
            "#let no = 1\n#figure(image(\"no.png\"), caption: [A cat's tail]) https://no.no Über-?mut",
            "A cat's tail Übermut",
        );
    }

    #[test]
    fn counts() {
        let words = words("A well-known fact", "latex");
        assert_eq!(
            Count::all(&words),
            Count {
                words: 3,
                characters: 14
            }
        );
        assert_eq!(Count::of(&words, 7..12).words, 1);
    }
}
