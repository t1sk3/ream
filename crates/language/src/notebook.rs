//! Notebooks: a main file with a heading for each course, and below it a line
//! for each note, which is a file in the folder of the course. This finds the
//! courses, and the place for a new note. The user may have changed the main
//! file in any way, so where the place is not certain, there is none.

use std::{iter, ops::Range};

use unicode_normalization::{UnicodeNormalization as _, char::canonical_combining_class};

use crate::structure::{OwnCommands, Part, argument, group, only_code, parts};

/// Longer names are cut off at a word.
const MAX_NAME: usize = 60;

/// What the creators keep there are no notes.
const CREATED: &str = "created";

/// The commands of LaTeX's headings, by their level.
const HEADINGS: [&str; 5] = ["part", "chapter", "section", "subsection", "subsubsection"];

/// The courses of a main file.
#[derive(Debug, Clone)]
pub struct Notebook {
    language: &'static str,
    text: String,
    /// The text without comments, with the same places.
    code: String,
    /// The part of the text that is the document.
    body: Range<usize>,
    pub courses: Vec<Course>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Course {
    pub title: String,
    /// As the main file writes it, such as `linear-algebra`. `None` as long as
    /// the course has no notes.
    pub folder: Option<String>,
    /// Its notes as the main file writes them, in their order.
    pub notes: Vec<String>,
    /// Of its heading, as [`crate::structure::Heading::level`]. `None` for
    /// notes above all headings.
    pub level: Option<u8>,
    /// The LaTeX command of its heading. `None` if it takes more than a title.
    command: Option<String>,
    /// Behind the last note, or behind the heading and its text.
    /// `None` if a line cannot go there.
    end: Option<usize>,
    form: Option<Form>,
}

/// How the main file writes the line of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Form {
    indent: String,
    /// `input` or `include` in LaTeX.
    command: String,
    /// Whether LaTeX's `.tex` is there.
    has_ending: bool,
}

/// A main file with a note added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// `None` if there is no place that is certainly right.
    pub text: Option<String>,
    /// What had to be added, for the user to do it by hand.
    pub lines: String,
}

struct Heading {
    title: String,
    level: u8,
    command: Option<String>,
    /// Without a number in LaTeX, such as a preface.
    is_starred: bool,
    end: usize,
}

struct Include {
    path: String,
    at: usize,
    end: usize,
    /// `None` for those that a note cannot copy, such as `\subfile`.
    form: Option<Form>,
}

impl Notebook {
    /// `language` is "typst" or "latex".
    pub fn read(text: &str, language: &'static str) -> Self {
        let code = live_code(text, language);
        let mut body = 0..text.len();
        if language == "latex" {
            const BEGIN: &str = "\\begin{document}";
            body.start = code.find(BEGIN).map_or(0, |it| it + BEGIN.len());
            let end = code[body.start..].find("\\end{document}");
            body.end = end.map_or(text.len(), |it| body.start + it);
        }
        let mut this = Self {
            language,
            text: text.to_owned(),
            code,
            body,
            courses: Vec::new(),
        };
        this.courses = this.find_courses();
        this
    }

    /// Whether a note has a date in its name, as those of a notebook do.
    pub fn has_dated_notes(&self) -> bool {
        let mut notes = self.courses.iter().flat_map(|it| &it.notes);
        notes.any(|it| date_of(it).is_some())
    }

    /// The course with the newest note, or else the first.
    pub fn latest(&self) -> Option<usize> {
        let newest = |course: &Course| {
            let dates = course.notes.iter().filter_map(|it| date_of(it));
            dates.max().map(str::to_owned)
        };
        let dated = self.courses.iter().enumerate();
        let dated = dated.filter_map(|(index, it)| Some((newest(it)?, index)));
        let latest = dated.max().map(|it| it.1);
        latest.or((!self.courses.is_empty()).then_some(0))
    }

    /// The folder for a course that has none yet, called `title`. `is_taken`
    /// says whether a folder of that name is there already.
    pub fn folder_for(&self, title: &str, is_taken: impl Fn(&str) -> bool) -> String {
        let folders = || self.courses.iter().filter_map(|it| it.folder.as_deref());
        // Next to the others.
        let beside = folders().next_back().and_then(|it| it.rsplit_once('/'));
        let beside = beside.map_or(String::new(), |it| format!("{}/", it.0));
        let name = folder_name(title);
        let is_own = !slug(title).is_empty();
        let mut folder = format!("{beside}{name}");
        let mut number = 2;
        // A folder with exactly this name was made for the course by hand,
        // unless another course uses it.
        while folders().any(|it| it.eq_ignore_ascii_case(&folder)) || (!is_own && is_taken(&folder))
        {
            folder = format!("{beside}{name}-{number}");
            number += 1;
        }
        folder
    }

