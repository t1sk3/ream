//! Checks the spelling of the words in a document.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    ops::Range,
    path::Path,
};

use anyhow::{Context as _, Result, anyhow};
use spellbook::Dictionary;

use crate::{
    prose::Word,
    structure::{group, only_code},
};

/// A language with a dictionary that we can get.
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    /// In LaTeX.
    names: &'static str,
}

const fn language(code: &'static str, name: &'static str, names: &'static str) -> Language {
    Language { code, name, names }
}

pub const LANGUAGES: &[Language] = &[
    language("eu", tr_mark!("Basque"), "basque"),
    language("bg", tr_mark!("Bulgarian"), "bulgarian"),
    language("ca", tr_mark!("Catalan"), "catalan"),
    language("hr", tr_mark!("Croatian"), "croatian"),
    language("cs", tr_mark!("Czech"), "czech"),
    language("da", tr_mark!("Danish"), "danish"),
    language("nl", tr_mark!("Dutch"), "dutch"),
    language(
        "en",
        tr_mark!("English (American)"),
        "english american usenglish",
    ),
    language("en-au", tr_mark!("English (Australian)"), "australian"),
    language("en-gb", tr_mark!("English (British)"), "british ukenglish"),
    language("en-ca", tr_mark!("English (Canadian)"), "canadian"),
    language("eo", tr_mark!("Esperanto"), "esperanto"),
    language("et", tr_mark!("Estonian"), "estonian"),
    language("fr", tr_mark!("French"), "french francais"),
    language("gl", tr_mark!("Galician"), "galician"),
    language("de", tr_mark!("German"), "german ngerman"),
    language("de-at", tr_mark!("German (Austrian)"), "austrian naustrian"),
    language(
        "de-ch",
        tr_mark!("German (Swiss)"),
        "swissgerman nswissgerman",
    ),
    language("el", tr_mark!("Greek"), "greek"),
    language("hu", tr_mark!("Hungarian"), "hungarian magyar"),
    language("is", tr_mark!("Icelandic"), "icelandic"),
    language("ga", tr_mark!("Irish"), "irish"),
    language("it", tr_mark!("Italian"), "italian"),
    language("la", tr_mark!("Latin"), "latin"),
    language("lv", tr_mark!("Latvian"), "latvian"),
    language("lt", tr_mark!("Lithuanian"), "lithuanian"),
    language(
        "nb",
        tr_mark!("Norwegian (Bokmål)"),
        "norsk norwegian bokmal",
    ),
    language("nn", tr_mark!("Norwegian (Nynorsk)"), "nynorsk"),
    language("pl", tr_mark!("Polish"), "polish"),
    language("pt", tr_mark!("Portuguese (Brazilian)"), "brazilian brazil"),
    language(
        "pt-pt",
        tr_mark!("Portuguese (European)"),
        "portuguese portuges",
    ),
    language("ro", tr_mark!("Romanian"), "romanian"),
    language("ru", tr_mark!("Russian"), "russian"),
    language("sr", tr_mark!("Serbian"), "serbianc"),
    language("sk", tr_mark!("Slovak"), "slovak"),
    language("sl", tr_mark!("Slovenian"), "slovene slovenian"),
    language("es", tr_mark!("Spanish"), "spanish"),
    language("sv", tr_mark!("Swedish"), "swedish"),
    language("tr", tr_mark!("Turkish"), "turkish"),
    language("uk", tr_mark!("Ukrainian"), "ukrainian"),
    language("vi", tr_mark!("Vietnamese"), "vietnamese"),
    language("cy", tr_mark!("Welsh"), "welsh"),
];

/// The language with this code, or the one that it belongs to: `nl` for
/// `nl-BE` and `nl_BE.UTF-8`.
pub fn language_for(code: &str) -> Option<&'static Language> {
    let code = code.split(['.', '@']).next().unwrap_or(code);
    let code = code.replace('_', "-").to_lowercase();
    let code = match code.as_str() {
        "no" => "nb",
        "pt-br" => "pt",
        "en-us" => "en",
        code => code,
    };
    let find = |code: &str| LANGUAGES.iter().find(|it| it.code == code);
    find(code).or_else(|| find(code.split('-').next()?))
}

/// What a main file says about the language of the document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stated {
    #[default]
    Nothing,
    Known(&'static Language),
    /// We have no dictionary for it.
    Unknown,
}

