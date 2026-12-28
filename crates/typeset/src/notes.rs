//! Builds one note of a long LaTeX document alone, with the numbers that it
//! has in the whole. The user's files stay as they are: Ream changes its own
//! copy of the main file. When the whole is built, that copy also says in the
//! log what all counters are before each note. When one note is built, it
//! leaves out the lines of the other notes, sets those counters, and knows
//! the labels of the others.
//!
//! What comes out of a build is text that a document can choose, so only
//! plain numbers and plain labels go into the next one. Whatever is unclear
//! means that the whole is built.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    ops::Range,
    path::{Component, Path, PathBuf},
};

use crate::Problem;

/// The file with the labels of the other notes, next to the main file in the
/// copy of the project.
pub(crate) const OTHERS: &str = "ream-others.tex";

/// Starts the lines about the counters in the log.
const RECORD: &str = "ream-note:";

/// The changes go in front of a line, so that all lines keep their numbers,
/// for errors and for jumps.
const RECORDING: &str = r"\makeatletter\def\reamnote#1{\begingroup\def\@elt##1{\immediate\write-1{ream-note:#1:##1=\the\csname c@##1\endcsname}}\cl@@ckpt\endgroup}\makeatother ";

/// A label of the open note itself wins. Signs that a language may have made
/// active are plain in names.
const LABELS: &str = r"\makeatletter\def\reamlabel#1#2{\@ifundefined{r@#1}{\newlabel{#1}{#2}}{}}\def\reamset#1#2{\@ifundefined{c@#1}{}{\setcounter{#1}{#2}}}\def\reamothers{\begingroup\makeatletter\catcode`\:=12 \catcode`\;=12 \catcode`\!=12 \catcode`\?=12 \catcode`\'=12 \catcode`\`=12 \catcode`\==12 \catcode`\<=12 \catcode`\>=12 \catcode`\|=12 \catcode`\-=12 \catcode`\*=12 \catcode`\/=12 \catcode`\+=12 \catcode`\_=12 \input{ream-others.tex}\endgroup}\AtBeginDocument{\reamothers}";

/// Tectonic runs BibTeX for each document that names a BibTeX file, which
/// would make a shorter list with other numbers. The list of the whole is
/// there.
const OLD_LIST: &str =
    r"\def\reamlist#1{\@input@{\jobname.bbl}}\AtBeginDocument{\let\bibliography\reamlist}";

/// The value of each counter.
pub(crate) type Counters = Vec<(String, i32)>;

/// A main file that brings in at least two notes, each with a line
/// `\input{…}` of its own.
pub(crate) struct Notebook<'a> {
    main: &'a str,
    notes: Vec<Note>,
}

struct Note {
    /// Of the command in the main file.
    range: Range<usize>,
    /// From the folder of the main file.
    file: PathBuf,
}

impl<'a> Notebook<'a> {
    /// `None` if this is not such a file, or if it is not clear what its
    /// lines do.
    pub fn read(main: &'a str) -> Option<Self> {
        let unclear = [
            "\\includeonly",
            "\\iffalse",
            "\\endinput",
            "{comment}",
            "verbatim",
            "lstlisting",
            "{minted}",
            "{filecontents",
        ];
        // A first line for TeX itself has to stay the first, as does the mark
        // of some editors for Unicode.
        if main.starts_with('\u{feff}')
            || main.starts_with("%&")
            || unclear.iter().any(|it| main.contains(it))
        {
            return None;
        }
        let mut notes: Vec<Note> = Vec::new();
        let mut is_body = false;
        let mut start = 0;
        for line in main.split_inclusive('\n') {
            let code = without_comment(line);
            if code.contains("\\end{document}") {
                break;
            }
            if is_body && let Some(file) = note_file(code) {
                let indent = code.len() - code.trim_start().len();
                let range = start + indent..start + code.trim_end().len();
                // Which of the two is open?
                if notes.iter().any(|it| it.file == file) {
                    return None;
                }
                notes.push(Note { range, file });
            }
            is_body |= code.contains("\\begin{document}");
            start += line.len();
        }
        (notes.len() > 1).then_some(Self { main, notes })
    }

