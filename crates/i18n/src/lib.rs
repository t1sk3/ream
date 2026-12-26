//! The texts of the interface, in the language of whoever uses Ream.
//!
//! Texts are written in English in the code, inside [`tr!`] or [`trn!`].
//! Translations are `.po` files in `crates/i18n/po`, one for each language,
//! which are built into the program. `docs/translating.md` explains how to
//! write one.

mod kinds;
mod plural;
mod po;

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{Mutex, RwLock},
};

pub use kinds::kind_of;
pub use po::Catalog;

// `LANGUAGES`: the code of each language and its `.po` file.
include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// The translation in use, `None` for English.
static CATALOG: RwLock<Option<&'static (&'static str, Catalog)>> = RwLock::new(None);

/// Every translation read so far. They are kept for as long as Ream runs,
/// as texts from them may still be on screen after a switch.
static READ: Mutex<Option<HashMap<&'static str, &'static (&'static str, Catalog)>>> =
    Mutex::new(None);

/// A language that Ream can be used in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// Such as `nl` or `pt_BR`.
    pub code: &'static str,
    /// In the language itself, such as "Nederlands".
    pub name: String,
}

/// Every language with a translation, besides English.
pub fn languages() -> Vec<Language> {
    LANGUAGES
        .iter()
        .map(|(code, text)| {
            let catalog = Catalog::parse(text);
            let name = catalog.text(LANGUAGE_NAME).unwrap_or(code).to_owned();
            Language { code, name }
        })
        .collect()
}

/// Translators write the name of their language here, in that language.
pub const LANGUAGE_NAME: &str = "English";

/// Translators write this number as their language does, from which Ream
/// learns the separators of thousands and of decimals.
pub const NUMBER_SAMPLE: &str = "1,234.5";

/// The separators of the language in use: between thousands, and before
/// decimals.
fn separators() -> (String, String) {
    let sample = catalog().and_then(|it| it.text(NUMBER_SAMPLE));
    sample
        .and_then(read_separators)
        .unwrap_or((",".into(), ".".into()))
}

/// The separators in a sample such as `1.234,5` or `1 234,5`.
fn read_separators(sample: &str) -> Option<(String, String)> {
    let rest = sample.trim().strip_prefix('1')?;
    let at = rest.find("234")?;
    let (group, rest) = (&rest[..at], &rest[at + 3..]);
    let decimal = rest.strip_suffix('5')?;
    let is_separator = |it: &str| !it.is_empty() && !it.contains(|c: char| c.is_ascii_digit());
    (is_separator(decimal) && (group.is_empty() || is_separator(group)))
        .then(|| (group.to_owned(), decimal.to_owned()))
}

/// A whole number as the language in use writes it, such as `3.456`.
pub fn number(n: impl Into<i128>) -> String {
    group(&n.into().to_string(), &separators().0)
}

/// A number with `places` decimals as the language in use writes it, such
/// as `0,3`.
pub fn decimal(x: f64, places: usize) -> String {
    let (group_by, decimal) = separators();
    let text = format!("{x:.places$}");
    match text.split_once('.') {
        Some((whole, part)) => format!("{}{decimal}{part}", group(whole, &group_by)),
        None => group(&text, &group_by),
    }
}

/// Puts `separator` between thousands of the digits in `whole`.
fn group(whole: &str, separator: &str) -> String {
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", whole),
    };
    let mut result = String::from(sign);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push_str(separator);
        }
        result.push(digit);
    }
    result
}

/// Chooses the language: `chosen` if given, otherwise that of the system.
/// English unless a translation is there. Texts shown afterwards are in
/// the new language.
pub fn set_language(chosen: Option<&str>) {
    let wanted: Vec<String> = match chosen {
        Some(code) => vec![code.to_owned()],
        None => sys_locale::get_locales().collect(),
    };
    let catalog = best_match(&wanted).map(|&(code, text)| {
        let mut read = READ.lock().expect("translations lock");
        let read = read.get_or_insert_with(HashMap::new);
        *read
            .entry(code)
            .or_insert_with(|| Box::leak(Box::new((code, Catalog::parse(text)))))
    });
    *CATALOG.write().expect("translation lock") = catalog;
}

/// The code of the language in use, or `None` for English.
pub fn language() -> Option<&'static str> {
    CATALOG.read().expect("translation lock").map(|it| it.0)
}

/// The first wanted language with a translation, such as `pt_BR` for
/// `pt-BR`, or `nl` for `nl-BE`.
fn best_match(wanted: &[String]) -> Option<&'static (&'static str, &'static str)> {
    wanted.iter().find_map(|locale| {
        let locale = locale.split(['.', '@']).next()?.replace('-', "_");
        let language = locale.split('_').next()?;
        let same = |code: &str| code.eq_ignore_ascii_case(&locale);
        LANGUAGES.iter().find(|it| same(it.0)).or_else(|| {
            LANGUAGES
                .iter()
                .find(|it| it.0.eq_ignore_ascii_case(language))
        })
    })
}

