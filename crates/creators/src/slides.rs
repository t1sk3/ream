//! Slides for a talk: a deck of slides with a title slide, sections, an
//! outline, points, two columns, pictures and a key message, each with
//! notes for the speaker. LaTeX gets Beamer frames, for a main file of
//! the class beamer; Typst gets pages of its own, with no package.
//!
//! The text of a slide is written as people write notes: a line that
//! starts with `- ` is a point, `1. ` a numbered one, and two spaces in
//! front put it under the one before. Other lines are text. `*bold*` is
//! bold, and formulas go between dollars, in the document's language.
//! Points can come up one at a time; Beamer does that with overlays, Typst
//! with a page for each step, the points to come kept in place but hidden.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, Language,
    figure::join,
    table::{escape_latex, escape_typst},
};

/// Where created slides go, from the main file's folder.
pub const FOLDER: &str = "created/slides";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// The title of the talk, the speaker and the date.
    Title,
    /// A heading of its own that starts a part of the talk.
    Section,
    /// The sections so far and to come.
    Outline,
    #[default]
    Points,
    Columns,
    Picture,
    /// One sentence, large, to remember.
    Key,
}

impl Layout {
    pub const ALL: [Self; 7] = [
        Self::Title,
        Self::Section,
        Self::Outline,
        Self::Points,
        Self::Columns,
        Self::Picture,
        Self::Key,
    ];

    /// Whether it shows the text of the slide.
    pub fn has_text(self) -> bool {
        matches!(
            self,
            Self::Points | Self::Columns | Self::Picture | Self::Key
        )
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    pub layout: Layout,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The right column.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub right: String,
    /// From the created file's folder, as Typst reads it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// Points come up one at a time.
    #[serde(default, skip_serializing_if = "is_false")]
    pub steps: bool,
    /// For the speaker, shown by Ream's player, not on the slide.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

impl Slide {
    pub fn new(layout: Layout, title: &str, text: &str) -> Self {
        Self {
            layout,
            title: title.to_owned(),
            text: text.to_owned(),
            ..Self::default()
        }
    }

    /// The points and text of its columns.
    fn blocks(&self) -> Vec<Vec<Block>> {
        match self.layout {
            Layout::Columns => vec![parse(&self.text), parse(&self.right)],
            layout if layout.has_text() => vec![parse(&self.text)],
            _ => Vec::new(),
        }
    }

    /// How many points come up one at a time.
    fn step_count(&self) -> usize {
        if !self.steps {
            return 0;
        }
        self.blocks()
            .iter()
            .flatten()
            .filter(|it| matches!(it, Block::Point { .. }))
            .count()
    }

    /// How many pages it makes.
    pub fn pages(&self) -> usize {
        self.step_count().max(1)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub institution: String,
    /// Empty for the day it is built.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Six hexadecimal digits, for titles and points.
    pub accent: String,
    pub slides: Vec<Slide>,
}

pub const ACCENT: &str = "1F4E79";

impl Default for Deck {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            author: String::new(),
            institution: String::new(),
            date: String::new(),
            accent: ACCENT.to_owned(),
            slides: vec![Slide::new(Layout::Title, "", "")],
        }
    }
}

/// A line of the text of a slide.
#[derive(Clone, Debug, PartialEq)]
enum Block {
    Point {
        level: usize,
        /// `Some(n)` for a numbered point.
        number: Option<u32>,
        text: String,
    },
    Text(String),
    Gap,
}

fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let indent: usize = line[..line.len() - trimmed.len()]
            .chars()
            .map(|it| if it == '\t' { 2 } else { 1 })
            .sum();
        let level = indent / 2;
        if trimmed.trim().is_empty() {
            if blocks.last().is_some_and(|it| *it != Block::Gap) {
                blocks.push(Block::Gap);
            }
        } else if let Some(rest) = ["- ", "* ", "• "]
            .iter()
            .find_map(|it| trimmed.strip_prefix(it))
        {
            blocks.push(Block::Point {
                level,
                number: None,
                text: rest.trim().to_owned(),
            });
        } else if let Some((number, rest)) = trimmed.split_once(". ")
            && let Ok(number) = number.parse::<u32>()
        {
            blocks.push(Block::Point {
                level,
                number: Some(number),
                text: rest.trim().to_owned(),
            });
        } else {
            blocks.push(Block::Text(trimmed.trim().to_owned()));
        }
    }
    while blocks.last() == Some(&Block::Gap) {
        blocks.pop();
    }
    blocks
}