    /// Adds the note `name`, without its ending, below the others of the
    /// course. `folder` is that of the course.
    pub fn add_note(&self, course: usize, folder: &str, name: &str) -> Added {
        let course = &self.courses[course];
        let form = course.form.clone().unwrap_or_else(|| self.usual_form());
        let path = self.path(&form, folder, name);
        let line = self.line(&form, &path);
        let is_first = course.notes.is_empty();
        let text = course.end.and_then(|at| {
            let new = if is_first {
                self.with_paragraphs(at, &line)
            } else {
                self.with_line(at, &line)
            };
            self.has_only_more(&new, &[&path]).then_some(new)
        });
        Added {
            text,
            lines: line.trim_start().to_owned(),
        }
    }

    /// The level of the heading that a new course gets.
    pub fn level_of_new(&self) -> u8 {
        let mut levels = self.courses.iter().rev().filter_map(|it| it.level);
        levels.next().unwrap_or_else(|| self.usual_level())
    }

    /// Adds a course with its first note. `title` is written in the language
    /// of the main file.
    pub fn add_course(&self, title: &str, folder: &str, name: &str) -> Added {
        let form = self.usual_form();
        let path = self.path(&form, folder, name);
        let line = self.line(&form, &path);
        let last = self.courses.iter().rev().find(|it| it.level.is_some());
        let level = self.level_of_new();
        let command = match last {
            Some(course) => course.command.as_deref(),
            None => HEADINGS.get(usize::from(level)).copied(),
        };
        let heading = match (self.language, command) {
            ("typst", _) => Some(format!("{} {title}", "=".repeat(level.into()))),
            (_, Some(command)) => Some(format!("\\{command}{{{title}}}")),
            _ => None,
        };
        let Some(heading) = heading else {
            return Added {
                text: None,
                lines: line.trim_start().to_owned(),
            };
        };
        let lines = format!("{heading}{0}{0}{line}", self.line_end());
        let end = match self.courses.last() {
            // Text behind the last note belongs to that course.
            Some(course) => course.end.map(|it| self.behind_text(it, self.body.end)),
            None => self.end_of_body(),
        };
        let text = end.and_then(|at| {
            let new = self.with_paragraphs(at, &lines);
            self.has_only_more(&new, &[title, &path]).then_some(new)
        });
        Added { text, lines }
    }

    fn find_courses(&self) -> Vec<Course> {
        let own = match self.language {
            "latex" => OwnCommands::of([self.code.as_str()]),
            _ => OwnCommands::default(),
        };
        // Each heading with what comes below it, up to the next.
        let mut sections: Vec<(Option<Heading>, Vec<Include>, usize)> =
            vec![(None, Vec::new(), self.body.end)];
        for (at, part) in parts(&self.code, self.language, &own) {
            if !self.body.contains(&at) {
                continue;
            }
            match part {
                Part::Heading(level, title) => {
                    sections.last_mut().expect("there is a first").2 = at;
                    let heading = self.heading(at, level, title, &own);
                    sections.push((Some(heading), Vec::new(), self.body.end));
                }
                Part::File(path) => {
                    let section = sections.last_mut().expect("there is a first");
                    let include = self.include(at, path);
                    // Notes above all headings are only sure by their dates.
                    if folder_of(&include.path).is_some()
                        && (section.0.is_some() || date_of(&include.path).is_some())
                    {
                        section.1.push(include);
                    }
                }
            }
        }
        let with_notes = sections.iter().filter(|it| !it.1.is_empty());
        let mut levels: Vec<_> = with_notes
            .filter_map(|it| Some(it.0.as_ref()?.level))
            .collect();
        if levels.is_empty() {
            levels.push(self.usual_level());
        }
        let courses = sections
            .into_iter()
            .filter_map(|(heading, includes, end)| self.course(heading, &includes, end, &levels));
        courses.collect()
    }

