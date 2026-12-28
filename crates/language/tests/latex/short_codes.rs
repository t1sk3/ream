//! What short codes write compiles, as it is right after Tab.

use std::{env, fs, path::Path};

use ream_language::{
    Snippet,
    blocks::{Blocks, Origin},
    short_codes::{BUILT_IN, Kind, expand},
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
        let text = document(&main, start, "", "typst");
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
        for preamble in ["", own] {
            let folder = tempfile::tempdir().unwrap();
            let main = folder.path().join("main.tex");
            let start = format!("\\documentclass{{article}}\n{preamble}\\begin{{document}}\n");
            let text = document(&main, &start, "\n\\end{document}\n", "latex");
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
