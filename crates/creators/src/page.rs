//! The design of the pages of a document: paper and margins, the font, the
//! line spacing, headers and footers, the look of headings, and a title
//! page. It is written to a file of its own, which the main file uses after
//! its own settings, so that it wins over them:
//!
//! - LaTeX: `\input{created/page}` at the end of the preamble, with the
//!   packages it needs in the preamble, as for the other creators. The size
//!   of the text is an option of `\documentclass`, which is changed there.
//! - Typst: `#import "created/page.typ": page-design` and `#show: page-design`
//!   before the first content, after the file's own `set` and `show` rules.
//!
//! A title page is a command, `\reamtitlepage` or `#title-page()`, put
//! where the document starts.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, Language, Need,
    table::{add, escape_latex, escape_typst, number},
};

/// Typst comes without a sans serif. This one is free, and Ream offers to
/// download it from Google Fonts when a document names it.
const SANS: &str = "\"Source Sans 3\"";

/// The file in the folder of created files, without its ending.
pub const FILE: &str = "page";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    #[default]
    A4,
    A5,
    Letter,
}

impl Paper {
    pub const ALL: [Self; 3] = [Self::A4, Self::A5, Self::Letter];

    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::Letter => "Letter",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Font {
    /// Computer Modern, as LaTeX has it, and Typst's New Computer Modern.
    #[default]
    Modern,
    /// Libertinus Serif, Typst's own font.
    Libertinus,
    /// The sans serif of Computer Modern in LaTeX; Source Sans 3 in Typst.
    Sans,
}

impl Font {
    pub const ALL: [Self; 3] = [Self::Modern, Self::Libertinus, Self::Sans];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spacing {
    #[default]
    Single,
    OneHalf,
    Double,
}

impl Spacing {
    pub const ALL: [Self; 3] = [Self::Single, Self::OneHalf, Self::Double];

    /// For setspace's `\setstretch`.
    fn stretch(self) -> &'static str {
        match self {
            Self::Single => "1",
            Self::OneHalf => "1.5",
            Self::Double => "2",
        }
    }

    /// Typst's `leading`, about as far apart as in LaTeX.
    fn leading(self) -> &'static str {
        match self {
            Self::Single => "0.65em",
            Self::OneHalf => "1.1em",
            Self::Double => "1.6em",
        }
    }
}

/// What a header or footer has on its left, in its middle and on its right.
/// `{page}`, `{chapter}` and `{title}` stand for the page number, the
/// chapter or top heading it is in, and the title of the document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub left: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub center: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub right: String,
}

impl Line {
    pub fn is_empty(&self) -> bool {
        [&self.left, &self.center, &self.right]
            .iter()
            .all(|it| it.trim().is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitlePage {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// Such as "A thesis submitted for the degree of Master of Science".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub supervisor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub institution: String,
    /// Empty for the day the document is built.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageDesign {
    #[serde(default, skip_serializing_if = "is_default")]
    pub paper: Paper,
    /// Top, bottom, inner and outer margins, in centimetres. Inner is left
    /// on one-sided pages.
    pub margins: [f32; 4],
    /// Left and right pages differ: margins and headers are mirrored.
    #[serde(default, skip_serializing_if = "is_default")]
    pub two_sided: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub font: Font,
    /// In points: 10, 11 or 12.
    pub size: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spacing: Spacing,
    #[serde(default, skip_serializing_if = "Line::is_empty")]
    pub header: Line,
    #[serde(default, skip_serializing_if = "Line::is_empty")]
    pub footer: Line,
    /// Headings in the sans serif.
    #[serde(default, skip_serializing_if = "is_default")]
    pub sans_headings: bool,
    /// Six hexadecimal digits, for headings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_page: Option<TitlePage>,
}

impl Default for PageDesign {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            margins: [2.5, 2.5, 2.5, 2.5],
            two_sided: false,
            font: Font::Modern,
            size: 11,
            spacing: Spacing::Single,
            header: Line::default(),
            footer: Line {
                center: "{page}".into(),
                ..Line::default()
            },
            sans_headings: false,
            heading_color: None,
            title_page: None,
        }
    }
}

/// A margin within reason, in centimetres.
fn margin(value: f32) -> String {
    let value = if value.is_finite() {
        value.clamp(0.5, 8.0)
    } else {
        2.5
    };
    format!("{}cm", number(value))
}

/// Text in a Typst string.
fn typst_string(text: &str) -> String {
    text.trim().replace('\\', "\\\\").replace('"', "\\\"")
}

/// `escape` keeps no spaces at the ends; these are kept.
fn spaced(text: &str, escape: fn(&str) -> String) -> String {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len().max(start);
    format!("{}{}{}", &text[..start], escape(text), &text[end..])
}

fn hex(color: &Option<String>) -> Option<String> {
    let hex = color
        .as_deref()?
        .trim()
        .trim_start_matches('#')
        .to_ascii_uppercase();
    (hex.len() == 6 && hex.chars().all(|it| it.is_ascii_hexdigit())).then_some(hex)
}

impl PageDesign {
    pub fn size(&self) -> u32 {
        self.size.clamp(10, 12)
    }