    /// The notes in their order, from the folder of the main file.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.notes.iter().map(|it| it.file.as_path())
    }

    /// The main file that also records the counters.
    pub fn recording(&self) -> String {
        self.changed(RECORDING.to_string(), |index, line| {
            format!("\\reamnote{{{index}}}{line}")
        })
    }

    /// The main file with one of the notes. `has_list` if it has to read the
    /// finished list of sources by itself.
    pub fn alone(&self, open: usize, counters: &Counters, has_list: bool) -> String {
        let mut start = LABELS.to_string();
        if has_list {
            start += OLD_LIST;
        }
        start += "\\def\\reamnote{";
        for (name, value) in counters {
            let _ = write!(start, "\\reamset{{{name}}}{{{value}}}");
        }
        start += "}\\makeatother ";
        self.changed(start, |index, line| {
            if index == open {
                format!("\\reamnote{line}")
            } else {
                String::new()
            }
        })
    }

    /// With `start` in front of the first line of code: comments before it
    /// may be for Ream, such as the one that chooses the program.
    fn changed(&self, start: String, line: impl Fn(usize, &str) -> String) -> String {
        let is_code = |it: &&str| !without_comment(it).trim().is_empty();
        let lines = self.main.split_inclusive('\n');
        let mut done = lines.take_while(|it| !is_code(it)).map(str::len).sum();
        let mut text = self.main[..done].to_string() + &start;
        for (index, note) in self.notes.iter().enumerate() {
            text += &self.main[done..note.range.start];
            text += &line(index, &self.main[note.range.clone()]);
            done = note.range.end;
        }
        text + &self.main[done..]
    }
}

fn without_comment(line: &str) -> &str {
    let mut escaped = false;
    for (at, char) in line.char_indices() {
        if char == '%' && !escaped {
            return &line[..at];
        }
        escaped = char == '\\' && !escaped;
    }
    line
}

/// The file of a line with nothing but `\input{…}`, if it is a plain name
/// inside the folder.
fn note_file(code: &str) -> Option<PathBuf> {
    let name = code.trim().strip_prefix("\\input{")?.strip_suffix('}')?;
    let is_plain = |it: char| !it.is_control() && !"\\{}%#$~^&\"".contains(it);
    if name.trim().is_empty() || !name.chars().all(is_plain) {
        return None;
    }
    let mut file = PathBuf::new();
    for part in Path::new(name.trim()).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(part) => file.push(part),
            _ => return None,
        }
    }
    if file.extension().is_none_or(|it| it != "tex") {
        file.as_mut_os_string().push(".tex");
    }
    Some(file)
}

/// The files that a note brings in itself, from the folder of the main file.
pub(crate) fn parts(note: &str) -> Vec<PathBuf> {
    let code = note.lines().map(without_comment);
    let inputs = code.flat_map(|it| it.split("\\input{").skip(1));
    inputs
        .filter_map(|it| note_file(&format!("\\input{{{}}}", it.split_once('}')?.0)))
        .collect()
}

