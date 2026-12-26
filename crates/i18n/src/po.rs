//! Reads translations from the `.po` files that gettext, Poedit and Weblate
//! write.

use std::collections::HashMap;

use crate::plural::Rule;

/// The translations of one language.
#[derive(Debug)]
pub struct Catalog {
    /// By the English text, one form for each plural form.
    texts: HashMap<String, Vec<String>>,
    rule: Rule,
}

impl Catalog {
    /// Leaves out what is untranslated or marked as fuzzy, so that English
    /// shows there instead.
    pub fn parse(text: &str) -> Self {
        let mut texts = HashMap::new();
        let mut rule = Rule::english();
        let mut entry = Entry::default();
        let mut add = |entry: Entry| {
            if entry.is_fuzzy || entry.context.is_some() {
                return;
            }
            if entry.id.is_empty() {
                let header = entry.forms.first().map_or("", String::as_str);
                let plural = header
                    .lines()
                    .find_map(|it| it.strip_prefix("Plural-Forms:"));
                if let Some(parsed) = plural.and_then(Rule::parse) {
                    rule = parsed;
                }
            } else if !entry.forms.is_empty() && entry.forms.iter().all(|it| !it.is_empty()) {
                texts.insert(entry.id, entry.forms);
            }
        };
        let mut part = Part::None;
        for line in text.lines().map(str::trim) {
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                if entry.has_content() {
                    add(std::mem::take(&mut entry));
                    part = Part::None;
                }
                if let Some(flags) = comment.strip_prefix(',') {
                    entry.is_fuzzy |= flags.split(',').any(|it| it.trim() == "fuzzy");
                }
                continue;
            }
            let (keyword, rest) = line.split_once(' ').unwrap_or((line, ""));
            let next = match keyword {
                "msgctxt" => Part::Context,
                "msgid" => Part::Id,
                "msgid_plural" => Part::IdPlural,
                "msgstr" => Part::Form(0),
                _ => match keyword
                    .strip_prefix("msgstr[")
                    .and_then(|it| it.strip_suffix(']'))
                {
                    Some(index) => Part::Form(index.parse().unwrap_or(usize::MAX)),
                    None => {
                        // A line that goes on with the part before.
                        entry.push(part, &unquote(line));
                        continue;
                    }
                },
            };
            // A new entry starts, unless its id follows its context.
            let is_new = matches!(next, Part::Context | Part::Id)
                && !(next == Part::Id && part == Part::Context);
            if is_new && entry.has_content() {
                add(std::mem::take(&mut entry));
            }
            part = next;
            entry.start(part);
            entry.push(part, &unquote(rest));
        }
        if entry.has_content() {
            add(entry);
        }
        Self { texts, rule }
    }

    pub fn text(&self, english: &str) -> Option<&str> {
        self.texts.get(english)?.first().map(String::as_str)
    }

    /// The form for `n` of what has `english` as its English singular.
    pub fn plural(&self, english: &str, n: u64) -> Option<&str> {
        let forms = self.texts.get(english)?;
        forms.get(self.rule.form(n)).map(String::as_str)
    }

    /// All forms of what has `english` as its English singular.
    pub(crate) fn forms(&self, english: &str) -> Option<&Vec<String>> {
        self.texts.get(english)
    }

    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}

/// The English texts of a template: the singular of each, and its plural if
/// it has one.
pub(crate) fn english(template: &str) -> Vec<Vec<String>> {
    let mut texts: Vec<Vec<String>> = Vec::new();
    let mut is_english = false;
    for line in template.lines().map(str::trim) {
        let text = if let Some(rest) = line.strip_prefix("msgid ") {
            texts.push(vec![String::new()]);
            rest
        } else if let Some(rest) = line.strip_prefix("msgid_plural ") {
            if let Some(forms) = texts.last_mut() {
                forms.push(String::new());
            }
            rest
        } else if is_english && line.starts_with('"') {
            line
        } else {
            is_english = false;
            continue;
        };
        is_english = true;
        if let Some(form) = texts.last_mut().and_then(|it| it.last_mut()) {
            form.push_str(&unquote(text));
        }
    }
    // The first entry is about the file itself.
    texts.retain(|it| !it[0].is_empty());
    texts
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    None,
    Context,
    Id,
    IdPlural,
    Form(usize),
}

#[derive(Default)]
struct Entry {
    context: Option<String>,
    id: String,
    has_id: bool,
    forms: Vec<String>,
    is_fuzzy: bool,
}

impl Entry {
    fn has_content(&self) -> bool {
        self.has_id || self.context.is_some()
    }

    fn start(&mut self, part: Part) {
        match part {
            Part::Context => self.context = Some(String::new()),
            Part::Id => self.has_id = true,
            Part::Form(index) if index < 16 && self.forms.len() <= index => {
                self.forms.resize(index + 1, String::new());
            }
            _ => {}
        }
    }

    fn push(&mut self, part: Part, text: &str) {
        match part {
            Part::Context => self.context.get_or_insert_default().push_str(text),
            Part::Id => self.id.push_str(text),
            Part::Form(index) => {
                if let Some(form) = self.forms.get_mut(index) {
                    form.push_str(text);
                }
            }
            Part::IdPlural | Part::None => {}
        }
    }
}

/// The text between the quotes, with its escapes undone.
fn unquote(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix('"').unwrap_or(text);
    let text = text.strip_suffix('"').unwrap_or(text);
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            result.push(char);
            continue;
        }
        match chars.next() {
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some('r') => result.push('\r'),
            Some(other) => result.push(other),
            None => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUTCH: &str = r#"
# A comment.
msgid ""
msgstr ""
"Language: nl\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

#: crates/app/src/workspace.rs
msgid "Open a file to start writing."
msgstr "Open een bestand om te beginnen."

msgid ""
"Two lines, "
"one text."
msgstr "Twee regels, één tekst."

msgid "Say \"hi\"\n"
msgstr "Zeg \"hoi\"\n"

msgid "One file"
msgid_plural "{n} files"
msgstr[0] "Eén bestand"
msgstr[1] "{n} bestanden"

#, fuzzy
msgid "Unsure"
msgstr "Onzeker"

msgid "Untranslated"
msgstr ""

msgctxt "menu"
msgid "Open"
msgstr "Openen"
"#;

    #[test]
    fn translations_are_read() {
        let dutch = Catalog::parse(DUTCH);
        let text = |english| dutch.text(english);
        assert_eq!(
            text("Open a file to start writing."),
            Some("Open een bestand om te beginnen.")
        );
        assert_eq!(
            text("Two lines, one text."),
            Some("Twee regels, één tekst.")
        );
        assert_eq!(text("Say \"hi\"\n"), Some("Zeg \"hoi\"\n"));
        assert_eq!(dutch.plural("One file", 1), Some("Eén bestand"));
        assert_eq!(dutch.plural("One file", 3), Some("{n} bestanden"));
        assert_eq!(text("Unsure"), None);
        assert_eq!(text("Untranslated"), None);
        assert_eq!(text("Open"), None);
        assert_eq!(dutch.len(), 4);
    }
}
