//! Code listings and algorithms. A listing is code as it is, coloured by
//! its language, with line numbers and marked lines; LaTeX gets the
//! package listings, and Typst its own raw blocks. An algorithm is steps
//! in words, indented as typed, with keywords in bold and formulas between
//! dollars; LaTeX gets algorithm and algpseudocode, Typst needs nothing.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, Language, Need,
    diagram::with_formulas,
    table::{add, escape_latex, escape_typst, is_typst_label},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Code of a programming language, shown as it is.
    #[default]
    Code,
    /// Steps in words, such as "for each x in A do".
    Algorithm,
}

/// The programming languages offered: the name shown, Typst's name, and
/// the name in LaTeX's package listings if it knows it.
pub const LANGUAGES: [(&str, &str, Option<&str>); 16] = [
    ("Python", "python", Some("Python")),
    ("R", "r", Some("R")),
    ("Stata", "stata", None),
    ("MATLAB", "matlab", Some("Matlab")),
    ("Julia", "julia", None),
    ("C", "c", Some("C")),
    ("C++", "cpp", Some("C++")),
    ("Java", "java", Some("Java")),
    ("JavaScript", "js", None),
    ("Rust", "rust", None),
    ("SQL", "sql", Some("SQL")),
    ("Shell", "bash", Some("bash")),
    ("HTML", "html", Some("HTML")),
    ("LaTeX", "latex", Some("[LaTeX]TeX")),
    ("Haskell", "haskell", Some("Haskell")),
    ("Plain text", "", None),
];

/// Words that are bold in an algorithm, as in most textbooks.
const KEYWORDS: [&str; 18] = [
    "if",
    "then",
    "else",
    "elif",
    "for",
    "each",
    "all",
    "do",
    "while",
    "repeat",
    "until",
    "return",
    "function",
    "procedure",
    "end",
    "break",
    "continue",
    "input",
];

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn one() -> u32 {
    1
}

fn is_one(it: &u32) -> bool {
    *it == 1
}

fn yes() -> bool {
    true
}

fn is_yes(it: &bool) -> bool {
    *it
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: Kind,
    /// Typst's name of the programming language, from [`LANGUAGES`];
    /// empty for plain text. Not used for algorithms.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// The code, or the steps of the algorithm, one on each line. Spaces
    /// or tabs in front of a step indent it.
    pub text: String,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub numbers: bool,
    /// The number of the first line.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub first: u32,
    /// Lines to mark, by their numbers as shown, such as `3-5, 8`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub marked: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            kind: Kind::Code,
            language: "python".into(),
            text: String::new(),
            numbers: true,
            first: 1,
            marked: String::new(),
            caption: String::new(),
            label: String::new(),
        }
    }
}

