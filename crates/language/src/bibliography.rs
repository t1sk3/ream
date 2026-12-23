//! Adds sources to the bibliography of a document.

use crate::structure::{Source, group, only_code, read_sources};

/// A source with its BibTeX code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub source: Source,
    pub code: String,
}

/// Those of a BibTeX file that are complete.
pub fn entries(text: &str) -> Vec<Entry> {
    let sources = read_sources(text).into_iter();
    let entries = sources.filter_map(|(source, range)| {
        let code = text[range].trim().to_string();
        code.ends_with('}').then_some(Entry { source, code })
    });
    entries.collect()
}

/// The abbreviations that a BibTeX file defines, with their names.
pub fn abbreviations(text: &str) -> Vec<(String, String)> {
    let lower = text.to_ascii_lowercase();
    let found = lower.match_indices("@string").filter_map(|(at, word)| {
        let open = at + word.len();
        let open = open + text[open..].len() - text[open..].trim_start().len();
        let inside = group(text, open)?;
        let name = inside.split_once('=')?.0.trim().to_lowercase();
        Some((name, text[at..open + inside.len() + 2].to_string()))
    });
    found.collect()
}

/// What became of entries that were added.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// The new text of the file.
    pub text: String,
    /// Under which key each one is there now.
    pub keys: Vec<String>,
    /// How many are new.
    pub count: usize,
}

/// Adds those that are not there yet. An entry whose key belongs to another
/// source gets a new one.
pub fn add(text: &str, abbreviations: &[(String, String)], entries: &[Entry]) -> Added {
    let mut known: Vec<_> = read_sources(text).into_iter().map(|it| it.0).collect();
    let mut added = Added {
        text: text.trim_end().to_string(),
        ..Added::default()
    };
    let append = |text: &mut String, code: &str| {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(code);
    };
    let here = self::abbreviations(text);
    for (name, code) in abbreviations {
        // It has to come before its first use.
        if !here.iter().any(|it| it.0 == *name) && entries.iter().any(|it| it.code.contains(name)) {
            append(&mut added.text, code);
        }
    }
    for Entry { source, code } in entries {
        if let Some(same) = known.iter().find(|it| is_same(it, source)) {
            added.keys.push(same.key.clone());
            continue;
        }
        let is_taken = |key: &str| known.iter().any(|it| it.key == key);
        let mut key = source.key.clone();
        let mut number = 2;
        while is_taken(&key) {
            key = format!("{}-{number}", source.key);
            number += 1;
        }
        // The kind may be the same word as the key.
        let (kind, rest) = code.split_once('{').unwrap_or((code, ""));
        let code = format!("{kind}{{{}", rest.replacen(&source.key, &key, 1));
        append(&mut added.text, &code);
        added.keys.push(key.clone());
        added.count += 1;
        known.push(Source {
            key,
            ..source.clone()
        });
    }
    if added.count == 0 {
        added.text = text.to_string();
    } else {
        added.text.push('\n');
    }
    added
}

