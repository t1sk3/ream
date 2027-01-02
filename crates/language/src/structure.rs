//! What a document consists of: headings, labels and sources. It reads the
//! text only roughly, so that it also works while somebody types.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

use ream_project::encoding::read_text;

use crate::builtin::{Builtin, MAX_SOURCE};

const MAX_FILES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// Lower is more important. Only the order matters.
    pub level: u8,
    pub title: String,
    pub file: PathBuf,
    /// Of its first character, in bytes.
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    /// The heading, caption or formula that it belongs to.
    pub context: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Source {
    pub key: String,
    /// `article`, `book` and so on.
    pub kind: String,
    pub title: String,
    /// Such as `Knuth`, `Knuth and Lamport` or `Knuth et al.`
    pub authors: String,
    /// All names in full, to search in.
    pub people: String,
    pub year: String,
}

/// Commands that a LaTeX document defines itself, such as
/// `\newcommand{\figref}[1]{Figure~\ref{fig:#1}}`, by what they stand for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnCommands {
    /// Those that make a heading, with its level.
    pub headings: HashMap<String, (u8, Pattern)>,
    pub labels: HashMap<String, Pattern>,
    /// Those that refer to a label.
    pub references: HashMap<String, Pattern>,
}

/// Which argument of an own command goes where, and what comes around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// From 0.
    pub argument: usize,
    pub before: String,
    pub after: String,
}

/// Commands with these names stand for references.
pub(crate) const REFERENCES: [&str; 8] = [
    "ref", "eqref", "pageref", "autoref", "cref", "Cref", "nameref", "vref",
];

const HEADINGS: [(&str, u8); 6] = [
    ("part", 0),
    ("chapter", 1),
    ("section", 2),
    ("subsection", 3),
    ("subsubsection", 4),
    ("paragraph", 6),
];

impl OwnCommands {
    /// Those defined in any of `texts`, which are LaTeX.
    pub fn of<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut own = Self::default();
        for text in texts {
            own.add(&only_code(text, "latex"));
        }
        own
    }

    pub fn is_empty(&self) -> bool {
        self.headings.is_empty() && self.labels.is_empty() && self.references.is_empty()
    }

    /// Those defined in `code`, without comments.
    pub(crate) fn add(&mut self, code: &str) {
        for (at, _) in code.match_indices('\\') {
            let rest = &code[at + 1..];
            let length = rest.find(|it: char| !it.is_ascii_alphabetic());
            let command = &rest[..length.unwrap_or(rest.len())];
            let after = at + 1 + command.len();
            let found = match command {
                "newcommand"
                | "renewcommand"
                | "providecommand"
                | "NewDocumentCommand"
                | "RenewDocumentCommand"
                | "DeclareDocumentCommand"
                | "ProvideDocumentCommand" => defined(code, after, !command.ends_with("command")),
                "def" | "gdef" | "edef" | "xdef" => defined_by_def(code, after),
                _ => None,
            };
            if let Some((name, body, optional)) = found
                && !name.is_empty()
            {
                self.learn(name, body, &optional);
            }
        }
    }

    /// `optional` says which of its arguments are, from the first.
    fn learn(&mut self, name: &str, body: &str, optional: &[bool]) {
        let name = name.to_string();
        for (call, argument) in calls(body) {
            let Some(mut pattern) = Pattern::in_argument(argument) else {
                continue;
            };
            // Only those in braces are found again.
            if optional.get(pattern.argument).is_some_and(|it| *it) {
                continue;
            }
            pattern.argument -= optional[..pattern.argument.min(optional.len())]
                .iter()
                .filter(|it| **it)
                .count();
            let heading = HEADINGS.iter().find(|it| it.0 == call);
            if let Some((_, level)) = heading {
                self.headings
                    .entry(name.clone())
                    .or_insert((*level, pattern));
            } else if call == "label" {
                self.labels.entry(name.clone()).or_insert(pattern);
            } else if REFERENCES.contains(&call) {
                self.references.entry(name.clone()).or_insert(pattern);
            }
        }
    }

    /// The command's argument at `after`, which is behind its name.
    pub(crate) fn argument_of<'a>(
        code: &'a str,
        after: usize,
        pattern: &Pattern,
    ) -> Option<(usize, &'a str)> {
        let mut at = after;
        for index in 0..=pattern.argument {
            at += code[at..].len() - code[at..].trim_start_matches([' ', '*']).len();
            while code[at..].starts_with('[') {
                at += code[at..].find(']')? + 1;
                at += code[at..].len() - code[at..].trim_start().len();
            }
            let inside = group(code, at)?;
            if index == pattern.argument {
                return Some((at + 1, inside));
            }
            at += inside.len() + 2;
        }
        None
    }
}

