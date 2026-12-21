//! New projects that already have the usual parts of a paper, thesis, talk or
//! letter.

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, ensure};

use crate::table::escape_latex;

#[derive(Debug, PartialEq)]
pub struct Template {
    pub title: &'static str,
    pub about: &'static str,
    /// What to call the folder.
    pub name: &'static str,
    /// The first one is the main file.
    files: &'static [(&'static str, &'static str)],
}

macro_rules! files {
    ($folder:literal: $($file:literal),+ $(; $($shared:literal),+)?) => {
        &[
            $(($file, include_str!(concat!("../templates/", $folder, "/", $file))),)+
            $($(($shared, include_str!(concat!("../templates/", $shared))),)+)?
        ]
    };
}

pub const TEMPLATES: &[Template] = &[
    Template {
        title: tr_mark!("Paper in LaTeX"),
        about: tr_mark!("Article with an abstract, sections, a formula, a table and sources"),
        name: "paper",
        files: files!("paper-latex": "main.tex"; "references.bib"),
    },
    Template {
        title: tr_mark!("Paper in Typst"),
        about: tr_mark!("Article with an abstract, sections, a formula, a table and sources"),
        name: "paper",
        files: files!("paper-typst": "main.typ"; "references.bib"),
    },
    Template {
        title: tr_mark!("Thesis in LaTeX"),
        about: tr_mark!(
            "Report with a title page, contents, an appendix and a file for each chapter"
        ),
        name: "thesis",
        files: files!(
            "thesis-latex": "main.tex", "chapters/introduction.tex", "chapters/background.tex",
            "chapters/method.tex", "chapters/results.tex", "chapters/conclusion.tex",
            "chapters/appendix.tex"; "references.bib"
        ),
    },
    Template {
        title: tr_mark!("Thesis in Typst"),
        about: tr_mark!(
            "Report with a title page, contents, an appendix and a file for each chapter"
        ),
        name: "thesis",
        files: files!(
            "thesis-typst": "main.typ", "chapters/introduction.typ", "chapters/background.typ",
            "chapters/method.typ", "chapters/results.typ", "chapters/conclusion.typ",
            "chapters/appendix.typ"; "references.bib"
        ),
    },
    Template {
        title: tr_mark!("Slides in LaTeX"),
        about: tr_mark!("Presentation for a talk, with Beamer"),
        name: "slides",
        files: files!("slides-latex": "main.tex"),
    },
    Template {
        title: tr_mark!("Slides in Typst"),
        about: tr_mark!("Presentation for a talk"),
        name: "slides",
        files: files!("slides-typst": "main.typ"),
    },
    Template {
        title: tr_mark!("Letter in LaTeX"),
        about: tr_mark!("With addresses, a subject and a date, by KOMA-Script"),
        name: "letter",
        files: files!("letter-latex": "main.tex"),
    },
    Template {
        title: tr_mark!("Letter in Typst"),
        about: tr_mark!("With addresses, a subject and a date"),
        name: "letter",
        files: files!("letter-typst": "main.typ"),
    },
];

impl Template {
    /// Writes the files into a folder that is new or empty, and returns the
    /// main one. `english` is a code such as `en-gb`.
    pub fn create(&self, folder: &Path, author: &str, english: &str) -> Result<PathBuf> {
        prepare(folder)?;
        let author = match author.trim() {
            "" => tr!("Your Name"),
            author => author,
        };
        let (babel, region) = match english {
            "en-gb" => ("british", "GB"),
            "en-au" => ("australian", "AU"),
            "en-ca" => ("canadian", "CA"),
            _ => ("american", "US"),
        };
        for (name, text) in self.files {
            let author = if name.ends_with(".tex") {
                escape_latex(author)
            } else {
                author.replace('\\', "\\\\").replace('"', "\\\"")
            };
            let text = text
                .replace("@BABEL@", babel)
                .replace("@LANG@", "en")
                .replace("@REGION@", region)
                .replace("@AUTHOR@", &author);
            let path = folder.join(name);
            fs::create_dir_all(path.parent().context("no folder")?)?;
            fs::File::create_new(&path)?.write_all(text.as_bytes())?;
        }
        let (main, _) = self.files.first().context("no files")?;
        Ok(folder.join(main))
    }
}

/// Makes sure that a new project gets a folder of its own.
pub fn prepare(folder: &Path) -> Result<()> {
    match fs::create_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let is_empty = fs::read_dir(folder).is_ok_and(|mut it| it.next().is_none());
            ensure!(
                is_empty,
                "{} is there already. Choose another name",
                folder.display()
            );
            Ok(())
        }
        result => result.with_context(|| format!("cannot create {}", folder.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTHOR: &str = "Zoë \"Z\" & Söns\\";

    #[test]
    fn typst_templates_compile() {
        for template in TEMPLATES.iter().filter(|it| it.title.ends_with("Typst")) {
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(folder.path(), AUTHOR, "en-gb").unwrap();
            let mut compiler = ream_typeset::typst::Compiler::new(folder.path(), &main).unwrap();
            let output = compiler.compile(&[]);
            assert!(
                output.problems.is_empty(),
                "{}: {:?}",
                template.title,
                output.problems
            );
            keep(template, "pdf", &output.pdf.unwrap());
        }
    }

    #[test]
    #[ignore = "needs latexmk"]
    fn latex_templates_compile() {
        for engine in ["-pdf", "-pdfxe", "-pdflua"] {
            for template in TEMPLATES.iter().filter(|it| it.title.ends_with("LaTeX")) {
                let folder = tempfile::tempdir().unwrap();
                template.create(folder.path(), AUTHOR, "en-gb").unwrap();
                let output = std::process::Command::new("latexmk")
                    .args([
                        engine,
                        "-interaction=nonstopmode",
                        "-halt-on-error",
                        "main.tex",
                    ])
                    .current_dir(folder.path())
                    .output()
                    .unwrap();
                let log = fs::read(folder.path().join("main.log")).unwrap();
                let log = String::from_utf8_lossy(&log);
                assert!(output.status.success(), "{}: {log}", template.title);
                for word in ["Warning", "Overfull", "undefined"] {
                    let lines = log.lines().filter(|it| it.contains(word));
                    for line in lines {
                        println!("{} {engine}: {line}", template.title);
                    }
                }
                keep(
                    template,
                    "pdf",
                    &fs::read(folder.path().join("main.pdf")).unwrap(),
                );
            }
        }
    }

    /// For looking at them.
    fn keep(template: &Template, ending: &str, data: &[u8]) {
        if let Ok(folder) = std::env::var("REAM_TEMPLATES") {
            let name = format!("{}.{ending}", template.title.replace(' ', "-"));
            fs::write(Path::new(&folder).join(name), data).unwrap();
        }
    }

    #[test]
    fn templates_have_no_mistakes() {
        let grammar = ream_language::grammar::Grammar::for_language("en-gb").unwrap();
        for (name, text) in TEMPLATES.iter().flat_map(|it| it.files) {
            let language = if name.ends_with(".tex") {
                "latex"
            } else {
                "typst"
            };
            if !name.ends_with(".bib") {
                assert_eq!(grammar.check(text, language), [], "{name}");
            }
        }
    }

    #[test]
    fn existing_folders_stay_as_they_are() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("main.tex"), "mine").unwrap();
        for template in TEMPLATES {
            assert!(template.create(folder.path(), "", "en").is_err());
        }
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