pub(crate) fn is_same(one: &Source, other: &Source) -> bool {
    let simple = |it: &str| -> String {
        let letters = it.chars().filter(|it| it.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    if one.title.is_empty() || other.title.is_empty() {
        return one.key == other.key;
    }
    simple(&one.title) == simple(&other.title)
        && one.year == other.year
        && simple(&one.authors) == simple(&other.authors)
}

/// The bibliographies that a document names.
pub fn named(text: &str, language: &str) -> Vec<String> {
    let code = only_code(text, language);
    let mut names = Vec::new();
    if language == "typst" {
        for (at, open) in code.match_indices("bibliography(") {
            let inside = code[at + open.len()..].trim_start_matches(['(', ' ', '\n']);
            let name = inside.strip_prefix('"').and_then(|it| it.split_once('"'));
            names.extend(name.map(|it| it.0.to_string()));
        }
        return names;
    }
    for command in ["\\bibliography", "\\addbibresource"] {
        for (at, _) in code.match_indices(command) {
            let Some(files) = group(&code, at + command.len()) else {
                continue;
            };
            let files = files.split(',').map(str::trim).filter(|it| !it.is_empty());
            names.extend(files.map(|it| {
                if it.ends_with(".bib") {
                    it.to_string()
                } else {
                    format!("{it}.bib")
                }
            }));
        }
    }
    names
}

/// Makes a document show the bibliography in `file`. `None` if there is no
/// obvious place for it.
pub fn with_bibliography(text: &str, language: &str, file: &str) -> Option<String> {
    if language == "typst" {
        return Some(format!(
            "{}\n\n#bibliography(\"{file}\")\n",
            text.trim_end()
        ));
    }
    let code = only_code(text, language);
    let end = code.rfind("\\end{document}")?;
    let mut new = text.to_string();
    if code.contains("{biblatex}") {
        if !code.contains("\\printbibliography") {
            new.insert_str(end, "\\printbibliography\n");
        }
        let start = code.find("\\begin{document}")?;
        new.insert_str(start, &format!("\\addbibresource{{{file}}}\n"));
    } else {
        let style = match code.contains("{natbib}") {
            _ if code.contains("\\bibliographystyle") => "",
            true => "\\bibliographystyle{plainnat}\n",
            false => "\\bibliographystyle{plain}\n",
        };
        let name = file.strip_suffix(".bib").unwrap_or(file);
        new.insert_str(end, &format!("{style}\\bibliography{{{name}}}\n"));
    }
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_only_new_sources() {
        let old = "@string{AW = {Addison}}\n@book{a, title = {One}}\n";
        let new = "@string{aw = {x}}@STRING{acm = \"ACM\"} @book{z, title={ONE!}}\n\
            @book{a, title = {Two}, publisher = acm}\n@book{b, title={Three}}@book{c, title={Half";
        let found = entries(new);
        assert_eq!(found.len(), 3);
        let added = add(old, &abbreviations(new), &found);
        assert_eq!(added.keys, ["a", "a-2", "b"]);
        assert_eq!(added.count, 2);
        assert_eq!(
            added.text,
            "@string{AW = {Addison}}\n@book{a, title = {One}}\n\n@STRING{acm = \"ACM\"}\n\n\
             @book{a-2, title = {Two}, publisher = acm}\n\n@book{b, title={Three}}\n"
        );
        let again = add(&added.text, &[], &found);
        assert_eq!((again.count, &again.text), (0, &added.text));
    }

    #[test]
    fn documents_get_a_bibliography() {
        assert_eq!(
            named(
                "\\bibliography{a, b.bib} % \\bibliography{c}\n\\addbibresource{d.bib}\\bibliographystyle{x}",
                "latex"
            ),
            ["a.bib", "b.bib", "d.bib"]
        );
        assert_eq!(
            named("#bibliography(\n  (\"a.bib\", \"b\"))", "typst"),
            ["a.bib"]
        );
        let latex = |text| with_bibliography(text, "latex", "x/refs.bib").unwrap();
        assert_eq!(
            latex("\\begin{document}\nHi\n\\end{document}"),
            "\\begin{document}\nHi\n\\bibliographystyle{plain}\n\\bibliography{x/refs}\n\\end{document}"
        );
        assert_eq!(
            latex("\\usepackage{biblatex}\n\\begin{document}\n\\end{document}"),
            "\\usepackage{biblatex}\n\\addbibresource{x/refs.bib}\n\\begin{document}\n\
             \\printbibliography\n\\end{document}"
        );
        assert_eq!(with_bibliography("\\section{a}", "latex", "a.bib"), None);
        assert_eq!(
            with_bibliography("Hi\n", "typst", "a.bib").unwrap(),
            "Hi\n\n#bibliography(\"a.bib\")\n"
        );
    }
}