/// Whether a note may change something for the notes after it that is not a
/// counter, such as a command of its own. Rather too often than not.
pub(crate) fn sets_something(note: &str) -> bool {
    let is_setting = |name: &str| {
        let exact = [
            "def",
            "edef",
            "gdef",
            "xdef",
            "let",
            "global",
            "appendix",
            "setlength",
            "addtolength",
            "setlist",
            "pagenumbering",
            "pagestyle",
            "selectlanguage",
            "makeatletter",
            "graphicspath",
            "theoremstyle",
            "bibliographystyle",
            "usepackage",
            "bibliography",
            "input",
            "include",
            "tikzset",
            "pgfplotsset",
            "lstset",
            "tcbset",
        ];
        // Not all that end in `set` or `style`: there are `\subset` and
        // `\displaystyle`.
        let starts = ["renew", "provide", "declare", "atbegin", "atend", "addto"];
        let ends = ["setup"];
        let is_new = name.starts_with("new") && !["newline", "newpage"].contains(&name);
        is_new
            || exact.contains(&name)
            || starts.iter().any(|it| name.starts_with(it))
            || ends.iter().any(|it| name.ends_with(it))
    };
    note.lines().map(without_comment).any(|line| {
        line.split('\\').skip(1).any(|it| {
            let end = it.find(|it: char| !it.is_ascii_alphabetic());
            let name = it[..end.unwrap_or(it.len())].to_ascii_lowercase();
            // What a note brings in is looked at by itself.
            let is_part = name == "input" && it[name.len()..].starts_with('{');
            !is_part && is_setting(&name)
        })
    })
}

/// The counters before each of `count` notes, from the log of the whole.
/// `None` for a note where anything is not as Ream writes it.
pub(crate) fn counters(log: &str, count: usize) -> Vec<Option<Counters>> {
    let mut found: Vec<Option<Counters>> = vec![Some(Vec::new()); count];
    for line in log.lines() {
        let Some(record) = line.strip_prefix(RECORD) else {
            continue;
        };
        let Some((index, rest)) = record.split_once(':') else {
            continue;
        };
        let Some(note) = index.parse::<usize>().ok().and_then(|it| found.get_mut(it)) else {
            continue;
        };
        match (counter(rest), &mut *note) {
            // A counter comes once.
            (Some((name, _)), Some(known)) if known.iter().any(|it| it.0 == name) => *note = None,
            (Some(counter), Some(known)) => known.push(counter),
            _ => *note = None,
        }
    }
    let is_there = |it: &Counters| it.iter().any(|it| it.0 == "page");
    found.into_iter().map(|it| it.filter(is_there)).collect()
}

fn counter(text: &str) -> Option<(String, i32)> {
    let (name, value) = text.split_once('=')?;
    let is_plain = |it: char| it.is_ascii_alphanumeric() || "@*-_.:/+".contains(it);
    let fits = !name.is_empty() && name.len() <= 100 && name.chars().all(is_plain);
    let is_number = value
        .strip_prefix('-')
        .unwrap_or(value)
        .bytes()
        .all(|it| it.is_ascii_digit());
    (fits && is_number).then_some(())?;
    Some((name.to_string(), value.parse().ok()?))
}

/// The log without the lines about the counters, which are of no use to
/// people.
pub(crate) fn without_records(log: &str) -> String {
    let lines = log.split_inclusive('\n');
    lines.filter(|it| !it.starts_with(RECORD)).collect()
}

/// What the note `open`, as it was in the whole, can know of the others: the
/// plain labels in what LaTeX wrote about the whole. Its own labels are left
/// out, as they may be gone by now.
pub(crate) fn labels(aux: &str, open: &str) -> String {
    let mut labels = String::new();
    for line in aux.lines() {
        let Some((name, value)) = label(line) else {
            continue;
        };
        let plain = name.strip_suffix("@cref").unwrap_or(name);
        if open.contains(&format!("label{{{plain}}}")) {
            continue;
        }
        let _ = writeln!(labels, "\\reamlabel{{{name}}}{{{value}}}");
    }
    labels
}