pub fn stated(text: &str, language: &str) -> Stated {
    let code = only_code(text, language);
    let found = match language {
        "latex" => in_latex(&code),
        "typst" => in_typst(&code),
        _ => None,
    };
    found.map_or(Stated::Nothing, |it| {
        it.map_or(Stated::Unknown, Stated::Known)
    })
}

/// A part of a document in another language than the rest. `None` if we
/// have no dictionary for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherLanguage {
    pub range: Range<usize>,
    pub language: Option<&'static Language>,
}

/// Parts such as `\foreignlanguage{german}{…}` in LaTeX and
/// `#text(lang: "de")[…]` in Typst, which are checked in their own language.
/// The first `#set text(lang: …)` of a Typst file is that of the document.
pub fn other_languages(text: &str, language: &str) -> Vec<OtherLanguage> {
    let code = only_code(text, language);
    let mut parts = match language {
        "latex" => latex_parts(&code),
        "typst" => typst_parts(&code),
        _ => Vec::new(),
    };
    parts.sort_by_key(|it| it.range.start);
    parts
}

fn by_latex_name(name: &str) -> Option<&'static Language> {
    let name = name.trim().to_lowercase();
    LANGUAGES
        .iter()
        .find(|it| it.names.split(' ').any(|it| it == name))
}

/// Whether `name` is one that babel or polyglossia knows, as far as Ream can
/// tell: those with a dictionary, and some common others.
fn is_latex_language(name: &str) -> bool {
    by_latex_name(name).is_some()
        || [
            "arabic", "chinese", "hebrew", "japanese", "korean", "hindi", "thai", "persian",
        ]
        .contains(&name)
}