/// Text with `*bold*` and formulas between dollars, in `language`.
fn inline(text: &str, language: Language) -> String {
    let mut out = String::new();
    for (index, part) in text.split('$').enumerate() {
        if index % 2 == 1 {
            out.push('$');
            out.push_str(part);
            out.push('$');
            continue;
        }
        for (index, piece) in part.split('*').enumerate() {
            let escaped = match language {
                Language::Latex => spaced(piece, escape_latex),
                Language::Typst => spaced(piece, escape_typst),
            };
            // Bold between pairs of stars, as long as a pair closes.
            let is_bold = index % 2 == 1 && part.matches('*').count() > index;
            match (is_bold, language) {
                (true, Language::Latex) => out.push_str(&format!("\\textbf{{{escaped}}}")),
                (true, Language::Typst) => out.push_str(&format!("*{escaped}*")),
                (false, _) => {
                    if index % 2 == 1 {
                        // An unpaired star is a star.
                        out.push_str(match language {
                            Language::Latex => "*",
                            Language::Typst => "\\*",
                        });
                    }
                    out.push_str(&escaped);
                }
            }
        }
    }
    // An unpaired dollar is text, not the start of a formula.
    if text.matches('$').count() % 2 == 1 {
        let (before, after) = text.rsplit_once('$').unwrap_or((text, ""));
        let mut fixed = inline(before, language);
        fixed.push_str(match language {
            Language::Latex => "\\$",
            Language::Typst => "\\$",
        });
        fixed.push_str(&inline(after, language));
        return fixed;
    }
    out
}

/// `escape` keeps no spaces at the ends; these are kept.
fn spaced(text: &str, escape: fn(&str) -> String) -> String {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len().max(start);
    format!("{}{}{}", &text[..start], escape(text), &text[end..])
}

fn hex(accent: &str) -> String {
    let hex = accent.trim().trim_start_matches('#').to_ascii_uppercase();
    if hex.len() == 6 && hex.chars().all(|it| it.is_ascii_hexdigit()) {
        hex
    } else {
        ACCENT.to_owned()
    }
}

fn typst_string(text: &str) -> String {
    format!(
        "\"{}\"",
        text.trim().replace('\\', "\\\\").replace('"', "\\\"")
    )
}

impl Deck {
    /// The titles of the sections, in order.
    fn sections(&self) -> Vec<&str> {
        self.slides
            .iter()
            .filter(|it| it.layout == Layout::Section)
            .map(|it| it.title.trim())
            .collect()
    }

    /// For each page of the slides, the slide it shows.
    pub fn slide_of_pages(&self) -> Vec<usize> {
        self.slides
            .iter()
            .enumerate()
            .flat_map(|(index, slide)| std::iter::repeat_n(index, slide.pages()))
            .collect()
    }

    fn latex(&self) -> Code {
        let text = |it: &str| inline(it.trim(), Language::Latex);
        let mut out = vec![
            "% The slides, from Ream's slide creator. The main file is of the class beamer."
                .to_owned(),
            format!(
                "\\definecolor{{reamaccent}}{{HTML}}{{{}}}",
                hex(&self.accent)
            ),
            "\\setbeamercolor{structure}{fg=reamaccent}".to_owned(),
            "\\setbeamercolor{title}{fg=reamaccent}".to_owned(),
            "\\setbeamercolor{frametitle}{fg=reamaccent}".to_owned(),
            format!("\\title{{{}}}", text(&self.title)),
        ];
        if !self.subtitle.trim().is_empty() {
            out.push(format!("\\subtitle{{{}}}", text(&self.subtitle)));
        }
        out.push(format!("\\author{{{}}}", text(&self.author)));
        if !self.institution.trim().is_empty() {
            out.push(format!("\\institute{{{}}}", text(&self.institution)));
        }
        if self.date.trim().is_empty() {
            out.push("\\date{\\today}".into());
        } else {
            out.push(format!("\\date{{{}}}", text(&self.date)));
        }
        for slide in &self.slides {
            out.push(String::new());
            out.extend(latex_slide(slide));
        }
        Code {
            text: out.join("\n") + "\n",
            needs: Vec::new(),
            lost: Vec::new(),
        }
    }

