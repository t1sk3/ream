//! A created file: a note for people, a line that Ream reads back, and the
//! code, which works without Ream.
//!
//! ```text
//! % Made with Ream's table creator, which opens it again from the next line.
//! % ream: {"kind":"table","version":1,"language":"latex","hash":"…","needs":[…],"model":{…}}
//! \begin{table}[htbp]
//! …
//! ```
//!
//! The hash is of the code below that line, so that changes by hand show:
//! Ream then asks before it writes over them.

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{Code, Creator, Language, Need};

/// The version of the format. A newer Ream may write a higher one, which
/// an older Ream does not open.
const VERSION: u32 = 1;
/// The line that Ream reads back starts so, after the comment sign.
const MARK: &str = " ream: ";
/// How far down the line may be, for those who add a line of their own.
const SEARCHED_LINES: usize = 5;

#[derive(Serialize, Deserialize)]
struct Header {
    kind: String,
    version: u32,
    language: Language,
    hash: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    needs: Vec<Need>,
    model: serde_json::Value,
}

/// A created file, to save.
#[derive(Debug)]
pub struct Written {
    pub text: String,
    pub code: Code,
}

/// The file for `model` in `language`. In Typst, created files that need
/// packages import them from the shared file at `packages`, a path from the
/// created file's folder, such as `../packages.typ`.
pub fn write<T: Creator>(model: &T, language: Language, packages: &str) -> Result<Written> {
    let mut code = model.write(language);
    let needs_typst = code.needs.iter().any(|it| matches!(it, Need::Typst { .. }));
    if language == Language::Typst && needs_typst {
        let packages = packages.replace('\\', "/").replace('"', "\\\"");
        code.text = format!("#import \"{packages}\": *\n\n{}", code.text);
    }
    if !code.text.ends_with('\n') {
        code.text.push('\n');
    }
    let header = Header {
        kind: T::KIND.to_owned(),
        version: VERSION,
        language,
        hash: hash(&code.text),
        needs: code.needs.clone(),
        model: serde_json::to_value(model)?,
    };
    let comment = language.comment();
    let note = tr!(
        "Made with Ream's {creator}, which opens it again from the next line.",
        creator = T::name()
    );
    let header = serde_json::to_string(&header)?;
    let text = format!("{comment} {note}\n{comment}{MARK}{header}\n{}", code.text);
    Ok(Written { text, code })
}

/// A created file, opened again.
#[derive(Debug)]
pub struct Opened {
    pub kind: String,
    pub language: Language,
    pub needs: Vec<Need>,
    /// Someone changed the code since Ream wrote it.
    pub is_changed_by_hand: bool,
    model: serde_json::Value,
}

impl Opened {
    pub fn model<T: Creator>(&self) -> Result<T> {
        ensure!(
            self.kind == T::KIND,
            tr!("This file was made by another creator")
        );
        serde_json::from_value(self.model.clone())
            .context(tr!("Ream cannot read what this file says about itself"))
    }
}

/// Reads a created file, or says why it is not one.
pub fn open(text: &str) -> Result<Opened> {
    let mut rest = text;
    for _ in 0..SEARCHED_LINES {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let line = line.trim_end_matches('\r');
        let header = ["%", "//"]
            .iter()
            .find_map(|comment| line.strip_prefix(comment)?.strip_prefix(MARK));
        if let Some(header) = header {
            let header: Header = serde_json::from_str(header)
                .context(tr!("Ream cannot read what this file says about itself"))?;
            ensure!(
                header.version <= VERSION,
                tr!("A newer version of Ream made this file")
            );
            return Ok(Opened {
                is_changed_by_hand: hash(after) != header.hash,
                kind: header.kind,
                language: header.language,
                needs: header.needs,
                model: header.model,
            });
        }
        if after.is_empty() {
            break;
        }
        rest = after;
    }
    bail!(tr!("This file was not made by a creator of Ream"))
}

/// Of the code as it reads: line endings and spaces at the ends of lines,
/// which editors change by themselves, do not count.
fn hash(code: &str) -> String {
    let mut hasher = Sha256::new();
    for line in code.trim_end().lines() {
        hasher.update(line.trim_end());
        hasher.update("\n");
    }
    let digest = hasher.finalize();
    digest[..8].iter().map(|it| format!("{it:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Table;

    fn table() -> Table {
        let mut table = Table::new(2, 2);
        table.rows = vec![
            vec!["Name".into(), "Age".into()],
            vec!["Ada".into(), "36".into()],
        ];
        table.caption = "People".into();
        table
    }

    #[test]
    fn a_created_file_opens_as_the_same_model() {
        for language in [Language::Typst, Language::Latex] {
            let written = write(&table(), language, "../packages.typ").unwrap();
            let opened = open(&written.text).unwrap();
            assert_eq!(opened.kind, "table");
            assert_eq!(opened.language, language);
            assert!(!opened.is_changed_by_hand);
            assert_eq!(opened.model::<Table>().unwrap(), table());
        }
    }

    #[test]
    fn changes_by_hand_show_but_line_endings_do_not() {
        let written = write(&table(), Language::Latex, "").unwrap();
        let windows = written
            .text
            .replace('\n', "\r\n")
            .replace("\\toprule", "\\toprule  ");
        assert!(!open(&windows).unwrap().is_changed_by_hand);

        let changed = written.text.replace("Ada", "Grace");
        assert!(open(&changed).unwrap().is_changed_by_hand);
    }

    #[test]
    fn other_files_are_not_opened() {
        assert!(open("\\begin{tabular}{l}\nA\n\\end{tabular}\n").is_err());
        let newer = write(&table(), Language::Typst, "")
            .unwrap()
            .text
            .replace("\"version\":1", "\"version\":99");
        let problem = open(&newer).unwrap_err().to_string();
        assert_eq!(problem, "A newer version of Ream made this file");
    }
}
