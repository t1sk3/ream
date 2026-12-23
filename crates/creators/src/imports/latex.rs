//! LaTeX: `\usepackage` and settings such as `\usetikzlibrary` go into the
//! preamble of the main file, never into a created file. Ream reads what
//! the preamble and the files it loads with `\input` already have, adds
//! only what is missing, merges options, and says where options clash.
//! The lines it adds end with a comment, so that it can take them away
//! again when nothing needs them any more.

use std::{collections::BTreeMap, ops::Range};

use crate::Need;

/// The end of every line that Ream adds.
pub const MARK: &str = "% added by Ream";
const PACKAGE_COMMANDS: [&str; 2] = ["usepackage", "RequirePackage"];
/// Commands that load libraries of a package, which created code may need.
const LIBRARY_COMMANDS: [&str; 5] = [
    "usetikzlibrary",
    "usepgfplotslibrary",
    "tcbuselibrary",
    "usegdlibrary",
    // Only for `compat=`, which plots set.
    "pgfplotsset",
];
/// Whether a library that the preamble loads is the one needed. Any
/// `compat=` of pgfplots will do: a newer one is the project's choice.
fn is_same_library(command: &str, have: &str, need: &str) -> bool {
    have == need
        || (command == "pgfplotsset" && have.starts_with("compat=") && need.starts_with("compat="))
}

/// How deep `\input` is followed, against files that load each other.
const MAX_DEPTH: usize = 4;

/// A package that the preamble loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub name: String,
    pub options: Vec<String>,
    /// Where: `None` for the main file, otherwise as `\input` names it.
    pub file: Option<String>,
    /// The whole command, in that file.
    pub range: Range<usize>,
    /// Where its options are, or would go: an edit there changes them.
    options_range: Range<usize>,
    /// The same command loads other packages too.
    pub is_shared: bool,
}

/// A command with an argument in braces, such as `\usepackage[a]{b}`.
struct Command {
    name: String,
    range: Range<usize>,
    /// Inside the brackets, or where they would go.
    options: Range<usize>,
    has_options: bool,
    /// Inside the braces.
    argument: Range<usize>,
}

/// The text with comments blanked out, so that offsets stay the same.
fn mask(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'%' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    bytes[index] = b' ';
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }
    // Whole characters became spaces, from a `%` to the end of the line.
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

/// Where the preamble ends.
fn preamble_end(masked: &str) -> usize {
    masked.find("\\begin{document}").unwrap_or(masked.len())
}

