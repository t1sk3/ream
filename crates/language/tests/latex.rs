//! New sources compile as they are written: in Typst from BibTeX and from
//! YAML, always; in LaTeX with biblatex and with BibTeX, like the other
//! LaTeX tests: `cargo test --workspace --test latex -- --ignored`.

#[path = "latex/short_codes.rs"]
mod short_codes;

use std::{env, fs};

use ream_language::source::{Id, Kind, NewSource};
use ream_typeset::{
    latex::{Builder, Cancel, Engine, Trust},
    typst::Compiler,
};

/// Builds as in the user's own projects, where Tectonic may run.
fn own_builder(folder: &std::path::Path, main: &std::path::Path) -> Builder {
    let builder = Builder::new(folder, main).unwrap();
    builder.set_trust(Trust {
        lualatex: true,
        ..Trust::default()
    });
    builder
}

/// One of each kind, from the answers of doi.org, Open Library and arXiv,
/// and by hand with signs that need care.
fn sources() -> Vec<NewSource> {
    let doi = Id::Doi("10.1038/nature14539".into());
    let isbn = Id::Isbn("9780201038040".into());
    let arxiv = Id::Arxiv("1706.03762".into());
    let mut sources = vec![
        doi.read(include_str!("fixtures/doi.json")).unwrap(),
        isbn.read(include_str!("fixtures/isbn.json")).unwrap(),
        arxiv.read(include_str!("fixtures/arxiv.xml")).unwrap(),
    ];
    for (at, kind) in Kind::ALL.into_iter().enumerate() {
        sources.push(NewSource {
            kind,
            key: format!("hand{at}"),
            authors: vec!["Müller, Jürgen".into(), "O'Neil, Ann & Co".into()],
            title: "50% of R&D: a $5 study_of #signs".into(),
            year: "2020".into(),
            container: "Journal of Things & Stuff".into(),
            volume: "3".into(),
            issue: "2".into(),
            number: "7".into(),
            pages: "1–10".into(),
            editors: vec!["Editor, Eve".into()],
            edition: "2".into(),
            publisher: "Press & Co".into(),
            place: "Ghent".into(),
            institution: "University of Ghent".into(),
            degree: "PhD".into(),
            doi: "10.1000/xyz_1".into(),
            isbn: "9780201038040".into(),
            arxiv: "1706.03762".into(),
            url: "https://example.org/a_b?c=1&d=2#e".into(),
            accessed: "2026-12-23".into(),
        });
    }
    sources
}

fn cite_all(sources: &[NewSource], cite: impl Fn(&str) -> String) -> String {
    sources
        .iter()
        .map(|it| cite(&it.key()))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn new_sources_compile_in_typst() {
    let sources = sources();
    for (name, text) in [
        (
            "sources.bib",
            sources
                .iter()
                .map(|it| it.to_bibtex())
                .collect::<Vec<_>>()
                .join("\n\n"),
        ),
        (
            "sources.yml",
            sources
                .iter()
                .map(|it| it.to_yaml())
                .collect::<Vec<_>>()
                .join("\n\n"),
        ),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::write(root.join(name), &text).unwrap();
        let main = root.join("main.typ");
        let cites = cite_all(&sources, |key| format!("@{key}"));
        fs::write(&main, format!("{cites}\n\n#bibliography(\"{name}\")\n")).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(
            output.pdf.is_some() && output.problems.is_empty(),
            "{name}: {:?}\n{text}",
            output.problems
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn new_sources_compile_in_latex() {
    let sources = sources();
    let bibtex = sources
        .iter()
        .map(|it| it.to_bibtex())
        .collect::<Vec<_>>()
        .join("\n\n");
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    let cites = cite_all(&sources, |key| format!("\\cite{{{key}}}"));
    let documents = [
        format!(
            "\\documentclass{{article}}\n\\usepackage[utf8]{{inputenc}}\n\\usepackage[T1]{{fontenc}}\n\\usepackage{{url}}\n\\begin{{document}}\n{cites}\n\\bibliographystyle{{plain}}\n\\bibliography{{sources}}\n\\end{{document}}\n"
        ),
        format!(
            "\\documentclass{{article}}\n\\usepackage[T1]{{fontenc}}\n\\usepackage[backend=biber]{{biblatex}}\n\\addbibresource{{sources.bib}}\n\\begin{{document}}\n{cites}\n\\printbibliography\n\\end{{document}}\n"
        ),
    ];
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for main_text in &documents {
            // Tectonic brings its own biber only when it is given one.
            if matches!(engine, Engine::Tectonic { .. }) && main_text.contains("biber") {
                continue;
            }
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join("sources.bib"), &bibtex).unwrap();
            let main = folder.path().join("main.tex");
            fs::write(&main, main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            // A citation that is not found is only a warning in LaTeX.
            let errors: Vec<_> = output
                .problems
                .iter()
                .filter(|it| {
                    let message = it.message.to_lowercase();
                    it.is_error || message.contains("undefined") || message.contains("citation")
                })
                .collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{main_text}\n{bibtex}"
            );
        }
    }
}