    /// `end` is where the next heading is, and `levels` are those of courses.
    fn course(
        &self,
        heading: Option<Heading>,
        includes: &[Include],
        end: usize,
        levels: &[u8],
    ) -> Option<Course> {
        let dated = includes.iter().rev().find(|it| date_of(&it.path).is_some());
        let Some(usual) = dated.or(includes.last()) else {
            let heading = heading?;
            if !levels.contains(&heading.level) || heading.is_starred {
                return None;
            }
            return Some(Course {
                title: heading.title,
                folder: None,
                notes: Vec::new(),
                level: Some(heading.level),
                command: heading.command,
                end: Some(self.behind_text(heading.end, end)),
                form: None,
            });
        };
        let folder = folder_of(&usual.path)?;
        let notes = || {
            let all = includes.iter();
            all.filter(|it| folder_of(&it.path) == Some(folder))
        };
        let last = notes().next_back()?;
        let title = heading.as_ref().map(|it| it.title.clone());
        Some(Course {
            title: title.unwrap_or_else(|| folder.to_owned()),
            folder: Some(folder.to_owned()),
            notes: notes().map(|it| it.path.clone()).collect(),
            level: heading.as_ref().map(|it| it.level),
            command: heading.and_then(|it| it.command),
            end: self.behind_note(last),
            form: last.form.clone(),
        })
    }

    fn heading(&self, at: usize, level: u8, title: String, own: &OwnCommands) -> Heading {
        let mut heading = Heading {
            title,
            level,
            command: None,
            is_starred: false,
            end: self.end_of_line(at),
        };
        if self.language != "latex" {
            return heading;
        }
        let name = command_at(&self.code, at);
        let after = at + 1 + name.len();
        let own_heading = own.headings.get(name);
        let title = match own_heading {
            Some((_, pattern)) => OwnCommands::argument_of(&self.code, after, pattern),
            None => {
                argument(&self.code, after).and_then(|it| Some((it + 1, group(&self.code, it)?)))
            }
        };
        if let Some((start, inside)) = title {
            heading.end = self.end_of_line(start + inside.len());
        }
        let is_simple = own_heading.is_none_or(|(_, it)| {
            (it.argument, it.before.as_str(), it.after.as_str()) == (0, "", "")
        });
        heading.command = is_simple.then(|| name.to_owned());
        heading.is_starred = self.code[after..].starts_with('*');
        heading
    }

    fn include(&self, at: usize, path: String) -> Include {
        let code = &self.code[at..];
        let line = self.start_of_line(at);
        let indent = self.text[line..at].to_owned();
        let (command, end) = if self.language == "latex" {
            let name = command_at(&self.code, at);
            let end = argument(&self.code, at + 1 + name.len())
                .and_then(|it| Some(it + group(&self.code, it)?.len() + 2));
            let is_known = matches!(name, "input" | "include");
            (is_known.then_some(name), end)
        } else {
            // The place is that of the line.
            let start = code.strip_prefix("#include \"");
            let end = start.and_then(|it| it.find('"'));
            (
                Some("include"),
                end.map(|it| at + "#include \"".len() + it + 1),
            )
        };
        let form = command.map(|command| Form {
            indent,
            command: command.to_owned(),
            has_ending: path.ends_with(".tex"),
        });
        Include {
            path,
            at,
            end: end.unwrap_or(at),
            form: form.filter(|_| end.is_some()),
        }
    }

    /// The end of the line of a note, if another line can follow it.
    fn behind_note(&self, note: &Include) -> Option<usize> {
        note.form.as_ref()?;
        let line = self.start_of_line(note.at);
        let end = self.end_of_line(note.end);
        let is_first = self.code[line..note.at].trim().is_empty();
        (is_first && is_whole(&self.code[note.end..end])).then_some(end)
    }

    /// Behind the paragraphs of plain text that follow `from`, such as who
    /// teaches the course. Commands and comments may belong to what is next.
    fn behind_text(&self, from: usize, limit: usize) -> usize {
        let mut end = from;
        let mut paragraph: Option<Range<usize>> = None;
        let mut at = from + self.text[from..].find('\n').map_or(0, |it| it + 1);
        while at > from && at < limit {
            let line_end = self.end_of_line(at);
            let (line, code) = (&self.text[at..line_end], &self.code[at..line_end]);
            if line.trim().is_empty() {
                match paragraph.take() {
                    Some(it) if !is_whole(&self.code[it.clone()]) => return end,
                    Some(it) => end = it.end,
                    None => {}
                }
            } else {
                let start = code.trim_start();
                let is_text = line == code
                    && (start.starts_with("\\label{")
                        || !start.starts_with(['\\', '#', '=', '{', '}', '[', ']']));
                if !is_text {
                    return end;
                }
                paragraph = Some(paragraph.map_or(at, |it| it.start)..line_end);
            }
            let Some(next) = self.text[line_end..].find('\n') else {
                break;
            };
            at = line_end + next + 1;
        }
        match paragraph {
            Some(it) if is_whole(&self.code[it.clone()]) => it.end,
            _ => end,
        }
    }