    fn typst(&self) -> Code {
        let accent = hex(&self.accent);
        let mut out = vec![
            "// The slides, from Ream's slide creator: a page for each slide, and for".to_owned(),
            "// each step of the points that come up one at a time.".to_owned(),
            format!("#let ream-accent = rgb(\"#{accent}\")"),
            "#set page(paper: \"presentation-16-9\", margin: (x: 2cm, top: 1.5cm, bottom: 1.6cm))".to_owned(),
            "#set text(size: 22pt)".to_owned(),
            "#set par(justify: false)".to_owned(),
            "#let ream-slide(number, title, body) = page(".to_owned(),
            "  footer: align(right, text(12pt, gray, str(number))),".to_owned(),
            "  {".to_owned(),
            "    if title != none { block(below: 1em, text(28pt, ream-accent, weight: \"bold\", title)) }".to_owned(),
            "    body".to_owned(),
            "  },".to_owned(),
            ")".to_owned(),
            "#let ream-point(level, marker, shown, body) = {".to_owned(),
            "  let it = block(above: 0.7em, below: 0.7em, pad(left: level * 1.2em, grid(".to_owned(),
            "    columns: (1.2em, 1fr),".to_owned(),
            "    text(ream-accent, marker),".to_owned(),
            "    body,".to_owned(),
            "  )))".to_owned(),
            "  if shown { it } else { hide(it) }".to_owned(),
            "}".to_owned(),
        ];
        let sections = self.sections();
        let mut number = 0;
        for slide in &self.slides {
            out.push(String::new());
            match slide.layout {
                Layout::Title => out.push(self.typst_title()),
                Layout::Section => {
                    number += 1;
                    out.push(format!(
                        "#ream-slide({number}, none, align(center + horizon, text(32pt, ream-accent, weight: \"bold\")[{}]))",
                        inline(slide.title.trim(), Language::Typst)
                    ));
                }
                Layout::Outline => {
                    number += 1;
                    let points: Vec<String> = sections
                        .iter()
                        .map(|it| {
                            format!(
                                "  ream-point(0, [•], true, [{}])",
                                inline(it, Language::Typst)
                            )
                        })
                        .collect();
                    out.push(format!(
                        "#ream-slide({number}, [{}], {{\n{}\n}})",
                        inline(slide.title.trim(), Language::Typst),
                        points.join("\n")
                    ));
                }
                _ => {
                    number += 1;
                    let steps = slide.step_count();
                    for step in 1..=steps.max(1) {
                        let shown = (steps > 0).then_some(step);
                        out.push(typst_slide(slide, number, shown));
                    }
                }
            }
        }
        Code {
            text: out.join("\n") + "\n",
            needs: Vec::new(),
            lost: Vec::new(),
        }
    }

