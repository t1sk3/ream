//! What short codes write compiles, as it is right after Tab.

use std::{env, fs, path::Path};

use ream_language::{
    Snippet,
    blocks::{Blocks, Origin},
    short_codes::{BUILT_IN, Kind, ShortCode, Where, expand},
};
use ream_typeset::{
    latex::{Builder, Cancel, Engine},
    typst::Compiler,
};

/// Expands every code in a document of its own language, one after another.
fn document(main: &Path, start: &str, end: &str, language: &str) -> String {
    let mut text = start.to_string();
    let read = |_: &Path| Some(format!("{start}{end}"));
    for code in BUILT_IN {
        // Where people type them, each by itself.
        let places: &[(&str, &str)] = match code.kind {
            Kind::Block(_) => &[("\n\n", "\n\n")],
            Kind::Formula { .. } => &[("$", "$ "), ("$2", "$ "), ("$x_1^", "$ "), ("$(a) ", "x$ ")],
            Kind::Script { .. } => &[("$x", "$ "), ("$(a + 2)", " y$ "), ("$x'", "$ ")],
            Kind::Own { .. } => unreachable!("Ream has none of the user"),
        };
        for (before, after) in places {
            // A space keeps the code apart from the next letter.
            let after = after
                .strip_prefix('x')
                .map_or(after.to_string(), |it| format!(" x{it}"));
            text += before;
            text += &code.code;
            let whole = format!("{text}{after}{end}");
            let caret = text.len();
            let blocks = || {
                Blocks::find(&Origin {
                    language,
                    file: main,
                    caret,
                    main,
                    project: None,
                    read: &read,
                })
            };
            let expansion = expand(BUILT_IN, &whole, caret, language, blocks);
            let expansion = expansion.unwrap_or_else(|| panic!("{before}{}", code.code));
            text.replace_range(expansion.range, &Snippet::parse(&expansion.source).text);
            text += &after;
        }
    }
    text + end
}

/// The examples of the guide for codes of the user's own, each where it works.
fn own_examples(language: &str) -> String {
    let proof = (
        "_Proof._ $1 #h(1fr) $square$",
        "\\begin{proof}\n  $1\n\\end{proof}",
    );
    let codes = [
        ("wrt", Where::Text, "with respect to", "with respect to"),
        ("pf", Where::Text, proof.0, proof.1),
        (
            "nn",
            Where::Formula,
            "norm(${1:x})",
            "\\left\\| ${1:x} \\right\\|",
        ),
    ]
    .map(|(code, place, typst, latex)| ShortCode::own(code, "", place, typst, latex));
    let mut text = String::new();
    for (code, (before, after)) in codes
        .iter()
        .zip([("so ", ""), ("\n\n", "\n\n"), ("$", "$")])
    {
        text += before;
        let whole = format!("{text}{}{after}", code.code);
        let caret = whole.len() - after.len();
        let it = expand(&codes, &whole, caret, language, Blocks::default).unwrap();
        text += &Snippet::parse(&it.source).text;
        text += after;
    }
    text
}

const NOTEBOOK: &str = "#let note-block(word, ..parts) = block[#word #parts.pos().join()]
#let definition = note-block.with(\"Definition\")
#let theorem = note-block.with(\"Theorem\")
#let example(body) = body
#let question = block.with(width: 100%)
";

#[test]
fn short_codes_compile_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.typ");
    for start in ["", NOTEBOOK] {
        let text = document(&main, start, &own_examples("typst"), "typst");
        fs::write(&main, &text).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(
            output.pdf.is_some() && output.problems.is_empty(),
            "{:?}\n{text}",
            output.problems
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn short_codes_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    let own = "\\newtheorem{definition}{Definition}\n\\newenvironment{todo}[1][]{#1}{}\n";
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        // Without any package, and with blocks of its own.
        let examples = own_examples("latex");
        let amsthm = "\\usepackage{amsthm}\n";
        for (preamble, examples) in [("", ""), (own, ""), (amsthm, &*examples)] {
            let folder = tempfile::tempdir().unwrap();
            let main = folder.path().join("main.tex");
            let start = format!("\\documentclass{{article}}\n{preamble}\\begin{{document}}\n");
            let text = document(
                &main,
                &start,
                &format!("\n{examples}\n\\end{{document}}\n"),
                "latex",
            );
            fs::write(&main, &text).unwrap();
            let builder = Builder::new(folder.path(), &main).unwrap();
            let output = builder.build(&engine, &Cancel::default());
            let output = output.unwrap().unwrap();
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{text}"
            );
        }
    }
}
