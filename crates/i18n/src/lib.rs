//! The texts of the interface, in the language of whoever uses Ream.
//!
//! Texts are written in English in the code, inside [`tr!`] or [`trn!`].
//! Translations are `.po` files in `crates/i18n/po`, one for each language,
//! which are built into the program. `docs/translating.md` explains how to
//! write one.

mod plural;
mod po;

use std::{fmt::Display, sync::OnceLock};

pub use po::Catalog;

// `LANGUAGES`: the code of each language and its `.po` file.
include!(concat!(env!("OUT_DIR"), "/languages.rs"));

static CATALOG: OnceLock<Option<(&'static str, Catalog)>> = OnceLock::new();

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

/// Chooses the language once, before any text is shown: `chosen` if given,
/// otherwise that of the system. English unless a translation is there.
pub fn set_language(chosen: Option<&str>) {
    CATALOG.get_or_init(|| {
        let wanted: Vec<String> = match chosen {
            Some(code) => vec![code.to_owned()],
            None => sys_locale::get_locales().collect(),
        };
        let &(code, text) = best_match(&wanted)?;
        Some((code, Catalog::parse(text)))
    });
}

/// The code of the language in use, or `None` for English.
pub fn language() -> Option<&'static str> {
    CATALOG.get()?.as_ref().map(|it| it.0)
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
    CATALOG.get()?.as_ref().map(|it| &it.1)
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

/// A text that depends on a number, translated, with the number at `{n}`.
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
            &[("n", &n as &dyn ::std::fmt::Display) $(, (stringify!($name), &$value as &dyn ::std::fmt::Display))*],
        )
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_into_their_places() {
        let values: [(&str, &dyn Display); 2] = [("file", &"a.tex"), ("count", &3)];
        assert_eq!(fill("{count} in {file}", &values), "3 in a.tex");
        assert_eq!(fill("{file}{file}", &values), "a.texa.tex");
        assert_eq!(fill("{other} {", &values), "{other} {");
        assert_eq!(fill("", &values), "");
    }
}