fn catalog() -> Option<&'static Catalog> {
    CATALOG.read().expect("translation lock").map(|it| &it.1)
}

/// `english` in the language in use. Use [`tr!`] instead, which the
/// template for translators is made from.
pub fn text(english: &'static str) -> &'static str {
    lookup(english)
}

/// `english` that comes from elsewhere, such as another computer,
/// translated if the template has it from a [`tr_mark!`].
pub fn lookup(english: &str) -> &str {
    catalog().and_then(|it| it.text(english)).unwrap_or(english)
}

/// `english` in the language in use, or nothing where no translation has
/// it, so that whoever asks can look elsewhere.
pub fn translation(english: &str) -> Option<&'static str> {
    catalog().and_then(|it| it.text(english))
}

/// The form for `n`. Use [`trn!`] instead.
pub fn plural(one: &'static str, other: &'static str, n: u64) -> &'static str {
    match catalog().and_then(|it| it.plural(one, n)) {
        Some(text) => text,
        None if n == 1 => one,
        None => other,
    }
}

/// Puts the values into the `{name}` places of `template`. Places without a
/// value stay as they are.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut result = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let value = after.find('}').and_then(|end| {
            let name = &after[..end];
            let value = values.iter().find(|it| it.0 == name)?;
            Some((value.1, end))
        });
        match value {
            Some((value, end)) => {
                result.push_str(&value.to_string());
                rest = &after[end + 1..];
            }
            None => {
                result.push('{');
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

/// A text of the interface, translated.
///
/// ```
/// # use ream_i18n::tr;
/// let title: &'static str = tr!("Open a file to start writing.");
/// let error = "it is gone";
/// let status: String = tr!("Cannot open {file}: {error}", file = "a.tex", error = error);
/// assert_eq!(status, "Cannot open a.tex: it is gone");
/// ```
///
/// Name every value that goes into the text, so that a translation can put
/// it where its language needs it.
#[macro_export]
macro_rules! tr {
    ($text:literal $(,)?) => {
        $crate::text($text)
    };
    ($text:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::fill(
            $crate::text($text),
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+],
        )
    };
}

/// Marks a text for translating where it cannot be translated yet, as in a
/// constant: it stays English here, and [`text`] translates it when shown.
///
/// ```
/// # use ream_i18n::tr_mark;
/// const TITLE: &str = tr_mark!("Paper in LaTeX");
/// assert_eq!(ream_i18n::text(TITLE), "Paper in LaTeX");
/// ```
#[macro_export]
macro_rules! tr_mark {
    ($text:literal $(,)?) => {
        $text
    };
}

/// A text that depends on a number, translated, with the number at `{n}`,
/// written as the language writes numbers.
///
/// ```
/// # use ream_i18n::trn;
/// assert_eq!(trn!(1, "One file", "{n} files"), "One file");
/// assert_eq!(trn!(3, "One file", "{n} files"), "3 files");
/// assert_eq!(trn!(2, "{n} file in {folder}", "{n} files in {folder}", folder = "a"), "2 files in a");
/// ```
#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $other:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        let n = $n;
        $crate::fill(
            $crate::plural($one, $other, n as u64),
            &[("n", &$crate::number(n as u64) as &dyn ::std::fmt::Display) $(, (stringify!($name), &$value as &dyn ::std::fmt::Display))*],
        )
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_sample_shows() {
        assert_eq!(read_separators("1,234.5"), Some((",".into(), ".".into())));
        assert_eq!(read_separators("1.234,5"), Some((".".into(), ",".into())));
        assert_eq!(
            read_separators("1\u{202f}234,5"),
            Some(("\u{202f}".into(), ",".into()))
        );
        assert_eq!(read_separators("1234,5"), Some(("".into(), ",".into())));
        assert_eq!(read_separators("1,2345"), None);
        assert_eq!(read_separators(""), None);
        assert_eq!(group("1234567", "."), "1.234.567");
        assert_eq!(group("-1000", " "), "-1 000");
        assert_eq!(group("999", "."), "999");
        // English, as no language is chosen in tests.
        assert_eq!(number(3456u32), "3,456");
        assert_eq!(decimal(1234.56, 1), "1,234.6");
        assert_eq!(decimal(0.25, 0), "0");
    }

    #[test]
    fn values_go_into_their_places() {
        let values: [(&str, &dyn Display); 2] = [("file", &"a.tex"), ("count", &3)];
        assert_eq!(fill("{count} in {file}", &values), "3 in a.tex");
        assert_eq!(fill("{file}{file}", &values), "a.texa.tex");
        assert_eq!(fill("{other} {", &values), "{other} {");
        assert_eq!(fill("", &values), "");
    }
}