/// The numbers in `3-5, 8`, in order and each once. What is not a number
/// or a range is left out; a range has at most 10,000 lines.
pub fn line_numbers(text: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    for part in text
        .split([',', ';', ' '])
        .filter(|it| !it.trim().is_empty())
    {
        let (from, to) = part.split_once(['-', '–']).unwrap_or((part, part));
        let (Ok(from), Ok(to)) = (from.trim().parse::<u32>(), to.trim().parse::<u32>()) else {
            continue;
        };
        if from <= to && to - from <= 10_000 {
            numbers.extend(from..=to);
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// The steps of an algorithm with their depth: the smallest indentation
/// that is used counts as one level; a tab is four spaces.
fn steps(text: &str) -> Vec<(usize, &str)> {
    let width = |line: &str| -> usize {
        line.chars()
            .take_while(|it| it.is_whitespace())
            .map(|it| if it == '\t' { 4 } else { 1 })
            .sum()
    };
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let unit = lines
        .iter()
        .filter(|it| !it.trim().is_empty())
        .map(|it| width(it))
        .filter(|it| *it > 0)
        .min()
        .unwrap_or(1);
    lines
        .iter()
        .map(|line| (width(line) / unit, line.trim()))
        .collect()
}

/// A step with its keywords made bold by `bold`, the rest escaped, and
/// formulas between dollars as they are.
fn step_text(step: &str, escape: fn(&str) -> String, bold: fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut in_formula = false;
    for (index, part) in step.split('$').enumerate() {
        if index > 0 {
            in_formula = !in_formula;
        }
        // A dollar without its partner is text.
        let is_last = index == step.split('$').count() - 1;
        if in_formula && !is_last {
            out.push('$');
            out.push_str(part);
            out.push('$');
            continue;
        }
        if in_formula {
            out.push_str(&with_formulas(&format!("${part}"), escape));
            continue;
        }
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            if KEYWORDS.contains(&word.as_str()) {
                out.push_str(&bold(word));
            } else if !word.is_empty() {
                out.push_str(&escape(word));
            }
            word.clear();
        };
        for char in part.chars() {
            if char.is_alphanumeric() || char == '_' {
                word.push(char);
            } else {
                flush(&mut word, &mut out);
                match char {
                    ' ' => out.push(' '),
                    other => out.push_str(&escape(&other.to_string())),
                }
            }
        }
        flush(&mut word, &mut out);
    }
    out
}

fn typst_string(text: &str) -> String {
    let mut out = String::from("\"");
    for char in text.chars() {
        match char {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Letters that LaTeX's listings cannot take as they are with pdfLaTeX.
const LITERATE: [(char, &str); 30] = [
    ('á', "\\'a"),
    ('é', "\\'e"),
    ('í', "\\'i"),
    ('ó', "\\'o"),
    ('ú', "\\'u"),
    ('à', "\\`a"),
    ('è', "\\`e"),
    ('ì', "\\`i"),
    ('ò', "\\`o"),
    ('ù', "\\`u"),
    ('ä', "\\\"a"),
    ('ë', "\\\"e"),
    ('ï', "\\\"i"),
    ('ö', "\\\"o"),
    ('ü', "\\\"u"),
    ('â', "\\^a"),
    ('ê', "\\^e"),
    ('î', "\\^i"),
    ('ô', "\\^o"),
    ('û', "\\^u"),
    ('ç', "\\c{c}"),
    ('ñ', "\\~n"),
    ('ß', "\\ss{}"),
    ('Á', "\\'A"),
    ('É', "\\'E"),
    ('Ä', "\\\"A"),
    ('Ö', "\\\"O"),
    ('Ü', "\\\"U"),
    ('Ç', "\\c{C}"),
    ('€', "\\euro{}"),
];

impl Listing {
    fn label_for_typst(&self, lost: &mut Vec<String>) -> String {
        if self.label.is_empty() {
            String::new()
        } else if is_typst_label(&self.label) {
            format!(" <{}>", self.label)
        } else {
            lost.push(tr!(
                "Typst cannot use {label} as a label: only letters, digits and the signs - _ : . are allowed",
                label = self.label.clone()
            ));
            String::new()
        }
    }

    fn marked_numbers(&self) -> Vec<u32> {
        line_numbers(&self.marked)
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let label = self.label_for_typst(&mut lost);
        let caption = if self.caption.is_empty() {
            String::new()
        } else {
            format!("  caption: [{}],\n", escape_typst(&self.caption))
        };
        let marked: Vec<String> = self.marked_numbers().iter().map(u32::to_string).collect();
        let marked = format!(
            "({})",
            marked.join(", ") + if marked.len() == 1 { "," } else { "" }
        );
        let text = match self.kind {
            Kind::Code => {
                let number = if self.numbers {
                    "box(width: 2em, align(right, text(fill: gray, size: 0.8em)[#number])) + h(0.8em) + "
                } else {
                    ""
                };
                format!(
                    "#[\n  #let marked = {marked}\n  #show raw.line: it => {{\n    \
                     let number = it.number + {first} - 1\n    \
                     let fill = if number in marked {{ yellow.lighten(60%) }}\n    \
                     {number}box(width: 1fr, fill: fill, outset: (y: 0.2em), it.body)\n  \
                     }}\n  #show figure: set figure.caption(position: top)\n  \
                     #figure(\n    raw(block: true, lang: {lang}, {code}),\n    \
                     kind: raw,\n{caption}  ){label}\n]\n",
                    first = self.first.max(1),
                    lang = typst_string(&self.language),
                    code = typst_string(self.text.trim_end_matches(['\n', '\r'])),
                    caption = caption.replace("  caption", "    caption"),
                )
            }
            Kind::Algorithm => {
                let marked = self.marked_numbers();
                let mut rows = Vec::new();
                for (index, (depth, step)) in steps(&self.text).into_iter().enumerate() {
                    let number = u32::try_from(index).unwrap_or(0) + self.first.max(1);
                    let shown = if self.numbers {
                        format!("align(right, text(size: 0.8em)[{number}:])")
                    } else {
                        "[]".into()
                    };
                    let indent = if depth > 0 {
                        format!("#h({}em)", depth as f32 * 1.5)
                    } else {
                        String::new()
                    };
                    let body = step_text(step, escape_typst, |it| format!("*{it}*"));
                    let fill = if marked.contains(&number) {
                        ", fill: yellow.lighten(60%)"
                    } else {
                        ""
                    };
                    rows.push(format!(
                        "    {shown}, box(width: 100%, outset: (y: 0.25em){fill})[{indent}{body}],\n"
                    ));
                }
                let width = if self.numbers { "2.2em" } else { "0em" };
                format!(
                    "#show figure.where(kind: \"algorithm\"): set figure.caption(position: top)\n\
                     #figure(\n  kind: \"algorithm\",\n  supplement: [{supplement}],\n{caption}  \
                     align(left, block(width: 100%, stroke: (y: 0.5pt), inset: (y: 0.5em), grid(\n    \
                     columns: ({width}, 1fr),\n    column-gutter: 0.6em,\n    row-gutter: 0.65em,\n{rows}  \
                     ))),\n){label}\n",
                    // As LaTeX's package algorithm calls it.
                    supplement = "Algorithm",
                    rows = rows.concat(),
                )
            }
        };
        Code {
            text,
            needs: Vec::new(),
            lost,
        }
    }

    fn latex(&self) -> Code {
        let mut needs = Vec::new();
        let mut lost = Vec::new();
        let marked = self.marked_numbers();
        let text = match self.kind {
            Kind::Code => {
                add(&mut needs, Need::package("listings"));
                add(&mut needs, Need::package("xcolor"));
                let mut options = Vec::new();
                match LANGUAGES.iter().find(|it| it.1 == self.language) {
                    Some((_, _, Some(name))) => options.push(format!("language={{{name}}}")),
                    Some((shown, _, None)) if !self.language.is_empty() => {
                        lost.push(tr!(
                            "LaTeX's package listings does not know {language}, so its code is not coloured there",
                            language = *shown
                        ));
                    }
                    _ => {}
                }
                // A name for the marks of this listing alone.
                let name = listing_name(&self.label, &self.text);
                let mut before = String::new();
                if self.numbers || !marked.is_empty() {
                    options.push("numbers=left".into());
                    if self.first.max(1) != 1 {
                        options.push(format!("firstnumber={}", self.first.max(1)));
                    }
                    let size = if self.numbers {
                        "\\footnotesize\\color{gray}"
                    } else {
                        ""
                    };
                    // Without numbers, the mark gets none, and the number
                    // that listings gives after it is swallowed.
                    let number = if self.numbers {
                        ""
                    } else {
                        "{}\\csname @gobble\\endcsname"
                    };
                    if marked.is_empty() {
                        options.push(format!("numberstyle={{{size}}}"));
                    } else {
                        before.push_str(MARK_COMMAND);
                        for number in &marked {
                            before.push_str(&format!(
                                "\\expandafter\\def\\csname reamlisting@{name}@{number}\\endcsname{{}}\n"
                            ));
                        }
                        options.push(format!(
                            "numberstyle={{{size}\\csname reamlisting@mark\\endcsname{{{name}}}{number}}}"
                        ));
                    }
                }
                options.extend(
                    [
                        "basicstyle=\\ttfamily\\small",
                        "keywordstyle=\\bfseries\\color{blue!60!black}",
                        "commentstyle=\\itshape\\color{gray}",
                        "stringstyle=\\color{red!60!black}",
                        "showstringspaces=false",
                        "columns=fullflexible",
                        "keepspaces=true",
                        "breaklines=true",
                        "tabsize=4",
                    ]
                    .map(String::from),
                );
                let code = self.text.trim_end_matches(['\n', '\r']).replace('\r', "");
                let letters: Vec<_> = LITERATE
                    .iter()
                    .filter(|(letter, _)| code.contains(*letter))
                    .map(|(letter, written)| format!("{{{letter}}}{{{{{written}}}}}1"))
                    .collect();
                if !letters.is_empty() {
                    options.push("extendedchars=true".into());
                    options.push(format!("literate={}", letters.join(" ")));
                    if code.contains('€') {
                        add(&mut needs, Need::package("eurosym"));
                    }
                }
                let others: String = code
                    .chars()
                    .filter(|it| !it.is_ascii() && !LITERATE.iter().any(|(letter, _)| letter == it))
                    .take(5)
                    .collect();
                if !others.is_empty() {
                    lost.push(tr!(
                        "pdfLaTeX's listings cannot show {letters} in code; XeLaTeX and LuaLaTeX may",
                        letters = others
                    ));
                }
                if !self.caption.is_empty() {
                    // listings reads `[…]` in a caption as a short caption.
                    let caption = escape_latex(&self.caption)
                        .replace('[', "{[}")
                        .replace(']', "{]}");
                    options.push(format!("caption={{{caption}}}"));
                }
                if !self.label.is_empty() {
                    options.push(format!("label={{{}}}", self.label));
                }
                // The environment ends at the first line that ends it.
                let code = if code.contains("\\end{lstlisting}") {
                    lost.push(tr!(
                        "LaTeX ends a listing at \\end{lstlisting}, so it is written with a space: \\end {lstlisting}"
                    )
                    .to_owned());
                    code.replace("\\end{lstlisting}", "\\end {lstlisting}")
                } else {
                    code
                };
                format!(
                    "{before}\\begin{{lstlisting}}[{}]\n{code}\n\\end{{lstlisting}}\n",
                    options.join(",\n  ")
                )
            }
            Kind::Algorithm => {
                add(&mut needs, Need::package("algorithm"));
                add(&mut needs, Need::package("algpseudocode"));
                let mut lines = Vec::new();
                if !self.caption.is_empty() {
                    lines.push(format!("\\caption{{{}}}", escape_latex(&self.caption)));
                }
                if !self.label.is_empty() {
                    lines.push(format!("\\label{{{}}}", self.label));
                }
                let numbers = if self.numbers { "[1]" } else { "" };
                lines.push(format!("\\begin{{algorithmic}}{numbers}"));
                if self.numbers && self.first.max(1) != 1 {
                    lines.push(format!("\\setcounter{{ALG@line}}{{{}}}", self.first - 1));
                }
                if !marked.is_empty() {
                    add(&mut needs, Need::package("xcolor"));
                }
                for (index, (depth, step)) in steps(&self.text).into_iter().enumerate() {
                    let number = u32::try_from(index).unwrap_or(0) + self.first.max(1);
                    let indent = if depth > 0 {
                        format!("\\hspace*{{\\dimexpr\\algorithmicindent*{depth}\\relax}}")
                    } else {
                        String::new()
                    };
                    let body = step_text(step, escape_latex, |it| format!("\\textbf{{{it}}}"));
                    let body = if marked.contains(&number) {
                        format!(
                            "\\makebox[0pt][l]{{\\color{{yellow!40}}\\rule[-0.3\\baselineskip]{{\\linewidth}}{{1.05\\baselineskip}}}}{indent}{body}"
                        )
                    } else {
                        format!("{indent}{body}")
                    };
                    lines.push(format!("  \\State {body}"));
                }
                lines.push("\\end{algorithmic}".into());
                format!(
                    "\\begin{{algorithm}}\n{}\n\\end{{algorithm}}\n",
                    lines.join("\n")
                )
            }
        };
        Code { text, needs, lost }
    }
}

/// Draws the mark behind a marked line: listings sets the line's number
/// through this, before the line, with the number as last argument.
const MARK_COMMAND: &str = "\\makeatletter\n\\providecommand\\reamlisting@mark[2]{%\n  \
\\ifcsname reamlisting@#1@\\the\\value{lstnumber}\\endcsname\n    \
\\makebox[0pt][l]{\\hspace{\\lst@numbersep}\\color{yellow!40}\\rule[-0.3\\baselineskip]{\\linewidth}{1.05\\baselineskip}}%\n  \
\\fi#2}\n\\makeatother\n";

/// Letters only, so that it can be part of a command's name: from the
/// label, or else from the code.
fn listing_name(label: &str, code: &str) -> String {
    let from_label: String = label.chars().filter(char::is_ascii_alphabetic).collect();
    if !from_label.is_empty() {
        return from_label;
    }
    let hash = code
        .bytes()
        .fold(5381u32, |hash, it| hash.wrapping_mul(33) ^ u32::from(it));
    (0..6)
        .map(|it| char::from(b'a' + ((hash >> (it * 5)) % 26) as u8))
        .collect()
}

impl Creator for Listing {
    const KIND: &'static str = "listing";

    fn name() -> &'static str {
        tr!("listing creator")
    }

    fn write(&self, language: Language) -> Code {
        match language {
            Language::Typst => self.typst(),
            Language::Latex => self.latex(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_lines_are_read() {
        assert_eq!(line_numbers("3-5, 8"), [3, 4, 5, 8]);
        assert_eq!(line_numbers(" 8;2 2–3 x 9-7"), [2, 3, 8]);
        assert!(line_numbers("1-99999").is_empty());
    }

    #[test]
    fn steps_are_indented_as_typed() {
        let text = "for each x do\n    if x > m then\n        m = x\n\treturn m\n";
        assert_eq!(
            steps(text),
            [
                (0, "for each x do"),
                (1, "if x > m then"),
                (2, "m = x"),
                (1, "return m")
            ]
        );
    }

    #[test]
    fn keywords_are_bold_and_formulas_stay() {
        let latex = step_text("if $x_1 > m$ then m_2 & 5%", escape_latex, |it| {
            format!("\\textbf{{{it}}}")
        });
        assert_eq!(
            latex,
            "\\textbf{if} $x_1 > m$ \\textbf{then} m\\_2 \\& 5\\%"
        );
        let typst = step_text("return $x$ #", escape_typst, |it| format!("*{it}*"));
        assert_eq!(typst, "*return* $x$ \\#");
        // A dollar alone is text.
        let alone = step_text("pay $5", escape_latex, |it| it.to_owned());
        assert_eq!(alone, "pay \\$5");
    }

    #[test]
    fn code_is_written_for_both_languages() {
        let listing = Listing {
            text: "print(\"café\")\n".into(),
            marked: "1".into(),
            caption: "Hello".into(),
            label: "lst:hello".into(),
            ..Listing::default()
        };
        let typst = listing.typst();
        assert!(typst.text.contains("lang: \"python\""), "{}", typst.text);
        assert!(
            typst.text.contains("\"print(\\\"café\\\")\""),
            "{}",
            typst.text
        );
        assert!(typst.text.contains("<lst:hello>"), "{}", typst.text);
        let latex = listing.latex();
        assert!(latex.text.contains("language={Python}"), "{}", latex.text);
        assert!(latex.text.contains("{é}{{\\'e}}1"), "{}", latex.text);
        assert!(
            latex.text.contains("reamlisting@lsthello@1"),
            "{}",
            latex.text
        );
        assert!(latex.lost.is_empty(), "{:?}", latex.lost);

        let rust = Listing {
            language: "rust".into(),
            text: "fn main() {}".into(),
            ..Listing::default()
        };
        assert_eq!(rust.latex().lost.len(), 1);
    }
}