    fn typst_title(&self) -> String {
        let text = |it: &str| inline(it.trim(), Language::Typst);
        let mut parts = vec![format!(
            "  #text(36pt, ream-accent, weight: \"bold\")[{}]",
            text(&self.title)
        )];
        if !self.subtitle.trim().is_empty() {
            parts.push(format!("  #text(24pt)[{}]", text(&self.subtitle)));
        }
        parts.push("  #v(1em)".into());
        if !self.author.trim().is_empty() {
            parts.push(format!("  {}", text(&self.author)));
        }
        if !self.institution.trim().is_empty() {
            parts.push(format!("  #text(18pt)[{}]", text(&self.institution)));
        }
        let date = if self.date.trim().is_empty() {
            "#datetime.today().display(\"[day padding:none] [month repr:long] [year]\")".to_owned()
        } else {
            text(&self.date)
        };
        parts.push(format!("  #text(18pt)[{date}]"));
        let mut document = vec![format!("title: {}", typst_string(&self.title))];
        if !self.author.trim().is_empty() {
            document.push(format!("author: {}", typst_string(&self.author)));
        }
        format!(
            "#set document({})\n#page(footer: none, align(center + horizon)[\n{}\n])",
            document.join(", "),
            parts.join("\n\n")
        )
    }
}

fn latex_frame_title(slide: &Slide) -> String {
    let title = inline(slide.title.trim(), Language::Latex);
    if title.is_empty() {
        String::new()
    } else {
        format!("{{{title}}}")
    }
}

fn latex_slide(slide: &Slide) -> Vec<String> {
    let mut out = Vec::new();
    match slide.layout {
        Layout::Title => {
            out.push("\\begin{frame}".into());
            out.push("  \\titlepage".into());
        }
        Layout::Section => {
            out.push(format!(
                "\\section{{{}}}",
                inline(slide.title.trim(), Language::Latex)
            ));
            out.push("\\begin{frame}".into());
            out.push("  \\sectionpage".into());
        }
        Layout::Outline => {
            out.push(format!("\\begin{{frame}}{}", latex_frame_title(slide)));
            out.push("  \\tableofcontents".into());
        }
        Layout::Points => {
            out.push(format!("\\begin{{frame}}{}", latex_frame_title(slide)));
            out.extend(latex_blocks(&parse(&slide.text), slide.steps, "  "));
        }
        Layout::Columns => {
            out.push(format!("\\begin{{frame}}[t]{}", latex_frame_title(slide)));
            out.push("  \\begin{columns}[T]".into());
            for text in [&slide.text, &slide.right] {
                out.push("    \\begin{column}{0.48\\textwidth}".into());
                out.extend(latex_blocks(&parse(text), slide.steps, "      "));
                out.push("    \\end{column}".into());
            }
            out.push("  \\end{columns}".into());
        }
        Layout::Picture => {
            out.push(format!("\\begin{{frame}}{}", latex_frame_title(slide)));
            let path = join(FOLDER, &slide.picture);
            let blocks = parse(&slide.text);
            if blocks.is_empty() {
                out.push("  \\centering".into());
                out.push(format!(
                    "  \\includegraphics[width=\\linewidth, height=0.75\\textheight, keepaspectratio]{{{path}}}"
                ));
            } else {
                out.push("  \\begin{columns}[c]".into());
                out.push("    \\begin{column}{0.45\\textwidth}".into());
                out.extend(latex_blocks(&blocks, slide.steps, "      "));
                out.push("    \\end{column}".into());
                out.push("    \\begin{column}{0.5\\textwidth}".into());
                out.push("      \\centering".into());
                out.push(format!(
                    "      \\includegraphics[width=\\linewidth, height=0.75\\textheight, keepaspectratio]{{{path}}}"
                ));
                out.push("    \\end{column}".into());
                out.push("  \\end{columns}".into());
            }
        }
        Layout::Key => {
            out.push(format!("\\begin{{frame}}[c]{}", latex_frame_title(slide)));
            out.push("  \\centering".into());
            out.push("  {\\Large\\usebeamercolor[fg]{structure}".into());
            for block in parse(&slide.text) {
                match block {
                    Block::Gap => out.push("  \\par\\medskip".into()),
                    Block::Point { text, .. } | Block::Text(text) => {
                        out.push(format!("  {}\\par", inline(&text, Language::Latex)));
                    }
                }
            }
            out.push("  }".into());
        }
    }
    if !slide.notes.trim().is_empty() {
        let notes: Vec<String> = slide
            .notes
            .lines()
            .map(|it| inline(it.trim(), Language::Latex))
            .filter(|it| !it.is_empty())
            .collect();
        out.push(format!("  \\note{{{}}}", notes.join("\\par ")));
    }
    out.push("\\end{frame}".into());
    out
}

