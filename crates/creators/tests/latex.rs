//! Every created table compiles: Typst with the built-in compiler, always;
//! LaTeX with an installed LaTeX, like the other LaTeX tests:
//! `cargo test --workspace --test latex -- --ignored`.

use std::{env, fs};

use ream_creators::{
    Language, imports,
    table::{Align, Table},
    write,
};
use ream_typeset::{
    latex::{Builder, Cancel, Engine},
    typst::Compiler,
};

const SIGNS: &str = "50% & $5 #1 *a* _b_ {c} ~d ^e \\f [g] <h> @i =j -k +l /m 'n' \"o\"";

fn tables() -> Vec<Table> {
    let mut full = Table::new(3, 3);
    full.rows = vec![
        vec!["Method".into(), "Score".into(), "Notes".into()],
        vec!["Ours".into(), "0.93".into(), SIGNS.into()],
        vec!["Theirs".into()],
    ];
    full.align = vec![Align::Left, Align::Right, Align::Center];
    full.caption = format!("Results with {SIGNS}");
    full.label = "tab:results".into();
    let mut plain = Table::new(2, 2);
    plain.header_rows = 0;
    let mut headers = Table::new(4, 2);
    headers.header_rows = 2;
    headers.caption = "Two header rows".into();
    vec![full, plain, headers]
}

#[test]
fn tables_compile_in_typst() {
    for table in tables() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("tables")).unwrap();
        let written = write(&table, Language::Typst, "../packages.typ").unwrap();
        fs::write(root.join("tables/table.typ"), &written.text).unwrap();
        let main = root.join("main.typ");
        let reference = if table.label.is_empty() {
            ""
        } else {
            "See @tab:results.\n"
        };
        fs::write(&main, format!("{reference}#include \"tables/table.typ\"\n")).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(
            output.pdf.is_some(),
            "{:?}\n{}",
            output.problems,
            written.text
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn tables_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for table in tables() {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("tables")).unwrap();
            let written = write(&table, Language::Latex, "").unwrap();
            fs::write(folder.path().join("tables/table.tex"), &written.text).unwrap();
            let main = "\\documentclass{article}\n\\begin{document}\nSee \\ref{tab:results}.\n\
                        \\input{tables/table}\n\\end{document}\n";
            let plan = imports::latex::plan(main, &written.code.needs, &|_| None);
            let main_text = imports::latex::apply(main, &plan);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = Builder::new(folder.path(), &main)
                .unwrap()
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{main_text}\n{}",
                written.text
            );
        }
    }
}