    /// Where a document without courses can go on.
    fn end_of_body(&self) -> Option<usize> {
        let before = &self.text[..self.body.end];
        let is_whole =
            self.language != "latex" || (self.body.end < self.text.len() && before.ends_with('\n'));
        is_whole.then(|| before.trim_end().len())
    }

    /// How other courses write their notes, or else as the template does.
    fn usual_form(&self) -> Form {
        let forms = self.courses.iter().rev().filter_map(|it| it.form.clone());
        let usual = Form {
            indent: String::new(),
            command: if self.language == "latex" {
                "input".into()
            } else {
                "include".into()
            },
            has_ending: false,
        };
        forms.into_iter().next().unwrap_or(usual)
    }

    /// Of a course, if there is none to compare with.
    fn usual_level(&self) -> u8 {
        let has_chapters = || {
            let classes = ["report}", "book}", "scrreprt}", "memoir}"];
            let class = self.code.split_once("\\documentclass");
            let class = class.and_then(|it| it.1.lines().next()).unwrap_or("");
            self.code.contains("\\chapter{") || classes.iter().any(|it| class.contains(it))
        };
        if self.language == "typst" || has_chapters() {
            1
        } else {
            2
        }
    }

    fn path(&self, form: &Form, folder: &str, name: &str) -> String {
        let ending = match self.language {
            "typst" => ".typ",
            _ if form.has_ending => ".tex",
            _ => "",
        };
        format!("{folder}/{name}{ending}")
    }

    fn line(&self, form: &Form, path: &str) -> String {
        let (indent, command) = (&form.indent, &form.command);
        if self.language == "typst" {
            format!("{indent}#include \"{path}\"")
        } else {
            format!("{indent}\\{command}{{{path}}}")
        }
    }

    fn line_end(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// `at` is the end of a line.
    fn with_line(&self, at: usize, line: &str) -> String {
        let (before, after) = self.text.split_at(at);
        format!("{before}{}{line}{after}", self.line_end())
    }

    /// With an empty line around `lines`.
    fn with_paragraphs(&self, at: usize, lines: &str) -> String {
        let (before, after) = self.text.split_at(at);
        let end = self.line_end();
        let above = if before.trim().is_empty() {
            String::new()
        } else {
            end.repeat(2)
        };
        let next = after.strip_prefix(end);
        let below = match next {
            // The line that follows is not empty.
            Some(next) if !next.trim().is_empty() && !next.starts_with(end) => end,
            _ => "",
        };
        format!("{before}{above}{lines}{below}{after}")
    }

    /// Whether `new` has the same headings and files as before, and `more`.
    /// A line in a comment, for example, would not count.
    fn has_only_more(&self, new: &str, more: &[&str]) -> bool {
        let all = |text: &str| -> Vec<String> {
            let code = live_code(text, self.language);
            let own = OwnCommands::of([code.as_str()]);
            let parts = parts(&code, self.language, &own).into_iter();
            let parts = parts.map(|(_, it)| match it {
                Part::Heading(level, title) => format!("{level} {title}"),
                Part::File(path) => path,
            });
            parts.collect()
        };
        let (old, new) = (all(&self.text), all(new));
        let same = iter::zip(&old, &new).take_while(|(old, new)| old == new);
        let same = same.count();
        let Some(added) = (new.len() == old.len() + more.len())
            .then(|| new.get(same..same + more.len()))
            .flatten()
        else {
            return false;
        };
        added.last().map(String::as_str) == more.last().copied()
            && new[same + more.len()..] == old[same..]
    }

    fn start_of_line(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |it| it + 1)
    }

    /// Before its line break.
    fn end_of_line(&self, at: usize) -> usize {
        let end = self.text[at..].find('\n');
        let end = end.map_or(self.text.len(), |it| at + it);
        end - usize::from(end > at && self.text[..end].ends_with('\r'))
    }
}