fn latex_parts(code: &str) -> Vec<OtherLanguage> {
    let mut parts = Vec::new();
    let skip_options = |mut at: usize| {
        at += code[at..].len() - code[at..].trim_start().len();
        if code[at..].starts_with('[') {
            at += code[at..].find(']').map_or(0, |it| it + 1);
        }
        at + code[at..].len() - code[at..].trim_start().len()
    };
    let mut selected: Option<(usize, Option<&'static Language>)> = None;
    for (at, _) in code.match_indices('\\') {
        let rest = &code[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let command = &rest[..length.unwrap_or(rest.len())];
        let after = at + 1 + command.len();
        match command {
            "foreignlanguage" => {
                let start = skip_options(after);
                let Some(name) = group(code, start) else {
                    continue;
                };
                let inside = skip_options(start + name.len() + 2);
                if let Some(content) = group(code, inside) {
                    parts.push(OtherLanguage {
                        range: inside + 1..inside + 1 + content.len(),
                        language: by_latex_name(name),
                    });
                }
            }
            "begin" => {
                let Some(name) = group(code, after) else {
                    continue;
                };
                let start = after + name.len() + 2;
                let (language, start) = match name.trim() {
                    "otherlanguage" | "otherlanguage*" => {
                        let start = skip_options(start);
                        let Some(other) = group(code, start) else {
                            continue;
                        };
                        (by_latex_name(other), start + other.len() + 2)
                    }
                    // Polyglossia's own environments.
                    name if is_latex_language(name) => (by_latex_name(name), skip_options(start)),
                    _ => continue,
                };
                let end = format!("\\end{{{}}}", name.trim());
                let stop = code[start..].find(&end).map_or(code.len(), |it| start + it);
                parts.push(OtherLanguage {
                    range: start..stop,
                    language,
                });
            }
            "selectlanguage" => {
                let start = skip_options(after);
                let Some(name) = group(code, start) else {
                    continue;
                };
                if let Some((start, language)) = selected.take() {
                    parts.push(OtherLanguage {
                        range: start..at,
                        language,
                    });
                }
                selected = Some((start + name.len() + 2, by_latex_name(name)));
            }
            // Polyglossia's `\textgerman{…}`.
            _ if command.len() > 4
                && is_latex_language(&command[4..])
                && command.starts_with("text") =>
            {
                let start = skip_options(after);
                if let Some(content) = group(code, start) {
                    parts.push(OtherLanguage {
                        range: start + 1..start + 1 + content.len(),
                        language: by_latex_name(&command[4..]),
                    });
                }
            }
            _ => {}
        }
    }
    if let Some((start, language)) = selected {
        parts.push(OtherLanguage {
            range: start..code.len(),
            language,
        });
    }
    parts
}

fn typst_parts(code: &str) -> Vec<OtherLanguage> {
    let mut parts = Vec::new();
    // Behind `lang:`, with the region if there is one.
    let language_in = |options: &str| {
        let value = |name: &str| {
            let (_, rest) = options.split_once(name)?;
            let rest = rest.trim_start().strip_prefix('"')?;
            Some(rest.split_once('"')?.0.to_string())
        };
        let code = value("lang:")?;
        let region = value("region:").unwrap_or_default();
        Some(language_for(&format!("{code}-{region}")))
    };
    let mut set: Option<(usize, Option<&'static Language>)> = None;
    let mut is_first_set = true;
    for (at, _) in code.match_indices("text(") {
        let before = code[..at].trim_end();
        let is_set = before.ends_with("set");
        if !is_set && !code[..at].ends_with('#') {
            continue;
        }
        let start = at + "text(".len();
        let Some(close) = code[start..].find(')') else {
            continue;
        };
        let options = &code[start..start + close];
        let Some(language) = language_in(options) else {
            continue;
        };
        let after = start + close + 1;
        if is_set {
            if let Some((from, language)) = set.take() {
                parts.push(OtherLanguage {
                    range: from..before.len() - "set".len(),
                    language,
                });
            }
            // That of the document.
            if !std::mem::take(&mut is_first_set) {
                set = Some((after, language));
            }
        } else if code[after..].starts_with('[') {
            let mut depth = 0;
            let end = code[after..].char_indices().find_map(|(index, char)| {
                match char {
                    '[' => depth += 1,
                    ']' if depth == 1 => return Some(after + index),
                    ']' => depth -= 1,
                    _ => {}
                }
                None
            });
            parts.push(OtherLanguage {
                range: after + 1..end.unwrap_or(code.len()),
                language,
            });
        }
    }
    if let Some((from, language)) = set {
        parts.push(OtherLanguage {
            range: from..code.len(),
            language,
        });
    }
    parts
}

fn in_latex(code: &str) -> Option<Option<&'static Language>> {
    let by_name = |name: &str| {
        let name = name.trim().to_lowercase();
        LANGUAGES
            .iter()
            .find(|it| it.names.split(' ').any(|it| it == name))
    };
    for command in ["\\setdefaultlanguage", "\\setmainlanguage"] {
        if let Some((_, rest)) = code.split_once(command) {
            let open = rest.find('{')?;
            return Some(by_name(group(rest, open)?));
        }
    }
    let before = code.split_once("{babel}").map(|it| it.0);
    let options = |before: &str, command: &str| -> Option<Vec<String>> {
        let (_, rest) = before.rsplit_once(command)?;
        let options = rest.strip_prefix('[')?.split(']').next()?;
        Some(options.split(',').map(|it| it.trim().to_string()).collect())
    };
    if let Some(options) = before.and_then(|it| options(it, "\\usepackage")) {
        let main = options.iter().find_map(|it| it.strip_prefix("main="));
        // Else the last one counts. Others are settings.
        let last = options.iter().rfind(|it| !it.contains('='));
        if let Some(name) = main.or(last.map(String::as_str)) {
            return Some(by_name(name));
        }
    }
    // Babel also looks at the options of the class.
    let options = options(code, "\\documentclass")?;
    options.iter().rev().find_map(|it| by_name(it)).map(Some)
}

fn in_typst(code: &str) -> Option<Option<&'static Language>> {
    let value = |text: &str, name: &str| {
        let (_, rest) = text.split_once(name)?;
        let rest = rest.trim_start().strip_prefix('"')?;
        Some(rest.split_once('"')?.0.to_string())
    };
    let sets = code.split("set text(").skip(1);
    sets.filter_map(|it| {
        let options = &it[..it.find("\n\n").unwrap_or(it.len())];
        let code = value(options, "lang:")?;
        let region = value(options, "region:").unwrap_or_default();
        Some(language_for(&format!("{code}-{region}")))
    })
    .next()
}

pub struct Checker(Dictionary);

impl Checker {
    /// Reads `index.aff` and `index.dic`.
    pub fn load(folder: &Path) -> Result<Self> {
        let read = |name| fs::read_to_string(folder.join(name)).context("reading the dictionary");
        Self::new(&read("index.aff")?, &read("index.dic")?)
    }

    pub fn new(rules: &str, words: &str) -> Result<Self> {
        let dictionary = Dictionary::new(rules, words).or_else(|_| {
            let (rules, words) = repaired(rules, words);
            Dictionary::new(&rules, &words)
        });
        let dictionary = dictionary.map_err(|error| anyhow!("the dictionary is damaged: {error}"));
        dictionary.map(Self)
    }

    /// The places of words that are not in the dictionary. `own` are words that
    /// the user added, in small letters.
    pub fn mistakes(
        &self,
        text: &str,
        words: &[Word],
        own: &BTreeSet<String>,
    ) -> Vec<Range<usize>> {
        let mut known = HashMap::new();
        let mut mistakes = Vec::new();
        for word in words.iter().filter(|it| is_checked(&it.text)) {
            let is_short = text[word.range.end..].starts_with('.');
            let is_right = *known
                .entry((word.text.as_str(), is_short))
                .or_insert_with(|| {
                    let word = &word.text;
                    self.0.check(word)
                    || own.contains(&word.to_lowercase())
                    // Such as `etc.`
                    || (is_short && self.0.check(&format!("{word}.")))
                });
            if !is_right {
                mistakes.push(word.range.clone());
            }
        }
        mistakes
    }

    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut suggestions = Vec::new();
        self.0.suggest(word, &mut suggestions);
        // Parts of compounds are no words.
        suggestions.retain(|it| !it.starts_with('-') && !it.ends_with('-'));
        suggestions.truncate(6);
        suggestions
    }
}