impl Pattern {
    /// Where an argument `#1` to `#9` stands alone in `text`, with text
    /// around it.
    fn in_argument(text: &str) -> Option<Self> {
        let at = text.find('#')?;
        let digit = text[at + 1..].chars().next()?.to_digit(10)?;
        let (before, after) = (&text[..at], &text[at + 2..]);
        if digit == 0 || before.contains(['#', '\\', '{']) || after.contains(['#', '\\', '{']) {
            return None;
        }
        Some(Self {
            argument: digit as usize - 1,
            before: before.to_string(),
            after: after.to_string(),
        })
    }

    /// What to write as the argument for `name`, if it fits.
    pub fn strip<'a>(&self, name: &'a str) -> Option<&'a str> {
        let inside = name.strip_prefix(&self.before)?.strip_suffix(&self.after)?;
        (!inside.is_empty()).then_some(inside)
    }

    /// The name or title that `argument` stands for.
    pub fn fill(&self, argument: &str) -> String {
        format!("{}{}{}", self.before, argument.trim(), self.after)
    }
}

/// Which of the arguments are optional, from the first, if Ream knows all.
type Optional = Vec<bool>;

/// The name and body of a command defined at `at`, behind
/// `\newcommand` and the like. `with_spec` for `\NewDocumentCommand`.
fn defined(code: &str, mut at: usize, with_spec: bool) -> Option<(&str, &str, Optional)> {
    let skip =
        |at: usize| at + code[at..].len() - code[at..].trim_start_matches([' ', '*', '\n']).len();
    at = skip(at);
    let name = if let Some(inside) = group(code, at) {
        at += inside.len() + 2;
        inside.trim()
    } else {
        let rest = code[at..].strip_prefix('\\')?;
        let length = rest
            .find(|it: char| !it.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let name = &code[at..at + 1 + length];
        at += 1 + length;
        name
    };
    let name = name.strip_prefix('\\')?;
    if !name.chars().all(|it| it.is_ascii_alphabetic()) {
        return None;
    }
    at = skip(at);
    let mut optional = Vec::new();
    if with_spec {
        let spec = group(code, at)?;
        at += spec.len() + 2;
        let mut chars = spec.chars();
        while let Some(char) = chars.next() {
            match char {
                'm' => optional.push(false),
                'o' | 's' => optional.push(true),
                'O' => {
                    optional.push(true);
                    // Its default, in braces.
                    let mut depth = 0;
                    for char in chars.by_ref() {
                        match char {
                            '{' => depth += 1,
                            '}' if depth == 1 => break,
                            '}' => depth -= 1,
                            _ => {}
                        }
                    }
                }
                '+' | '!' | ' ' | '\n' => {}
                _ => return None,
            }
        }
    } else {
        // How many arguments, and the default of the first.
        let mut options = 0;
        while code[at..].starts_with('[') {
            at += code[at..].find(']')? + 1;
            at = skip(at);
            options += 1;
        }
        if options == 2 {
            optional.push(true);
        }
    }
    at = skip(at);
    Some((name, group(code, at)?, optional))
}

/// `\def\name#1{body}`.
fn defined_by_def(code: &str, at: usize) -> Option<(&str, &str, Optional)> {
    let rest = code[at..].strip_prefix('\\')?;
    let length = rest
        .find(|it: char| !it.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let name = &rest[..length];
    let start = at + 1 + length;
    let open = start + code[start..].find('{')?;
    let between = &code[start..open];
    between
        .chars()
        .all(|it| it == '#' || it.is_ascii_digit())
        .then_some(())?;
    Some((name, group(code, open)?, Vec::new()))
}

/// The commands in a body with their first argument.
fn calls(body: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    for (at, _) in body.match_indices('\\') {
        let rest = &body[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let command = &rest[..length.unwrap_or(rest.len())];
        if let Some(start) = argument(body, at + 1 + command.len())
            && let Some(inside) = group(body, start)
        {
            found.push((command, inside));
        }
    }
    found
}

/// A part of the file itself or another file in its place.
pub(crate) enum Part {
    Heading(u8, String),
    File(String),
}

/// Finds the main file of the files in a project that other files include:
/// LaTeX files without `\documentclass`, and Typst files that another
/// Typst file includes.
pub fn main_files(project: &Path) -> HashMap<PathBuf, PathBuf> {
    let mut mains = main_files_in(project, "latex", &["tex", "ltx"]);
    mains.extend(main_files_in(project, "typst", &["typ"]));
    mains
}

fn main_files_in(
    project: &Path,
    language: &'static str,
    endings: &[&str],
) -> HashMap<PathBuf, PathBuf> {
    let files = Builtin {
        project: Some(project.to_path_buf()),
        // None to leave out.
        file: PathBuf::new(),
        language,
    }
    .files(endings);
    let read = |path: &Path| {
        let is_small = fs::metadata(path).is_ok_and(|it| it.len() < MAX_SOURCE);
        is_small.then(|| read_text(path).ok()).flatten()
    };
    let texts = files
        .into_iter()
        .filter_map(|it| read(&it).map(|text| (it, text)));
    let texts: BTreeMap<_, _> = texts.collect();
    let parts_of = |main: &Path| outline(main, language, &|path| texts.get(path).cloned()).1;
    // Typst has no mark for a main file: it is one that nothing includes.
    let included: HashSet<PathBuf> = match language {
        "typst" => texts
            .keys()
            .flat_map(|it| parts_of(it).into_iter().filter(move |part| part != it))
            .collect(),
        _ => HashSet::new(),
    };
    let is_main = |path: &Path, text: &str| match language {
        "typst" => !included.contains(path),
        _ => only_code(text, "latex").contains("\\documentclass"),
    };
    let mut mains = HashMap::new();
    for (main, _) in texts.iter().filter(|it| is_main(it.0, it.1)) {
        for part in parts_of(main) {
            if texts.get(&part).is_some_and(|it| !is_main(&part, it)) {
                mains.entry(part).or_insert_with(|| main.clone());
            }
        }
    }
    mains
}

/// The headings of a document with all files that it includes. Also says which
/// files those are. `read` returns the text of a file.
pub fn outline(
    main: &Path,
    language: &str,
    read: &dyn Fn(&Path) -> Option<String>,
) -> (Vec<Heading>, HashSet<PathBuf>) {
    let mut headings = Vec::new();
    let mut seen = HashSet::from([main.to_path_buf()]);
    let folder = main.parent().unwrap_or(main);
    let mut own = OwnCommands::default();
    let mut found = Found {
        headings: &mut headings,
        seen: &mut seen,
        own: &mut own,
    };
    add(main, folder, language, read, &mut found);
    if language == "latex" && !own.is_empty() {
        // Again, now that the commands of all files are known: they may be
        // used before the file that defines them is included.
        headings.clear();
        seen.clear();
        seen.insert(main.to_path_buf());
        let mut found = Found {
            headings: &mut headings,
            seen: &mut seen,
            own: &mut own,
        };
        add(main, folder, language, read, &mut found);
    }
    (headings, seen)
}

/// What [`outline`] has found so far.
struct Found<'a> {
    headings: &'a mut Vec<Heading>,
    seen: &'a mut HashSet<PathBuf>,
    /// Defined in the files before, which come first in the document.
    own: &'a mut OwnCommands,
}

fn add(
    file: &Path,
    folder: &Path,
    language: &str,
    read: &dyn Fn(&Path) -> Option<String>,
    found: &mut Found,
) {
    let Some(text) = read(file) else { return };
    if language == "latex" {
        found.own.add(&only_code(&text, language));
    }
    for (offset, part) in parts(&text, language, found.own) {
        match part {
            Part::Heading(level, title) => found.headings.push(Heading {
                level,
                title,
                file: file.to_path_buf(),
                offset,
            }),
            Part::File(name) => {
                // LaTeX looks from the main file, Typst from this one.
                let from = match language {
                    "typst" => file.parent().unwrap_or(folder),
                    _ => folder,
                };
                let mut path = tidy(&from.join(name.trim_start_matches('/')));
                if language == "latex" && path.extension().is_none_or(|it| it != "tex") {
                    path.as_mut_os_string().push(".tex");
                }
                if found.seen.len() < MAX_FILES && found.seen.insert(path.clone()) {
                    add(&path, folder, language, read, found);
                }
            }
        }
    }
}

/// Without `.` and `..`, so that the same file always has the same path.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                tidy.pop();
            }
            part => tidy.push(part),
        }
    }
    tidy
}