/// Points as Beamer lists, nested by their level; `steps` brings them up
/// one at a time.
fn latex_blocks(blocks: &[Block], steps: bool, indent: &str) -> Vec<String> {
    let mut out = Vec::new();
    // The lists that are open: numbered or not.
    let mut open: Vec<bool> = Vec::new();
    let spec = if steps { "[<+->]" } else { "" };
    let close_to = |out: &mut Vec<String>, open: &mut Vec<bool>, depth: usize| {
        while open.len() > depth {
            let numbered = open.pop().unwrap_or(false);
            let name = if numbered { "enumerate" } else { "itemize" };
            out.push(format!(
                "{indent}{}\\end{{{name}}}",
                "  ".repeat(open.len())
            ));
        }
    };
    for block in blocks {
        match block {
            Block::Point {
                level,
                number,
                text,
            } => {
                let depth = (*level + 1).min(open.len() + 1).min(3);
                close_to(&mut out, &mut open, depth);
                let numbered = number.is_some();
                if open.len() == depth && open.last() != Some(&numbered) {
                    close_to(&mut out, &mut open, depth - 1);
                }
                while open.len() < depth {
                    let name = if numbered { "enumerate" } else { "itemize" };
                    out.push(format!(
                        "{indent}{}\\begin{{{name}}}{spec}",
                        "  ".repeat(open.len())
                    ));
                    open.push(numbered);
                }
                out.push(format!(
                    "{indent}{}\\item {}",
                    "  ".repeat(open.len()),
                    inline(text, Language::Latex)
                ));
            }
            Block::Text(text) => {
                close_to(&mut out, &mut open, 0);
                out.push(format!("{indent}{}", inline(text, Language::Latex)));
            }
            Block::Gap => {
                close_to(&mut out, &mut open, 0);
                out.push(format!("{indent}\\medskip"));
            }
        }
    }
    close_to(&mut out, &mut open, 0);
    out
}

/// The points and text of `blocks`; with `shown`, only that many points
/// show, and the rest keep their place.
fn typst_blocks(blocks: &[Block], shown: Option<usize>, seen: &mut usize) -> String {
    let mut out = Vec::new();
    // Counts numbered points at each level.
    let mut counts: Vec<u32> = Vec::new();
    for block in blocks {
        match block {
            Block::Point {
                level,
                number,
                text,
            } => {
                *seen += 1;
                let level = (*level).min(counts.len()).min(2);
                counts.truncate(level + 1);
                let marker = match number {
                    Some(number) => {
                        while counts.len() <= level {
                            counts.push(number.saturating_sub(1));
                        }
                        counts[level] += 1;
                        format!("[{}.]", counts[level])
                    }
                    None => {
                        while counts.len() <= level {
                            counts.push(0);
                        }
                        ["[•]", "[–]", "[◦]"][level].to_owned()
                    }
                };
                let is_shown = shown.is_none_or(|it| *seen <= it);
                out.push(format!(
                    "  ream-point({level}, {marker}, {is_shown}, [{}])",
                    inline(text, Language::Typst)
                ));
            }
            Block::Text(text) => {
                counts.clear();
                out.push(format!(
                    "  block(above: 0.7em, below: 0.7em)[{}]",
                    inline(text, Language::Typst)
                ));
            }
            Block::Gap => {
                counts.clear();
                out.push("  v(0.6em)".into());
            }
        }
    }
    format!("{{\n{}\n}}", out.join("\n"))
}

