//! Names of labels and sources, wherever they are used in a project.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use crate::{
    builtin::Builtin,
    structure::{OwnCommands, Pattern, group, only_code},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameKind {
    Label,
    Source,
}

/// A name in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Use {
    range: Range<usize>,
    /// `None` in Typst, where both look the same.
    kind: Option<NameKind>,
    is_definition: bool,
    /// What a command of the document's own adds around the name.
    around: Option<Pattern>,
}

/// The languages whose files may use the names, with their endings.
const LANGUAGES: [(&str, &[&str]); 3] = [
    ("latex", &["tex", "ltx"]),
    ("typst", &["typ"]),
    ("bibtex", &["bib"]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub name: String,
    pub kind: NameKind,
}

/// The name at `offset`.
pub fn name_at(builtin: &Builtin, text: &str, offset: usize) -> Option<Name> {
    let own = match builtin.language {
        "latex" => builtin.own_commands(text, &builtin.texts(&["tex", "ltx"])),
        _ => OwnCommands::default(),
    };
    let uses = uses(text, builtin.language, &own);
    let found = uses
        .into_iter()
        .find(|it| it.range.start <= offset && offset <= it.range.end)?;
    let name = found.name(text);
    let kind = found.kind.unwrap_or_else(|| {
        let is_source = builtin.sources(text).iter().any(|it| it.key == name);
        if is_source {
            NameKind::Source
        } else {
            NameKind::Label
        }
    });
    Some(Name { name, kind })
}

/// Why `new` cannot be a name, if so. `texts` are all those of the project with
/// their languages.
pub fn problem_with(name: &Name, new: &str, texts: &[(&str, &str)]) -> Option<String> {
    let own = own_commands(texts);
    let in_typst = texts.iter().any(|(language, text)| {
        *language == "typst" && !places(name, new, text, language, &own).is_empty()
    });
    let fits = if in_typst {
        new.chars().all(is_typst_name) && !new.ends_with(['.', ':'])
    } else {
        !new.contains(|it: char| {
            it.is_whitespace() || it.is_control() || "{}[]\\,%#~$&\"=()<>@".contains(it)
        })
    };
    if new.is_empty() || !fits {
        let allowed = tr!("Use only letters, digits and the signs - _ : . inside the name.");
        return Some(allowed.to_string());
    }
    let wanted = Name {
        name: new.to_string(),
        ..name.clone()
    };
    let is_taken = texts.iter().any(|(language, text)| {
        let uses = uses(text, language, &own).into_iter();
        let mut found = uses.filter(|it| it.is_definition && it.fits(&wanted, text));
        found.next().is_some()
    });
    if is_taken {
        return Some(format!("{new} is used already."));
    }
    // A command of the document's own writes only a part of the name.
    let unfit = texts.iter().find_map(|(language, text)| {
        let uses = uses(text, language, &own).into_iter();
        let mut found = uses.filter(|it| it.fits(name, text));
        found.find_map(|it| it.around.filter(|around| around.strip(new).is_none()))
    });
    unfit.map(|around| {
        let pattern = format!("{}…{}", around.before, around.after);
        tr!(
            "A command writes this name as {pattern}, so the new name has to fit that.",
            pattern = pattern
        )
        .to_string()
    })
}

/// The commands that the LaTeX texts among `texts` define themselves.
pub fn own_commands(texts: &[(&str, &str)]) -> OwnCommands {
    let latex = texts.iter().filter(|it| it.0 == "latex").map(|it| it.1);
    OwnCommands::of(latex)
}

/// Files that may use names, with their languages.
pub fn files(project: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut files = Vec::new();
    for (language, endings) in LANGUAGES {
        let builtin = Builtin {
            project: Some(project.to_path_buf()),
            // None to leave out.
            file: PathBuf::new(),
            language,
        };
        files.extend(builtin.files(endings).into_iter().map(|it| (it, language)));
    }
    files
}

/// Where a text has the name, from start to end, with what to write there
/// for `new`. `own` are the commands that the project defines itself.
pub fn places(
    name: &Name,
    new: &str,
    text: &str,
    language: &str,
    own: &OwnCommands,
) -> Vec<(Range<usize>, String)> {
    let uses = uses(text, language, own).into_iter();
    let places = uses.filter(|it| it.fits(name, text)).map(|it| {
        let new = match &it.around {
            Some(around) => around.strip(new).unwrap_or(new),
            None => new,
        };
        (it.range, new.to_string())
    });
    places.collect()
}

impl Use {
    fn fits(&self, name: &Name, text: &str) -> bool {
        self.kind.is_none_or(|it| it == name.kind) && self.name(text) == name.name
    }

    fn name(&self, text: &str) -> String {
        let inside = &text[self.range.clone()];
        match &self.around {
            Some(around) => around.fill(inside),
            None => inside.to_string(),
        }
    }
}

fn uses(text: &str, language: &str, own: &OwnCommands) -> Vec<Use> {
    match language {
        "latex" => in_latex(&only_code(text, language), own),
        "typst" => in_typst(&only_code(text, language)),
        "bibtex" => in_bibtex(text),
        _ => Vec::new(),
    }
}

/// The names in `text[range]`, with commas between them.
fn names(
    text: &str,
    range: Range<usize>,
    kind: NameKind,
    is_definition: bool,
) -> impl Iterator<Item = Use> {
    let mut start = range.start;
    text[range].split(',').filter_map(move |part| {
        let at = start + part.len() - part.trim_start().len();
        start += part.len() + 1;
        let name = part.trim();
        let range = at..at + name.len();
        (!name.is_empty()).then_some(Use {
            range,
            kind: Some(kind),
            is_definition,
            around: None,
        })
    })
}

fn in_latex(text: &str, own: &OwnCommands) -> Vec<Use> {
    let mut uses = Vec::new();
    for (at, _) in text.match_indices('\\') {
        let rest = &text[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let command = &rest[..length.unwrap_or(rest.len())];
        let mut at = at + 1 + command.len();
        let lower = command.to_lowercase();
        let made = [(&own.labels, true), (&own.references, false)];
        if let Some((pattern, is_definition)) = made
            .iter()
            .find_map(|(it, is_definition)| Some((it.get(command)?, *is_definition)))
        {
            if let Some((start, inside)) = OwnCommands::argument_of(text, at, pattern)
                && !inside.trim().is_empty()
                && !inside.contains(['#', '\\', '\n', ','])
            {
                let start = start + inside.len() - inside.trim_start().len();
                uses.push(Use {
                    range: start..start + inside.trim().len(),
                    kind: Some(NameKind::Label),
                    is_definition,
                    around: Some(pattern.clone()),
                });
            }
            continue;
        }
        let kind = match lower.as_str() {
            "label" => NameKind::Label,
            "bibitem" => NameKind::Source,
            "href" | "bibliography" => continue,
            "hyperref" => {
                // `\hyperref[name]{text}`
                if let Some(rest) = text[at..].strip_prefix('[')
                    && let Some(end) = rest.find(']')
                {
                    uses.extend(names(text, at + 1..at + 1 + end, NameKind::Label, false));
                }
                continue;
            }
            it if it.contains("cite") => NameKind::Source,
            it if it.ends_with("ref") || it.ends_with("refrange") => NameKind::Label,
            _ => continue,
        };
        let is_definition = matches!(command, "label" | "bibitem");
        let takes_several = lower.ends_with("cites") || lower.ends_with("range");
        loop {
            at += text[at..].len() - text[at..].trim_start_matches([' ', '*']).len();
            let rest = &text[at..];
            if let Some((open, close)) = [('[', ']'), ('(', ')')]
                .into_iter()
                .find(|it| rest.starts_with(it.0))
            {
                // Notes, such as the page.
                match (open, rest.find(close)) {
                    ('(', _) if !takes_several => break,
                    (_, Some(end)) => at += end + 1,
                    _ => break,
                }
                continue;
            }
            let Some(inside) = group(text, at) else { break };
            let start = at + 1;
            at = start + inside.len() + 1;
            // Parts of a macro's definition are not names.
            if !inside.contains(['#', '\\', '\n']) || inside.contains(',') {
                let found = names(text, start..start + inside.len(), kind, is_definition);
                uses.extend(found.filter(|it| !text[it.range.clone()].contains(['#', '\\'])));
            }
            if !takes_several {
                break;
            }
        }
    }
    uses
}

fn is_typst_name(char: char) -> bool {
    char.is_alphanumeric() || "_-:.".contains(char)
}

fn in_typst(text: &str) -> Vec<Use> {
    let mut uses = Vec::new();
    let mut add = |range, is_definition| {
        uses.push(Use {
            range,
            kind: None,
            is_definition,
            around: None,
        });
    };
    for (at, sign) in text.char_indices().filter(|it| "<@".contains(it.1)) {
        let rest = &text[at + 1..];
        let name = &rest[..rest.find(|it| !is_typst_name(it)).unwrap_or(rest.len())];
        let range = at + 1..at + 1 + name.len();
        if sign == '<' && !name.is_empty() && rest[name.len()..].starts_with('>') {
            // As an argument, it refers to something.
            let before = text[..at].trim_end();
            let is_argument = before.ends_with(['(', ',', ':']) && !before.ends_with("::");
            add(range, !is_argument);
        } else if sign == '@' && !text[..at].ends_with(|it: char| it.is_alphanumeric() || it == '"')
        {
            // At the end, these belong to the sentence.
            let name = name.trim_end_matches(['.', ':']);
            if !name.is_empty() {
                add(at + 1..at + 1 + name.len(), false);
            }
        }
    }
    for (at, open) in text.match_indices("label(\"") {
        let start = at + open.len();
        if let Some(end) = text[start..].find('"') {
            add(start..start + end, false);
        }
    }
    uses.sort_by_key(|it| it.range.start);
    uses
}

fn in_bibtex(text: &str) -> Vec<Use> {
    let mut uses = Vec::new();
    for (at, _) in text.match_indices('@') {
        let rest = &text[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let kind = &rest[..length.unwrap_or(0)];
        let open = at + 1 + kind.len();
        let open = open + text[open..].len() - text[open..].trim_start().len();
        let is_entry = !["", "comment", "string", "preamble"].contains(&&*kind.to_lowercase());
        if is_entry
            && let Some(rest) = text[open..].strip_prefix('{')
            && let Some(end) = rest.find([',', '}', '\n'])
        {
            let range = open + 1..open + 1 + end;
            uses.extend(names(text, range, NameKind::Source, true));
        }
    }
    let lower = text.to_ascii_lowercase();
    for field in ["crossref", "xref", "xdata", "related", "entryset"] {
        for (at, _) in lower.match_indices(field) {
            let is_whole = lower[..at].ends_with(|it: char| it.is_whitespace() || it == ',');
            let after = at + field.len();
            let value = text[after..].trim_start().strip_prefix('=');
            if is_whole && let Some(value) = value.map(str::trim_start) {
                let start = text.len() - value.len();
                let end = match value.chars().next() {
                    Some('{') => value.find('}'),
                    Some('"') => value[1..].find('"').map(|it| it + 1),
                    _ => None,
                };
                if let Some(end) = end {
                    uses.extend(names(text, start + 1..start + end, NameKind::Source, false));
                }
            }
        }
    }
    uses.sort_by_key(|it| it.range.start);
    uses
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rename(text: &str, language: &str, kind: NameKind) -> String {
        let name = Name {
            name: "a".into(),
            kind,
        };
        let mut new = text.to_string();
        let own = own_commands(&[(language, text)]);
        for (place, write) in places(&name, "NEW", text, language, &own).into_iter().rev() {
            new.replace_range(place, &write);
        }
        new
    }

    #[test]
    fn commands_of_the_document_name_labels_too() {
        let text = "\\newcommand{\\fig}[2]{\\includegraphics{#2}\\label{fig:#1}}\n\
            \\newcommand\\figref[1]{Figure~\\ref{fig:#1}}\n\
            \\fig{a}{a.png} \\figref{a} \\ref{fig:a} \\figref{b}";
        let name = Name {
            name: "fig:a".into(),
            kind: NameKind::Label,
        };
        let own = own_commands(&[("latex", text)]);
        let mut new = text.to_string();
        for (place, write) in places(&name, "fig:c", text, "latex", &own)
            .into_iter()
            .rev()
        {
            new.replace_range(place, &write);
        }
        assert!(
            new.ends_with("\\fig{c}{a.png} \\figref{c} \\ref{fig:c} \\figref{b}"),
            "{new}"
        );
        // The command adds `fig:`, so a new name needs it.
        assert!(problem_with(&name, "c", &[("latex", text)]).is_some());
        assert!(problem_with(&name, "fig:c", &[("latex", text)]).is_none());
    }

    #[test]
    fn renames_in_latex() {
        let text = "\\label{a} \\ref{a} \\Cref{b, a,c} \\crefrange{a}{a} \\hyperref[a]{a} \
            \\cite[see][a]{b,a} \\footcites[a]{a}[2]{a} \\eqref*{a} \\href{a}{a} % \\ref{a}\n\
            \\newcommand{\\myref}[1]{\\ref{#1}} \\textbf{a} \\bibitem[a]{a}";
        assert_eq!(
            rename(text, "latex", NameKind::Label),
            "\\label{NEW} \\ref{NEW} \\Cref{b, NEW,c} \\crefrange{NEW}{NEW} \\hyperref[NEW]{a} \
             \\cite[see][a]{b,a} \\footcites[a]{a}[2]{a} \\eqref*{NEW} \\href{a}{a} % \\ref{a}\n\
             \\newcommand{\\myref}[1]{\\ref{#1}} \\textbf{a} \\bibitem[a]{a}"
        );
        assert_eq!(
            rename(text, "latex", NameKind::Source),
            "\\label{a} \\ref{a} \\Cref{b, a,c} \\crefrange{a}{a} \\hyperref[a]{a} \
             \\cite[see][a]{b,NEW} \\footcites[a]{NEW}[2]{NEW} \\eqref*{a} \\href{a}{a} % \\ref{a}\n\
             \\newcommand{\\myref}[1]{\\ref{#1}} \\textbf{a} \\bibitem[a]{NEW}"
        );
    }

    #[test]
    fn renames_in_typst_and_bibtex() {
        assert_eq!(
            rename(
                "= A <a>\nSee @a. @a[p. 3] @ab x@a.be #cite(<a>) #ref(label(\"a\")) // @a\n`@preview/a`",
                "typst",
                NameKind::Label
            ),
            "= A <NEW>\nSee @NEW. @NEW[p. 3] @ab x@a.be #cite(<NEW>) #ref(label(\"NEW\")) // @a\n`@preview/a`"
        );
        assert_eq!(
            rename(
                "@book{a, title = {a}, crossref = {a}}\n@misc{ b, xdata={b,a}}\n@comment{a}",
                "bibtex",
                NameKind::Source
            ),
            "@book{NEW, title = {a}, crossref = {NEW}}\n@misc{ b, xdata={b,NEW}}\n@comment{a}"
        );
    }

    #[test]
    fn new_names_are_free_and_fit() {
        let name = Name {
            name: "a".into(),
            kind: NameKind::Label,
        };
        let check =
            |new, language, text: &str| problem_with(&name, new, &[(language, text)]).is_some();
        assert!(!check("eq:b/c", "latex", "\\label{a}\\ref{gone}"));
        assert!(!check("gone", "latex", "\\label{a}\\ref{gone}\\cite{x}"));
        assert!(check("b", "latex", "\\label{a}\\label{b}"));
        assert!(check("b c", "latex", "\\label{a}"));
        assert!(check("b/c", "typst", "= A <a>"));
        assert!(check("", "typst", "= A <a>"));
        assert!(!check("b-c", "typst", "= A <a>"));
    }
}