    fn title(&self) -> &str {
        self.title_page.as_ref().map_or("", |it| it.title.trim())
    }

    /// A text of a header or footer, with its places filled in.
    fn typst_slot(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text.trim();
        while let Some(start) = rest.find('{') {
            out.push_str(&spaced(&rest[..start], escape_typst));
            let after = &rest[start..];
            let (place, length) = match () {
                () if after.starts_with("{page}") => ("#counter(page).display()", 6),
                () if after.starts_with("{chapter}") => ("#ream-chapter()", 9),
                () if after.starts_with("{title}") => {
                    out.push_str(&escape_typst(self.title()));
                    rest = &after[7..];
                    continue;
                }
                () => ("\\{", 1),
            };
            out.push_str(place);
            rest = &after[length..];
        }
        out.push_str(&spaced(rest, escape_typst));
        out
    }

    fn latex_slot(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text.trim();
        while let Some(start) = rest.find('{') {
            out.push_str(&spaced(&rest[..start], escape_latex));
            let after = &rest[start..];
            let (place, length) = match () {
                () if after.starts_with("{page}") => ("\\thepage{}".to_owned(), 6),
                () if after.starts_with("{chapter}") => ("\\nouppercase{\\leftmark}".to_owned(), 9),
                () if after.starts_with("{title}") => (escape_latex(self.title()), 7),
                () => ("\\{".to_owned(), 1),
            };
            out.push_str(&place);
            rest = &after[length..];
        }
        out.push_str(&spaced(rest, escape_latex));
        out
    }

    fn typst_line(&self, line: &Line) -> String {
        let (left, center, right) = (
            self.typst_slot(&line.left),
            self.typst_slot(&line.center),
            self.typst_slot(&line.right),
        );
        let grid = |left: &str, right: &str| {
            format!(
                "grid(columns: (1fr, auto, 1fr), align(left)[{left}], align(center)[{center}], align(right)[{right}])"
            )
        };
        if self.two_sided {
            // Left pages have left and right the other way round.
            format!(
                "if calc.even(here().page()) {{ {} }} else {{ {} }}",
                grid(&right, &left),
                grid(&left, &right)
            )
        } else {
            grid(&left, &right)
        }
    }