fn typst_slide(slide: &Slide, number: usize, shown: Option<usize>) -> String {
    let title = inline(slide.title.trim(), Language::Typst);
    let title = if title.is_empty() {
        "none".to_owned()
    } else {
        format!("[{title}]")
    };
    let mut seen = 0;
    let body = match slide.layout {
        Layout::Columns => {
            let left = typst_blocks(&parse(&slide.text), shown, &mut seen);
            let right = typst_blocks(&parse(&slide.right), shown, &mut seen);
            format!("grid(columns: (1fr, 1fr), gutter: 1cm, {left}, {right})")
        }
        Layout::Picture => {
            let picture = format!(
                "align(center + horizon, image({}, height: 75%, fit: \"contain\"))",
                typst_string(&slide.picture)
            );
            let blocks = parse(&slide.text);
            if blocks.is_empty() {
                picture
            } else {
                let text = typst_blocks(&blocks, shown, &mut seen);
                format!("grid(columns: (45%, 1fr), gutter: 1cm, align: horizon, {text}, {picture})")
            }
        }
        Layout::Key => {
            let lines: Vec<String> = parse(&slide.text)
                .into_iter()
                .filter_map(|it| match it {
                    Block::Point { text, .. } | Block::Text(text) => {
                        Some(inline(&text, Language::Typst))
                    }
                    Block::Gap => None,
                })
                .collect();
            format!(
                "align(center + horizon, text(30pt, ream-accent)[{}])",
                lines.join(" \\\n")
            )
        }
        _ => typst_blocks(&parse(&slide.text), shown, &mut seen),
    };
    format!("#ream-slide({number}, {title}, {body})")
}

impl Creator for Deck {
    const KIND: &'static str = "slides";

    fn name() -> &'static str {
        tr!("slide creator")
    }

    fn write(&self, language: Language) -> Code {
        match language {
            Language::Latex => self.latex(),
            Language::Typst => self.typst(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_like_text_becomes_points() {
        let blocks = parse("Intro\n- one\n  - under\n\n1. first\n2. second\n");
        assert_eq!(
            blocks,
            [
                Block::Text("Intro".into()),
                Block::Point {
                    level: 0,
                    number: None,
                    text: "one".into()
                },
                Block::Point {
                    level: 1,
                    number: None,
                    text: "under".into()
                },
                Block::Gap,
                Block::Point {
                    level: 0,
                    number: Some(1),
                    text: "first".into()
                },
                Block::Point {
                    level: 0,
                    number: Some(2),
                    text: "second".into()
                },
            ]
        );
    }

    #[test]
    fn bold_and_formulas_stay_and_signs_are_escaped() {
        assert_eq!(
            inline("a *big* 50% of $x_1$", Language::Latex),
            "a \\textbf{big} 50\\% of $x_1$"
        );
        assert_eq!(
            inline("a *big* #1 of $x_1$", Language::Typst),
            "a *big* \\#1 of $x_1$"
        );
        assert_eq!(inline("5 * 3", Language::Latex), "5 * 3");
        assert_eq!(inline("costs $5", Language::Latex), "costs \\$5");
    }

    #[test]
    fn lists_nest_and_close() {
        let blocks = parse("- a\n  - b\n1. c\nText");
        assert_eq!(
            latex_blocks(&blocks, true, ""),
            [
                "\\begin{itemize}[<+->]",
                "  \\item a",
                "  \\begin{itemize}[<+->]",
                "    \\item b",
                "  \\end{itemize}",
                "\\end{itemize}",
                "\\begin{enumerate}[<+->]",
                "  \\item c",
                "\\end{enumerate}",
                "Text",
            ]
        );
    }

    #[test]
    fn steps_make_a_page_each() {
        let mut slide = Slide::new(Layout::Points, "Why", "- a\n  - b\nText\n- c");
        assert_eq!(slide.pages(), 1);
        slide.steps = true;
        assert_eq!(slide.pages(), 3);
        let deck = Deck {
            slides: vec![Slide::new(Layout::Title, "", ""), slide],
            ..Deck::default()
        };
        assert_eq!(deck.slide_of_pages(), [0, 1, 1, 1]);
        let typst = deck.write(Language::Typst).text;
        assert_eq!(typst.matches("#ream-slide(1, [Why]").count(), 3);
        assert!(typst.contains("ream-point(0, [•], false, [c])"), "{typst}");
    }
}