pub(crate) fn parts(text: &str, language: &str, own: &OwnCommands) -> Vec<(usize, Part)> {
    let code = only_code(text, language);
    match language {
        "latex" => latex_parts(&code, own),
        "typst" => typst_parts(&code),
        _ => Vec::new(),
    }
}

/// Comments and literal text as spaces, so that places stay the same.
pub(crate) fn only_code(text: &str, language: &str) -> String {
    let mut code = text.as_bytes().to_vec();
    let mut blank = |range: Range<usize>| {
        for byte in &mut code[range] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut start = 0;
    // What the literal text ends with.
    let mut literal: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let is_latex = language == "latex";
        if let Some(close) = &literal {
            if line.contains(close.as_str()) {
                literal = None;
            }
            blank(start..end);
        } else if is_latex {
            let mut escaped = false;
            for (at, char) in line.char_indices() {
                if char == '%' && !escaped {
                    blank(start + at..end);
                    break;
                }
                escaped = char == '\\' && !escaped;
            }
            let names = ["verbatim", "lstlisting", "minted", "comment"];
            let name = names
                .iter()
                .find(|it| line.contains(&format!("\\begin{{{it}}}")));
            let close = name.map(|it| format!("\\end{{{it}}}"));
            literal = close.filter(|it| !line.contains(it));
        } else if language == "typst" {
            let fences = line.matches("```").count();
            if fences > 0 {
                blank(start..end);
                literal = (fences % 2 == 1).then(|| "```".to_string());
            } else if let Some(at) = line.find("/*") {
                blank(start + at..end);
                literal = (!line[at..].contains("*/")).then(|| "*/".to_string());
            } else {
                let mut slashes = line.match_indices("//");
                // Not in `https://`.
                let comment = slashes.find(|(at, _)| !line[..*at].ends_with(':'));
                if let Some((at, _)) = comment {
                    blank(start + at..end);
                }
            }
        }
        start = end;
    }
    String::from_utf8(code).unwrap_or_default()
}