/// Corrects what Hunspell accepts and our library does not, as found in the
/// Danish, Galician, Latin and Turkish dictionaries.
fn repaired(rules: &str, words: &str) -> (String, String) {
    let rules = rules.replace("\nSFK ", "\nSFX ");
    if !rules.lines().any(|it| it.trim() == "FLAG num") {
        return (rules, words.to_string());
    }
    let flag = |flag: &str| match flag.parse::<u16>() {
        // Not allowed, and this number is not in use.
        Ok(0) => Some("64999".to_string()),
        Ok(_) => Some(flag.to_string()),
        Err(_) => None,
    };
    // Changes the flags in `word/1,2`.
    let with_flags = |word: &str| match word.split_once('/') {
        Some((word, flags)) => {
            let flags: Vec<_> = flags.split(',').filter_map(flag).collect();
            let slash = if flags.is_empty() { "" } else { "/" };
            format!("{word}{slash}{}", flags.join(","))
        }
        None => word.to_string(),
    };
    let line_of_rules = |line: &str| {
        if !line.starts_with("SFX") && !line.starts_with("PFX") {
            return line.to_string();
        }
        let parts = line.split_whitespace().enumerate();
        let parts = parts.map(|(index, part)| match index {
            1 => flag(part).unwrap_or_else(|| part.to_string()),
            3 => with_flags(part),
            _ => part.to_string(),
        });
        parts.collect::<Vec<_>>().join(" ")
    };
    let line_of_words = |line: &str| match line.split_once(char::is_whitespace) {
        Some((word, rest)) => format!("{} {rest}", with_flags(word)),
        None => with_flags(line),
    };
    let rules: Vec<_> = rules.lines().map(line_of_rules).collect();
    let words: Vec<_> = words.lines().map(line_of_words).collect();
    (rules.join("\n"), words.join("\n"))
}