    fn typst(&self) -> Code {
        let [top, bottom, inner, outer] = self.margins.map(margin);
        let (inner_name, outer_name) = if self.two_sided {
            ("inside", "outside")
        } else {
            ("left", "right")
        };
        let font = match self.font {
            Font::Modern => "\"New Computer Modern\"",
            Font::Libertinus => "\"Libertinus Serif\"",
            Font::Sans => SANS,
        };
        let mut lines = vec![
            "// The design of the pages, from Ream's page design. It comes after the".to_owned(),
            "// main file's own settings, so these win.".to_owned(),
            "// The top heading of the page, or else the one before it.".to_owned(),
            "#let ream-chapter() = context {".to_owned(),
            "  let page = here().page()".to_owned(),
            "  let before = query(heading.where(level: 1)).filter(it => it.location().page() <= page)".to_owned(),
            "  if before.len() > 0 { before.last().body }".to_owned(),
            "}".to_owned(),
            "#let page-design(body) = {".to_owned(),
            format!(
                "  set page(paper: \"{}\", margin: (top: {top}, bottom: {bottom}, {inner_name}: {inner}, {outer_name}: {outer}))",
                match self.paper {
                    Paper::A4 => "a4",
                    Paper::A5 => "a5",
                    Paper::Letter => "us-letter",
                }
            ),
            format!("  set text(font: {font}, size: {}pt)", self.size()),
            format!("  set par(leading: {})", self.spacing.leading()),
        ];
        if let Some(page) = &self.title_page {
            let mut info = vec![format!("title: \"{}\"", typst_string(&page.title))];
            if !page.author.trim().is_empty() {
                info.push(format!("author: \"{}\"", typst_string(&page.author)));
            }
            lines.push(format!("  set document({})", info.join(", ")));
        }
        for (name, line) in [("header", &self.header), ("footer", &self.footer)] {
            if line.is_empty() {
                lines.push(format!("  set page({name}: none)"));
            } else {
                lines.push(format!(
                    "  set page({name}: context {{ {} }})",
                    self.typst_line(line)
                ));
            }
        }
        let mut heading = Vec::new();
        if self.sans_headings {
            heading.push(format!("font: {SANS}"));
        }
        if let Some(hex) = hex(&self.heading_color) {
            heading.push(format!("fill: rgb(\"#{hex}\")"));
        }
        if !heading.is_empty() {
            lines.push(format!("  show heading: set text({})", heading.join(", ")));
        }
        lines.push("  body".into());
        lines.push("}".into());
        if let Some(page) = &self.title_page {
            lines.push(String::new());
            lines.push(self.typst_title_page(page));
        }
        Code {
            text: lines.join("\n") + "\n",
            needs: Vec::new(),
            lost: Vec::new(),
        }
    }

    fn typst_title_page(&self, page: &TitlePage) -> String {
        let text = |it: &str| escape_typst(it.trim());
        let mut parts = vec![
            "#let title-page() = page(header: none, footer: none, align(center)[".to_owned(),
            "  #v(3cm)".to_owned(),
            format!("  #text(24pt, strong[{}])", text(&page.title)),
        ];
        if !page.subtitle.trim().is_empty() {
            parts.push("  #v(0.5cm)".into());
            parts.push(format!("  #text(16pt)[{}]", text(&page.subtitle)));
        }
        if !page.author.trim().is_empty() {
            parts.push("  #v(2cm)".into());
            parts.push(format!("  #text(14pt)[{}]", text(&page.author)));
        }
        parts.push("  #v(1fr)".into());
        for part in [&page.kind, &page.supervisor, &page.institution] {
            if !part.trim().is_empty() {
                parts.push(format!("  {}", text(part)));
                parts.push("  #v(0.8cm)".into());
            }
        }
        let date = if page.date.trim().is_empty() {
            "#datetime.today().display(\"[day padding:none] [month repr:long] [year]\")".to_owned()
        } else {
            text(&page.date)
        };
        parts.push(format!("  {date}"));
        parts.push("])".into());
        parts.join("\n")
    }