/// The inside of the braces that open at `at`.
pub(crate) fn group(text: &str, at: usize) -> Option<&str> {
    let rest = text.get(at..)?.strip_prefix('{')?;
    let mut depth = 0;
    let mut escaped = false;
    for (end, char) in rest.char_indices() {
        match char {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' if depth == 0 => return Some(&rest[..end]),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where the first argument in braces starts, after a star and options.
pub(crate) fn argument(text: &str, mut at: usize) -> Option<usize> {
    let skip = |at: usize| at + text[at..].len() - text[at..].trim_start_matches([' ', '*']).len();
    at = skip(at);
    if text[at..].starts_with('[') {
        at = skip(at + text[at..].find(']')? + 1);
    }
    text[at..].starts_with('{').then_some(at)
}

fn latex_parts(text: &str, own: &OwnCommands) -> Vec<(usize, Part)> {
    let mut parts = Vec::new();
    for (at, _) in text.match_indices('\\') {
        let rest = &text[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let name = &rest[..length.unwrap_or(rest.len())];
        let after = at + 1 + name.len();
        let level = match name {
            "part" => 0,
            "chapter" => 1,
            "section" => 2,
            "subsection" => 3,
            "subsubsection" => 4,
            "frametitle" => 5,
            "paragraph" => 6,
            "begin" => {
                // A slide with its title right behind.
                if let Some(rest) = text[after..].strip_prefix("{frame}")
                    && let start = text.len() - rest.len()
                    && let Some(start) = argument(text, start)
                    && let Some(title) = group(text, start)
                {
                    parts.push((at, Part::Heading(5, plain(title))));
                }
                continue;
            }
            "input" | "include" | "subfile" => {
                if let Some(file) = argument(text, after).and_then(|it| group(text, it)) {
                    parts.push((at, Part::File(file.trim().to_string())));
                }
                continue;
            }
            _ => {
                if let Some((level, pattern)) = own.headings.get(name)
                    && let Some((_, title)) = OwnCommands::argument_of(text, after, pattern)
                {
                    parts.push((at, Part::Heading(*level, plain(&pattern.fill(title)))));
                }
                continue;
            }
        };
        // Not those in the definitions of commands.
        if let Some(title) = argument(text, after).and_then(|it| group(text, it))
            && !title.contains('#')
        {
            parts.push((at, Part::Heading(level, plain(title))));
        }
    }
    parts
}

fn typst_parts(text: &str) -> Vec<(usize, Part)> {
    let mut parts = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let at = start + line.len() - trimmed.len();
        let title = trimmed.trim_start_matches('=');
        let level = trimmed.len() - title.len();
        if level > 0 && title.starts_with(' ') {
            let title = title.trim();
            // Without its label.
            let title = match title.rsplit_once('<') {
                Some((title, label)) if label.ends_with('>') => title.trim(),
                _ => title,
            };
            let title = plain_typst(title);
            parts.push((at, Part::Heading(level.min(250) as u8, title)));
        } else if let Some((_, rest)) = line.split_once("include \"")
            && let Some((file, _)) = rest.split_once('"')
        {
            parts.push((at, Part::File(file.to_string())));
        }
        start += line.len();
    }
    parts
}

/// Roughly how Typst markup reads on paper.
fn plain_typst(code: &str) -> String {
    let mut plain = String::new();
    let mut chars = code.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            // A sign that is only text.
            '\\' if chars.peek().is_some_and(char::is_ascii_punctuation) => {
                plain.extend(chars.next());
            }
            '*' | '_' | '$' => {}
            _ => plain.push(char),
        }
    }
    plain
}

/// Roughly how LaTeX code reads on paper.
fn plain(code: &str) -> String {
    let mut plain = String::new();
    let mut chars = code.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '\\' => match chars.peek() {
                Some(next) if next.is_ascii_alphabetic() => {
                    while chars.next_if(char::is_ascii_alphabetic).is_some() {}
                    // The space only ends the name.
                    chars.next_if_eq(&' ');
                }
                // Accents. The letter after them is enough here.
                Some('"' | '\'' | '`' | '^' | '~' | '=' | '.') => {
                    chars.next();
                }
                _ => plain.extend(chars.next()),
            },
            '{' | '}' | '$' => {}
            '~' => plain.push(' '),
            _ => plain.push(char),
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn labels(text: &str, language: &str) -> Vec<Label> {
    let own = match language {
        "latex" => OwnCommands::of([text]),
        _ => OwnCommands::default(),
    };
    labels_with(text, language, &own)
}

/// With commands defined elsewhere too.
pub fn labels_with(text: &str, language: &str, own: &OwnCommands) -> Vec<Label> {
    let code = only_code(text, language);
    let headings = parts(text, language, own).into_iter();
    let headings: Vec<_> = headings
        .filter_map(|(at, part)| match part {
            Part::Heading(_, title) => Some((at, title)),
            Part::File(_) => None,
        })
        .collect();
    let heading_at = |at: usize| {
        // Also one that the same command makes.
        let before = headings.iter().rev().find(|it| it.0 <= at);
        before.map_or(String::new(), |it| it.1.clone())
    };
    let is_label = |char: char| char.is_alphanumeric() || "_-:.".contains(char);
    let (open, close) = match language {
        "typst" => ("<", '>'),
        _ => ("\\label{", '}'),
    };
    let found = code.match_indices(open).filter_map(|(at, _)| {
        let (name, _) = code[at + open.len()..].split_once(close)?;
        let fits = match language {
            "typst" => name.chars().all(is_label),
            _ => !name.contains(['\n', '#']),
        };
        if name.is_empty() || name.len() > 200 || !fits {
            return None;
        }
        let context = caption_near(&code, at, language).unwrap_or_else(|| heading_at(at));
        Some(Label {
            name: name.to_string(),
            context,
        })
    });
    let mut labels: Vec<_> = found.collect();
    if language == "latex" && !own.labels.is_empty() {
        for (at, _) in code.match_indices('\\') {
            let rest = &code[at + 1..];
            let length = rest.find(|it: char| !it.is_ascii_alphabetic());
            let command = &rest[..length.unwrap_or(rest.len())];
            let Some(pattern) = own.labels.get(command) else {
                continue;
            };
            let after = at + 1 + command.len();
            let Some((_, name)) = OwnCommands::argument_of(&code, after, pattern) else {
                continue;
            };
            if name.trim().is_empty() || name.len() > 200 || name.contains(['\n', '#', '\\']) {
                continue;
            }
            let context = caption_near(&code, at, language).unwrap_or_else(|| heading_at(at));
            labels.push(Label {
                name: pattern.fill(name),
                context,
            });
        }
    }
    labels
}

/// The caption in the same figure or table.
fn caption_near(code: &str, at: usize, language: &str) -> Option<String> {
    let caption = if language == "typst" {
        // It is in the call before the label.
        let start = code[..at].rfind("#figure(")?;
        let figure = code[start..at].trim_end();
        if !figure.ends_with(')') || figure.contains("\n\n\n") || figure.contains("\n= ") {
            return None;
        }
        let (_, caption) = figure.rsplit_once("caption:")?;
        let (_, caption) = caption.split_once('[')?;
        caption.split_once(']')?.0.to_string()
    } else {
        let start = code[..at].rfind("\\begin{")?;
        if code[start..at].contains("\\end{") {
            return None;
        }
        let end = at + code[at..].find("\\end{")?;
        let caption = start + code[start..end].find("\\caption")?;
        plain(group(code, argument(code, caption + "\\caption".len())?)?)
    };
    let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
    (!caption.is_empty()).then_some(caption)
}

/// The entries of a BibTeX file.
pub fn sources(text: &str) -> Vec<Source> {
    read_sources(text).into_iter().map(|it| it.0).collect()
}

/// With the place of each entry.
pub(crate) fn read_sources(text: &str) -> Vec<(Source, Range<usize>)> {
    let mut sources = Vec::new();
    let mut rest = 0;
    while let Some(at) = text[rest..].find('@').map(|it| it + rest) {
        rest = at + 1;
        let Some(open) = text[rest..].find('{').map(|it| it + rest) else {
            break;
        };
        let kind = text[rest..open].trim().to_lowercase();
        if kind.is_empty() || !kind.chars().all(char::is_alphabetic) {
            continue;
        }
        // While somebody types, the end may be missing.
        let body = group(text, open).unwrap_or(&text[open + 1..]);
        let Some((key, fields)) = body.split_once(',') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || key.contains(|it: char| it.is_whitespace() || it == '=') {
            continue;
        }
        let mut source = Source {
            key: key.to_string(),
            kind,
            ..Source::default()
        };
        for (name, value) in fields_of(fields) {
            match name.as_str() {
                "title" => source.title = plain(value),
                "author" => {
                    source.authors = authors(value);
                    source.people = plain(value);
                }
                "editor" if source.authors.is_empty() => {
                    source.authors = authors(value);
                    source.people = plain(value);
                }
                "year" => source.year = plain(value),
                "date" if source.year.is_empty() => {
                    source.year = plain(value).chars().take(4).collect();
                }
                _ => {}
            }
        }
        let end = if group(text, open).is_some() {
            rest = open + body.len();
            rest + 2
        } else {
            open
        };
        sources.push((source, at..end));
    }
    sources
}

fn fields_of(mut text: &str) -> Vec<(String, &str)> {
    let mut fields = Vec::new();
    while let Some((name, rest)) = text.split_once('=') {
        let name = name.trim_matches(|it: char| !it.is_alphanumeric());
        let rest = rest.trim_start();
        let value = if let Some(inside) = rest.strip_prefix('{') {
            group(rest, 0).unwrap_or(inside)
        } else if let Some(rest) = rest.strip_prefix('"') {
            rest.split('"').next().unwrap_or_default()
        } else {
            rest.split([',', '\n']).next().unwrap_or_default()
        };
        fields.push((name.to_lowercase(), value));
        let start = rest.len().min(value.len() + 1);
        // Right behind the value, which may be followed by its closing sign.
        text = rest.get(start..).unwrap_or_default();
    }
    fields
}

pub(crate) fn authors(value: &str) -> String {
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let names: Vec<_> = value
        .split(" and ")
        .map(|name| {
            let name = match name.split_once(',') {
                Some((last, _)) => last.to_string(),
                // A group is one name.
                None if name.starts_with('{') => name.to_string(),
                None => name.rsplit(' ').next().unwrap_or(name).to_string(),
            };
            plain(&name)
        })
        .filter(|it| !it.is_empty())
        .collect();
    match &names[..] {
        [] => String::new(),
        [one] => one.clone(),
        [one, other] if other == "others" => format!("{one} et al."),
        [one, other] => format!("{one} and {other}"),
        [one, ..] => format!("{one} et al."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(files: &[(&str, &str)], language: &str) -> Vec<String> {
        let read = |path: &Path| {
            let file = files.iter().find(|it| Path::new("/p").join(it.0) == path);
            file.map(|it| it.1.to_string())
        };
        let main = Path::new("/p").join(files[0].0);
        let (headings, _) = outline(&main, language, &read);
        let headings = headings.into_iter();
        headings
            .map(|it| {
                let text = files.iter().find(|file| it.file.ends_with(file.0));
                let start = &text.unwrap().1[it.offset..];
                assert!(start.starts_with(['=', '\\']), "{start}");
                format!("{} {}", it.level, it.title)
            })
            .collect()
    }

    #[test]
    fn outlines_span_files() {
        let main = "\\chapter{One}\n% \\section{no}\n\\section*{A \\emph{b} \\& c}\n\
            \\begin{verbatim}\n\\section{no}\n\\end{verbatim}\n\\input{parts/x}\n\
            \\section[short]{Last $x$}100\\% \\begin{frame}[t]{Slide}\\input{main}";
        let part = "\\subsection{Über~uns}\\input{parts/x}\\input{gone}";
        assert_eq!(
            titles(&[("main.tex", main), ("parts/x.tex", part)], "latex"),
            ["1 One", "2 A b & c", "3 Über uns", "2 Last x", "5 Slide"]
        );
        let main =
            "= One <a>\n```\n= no\n```\n// = no\n#include \"x/y.typ\"\n== *Two* https://a.b\n=no";
        let part = "#include \"../main.typ\"\n = Part";
        assert_eq!(
            titles(&[("main.typ", main), ("x/y.typ", part)], "typst"),
            ["1 One", "1 Part", "2 Two https://a.b"]
        );
    }

    #[test]
    fn commands_of_the_document_make_headings_and_labels() {
        let macros = "\\newcommand{\\mysection}[1]{\\section{#1}\\label{sec:#1}}\n\
            \\def\\topic#1{\\subsection*{Topic: #1}}\n\
            \\NewDocumentCommand{\\fig}{O{} m}{\\begin{figure}\\caption{#2}\\label{fig:#2}\\end{figure}}";
        let main = "\\input{macros}\n\\mysection{Intro}\n\\topic{Cats}\n\\fig[w]{dog}";
        assert_eq!(
            titles(&[("main.tex", main), ("macros.tex", macros)], "latex"),
            ["2 Intro", "3 Topic: Cats"]
        );
        let own = OwnCommands::of([macros]);
        let labels: Vec<_> = labels_with(main, "latex", &own)
            .into_iter()
            .map(|it| (it.name, it.context))
            .collect();
        let pair = |name: &str, context: &str| (name.to_string(), context.to_string());
        assert_eq!(
            labels,
            [pair("sec:Intro", "Intro"), pair("fig:dog", "Topic: Cats")]
        );
        // The definitions themselves are none.
        assert!(labels_with(macros, "latex", &own).is_empty());
    }

    #[test]
    fn parts_know_their_main_file() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "thesis.tex",
            "\\documentclass{report}\\include{chapters/one}",
        );
        write("chapters/one.tex", "\\chapter{One}");
        write(
            "main.typ",
            "#include \"chapters/a.typ\"\n#import \"style.typ\": *",
        );
        write("chapters/a.typ", "= A\n#include \"b.typ\"");
        write("chapters/b.typ", "== B");
        write("style.typ", "#let x = 1");
        write("other.typ", "= Alone");
        let mains = main_files(&root);
        let main_of = |name: &str| {
            mains
                .get(&root.join(name))
                .map(|it| it.strip_prefix(&root).unwrap().to_path_buf())
        };
        assert_eq!(main_of("chapters/one.tex"), Some("thesis.tex".into()));
        assert_eq!(main_of("chapters/a.typ"), Some("main.typ".into()));
        assert_eq!(main_of("chapters/b.typ"), Some("main.typ".into()));
        // Imported, not included, and files on their own.
        assert_eq!(main_of("style.typ"), None);
        assert_eq!(main_of("other.typ"), None);
        assert_eq!(main_of("main.typ"), None);
    }

    #[test]
    fn a_main_file_in_an_older_encoding_has_parts() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let main = b"\\documentclass{book} % \xe9\n\\include{one}\n";
        fs::write(root.join("main.tex"), main).unwrap();
        fs::write(root.join("one.tex"), b"\\section{\xc9t\xe9}\n").unwrap();
        let mains = main_files(&root);
        assert_eq!(mains[&root.join("one.tex")], root.join("main.tex"));
    }

    #[test]
    fn signs_in_typst_headings_are_text() {
        let text = "= Bases \\[2\\] \\#1 \\_a\\_ *b* a \\ b <x>\n";
        let titles = titles(&[("main.typ", text)], "typst");
        assert_eq!(titles, ["1 Bases [2] #1 _a_ b a \\ b"]);
    }

    #[test]
    fn labels_know_what_they_belong_to() {
        let show = |text, language| -> Vec<_> {
            let labels = labels(text, language).into_iter();
            labels.map(|it| (it.name, it.context)).collect()
        };
        let pair = |name: &str, context: &str| (name.to_string(), context.to_string());
        assert_eq!(
            show(
                "\\section{Start}\\label{s}\n%\\label{no}\n\\begin{figure}\\caption[x]{A \
                 \\textbf{cat}}\\label{f}\\end{figure} \\label{t}",
                "latex"
            ),
            [pair("s", "Start"), pair("f", "A cat"), pair("t", "Start")]
        );
        assert_eq!(
            show(
                "= Start <s>\n1 < 2 > 1\n#figure(image(\"a\"), caption: [A cat]) <f>\n$ x $ <e>",
                "typst"
            ),
            [pair("s", "Start"), pair("f", "A cat"), pair("e", "Start")]
        );
    }

    #[test]
    fn sources_are_read() {
        let text = "@book{knuth84,\n title = {The {\\TeX}book}, author=\"Knuth, Donald E.\", \
            year = 1984}\n@comment{x}\n@article{ l , author = {Leslie Lamport and G{\\\"o}del, K \
            and Others}, date = {1994-05}, title={a=b}}\n@misc{open, title = {Half";
        let found: Vec<_> = sources(text)
            .into_iter()
            .map(|it| [it.key, it.kind, it.title, it.authors, it.year].join("|"))
            .collect();
        assert_eq!(
            found,
            [
                "knuth84|book|The book|Knuth|1984",
                "l|article|a=b|Lamport et al.|1994",
                "open|misc|Half||",
            ]
        );
    }
}
