//! Creators: visual editors that write Typst or LaTeX for things that are
//! tedious to type, such as tables. This crate has no windows in it: it
//! holds the model of each creator, writes it as code in either language,
//! says what a language cannot show, opens a created file again, notices
//! changes made by hand, and keeps the packages that created files need in
//! one place.

#[macro_use]
extern crate ream_i18n;

pub mod diagram;
pub mod figure;
mod file;
pub mod formula;
pub mod imports;
pub mod listing;
pub mod page;
pub mod plot;
pub mod slides;
pub mod table;

use std::path::Path;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use file::{Opened, Written, inline_blocks, open, open_inline, write, write_inline};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Typst,
    Latex,
}

impl Language {
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()? {
            "typ" => Some(Self::Typst),
            "tex" => Some(Self::Latex),
            _ => None,
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            Self::Typst => "typ",
            Self::Latex => "tex",
        }
    }

    fn comment(self) -> &'static str {
        match self {
            Self::Typst => "//",
            Self::Latex => "%",
        }
    }
}

/// The folder of created files, in the folder of the main file.
pub const FOLDER: &str = "created";

/// The file that a line includes, as written: `\input{created/tables/a}`,
/// `\include{…}` or `#include "…"`.
pub fn included(line: &str) -> Option<&str> {
    let line = line.trim();
    for command in ["\\input{", "\\include{"] {
        if let Some(rest) = line.find(command).map(|it| &line[it + command.len()..]) {
            return rest.split_once('}').map(|it| it.0.trim());
        }
    }
    let rest = &line[line.find("#include")? + "#include".len()..];
    let rest = rest.trim_start().strip_prefix('"')?;
    rest.split_once('"').map(|it| it.0)
}

/// What created code needs from outside of its own file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "need", rename_all = "lowercase")]
pub enum Need {
    /// A LaTeX package, such as `booktabs`, with the options it needs.
    Package {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        options: Vec<String>,
    },
    /// A library that a LaTeX package loads by a command of its own, such
    /// as `arrows.meta` by `\usetikzlibrary`.
    Library { command: String, name: String },
    /// A Typst package from Typst Universe, such as `cetz` `0.4.2`.
    Typst { name: String, version: String },
}

impl Need {
    pub fn package(name: &str) -> Self {
        Self::Package {
            name: name.to_owned(),
            options: Vec::new(),
        }
    }
}

/// A creator's result in one language.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    pub text: String,
    pub needs: Vec<Need>,
    /// What the language cannot show, in sentences for people. It is said,
    /// never dropped silently.
    pub lost: Vec<String>,
}

/// The model behind a creator, the same for both languages.
pub trait Creator: Serialize + DeserializeOwned {
    /// Its name in a created file, such as `table`. It never changes.
    const KIND: &'static str;

    /// Its name for people, such as "table creator".
    fn name() -> &'static str;

    fn write(&self, language: Language) -> Code;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn included_files_are_found() {
        assert_eq!(
            included("  \\input{created/tables/a} % x"),
            Some("created/tables/a")
        );
        assert_eq!(included("\\include{ chapter }"), Some("chapter"));
        assert_eq!(
            included("#include \"../created/tables/a.typ\""),
            Some("../created/tables/a.typ")
        );
        assert_eq!(included("\\section{Input}"), None);
    }
}
