//! How long a thesis of about 150 pages takes. Only when asked for:
//!
//!   python3 scripts/big-thesis.py target/big-thesis
//!   cargo test --release -p rustex-typeset --test big -- --ignored --nocapture

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use rustex_typeset::{pdf::Document, typst::Compiler};

fn thesis() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/big-thesis/typst")
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
#[ignore = "needs scripts/big-thesis.py and a release build"]
fn a_thesis_follows_typing() {
    let root = thesis();
    let main = root.join("main.typ");
    let chapter = root.join("chapters/chapter06.typ");
    let text = std::fs::read_to_string(&chapter).expect("run scripts/big-thesis.py first");
    let mut compiler = Compiler::new(&root, &main).unwrap();

    let start = Instant::now();
    let output = compiler.compile(&[]);
    let first = start.elapsed();
    let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let pdf = Arc::new(output.pdf.unwrap());

    let start = Instant::now();
    let document = Document::open(pdf.clone()).unwrap();
    let pages = document.page_sizes().len();
    let opened = start.elapsed();
    let mut drawn = Vec::new();
    for page in [0, pages / 2, pages - 1] {
        let start = Instant::now();
        document.render(page, 2.0).unwrap();
        drawn.push(start.elapsed());
    }

    // A word typed in the middle of a chapter, one keystroke at a time.
    let middle = text[..text.len() / 2].rfind(' ').unwrap();
    let mut typed = Vec::new();
    for count in 0.."results".len() {
        let mut changed = text.clone();
        changed.insert_str(middle, &format!(" {}", &"results"[..=count]));
        let start = Instant::now();
        let output = compiler.compile(&[(chapter.clone(), changed)]);
        typed.push(start.elapsed());
        assert!(output.pdf.is_some());
    }

    println!(
        "{pages} pages, {} KB of PDF\nfirst build {first:.0?}\nafter a keystroke {:.0?} (median of {}), slowest {:.0?}\nopening the PDF {opened:.0?}\ndrawing a page at 200%: {:.0?}",
        pdf.len() / 1024,
        median(typed.clone()),
        typed.len(),
        typed.iter().max().unwrap(),
        drawn,
    );
}
