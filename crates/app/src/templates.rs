//! New projects that already have the usual parts of a paper, thesis, notebook,
//! talk or letter.

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, ensure};

use ream_creators::{
    Language,
    page::{Font, PageDesign, Spacing, TitlePage},
    slides::{Deck, Layout, Slide},
};

use crate::table::escape_latex;

#[derive(Debug)]
pub struct Template {
    pub title: &'static str,
    pub about: &'static str,
    /// What to call the folder.
    pub name: &'static str,
    /// The first one is the main file.
    files: &'static [(&'static str, &'static str)],
    /// The design of its pages, written to `created/page` by the page
    /// design's creator, so that it opens there.
    design: Option<fn() -> PageDesign>,
    /// Slides, written to `created/slides/talk` by the slide creator.
    deck: Option<fn(Language) -> Deck>,
}

/// A short talk that shows what slides can have.
fn talk(language: Language) -> Deck {
    let formula = match language {
        Language::Latex => "$\\bar{x} = \\frac{1}{n} \\sum_{i=1}^{n} x_i$",
        Language::Typst => "$ macron(x) = 1 / n sum_(i=1)^n x_i $",
    };
    let mut points = Slide::new(
        Layout::Points,
        "One message for each slide",
        "- Say it in the title.\n- Support it with a few short points.\n- Show them one at a time, if you like.",
    );
    points.steps = true;
    points.notes = "Notes like these show in Ream's player, not on the slides.".into();
    let mut columns = Slide::new(
        Layout::Columns,
        "Two things side by side",
        "A short explanation goes here, next to the formula or picture that it is about.",
    );
    columns.right = formula.into();
    Deck {
        title: "The Title of Your Talk".into(),
        subtitle: "A subtitle, if you need one".into(),
        slides: vec![
            Slide::new(Layout::Title, "", ""),
            Slide::new(Layout::Outline, "Outline", ""),
            Slide::new(Layout::Section, "Introduction", ""),
            points,
            Slide::new(Layout::Section, "Results", ""),
            columns,
            Slide::new(Layout::Section, "Conclusion", ""),
            Slide::new(
                Layout::Key,
                "What to remember",
                "End with the one thing that everybody should take home.",
            ),
        ],
        ..Deck::default()
    }
}

impl PartialEq for Template {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
    }
}

/// A thesis: wide margins, one and a half lines apart, the page number
/// below, and a title page.
fn thesis_design(font: Font) -> PageDesign {
    PageDesign {
        margins: [2.5, 3.0, 3.0, 2.5],
        font,
        spacing: Spacing::OneHalf,
        title_page: Some(TitlePage {
            title: "The Title of Your Thesis".into(),
            kind: "A thesis submitted for the degree of Master of Science".into(),
            supervisor: "Supervisor: Name of Your Supervisor".into(),
            institution: "Name of Your University".into(),
            ..TitlePage::default()
        }),
        ..PageDesign::default()
    }
}