/// The name and value of `\newlabel{…}{…}` when both are plain text: no
/// command, nor a character that could make one.
fn label(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("\\newlabel{")?;
    let (name, rest) = rest.split_once('}')?;
    let value = rest.strip_prefix('{')?.strip_suffix('}')?;
    let is_plain = |it: char| !it.is_control() && !"\\%#$&~^\"\u{fffd}".contains(it);
    let is_name = |it: char| is_plain(it) && !"{}".contains(it);
    if name.is_empty() || !name.chars().all(is_name) || !value.chars().all(is_plain) {
        return None;
    }
    let mut depth = 0;
    for char in value.chars() {
        match char {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    (depth == 0).then_some((name, value))
}

const SOME_MISSING: &str = "There were undefined";

/// Leaves out what biblatex says of a note alone: that its sources are not
/// those that Biber saw, which were the ones of the whole.
pub(crate) fn without_remarks(problems: &mut Vec<Problem>) {
    let is_complete = missing(problems).is_empty();
    problems.retain(|it| {
        let is_remark = it.message.contains("(re)run Biber")
            || (is_complete && it.message.starts_with(SOME_MISSING));
        it.is_error || !is_remark
    });
}

/// The labels and sources that a build did not find.
pub(crate) fn missing(problems: &[Problem]) -> BTreeSet<String> {
    let messages = problems.iter().map(|it| it.message.as_str());
    messages
        .filter(|it| it.contains("undefined") && !it.starts_with(SOME_MISSING))
        // Without the page and the line, which change all the time.
        .map(|it| it.split(" on page ").next().unwrap_or(it))
        .map(|it| it.split(" on input line ").next().unwrap_or(it))
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "% !TEX program = pdflatex\n\\documentclass{report}\n\
        \\input{style}\n\\begin{document}\n\\chapter{A}\n\\input{a/one}\n\
        \x20 \\input{./a/two.tex} % the second\n% \\input{a/three}\n\\input{a/four}\n\\end{document}\n";

    #[test]
    fn finds_the_notes_and_keeps_the_lines() {
        let notebook = Notebook::read(MAIN).unwrap();
        let files: Vec<_> = notebook.files().collect();
        assert_eq!(
            files,
            ["a/one.tex", "a/two.tex", "a/four.tex"].map(Path::new)
        );
        let recording = notebook.recording();
        assert_eq!(recording.lines().count(), MAIN.lines().count());
        assert!(recording.starts_with("% !TEX program = pdflatex\n\\makeatletter"));
        assert!(recording.contains("\\chapter{A}\n\\reamnote{0}\\input{a/one}\n"));
        assert!(recording.contains("\n  \\reamnote{1}\\input{./a/two.tex} % the second\n"));

        let counters = vec![("page".to_string(), 7), ("equation".to_string(), -1)];
        let alone = notebook.alone(1, &counters, false);
        assert_eq!(alone.lines().count(), MAIN.lines().count());
        assert!(alone.contains("\\def\\reamnote{\\reamset{page}{7}\\reamset{equation}{-1}}"));
        assert!(alone.contains("\\chapter{A}\n\n  \\reamnote\\input{./a/two.tex} % the second\n"));
        assert!(!alone.contains("\\input{a/one}") && !alone.contains("\n\\input{a/four}"));
        // Not a note: it belongs to the preamble.
        assert!(alone.contains("\n\\input{style}\n"));
        assert!(!alone.contains("bibliography"));
        assert!(notebook.alone(1, &counters, true).contains(".bbl"));
    }

    #[test]
    fn unclear_main_files_are_built_whole() {
        let with = |line: &str| MAIN.replace("\\chapter{A}", line);
        assert!(Notebook::read(&with("\\section{B}")).is_some());
        for line in [
            "\\includeonly{a/one}",
            "\\iffalse",
            "\\begin{comment}",
            "\\begin{verbatim}",
            "\\input{a/one}",
        ] {
            assert!(Notebook::read(&with(line)).is_none(), "{line}");
        }
        assert!(Notebook::read(&format!("%&fast\n{MAIN}")).is_none());
        assert!(Notebook::read(&format!("\u{feff}{MAIN}")).is_none());
        assert!(Notebook::read("\\begin{document}\n\\input{one}\n\\end{document}").is_none());
        // These are no lines of notes, and always stay.
        let main = with("{\\small \\input{b}}\n\\input{../c}\n\\input{/etc/d}\n\\input{\\e}");
        assert_eq!(Notebook::read(&main).unwrap().notes.len(), 3);
    }

    #[test]
    fn only_plain_counters_count() {
        let log = "This is pdfTeX\nream-note:0:page=1\nream-note:0:tcolorbox@number=28\n\
            [1]\nream-note:1:page=4\nream-note:1:equation=17\\input{x}\n\
            ream-note:2:page=5\nream-note:2:a}\\evil{=3\nream-note:3:equation=2\n\
            ream-note:4:page=1\nream-note:4:page=2\nream-note:99:page=1\nream-note:x\n";
        let found = counters(log, 6);
        assert_eq!(
            found[0],
            Some(vec![("page".into(), 1), ("tcolorbox@number".into(), 28)])
        );
        // A command, a name that is none, no page, twice, and nothing.
        assert_eq!(found[1..], [None, None, None, None, None]);
        for value in ["", "-", "+1", "1 ", "99999999999", "0x1"] {
            assert_eq!(counter(&format!("page={value}")), None, "{value}");
        }
        assert_eq!(without_records(log), "This is pdfTeX\n[1]\n");
    }

    #[test]
    fn only_plain_labels_of_others_are_known() {
        let aux = "\\relax \n\\newlabel{sec:one}{{1.1}{3}{Été: a title}{section.1.1}{}}\n\
            \\newlabel{sec:one@cref}{{[section][1][1]1.1}{[1][3][]3}}\n\
            \\newlabel{own}{{1}{1}}\n\\newlabel{own@cref}{{[a][1][]1}{1}}\n\
            \\newlabel{evil}{{\\input{x}}{1}}\n\\newlabel{hidden}{{^^5cinput}{1}}\n\
            \\newlabel{open}{{1}}{}{1}\n\\newlabel{broken}{{1}{1}\n\
            \\newlabel{a\\b}{{1}{1}}\n\\newlabel{x}{{1}{1}}\\evil\n\\evil{y}\n";
        assert_eq!(
            labels(aux, "Text \\label{own} and \\ref{sec:one}"),
            "\\reamlabel{sec:one}{{1.1}{3}{Été: a title}{section.1.1}{}}\n\
             \\reamlabel{sec:one@cref}{{[section][1][1]1.1}{[1][3][]3}}\n"
        );
    }

    #[test]
    fn notes_that_set_something_are_noticed() {
        for note in [
            "\\newcommand{\\R}{x}",
            "Text \\def\\x{y}",
            "\\appendix",
            "\\graphicspath{{a/}}",
            "\\DeclareMathOperator{\\a}{a}",
            "\\lstset{a=b}",
            "\\AtEndDocument{x}",
        ] {
            assert!(sets_something(note), "{note}");
        }
        let plain = "\\section{A}\\label{a}\n\\newpage % \\def\\x{}\n\\input{created/x}\\newline \
            $\\frac{1}{2} \\leq \\alpha \\subset \\displaystyle X$ \\begin{theorem}x\\end{theorem} \\textbf{a} \\cref{b}";
        assert!(!sets_something(plain));
        assert_eq!(parts(plain), [Path::new("created/x.tex")]);
    }

    #[test]
    fn what_is_missing_does_not_depend_on_its_place() {
        let problem = |message: &str| Problem {
            is_error: false,
            message: message.into(),
            hints: Vec::new(),
            place: None,
        };
        let one = missing(&[problem(
            "Reference `a' on page 1 undefined on input line 4.",
        )]);
        let two = missing(&[
            problem("Reference `a' on page 9 undefined on input line 7."),
            problem("Marginpar on page 1 moved."),
        ]);
        assert_eq!(one, two);
        assert_eq!(one.len(), 1);

        let some = problem("There were undefined references.");
        let mut problems = vec![some.clone(), problem("Please (re)run Biber on the file:")];
        without_remarks(&mut problems);
        assert_eq!(problems, []);
        let mut problems = vec![
            some,
            problem("Citation 'x' on page 1 undefined on input line 4."),
        ];
        without_remarks(&mut problems);
        assert_eq!(problems.len(), 2);
    }
}