/// The commands in `masked[..end]` named one of `names`.
fn commands(masked: &str, end: usize, names: &[&str]) -> Vec<Command> {
    let bytes = masked.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < end {
        if bytes[index] != b'\\' {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        let name_start = index;
        while index < end && bytes[index].is_ascii_alphabetic() {
            index += 1;
        }
        if index == name_start {
            // An escaped sign, such as `\%`.
            index += 1;
            continue;
        }
        let name = &masked[name_start..index];
        if !names.contains(&name) {
            continue;
        }
        let mut at = skip_space(bytes, index, end);
        let (options, has_options) = if bytes.get(at) == Some(&b'[') {
            let Some(close) = closing(bytes, at, end) else {
                continue;
            };
            let options = at + 1..close;
            at = skip_space(bytes, close + 1, end);
            (options, true)
        } else {
            (at..at, false)
        };
        if bytes.get(at) != Some(&b'{') {
            continue;
        }
        let Some(close) = closing(bytes, at, end) else {
            continue;
        };
        found.push(Command {
            name: name.to_owned(),
            range: start..close + 1,
            options,
            has_options,
            argument: at + 1..close,
        });
        index = close + 1;
    }
    found
}

fn skip_space(bytes: &[u8], mut index: usize, end: usize) -> usize {
    while index < end && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// The bracket or brace that closes the one at `open`. Braces inside are
/// counted, and escaped signs skipped.
fn closing(bytes: &[u8], open: usize, end: usize) -> Option<usize> {
    let left = bytes[open];
    let mut braces = 0usize;
    let mut index = open + 1;
    while index < end {
        match bytes[index] {
            b'\\' => index += 1,
            b'{' => braces += 1,
            b'}' if braces == 0 => return (left == b'{').then_some(index),
            b'}' => braces -= 1,
            b']' if left == b'[' && braces == 0 => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

/// A list such as `a, b={c,d}`, split at commas outside of braces.
fn items(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (index, char) in text.char_indices() {
        match char {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(text[start..index].trim().to_owned());
                start = index + 1;
            }
            _ => {}
        }
    }
    items.push(text[start..].trim().to_owned());
    items.retain(|it| !it.is_empty());
    items
}

/// What the preamble of `main` and the files it loads have: packages and
/// the libraries loaded by each command in [`LIBRARY_COMMANDS`].
struct Preamble {
    packages: Vec<Loaded>,
    libraries: Vec<(String, String)>,
}

fn read_preamble(main: &str, read: &dyn Fn(&str) -> Option<String>) -> Preamble {
    let mut preamble = Preamble {
        packages: Vec::new(),
        libraries: Vec::new(),
    };
    let mut seen = Vec::new();
    read_file(main, None, read, 0, &mut seen, &mut preamble);
    preamble
}

fn read_file(
    text: &str,
    file: Option<String>,
    read: &dyn Fn(&str) -> Option<String>,
    depth: usize,
    seen: &mut Vec<String>,
    preamble: &mut Preamble,
) {
    let masked = mask(text);
    let end = if file.is_none() {
        preamble_end(&masked)
    } else {
        masked.len()
    };
    let mut names = vec!["input"];
    names.extend(PACKAGE_COMMANDS);
    names.extend(LIBRARY_COMMANDS);
    for command in commands(&masked, end, &names) {
        let argument = &text[command.argument.clone()];
        if command.name == "input" {
            let name = argument.trim().to_owned();
            if depth < MAX_DEPTH && !seen.contains(&name) {
                seen.push(name.clone());
                let with_ending = format!("{name}.tex");
                if let Some(inner) = read(&name).or_else(|| read(&with_ending)) {
                    read_file(&inner, Some(name), read, depth + 1, seen, preamble);
                }
            }
        } else if PACKAGE_COMMANDS.contains(&command.name.as_str()) {
            let names = items(argument);
            let options = items(&text[command.options.clone()]);
            for name in &names {
                preamble.packages.push(Loaded {
                    name: name.clone(),
                    options: options.clone(),
                    file: file.clone(),
                    range: command.range.clone(),
                    options_range: if command.has_options {
                        command.options.clone()
                    } else {
                        command.argument.start - 1..command.argument.start - 1
                    },
                    is_shared: names.len() > 1,
                });
            }
        } else {
            for name in items(argument) {
                preamble.libraries.push((command.name.clone(), name));
            }
        }
    }
}

/// The packages that the preamble of `main` loads, also through `\input`.
/// `read` gives the text of a file by the name that `\input` uses.
pub fn loaded(main: &str, read: &dyn Fn(&str) -> Option<String>) -> Vec<Loaded> {
    read_preamble(main, read).packages
}

/// What to change in the main file so that it has what created code needs.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Lines to add to the preamble.
    pub lines: Vec<String>,
    /// Options to change on packages that the main file loads.
    edits: Vec<(Range<usize>, String)>,
    /// Packages loaded with options that clash with the needed ones, in
    /// sentences for people. Ream changes nothing about them.
    pub clashes: Vec<String>,
    /// Where the lines go.
    at: usize,
}

impl Plan {
    /// Whether the main file stays as it is.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.edits.is_empty()
    }
}

/// The key of an option such as `margin=2cm`, and its value.
fn key_value(option: &str) -> (&str, Option<&str>) {
    match option.split_once('=') {
        Some((key, value)) => (key.trim(), Some(value.trim())),
        None => (option.trim(), None),
    }
}

/// What `main` lacks of `needs`.
pub fn plan(main: &str, needs: &[Need], read: &dyn Fn(&str) -> Option<String>) -> Plan {
    let preamble = read_preamble(main, read);
    let mut plan = Plan {
        at: insertion_point(main),
        ..Plan::default()
    };

    // Several created files may need the same package.
    let mut packages: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut order = Vec::new();
    let mut libraries: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for need in needs {
        match need {
            Need::Package { name, options } => {
                if !packages.contains_key(name.as_str()) {
                    order.push(name.as_str());
                }
                let wanted = packages.entry(name).or_default();
                for option in options {
                    if !wanted.contains(&option.as_str()) {
                        wanted.push(option);
                    }
                }
            }
            Need::Library { command, name } => {
                let have = preamble
                    .libraries
                    .iter()
                    .any(|(it, library)| it == command && is_same_library(command, library, name));
                let wanted = libraries.entry(command).or_default();
                if !have && !wanted.contains(&name.as_str()) {
                    wanted.push(name);
                }
            }
            Need::Typst { .. } => {}
        }
    }

    for name in order {
        let wanted = &packages[name];
        let Some(loaded) = preamble.packages.iter().find(|it| it.name == name) else {
            let options = if wanted.is_empty() {
                String::new()
            } else {
                format!("[{}]", wanted.join(", "))
            };
            plan.lines
                .push(format!("\\usepackage{options}{{{name}}} {MARK}"));
            continue;
        };
        let mut missing = Vec::new();
        let mut clashing = Vec::new();
        for option in wanted {
            let (key, value) = key_value(option);
            let theirs = loaded.options.iter().map(|it| key_value(it));
            match theirs.clone().find(|(it, _)| *it == key) {
                Some((_, their_value)) if their_value == value => {}
                Some(_) => clashing.push(*option),
                None => missing.push(*option),
            }
        }
        if !clashing.is_empty() {
            plan.clashes.push(tr!(
                "{package} is loaded with [{theirs}], but a created file needs [{ours}]",
                package = name,
                theirs = loaded.options.join(", "),
                ours = clashing.join(", ")
            ));
        } else if missing.is_empty() {
        } else if loaded.file.is_none() && !loaded.is_shared {
            let mut options = loaded.options.clone();
            options.extend(missing.iter().map(|it| it.to_string()));
            let options = options.join(", ");
            let range = loaded.options_range.clone();
            let text = if range.is_empty() && main[range.end..].starts_with('{') {
                format!("[{options}]")
            } else {
                options
            };
            plan.edits.push((range, text));
        } else {
            let place = loaded
                .file
                .clone()
                .unwrap_or_else(|| tr!("the main file").to_owned());
            plan.clashes.push(tr!(
                "{package} needs the options [{options}]: add them where it is loaded, in {file}",
                package = name,
                options = missing.join(", "),
                file = place
            ));
        }
    }

    for (command, names) in libraries {
        if !names.is_empty() {
            plan.lines
                .push(format!("\\{command}{{{}}} {MARK}", names.join(",")));
        }
    }
    plan
}

/// After the last package that the main file loads, or after the document
/// class, at the start of the next line.
fn insertion_point(main: &str) -> usize {
    let masked = mask(main);
    let end = preamble_end(&masked);
    let mut names = vec!["documentclass"];
    names.extend(PACKAGE_COMMANDS);
    names.extend(LIBRARY_COMMANDS);
    let last = commands(&masked, end, &names).last().map(|it| it.range.end);
    match last {
        Some(after) => main[after..]
            .find('\n')
            .map_or(main.len(), |it| after + it + 1),
        None => 0,
    }
}

/// `main` with the plan carried out.
pub fn apply(main: &str, plan: &Plan) -> String {
    let mut text = main.to_owned();
    let mut changes: Vec<(Range<usize>, String)> = plan.edits.clone();
    if !plan.lines.is_empty() {
        let mut lines = plan.lines.join("\n") + "\n";
        if plan.at == main.len() && !main.is_empty() && !main.ends_with('\n') {
            lines.insert(0, '\n');
        }
        changes.push((plan.at..plan.at, lines));
    }
    changes.sort_by_key(|it| std::cmp::Reverse(it.0.start));
    for (range, new) in changes {
        text.replace_range(range, &new);
    }
    text
}

/// `main` without the lines that Ream added for what `needs` no longer has.
pub fn unneeded(main: &str, needs: &[Need]) -> String {
    let mut text = String::new();
    for line in main.split_inclusive('\n') {
        let content = line.trim_end();
        let Some(command) = content.strip_suffix(MARK) else {
            text += line;
            continue;
        };
        let masked = mask(command);
        let mut names = PACKAGE_COMMANDS.to_vec();
        names.extend(LIBRARY_COMMANDS);
        let Some(found) = commands(&masked, masked.len(), &names).pop() else {
            text += line;
            continue;
        };
        let argument = items(&command[found.argument.clone()]);
        let kept: Vec<_> = argument
            .iter()
            .filter(|name| {
                needs.iter().any(|need| match need {
                    Need::Package { name: it, .. } => {
                        PACKAGE_COMMANDS.contains(&found.name.as_str()) && it == *name
                    }
                    Need::Library { command, name: it } => {
                        *command == found.name && is_same_library(command, name, it)
                    }
                    Need::Typst { .. } => false,
                })
            })
            .collect();
        if kept.len() == argument.len() {
            text += line;
        } else if !kept.is_empty() {
            let kept: Vec<_> = kept.iter().map(|it| it.as_str()).collect();
            let mut changed = command.to_owned();
            changed.replace_range(found.argument.clone(), &kept.join(","));
            text += &format!("{changed}{MARK}{}", &line[content.len()..]);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "\\documentclass{article}\n\
        \\usepackage[margin=2cm]{geometry}\n\
        % \\usepackage{booktabs}\n\
        \\usepackage{graphicx,xcolor}\n\
        \\input{preamble}\n\
        \\begin{document}\n\
        \\usepackage{late}\n\
        \\end{document}\n";

    fn read(name: &str) -> Option<String> {
        (name == "preamble.tex")
            .then(|| "\\usepackage[final]{hyperref}\n\\usetikzlibrary{calc}\n".into())
    }

    fn library(command: &str, name: &str) -> Need {
        Need::Library {
            command: command.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_preamble_is_read_with_its_files_but_not_comments() {
        let loaded = loaded(MAIN, &read);
        let names: Vec<_> = loaded.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["geometry", "graphicx", "xcolor", "hyperref"]);
        assert_eq!(loaded[0].options, ["margin=2cm"]);
        assert!(loaded[1].is_shared);
        assert_eq!(loaded[3].file.as_deref(), Some("preamble"));
    }

    #[test]
    fn only_what_is_missing_is_added_after_the_packages() {
        let needs = [
            Need::package("booktabs"),
            Need::package("graphicx"),
            Need::package("booktabs"),
            library("usetikzlibrary", "calc"),
            library("usetikzlibrary", "arrows.meta"),
        ];
        let plan = plan(MAIN, &needs, &read);
        assert!(plan.clashes.is_empty());
        let text = apply(MAIN, &plan);
        assert!(text.contains(
            "\\usepackage{graphicx,xcolor}\n\\usepackage{booktabs} % added by Ream\n\
             \\usetikzlibrary{arrows.meta} % added by Ream\n\\input{preamble}"
        ));
        // Nothing twice, once everything is there.
        assert!(super::plan(&text, &needs, &read).is_empty());
    }

    #[test]
    fn options_are_merged_and_clashes_said() {
        let wants = |name: &str, options: &[&str]| Need::Package {
            name: name.into(),
            options: options.iter().map(|it| it.to_string()).collect(),
        };
        let plan = plan(
            MAIN,
            &[
                wants("geometry", &["margin=2cm", "landscape"]),
                wants("hyperref", &["hidelinks"]),
                wants("xcolor", &["table"]),
            ],
            &read,
        );
        let text = apply(MAIN, &plan);
        assert!(text.contains("\\usepackage[margin=2cm, landscape]{geometry}"));
        // In another file, and with other packages: said, not changed.
        assert_eq!(plan.clashes.len(), 2, "{:?}", plan.clashes);
        assert!(text.contains("\\usepackage{graphicx,xcolor}\n"));

        let plan = super::plan(MAIN, &[wants("geometry", &["margin=1in"])], &read);
        assert!(plan.is_empty());
        assert_eq!(
            plan.clashes,
            ["geometry is loaded with [margin=2cm], but a created file needs [margin=1in]"]
        );
    }

    #[test]
    fn options_go_onto_a_package_without_any() {
        let main = "\\documentclass{article}\n\\usepackage{xcolor}\n";
        let needs = [Need::Package {
            name: "xcolor".into(),
            options: vec!["table".into()],
        }];
        let text = apply(main, &plan(main, &needs, &|_| None));
        assert_eq!(
            text,
            "\\documentclass{article}\n\\usepackage[table]{xcolor}\n"
        );
    }

    #[test]
    fn a_file_without_packages_gets_them_after_its_class() {
        let main = "\\documentclass[a4paper]{article}\n\\begin{document}\n";
        let text = apply(main, &plan(main, &[Need::package("booktabs")], &|_| None));
        assert_eq!(
            text,
            "\\documentclass[a4paper]{article}\n\\usepackage{booktabs} % added by Ream\n\\begin{document}\n"
        );
    }

    #[test]
    fn what_is_no_longer_needed_goes_and_nothing_else() {
        let main = "\\documentclass{article}\n\\usepackage{booktabs} % added by Ream\n\
            \\usepackage{tikz} % added by Ream\n\\usetikzlibrary{calc,arrows.meta} % added by Ream\n\
            \\usepackage{amsmath}\n";
        let needs = [Need::package("tikz"), library("usetikzlibrary", "calc")];
        assert_eq!(
            unneeded(main, &needs),
            "\\documentclass{article}\n\\usepackage{tikz} % added by Ream\n\
             \\usetikzlibrary{calc} % added by Ream\n\\usepackage{amsmath}\n"
        );
    }
}