/// Notes of lectures: a title page and the page number below.
fn notebook_design(font: Font) -> PageDesign {
    PageDesign {
        font,
        title_page: Some(TitlePage {
            title: "The Title of Your Notebook".into(),
            kind: "Lecture notes".into(),
            institution: "Name of Your University".into(),
            ..TitlePage::default()
        }),
        ..PageDesign::default()
    }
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
        design: None,
        deck: None,
        files: files!("paper-latex": "main.tex"; "references.bib"),
    },
    Template {
        title: tr_mark!("Paper in Typst"),
        about: tr_mark!("Article with an abstract, sections, a formula, a table and sources"),
        name: "paper",
        design: None,
        deck: None,
        files: files!("paper-typst": "main.typ"; "references.bib"),
    },
    Template {
        title: tr_mark!("Thesis in LaTeX"),
        about: tr_mark!(
            "Report with a title page, contents, an appendix and a file for each chapter"
        ),
        name: "thesis",
        design: Some(|| thesis_design(Font::Modern)),
        deck: None,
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
        design: Some(|| thesis_design(Font::Libertinus)),
        deck: None,
        files: files!(
            "thesis-typst": "main.typ", "chapters/introduction.typ", "chapters/background.typ",
            "chapters/method.typ", "chapters/results.typ", "chapters/conclusion.typ",
            "chapters/appendix.typ"; "references.bib"
        ),
    },
    Template {
        title: tr_mark!("Notebook in LaTeX"),
        about: tr_mark!(
            "Lecture notes with a folder for each course, and blocks for definitions, questions and to-dos"
        ),
        name: "notebook",
        design: Some(|| notebook_design(Font::Modern)),
        deck: None,
        files: files!(
            "notebook-latex": "main.tex", "notebook.sty",
            "linear-algebra/2026-09-07-vector-spaces.tex",
            "linear-algebra/2026-09-14-linear-maps.tex",
            "mechanics/2026-09-08-motion.tex"
        ),
    },
    Template {
        title: tr_mark!("Notebook in Typst"),
        about: tr_mark!(
            "Lecture notes with a folder for each course, and blocks for definitions, questions and to-dos"
        ),
        name: "notebook",
        design: Some(|| notebook_design(Font::Libertinus)),
        deck: None,
        files: files!(
            "notebook-typst": "main.typ", "notebook.typ",
            "linear-algebra/2026-09-07-vector-spaces.typ",
            "linear-algebra/2026-09-14-linear-maps.typ",
            "mechanics/2026-09-08-motion.typ"
        ),
    },
    Template {
        title: tr_mark!("Slides in LaTeX"),
        about: tr_mark!("Presentation for a talk, with Beamer"),
        name: "slides",
        design: None,
        deck: Some(talk),
        files: files!("slides-latex": "main.tex"),
    },
    Template {
        title: tr_mark!("Slides in Typst"),
        about: tr_mark!("Presentation for a talk"),
        name: "slides",
        design: None,
        deck: Some(talk),
        files: files!("slides-typst": "main.typ"),
    },
    Template {
        title: tr_mark!("Letter in LaTeX"),
        about: tr_mark!("With addresses, a subject and a date, by KOMA-Script"),
        name: "letter",
        design: None,
        deck: None,
        files: files!("letter-latex": "main.tex"),
    },
    Template {
        title: tr_mark!("Letter in Typst"),
        about: tr_mark!("With addresses, a subject and a date"),
        name: "letter",
        design: None,
        deck: None,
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
        if let Some(design) = self.design {
            let mut design = design();
            if let Some(page) = &mut design.title_page {
                page.author = author.to_owned();
            }
            let language = if main.ends_with(".tex") {
                Language::Latex
            } else {
                Language::Typst
            };
            let written = ream_creators::write(&design, language, "../packages.typ")?;
            let name = format!("{}.{}", ream_creators::page::FILE, language.ending());
            let path = folder.join("created").join(name);
            fs::create_dir_all(path.parent().context("no folder")?)?;
            fs::File::create_new(&path)?.write_all(written.text.as_bytes())?;
        }
        if let Some(deck) = self.deck {
            let language = if main.ends_with(".tex") {
                Language::Latex
            } else {
                Language::Typst
            };
            let mut deck = deck(language);
            deck.author = author.to_owned();
            let written = ream_creators::write(&deck, language, "../packages.typ")?;
            let path = folder
                .join(ream_creators::slides::FOLDER)
                .join(format!("talk.{}", language.ending()));
            fs::create_dir_all(path.parent().context("no folder")?)?;
            fs::File::create_new(&path)?.write_all(written.text.as_bytes())?;
        }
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

    #[test]
    #[ignore = "needs Tectonic, in REAM_TECTONIC"]
    fn latex_templates_compile_with_tectonic() {
        let Some(tectonic) = std::env::var_os("REAM_TECTONIC") else {
            return;
        };
        for template in TEMPLATES.iter().filter(|it| it.title.ends_with("LaTeX")) {
            let folder = tempfile::tempdir().unwrap();
            template.create(folder.path(), AUTHOR, "en-gb").unwrap();
            let output = std::process::Command::new(&tectonic)
                .arg("main.tex")
                .current_dir(folder.path())
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{}: {log}", template.title);
            assert!(folder.path().join("main.pdf").exists());
        }
    }

    /// A small TeX Live does not have the package framed.
    #[test]
    #[ignore = "needs latexmk"]
    fn latex_notebooks_compile_without_framed() {
        let folder = tempfile::tempdir().unwrap();
        let template = notebook("LaTeX");
        template.create(folder.path(), AUTHOR, "en-gb").unwrap();
        let style = folder.path().join("notebook.sty");
        let text = fs::read_to_string(&style).unwrap();
        assert!(text.contains("{framed.sty}"));
        fs::write(&style, text.replace("{framed.sty}", "{no-framed.sty}")).unwrap();
        let output = std::process::Command::new("latexmk")
            .args([
                "-pdf",
                "-interaction=nonstopmode",
                "-halt-on-error",
                "main.tex",
            ])
            .current_dir(folder.path())
            .output()
            .unwrap();
        let log = fs::read(folder.path().join("main.log")).unwrap();
        let log = String::from_utf8_lossy(&log);
        assert!(output.status.success(), "{log}");
        assert!(log.contains("Package notebook Warning"), "{log}");
        assert!(!log.contains("Overfull"), "{log}");
        if let Ok(kept) = std::env::var("REAM_TEMPLATES") {
            let pdf = folder.path().join("main.pdf");
            fs::copy(pdf, Path::new(&kept).join("without-framed.pdf")).unwrap();
        }
    }

    /// Also without the package framed, as in a small TeX Live.
    #[test]
    #[ignore = "needs latexmk, and uses Tectonic from REAM_TECTONIC"]
    fn a_latex_note_builds_alone() {
        use ream_typeset::latex::{Builder, Cancel, Engine};
        let mut engines = vec![Engine::Latexmk(None)];
        engines.extend(
            std::env::var_os("REAM_TECTONIC").map(|it| Engine::Tectonic {
                program: it.into(),
                biber: None,
            }),
        );
        for engine in engines {
            for has_framed in [true, false] {
                let folder = tempfile::tempdir().unwrap();
                let folder = folder.path().canonicalize().unwrap();
                let template = notebook("LaTeX");
                let main = template.create(&folder, AUTHOR, "en-gb").unwrap();
                if !has_framed {
                    let style = folder.join("notebook.sty");
                    let text = fs::read_to_string(&style).unwrap();
                    fs::write(&style, text.replace("{framed.sty}", "{no-framed.sty}")).unwrap();
                }
                let builder = Builder::new(&folder, &main).unwrap();
                let build = |note: &str| {
                    let cancel = Cancel::default();
                    let built = builder.build_note(&engine, &[], &folder.join(note), &cancel);
                    let built = built.unwrap().unwrap();
                    let pdf = built.output.pdf.expect("a PDF");
                    let pdf = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
                    let pages = pdf.page_sizes().len();
                    let text: String = (0..pages).filter_map(|it| pdf.text(it)).collect();
                    let text: String = text.split_whitespace().collect();
                    (built.is_alone, text)
                };
                let (is_alone, text) = build("linear-algebra/2026-09-14-linear-maps.tex");
                assert!(is_alone && text.contains("1.2LinearMaps"), "{text}");
                assert!(!text.contains("7September") && !text.contains("8September"));
                let (is_alone, text) = build("mechanics/2026-09-08-motion.tex");
                assert!(is_alone && text.contains("2.1Motion"), "{text}");

                // A new note, before and after its line is in the main file.
                let new = "mechanics/2026-09-15-forces.tex";
                fs::write(folder.join(new), "\\section{Forces}\n").unwrap();
                let (is_alone, text) = build(new);
                assert!(!is_alone && text.contains("2.1Motion"), "{text}");
                let last = "\\input{mechanics/2026-09-08-motion}\n";
                let line = format!("{last}\\input{{mechanics/2026-09-15-forces}}\n");
                let text = fs::read_to_string(&main).unwrap();
                fs::write(&main, text.replace(last, &line)).unwrap();
                let (is_alone, text) = build(new);
                assert!(is_alone && text.contains("2.2Forces"), "{text}");
            }
        }
    }

    fn notebook(language: &str) -> &'static Template {
        let title = format!("Notebook in {language}");
        TEMPLATES.iter().find(|it| it.title == title).unwrap()
    }

    /// The name, word and colour of each block of a style file.
    fn blocks(style: &str, pattern: &str) -> Vec<[String; 3]> {
        let pattern = regex::Regex::new(pattern).unwrap();
        let found = pattern.captures_iter(style);
        found
            .map(|it| [1, 2, 3].map(|n| it[n].to_lowercase()))
            .collect()
    }

    /// Creators, codes and lists of open questions rely on these names.
    #[test]
    fn notebooks_have_the_same_blocks_in_both_languages() {
        let typst = blocks(
            include_str!("../templates/notebook-typst/notebook.typ"),
            r##"#let (\w+) = note-block\.with\("([^"]+)", rgb\("#(\w{6})"\)\)"##,
        );
        let latex = blocks(
            include_str!("../templates/notebook-latex/notebook.sty"),
            r"(?m)^\\notebookblock\{(\w+)\}\{([^}]+)\}\{(\w{6})\}",
        );
        assert_eq!(typst, latex);
        let names: Vec<_> = typst.iter().map(|it| it[0].as_str()).collect();
        assert_eq!(
            names,
            [
                "definition",
                "theorem",
                "example",
                "question",
                "todo",
                "summary"
            ]
        );
    }

    /// The preview of a note finds the notebook, and the notebook every note.
    #[test]
    fn notebooks_join_all_their_notes() {
        for language in ["Typst", "LaTeX"] {
            let folder = tempfile::tempdir().unwrap();
            let folder = folder.path().canonicalize().unwrap();
            let template = notebook(language);
            let main = template.create(&folder, AUTHOR, "en-gb").unwrap();
            let mains = ream_language::structure::main_files(&folder);
            let notes = template.files.iter().filter(|it| it.0.contains('/'));
            let notes: Vec<_> = notes.map(|it| folder.join(it.0)).collect();
            assert_eq!(notes.len(), 3);
            for note in notes {
                assert_eq!(mains.get(&note), Some(&main), "{}", note.display());
            }
        }
    }

    #[test]
    fn a_typst_note_compiles_alone() {
        let folder = tempfile::tempdir().unwrap();
        let template = notebook("Typst");
        template.create(folder.path(), AUTHOR, "en-gb").unwrap();
        for (name, _) in template.files.iter().filter(|it| it.0.contains('/')) {
            let note = folder.path().join(name);
            let mut compiler = ream_typeset::typst::Compiler::new(folder.path(), &note).unwrap();
            let output = compiler.compile(&[]);
            assert!(output.problems.is_empty(), "{name}: {:?}", output.problems);
            assert!(output.pdf.is_some());
        }
    }

    /// Tab after a short code writes the blocks of the notebook, also in a note
    /// that does not load them itself, and the title may stay empty.
    #[test]
    fn short_codes_use_the_blocks_of_a_notebook() {
        use ream_language::{
            Snippet,
            blocks::{Blocks, Origin},
            short_codes::{BUILT_IN, Kind},
        };
        for (title, language, note) in [
            ("Typst", "typst", "mechanics/2026-09-08-motion.typ"),
            ("LaTeX", "latex", "mechanics/2026-09-08-motion.tex"),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let folder = folder.path().canonicalize().unwrap();
            let main = notebook(title).create(&folder, AUTHOR, "en-gb").unwrap();
            let file = folder.join(note);
            let mut text = fs::read_to_string(&file).unwrap();
            let blocks = Blocks::find(&Origin {
                language,
                file: &file,
                caret: text.len(),
                main: &main,
                project: Some(&folder),
                read: &|path| fs::read_to_string(path).ok(),
            });
            for short in BUILT_IN {
                if let Kind::Block(block) = short.kind {
                    let code = Snippet::parse(&blocks.code(block, language)).text;
                    let start = match language {
                        "typst" => format!("#{}[", block.name()),
                        _ => format!("\\begin{{{}}}", block.name()),
                    };
                    assert!(code.starts_with(&start), "{code}");
                    text += &format!("\n{code}\n");
                }
            }
            if language == "typst" {
                fs::write(&file, text).unwrap();
                let mut compiler = ream_typeset::typst::Compiler::new(&folder, &file).unwrap();
                let output = compiler.compile(&[]);
                assert!(output.problems.is_empty(), "{:?}", output.problems);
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
            let language = if name.ends_with(".tex") || name.ends_with(".sty") {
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