    fn latex(&self) -> Code {
        let mut needs = Vec::new();
        let [top, bottom, inner, outer] = self.margins.map(margin);
        let paper = match self.paper {
            Paper::A4 => "a4paper",
            Paper::A5 => "a5paper",
            Paper::Letter => "letterpaper",
        };
        let (inner_name, outer_name) = if self.two_sided {
            ("inner", "outer")
        } else {
            ("left", "right")
        };
        add(&mut needs, Need::package("geometry"));
        add(&mut needs, Need::package("setspace"));
        add(&mut needs, Need::package("fancyhdr"));
        let mut lines = vec![
            "% The design of the pages, from Ream's page design. It comes at the end".to_owned(),
            "% of the preamble, so these settings win.".to_owned(),
            format!(
                "\\geometry{{{paper}, top={top}, bottom={bottom}, {inner_name}={inner}, {outer_name}={outer}{}}}",
                if self.two_sided { ", twoside" } else { "" }
            ),
            format!("\\setstretch{{{}}}", self.spacing.stretch()),
        ];
        match self.font {
            Font::Modern => {}
            Font::Libertinus => add(&mut needs, Need::package("libertinus")),
            Font::Sans => lines.push("\\renewcommand{\\familydefault}{\\sfdefault}".into()),
        }
        // fancyhdr: the plain style of chapter pages keeps the footer.
        let slots = |line: &Line, command: &str| -> Vec<String> {
            let (left, right) = if self.two_sided {
                ("LE,RO", "RE,LO")
            } else {
                ("L", "R")
            };
            let mut out = Vec::new();
            for (place, text) in [
                (left, &line.left),
                ("C", &line.center),
                (right, &line.right),
            ] {
                if !text.trim().is_empty() {
                    out.push(format!("\\{command}[{place}]{{{}}}", self.latex_slot(text)));
                }
            }
            out
        };
        lines.push("\\pagestyle{fancy}".into());
        lines.push("\\fancyhf{}".into());
        lines.extend(slots(&self.header, "fancyhead"));
        lines.extend(slots(&self.footer, "fancyfoot"));
        if self.header.is_empty() {
            lines.push("\\renewcommand{\\headrulewidth}{0pt}".into());
        }
        lines.push("\\fancypagestyle{plain}{\\fancyhf{}%".into());
        for line in slots(&self.footer, "fancyfoot") {
            lines.push(format!("  {line}%"));
        }
        lines.push("  \\renewcommand{\\headrulewidth}{0pt}}".into());
        let mut heading = Vec::new();
        if self.sans_headings {
            heading.push("\\sffamily".to_owned());
        }
        if let Some(hex) = hex(&self.heading_color) {
            add(&mut needs, Need::package("xcolor"));
            heading.push(format!("\\color[HTML]{{{hex}}}"));
        }
        if !heading.is_empty() {
            add(&mut needs, Need::package("sectsty"));
            lines.push(format!("\\allsectionsfont{{{}}}", heading.concat()));
        }
        if let Some(page) = &self.title_page {
            lines.push(self.latex_title_page(page));
        }
        Code {
            text: lines.join("\n") + "\n",
            needs,
            lost: Vec::new(),
        }
    }

    fn latex_title_page(&self, page: &TitlePage) -> String {
        let text = |it: &str| escape_latex(it.trim());
        let mut parts = vec![
            "\\newcommand{\\reamtitlepage}{\\begin{titlepage}".to_owned(),
            "  \\centering".to_owned(),
            "  \\vspace*{3cm}".to_owned(),
            format!("  {{\\Huge\\bfseries {}\\par}}", text(&page.title)),
        ];
        if !page.subtitle.trim().is_empty() {
            parts.push("  \\vspace{0.5cm}".into());
            parts.push(format!("  {{\\Large {}\\par}}", text(&page.subtitle)));
        }
        if !page.author.trim().is_empty() {
            parts.push("  \\vspace{2cm}".into());
            parts.push(format!("  {{\\Large {}\\par}}", text(&page.author)));
        }
        parts.push("  \\vfill".into());
        for part in [&page.kind, &page.supervisor, &page.institution] {
            if !part.trim().is_empty() {
                parts.push(format!("  {}\\par", text(part)));
                parts.push("  \\vspace{0.8cm}".into());
            }
        }
        let date = if page.date.trim().is_empty() {
            "\\today".to_owned()
        } else {
            text(&page.date)
        };
        parts.push(format!("  {date}"));
        parts.push("\\end{titlepage}}".into());
        parts.join("\n")
    }
}

impl Creator for PageDesign {
    const KIND: &'static str = "page";

    fn name() -> &'static str {
        tr!("page design")
    }

    fn write(&self, language: Language) -> Code {
        match language {
            Language::Typst => self.typst(),
            Language::Latex => self.latex(),
        }
    }
}