/// Not abbreviations and names such as `DNA`, `LaTeX` and `H2O`.
fn is_checked(word: &str) -> bool {
    let mut letters = word.chars();
    letters.next();
    word.chars().nth(1).is_some()
        && !letters.any(char::is_uppercase)
        && !word.chars().any(char::is_numeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_parts_in_other_languages() {
        let found = |text: &str, language| -> Vec<(String, Option<&str>)> {
            let parts = other_languages(text, language).into_iter();
            parts
                .map(|it| (text[it.range].to_string(), it.language.map(|it| it.code)))
                .collect()
        };
        let part = |text: &str, code: Option<&'static str>| (text.to_string(), code);
        assert_eq!(
            found(
                "\\usepackage[ngerman,english]{babel} \\foreignlanguage{ngerman}{Haus \\emph{und} Hof} \\
                 \\begin{otherlanguage*}{french}Bonjour\\end{otherlanguage*} \\textitalian[x]{ciao} \\
                 \\foreignlanguage{klingon}{Qapla} \\textbf{no} \\selectlanguage{dutch}Tot ziens",
                "latex"
            ),
            [
                part("Haus \\emph{und} Hof", Some("de")),
                part("Bonjour", Some("fr")),
                part("ciao", Some("it")),
                part("Qapla", None),
                part("Tot ziens", Some("nl")),
            ]
        );
        assert_eq!(
            found(
                "#set text(lang: \"en\")\nHello #text(lang: \"de\")[Haus [und] Hof] and #text(size: 2pt)[x]\n\
                 #set text(lang: \"nl\", region: \"be\")\nTot ziens",
                "typst"
            ),
            [
                part("Haus [und] Hof", Some("de")),
                part("\nTot ziens", Some("nl"))
            ]
        );
    }
    use crate::prose::words;

    #[test]
    fn finds_mistakes() {
        let checker = Checker::new(
            "SET UTF-8\nTRY aeinorst\nSFX S Y 1\nSFX S 0 s .\n",
            "5\ncat/S\nthe\netc.\nsees\nGödel\n",
        )
        .unwrap();
        let text = "The cats sees teh cat etc. DNA LaTeX H2O G\\\"odel G\\\"odle Ream.";
        let own = BTreeSet::from(["ream".to_string()]);
        let found = checker.mistakes(text, &words(text, "latex"), &own);
        let found: Vec<_> = found.into_iter().map(|it| &text[it]).collect();
        assert_eq!(found, ["teh", "G\\\"odle"]);
        assert_eq!(checker.suggestions("teh"), ["the"]);
    }

    #[test]
    fn documents_say_their_language() {
        let check = |text, language, code| {
            let found = match stated(text, language) {
                Stated::Nothing => "nothing",
                Stated::Unknown => "unknown",
                Stated::Known(language) => language.code,
            };
            assert_eq!(found, code, "{text}");
        };
        check("\\usepackage[english,dutch]{babel}", "latex", "nl");
        check("\\usepackage[main=british, dutch]{babel}", "latex", "en-gb");
        check(
            "\\usepackage[T1]{fontenc}\\usepackage[klingon]{babel}",
            "latex",
            "unknown",
        );
        check(
            "\\documentclass[a4paper,ngerman]{article}\\usepackage{babel}",
            "latex",
            "de",
        );
        check(
            "\\setdefaultlanguage[variant=british]{english}",
            "latex",
            "en",
        );
        check("%\\usepackage[dutch]{babel}", "latex", "nothing");
        check(
            "#set text(size: 11pt)\n\n#set text(\n  lang: \"de\", region: \"AT\")",
            "typst",
            "de-at",
        );
        check("#set text(lang: \"nl\", region: \"BE\")", "typst", "nl");
        check("#set text(lang: \"ja\")", "typst", "unknown");
        assert_eq!(language_for("nl_BE.UTF-8").unwrap().code, "nl");
        assert_eq!(language_for("C"), None);
    }

    /// Reads all dictionaries below a folder, as `dictionary-*` packages.
    #[test]
    #[ignore = "needs downloaded dictionaries in REAM_DICTIONARIES"]
    fn real_dictionaries_work() {
        let folder = std::env::var("REAM_DICTIONARIES").unwrap();
        let mut failed = 0;
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let start = std::time::Instant::now();
            let checker = match Checker::load(&entry.path().join("package")) {
                Ok(checker) => checker,
                Err(error) => {
                    println!("{:?} FAILS {error:#}", entry.file_name());
                    failed += 1;
                    continue;
                }
            };
            let loaded = start.elapsed();
            let start = std::time::Instant::now();
            let word = match entry.file_name().to_str().unwrap() {
                "en" => "recieve",
                "nl" => "onmidellijk",
                "de" => "Wissenshaft",
                _ => "langauge",
            };
            let suggestions = checker.suggestions(word);
            let took = start.elapsed();
            println!(
                "{:?} {loaded:?} {took:?} {suggestions:?}",
                entry.file_name()
            );
        }
        assert_eq!(failed, 0);
    }
}