/// The text without comments and what LaTeX leaves out, as spaces.
fn live_code(text: &str, language: &str) -> String {
    let mut code = only_code(text, language);
    if language != "latex" {
        return code;
    }
    let mut from = 0;
    while let Some(start) = code[from..].find("\\iffalse").map(|it| from + it) {
        let end = code[start..].find("\\fi\n").or(code[start..].find("\\fi "));
        let end = end.map_or(code.len(), |it| start + it + "\\fi".len());
        let blank = |it: char| {
            if it == '\n' {
                "\n".into()
            } else {
                " ".repeat(it.len_utf8())
            }
        };
        let blank: String = code[start..end].chars().map(blank).collect();
        code.replace_range(start..end, &blank);
        from = end;
    }
    code
}

/// Whether everything that opens in the code also closes there.
fn is_whole(code: &str) -> bool {
    let count = |sign: char| code.matches(sign).count();
    let mut pairs = [('{', '}'), ('[', ']'), ('(', ')')].into_iter();
    pairs.all(|(open, close)| count(open) == count(close)) && count('$') % 2 == 0
}

/// The name of the LaTeX command whose backslash is at `at`.
fn command_at(code: &str, at: usize) -> &str {
    let rest = &code[at + 1..];
    let length = rest.find(|it: char| !it.is_ascii_alphabetic());
    &rest[..length.unwrap_or(rest.len())]
}

/// The folder of a note as it is written. `None` for files that are no notes.
fn folder_of(path: &str) -> Option<&str> {
    let (folder, name) = path.rsplit_once('/')?;
    let mut names = folder.split('/').filter(|it| !matches!(*it, "" | "."));
    let is_inside = names.clone().all(|it| it != "..");
    let first = names.next()?;
    // LaTeX may put them together from commands.
    let is_plain = !path.contains(['\\', '"', '{', '@']);
    (!name.is_empty() && first != CREATED && is_inside && is_plain).then_some(folder)
}

/// The date `YYYY-MM-DD` that the name of a file starts with.
pub fn date_of(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    let date = name.get(..10)?;
    let fits = iter::zip(date.bytes(), *b"0000-00-00").all(|(it, form)| match form {
        b'-' => it == b'-',
        _ => it.is_ascii_digit(),
    });
    let is_whole = !name[10..].starts_with(|it: char| it.is_ascii_digit());
    (fits && is_whole).then_some(date)
}

/// The name of a note's file without its ending: the date and the title.
pub fn note_name(date: &str, title: &str) -> String {
    match slug(title).as_str() {
        "" => date.to_owned(),
        slug => format!("{date}-{slug}"),
    }
}

fn folder_name(title: &str) -> String {
    let slug = slug(title);
    // Names that Windows keeps for devices.
    let is_device = matches!(slug.as_str(), "con" | "prn" | "aux" | "nul")
        || (slug.len() == 4 && (slug.starts_with("com") || slug.starts_with("lpt")));
    match slug.as_str() {
        "" => "course".into(),
        _ if is_device || slug == CREATED => format!("course-{slug}"),
        _ => slug,
    }
}

/// Only small letters without accents, digits and hyphens, which every LaTeX
/// and every system can have in a path. Empty for scripts without them.
fn slug(title: &str) -> String {
    let mut slug = String::new();
    for char in title.nfkd().flat_map(char::to_lowercase) {
        let plain = match char {
            'ß' => "ss",
            'æ' => "ae",
            'œ' => "oe",
            'ø' => "o",
            'đ' | 'ð' => "d",
            'ł' => "l",
            'þ' => "th",
            'ħ' => "h",
            'ı' => "i",
            // Within a word, as in "Newton's".
            '\'' | '’' => continue,
            _ if canonical_combining_class(char) != 0 => continue,
            _ if char.is_ascii_alphanumeric() => {
                slug.push(char);
                continue;
            }
            _ => {
                if !slug.is_empty() && !slug.ends_with('-') {
                    slug.push('-');
                }
                continue;
            }
        };
        slug.push_str(plain);
    }
    if slug.len() > MAX_NAME {
        let cut = &slug[..=MAX_NAME];
        let end = cut.rfind('-').filter(|it| *it > MAX_NAME / 2);
        slug.truncate(end.unwrap_or(MAX_NAME));
    }
    slug.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests;