/// The line that uses the design in a Typst main file, at `path` from it.
fn typst_lines(path: &str) -> [String; 2] {
    [
        format!("#import \"{path}.typ\": page-design, title-page"),
        "#show: page-design".to_owned(),
    ]
}

/// The main file with the design in use: `path` is the design's file as
/// seen from the main file, without its ending. Lines that are already
/// there stay; the title page comes or goes with `title_page`.
pub fn use_in_main(main: &str, language: Language, path: &str, design: &PageDesign) -> String {
    match language {
        Language::Latex => latex_main(main, path, design),
        Language::Typst => typst_main(main, path, design),
    }
}

fn latex_main(main: &str, path: &str, design: &PageDesign) -> String {
    let input = format!("\\input{{{path}}}");
    let mut text = main.to_owned();
    // The size of the text is an option of the class.
    text = with_class_size(&text, design.size());
    if !text.lines().any(|it| it.trim() == input)
        && let Some(at) = text.find("\\begin{document}")
    {
        text.insert_str(at, &format!("{input}\n"));
    }
    let command = "\\reamtitlepage";
    let has_title = text.lines().any(|it| it.trim() == command);
    if design.title_page.is_some() && !has_title {
        if let Some(at) = text.find("\\begin{document}") {
            let end = at + "\\begin{document}".len();
            let end = end + usize::from(text[end..].starts_with('\n'));
            text.insert_str(end, &format!("{command}\n"));
        }
    } else if design.title_page.is_none() && has_title {
        text = without_line(&text, command);
    }
    text
}

/// `\documentclass[11pt, a4paper]{report}` with `size` points instead.
fn with_class_size(text: &str, size: u32) -> String {
    let Some(start) = text.find("\\documentclass") else {
        return text.to_owned();
    };
    let rest = &text[start + "\\documentclass".len()..];
    let wanted = format!("{size}pt");
    if let Some(options) = rest.strip_prefix('[')
        && let Some(end) = options.find(']')
    {
        let list: Vec<&str> = options[..end].split(',').map(str::trim).collect();
        let is_size = |it: &&str| matches!(*it, "10pt" | "11pt" | "12pt");
        let mut new: Vec<String> = list
            .iter()
            .filter(|it| !it.is_empty())
            .map(|it| {
                if is_size(it) {
                    wanted.clone()
                } else {
                    (*it).to_owned()
                }
            })
            .collect();
        if !list.iter().any(is_size) {
            new.insert(0, wanted);
        }
        let from = start + "\\documentclass[".len();
        return format!("{}{}{}", &text[..from], new.join(", "), &text[from + end..]);
    }
    if size == 10 {
        return text.to_owned();
    }
    let at = start + "\\documentclass".len();
    format!("{}[{wanted}]{}", &text[..at], &text[at..])
}

fn without_line(text: &str, line: &str) -> String {
    let mut out: Vec<&str> = text.split_inclusive('\n').collect();
    out.retain(|it| it.trim() != line);
    out.concat()
}

fn typst_main(main: &str, path: &str, design: &PageDesign) -> String {
    let [import, show] = typst_lines(path);
    let call = "#title-page()";
    let has = |text: &str, line: &str| text.lines().any(|it| it.trim() == line);
    let mut text = main.to_owned();
    if !has(&text, &show) {
        // Before the first content, after the file's own settings.
        let at = first_content(&text);
        let mut lines = format!("{import}\n{show}\n");
        if design.title_page.is_some() && !has(&text, call) {
            lines.push_str(&format!("{call}\n"));
        }
        let gap = if at > 0 && !text[..at].ends_with("\n\n") {
            "\n"
        } else {
            ""
        };
        text.insert_str(at, &format!("{gap}{lines}\n"));
        return text;
    }
    if !has(&text, &import) {
        // Moved or changed by hand: the show line stays, the import comes.
        text.insert_str(0, &format!("{import}\n"));
    }
    if design.title_page.is_some() && !has(&text, call) {
        let at = text
            .lines()
            .position(|it| it.trim() == show)
            .map_or(0, |line| {
                text.split_inclusive('\n')
                    .take(line + 1)
                    .map(str::len)
                    .sum()
            });
        text.insert_str(at, &format!("{call}\n"));
    } else if design.title_page.is_none() && has(&text, call) {
        text = without_line(&text, call);
    }
    text
}

/// Where the content of a Typst file starts: after the `set`, `show`,
/// `let` and `import` lines at its top, and the comments and blank lines
/// between them; a rule over several lines counts as one.
fn first_content(text: &str) -> usize {
    let mut depth = 0i32;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let is_setting = depth > 0
            || trimmed.is_empty()
            || trimmed.starts_with("//")
            || ["#set ", "#show", "#let ", "#import "]
                .iter()
                .any(|it| trimmed.starts_with(it));
        if !is_setting {
            return offset;
        }
        for char in line.chars() {
            match char {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        depth = depth.max(0);
        offset += line.len();
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_an_option_of_the_class() {
        assert_eq!(
            with_class_size("\\documentclass[11pt, a4paper]{report}", 12),
            "\\documentclass[12pt, a4paper]{report}"
        );
        assert_eq!(
            with_class_size("\\documentclass[a4paper]{article}", 10),
            "\\documentclass[10pt, a4paper]{article}"
        );
        assert_eq!(
            with_class_size("\\documentclass{article}", 12),
            "\\documentclass[12pt]{article}"
        );
        assert_eq!(
            with_class_size("\\documentclass{article}", 10),
            "\\documentclass{article}"
        );
    }

    #[test]
    fn latex_main_files_use_it_once() {
        let main =
            "\\documentclass{report}\n\\usepackage{x}\n\\begin{document}\nHi\n\\end{document}\n";
        let design = PageDesign {
            title_page: Some(TitlePage::default()),
            ..PageDesign::default()
        };
        let once = use_in_main(main, Language::Latex, "created/page", &design);
        assert_eq!(
            once,
            "\\documentclass[11pt]{report}\n\\usepackage{x}\n\\input{created/page}\n\\begin{document}\n\\reamtitlepage\nHi\n\\end{document}\n"
        );
        assert_eq!(
            use_in_main(&once, Language::Latex, "created/page", &design),
            once
        );
        let without = PageDesign::default();
        let again = use_in_main(&once, Language::Latex, "created/page", &without);
        assert!(!again.contains("\\reamtitlepage"), "{again}");
    }

    #[test]
    fn typst_main_files_use_it_after_their_own_settings() {
        let main = "#let title = \"T\"\n#set text(size: 11pt)\n#show heading: it => {\n  pagebreak()\n  it\n}\n\n= Introduction\n";
        let design = PageDesign {
            title_page: Some(TitlePage::default()),
            ..PageDesign::default()
        };
        let once = use_in_main(main, Language::Typst, "created/page", &design);
        assert_eq!(
            once,
            "#let title = \"T\"\n#set text(size: 11pt)\n#show heading: it => {\n  pagebreak()\n  it\n}\n\n\
             #import \"created/page.typ\": page-design, title-page\n#show: page-design\n#title-page()\n\n= Introduction\n"
        );
        assert_eq!(
            use_in_main(&once, Language::Typst, "created/page", &design),
            once
        );
        let without = use_in_main(
            &once,
            Language::Typst,
            "created/page",
            &PageDesign::default(),
        );
        assert!(!without.contains("#title-page()"), "{without}");
        assert!(without.contains("#show: page-design"), "{without}");
    }

    #[test]
    fn places_in_headers_are_filled_in() {
        let design = PageDesign {
            title_page: Some(TitlePage {
                title: "A & B".into(),
                ..TitlePage::default()
            }),
            ..PageDesign::default()
        };
        assert_eq!(
            design.latex_slot("{title}: {chapter}, page {page} {x}"),
            "A \\& B: \\nouppercase{\\leftmark}, page \\thepage{} \\{x\\}"
        );
        assert_eq!(
            design.typst_slot("{page} of {title}"),
            "#counter(page).display() of A & B"
        );
    }
}
