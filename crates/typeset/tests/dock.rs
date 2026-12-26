//! Needs MacTeX or BasicTeX:
//! `cargo test -p ream-typeset --test dock -- --ignored`
//!
//! In a file of its own, as it changes the `PATH` of the whole program.

#![cfg(target_os = "macos")]

use std::{env, fs};

use ream_toolchain::on_path;
use ream_typeset::{
    latex::{Builder, Cancel, Engine},
    sandbox::{Strength, strength},
};

/// macOS gives a short `PATH` to apps opened from the Dock. The sandbox is
/// that of a shared project, which may read the least.
#[test]
#[ignore = "needs MacTeX or BasicTeX"]
fn builds_when_opened_from_the_dock() {
    // The only test here, so nothing else reads the environment.
    #[allow(unsafe_code)]
    unsafe {
        env::set_var("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    }
    assert_eq!(on_path("latexmk"), None);
    ream_toolchain::path::complete();
    let latexmk = on_path("latexmk").expect("latexmk is found");
    assert!(latexmk.starts_with("/Library/TeX/texbin"), "{latexmk:?}");
    assert_eq!(strength(false), Strength::Full);

    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    // Needs a package that kpsewhich has to find, and BibTeX.
    let text = "\\documentclass{article}\\usepackage{amsmath}\\begin{document}\
                \\(\\text{Hi}\\) \\cite{a}\\bibliographystyle{plain}\\bibliography{refs}\
                \\end{document}";
    fs::write(&main, text).unwrap();
    let source = "@book{a, author={A}, title={B}, year={2026}, publisher={C}}";
    fs::write(folder.path().join("refs.bib"), source).unwrap();
    let chosen = latexmk.parent().unwrap().to_path_buf();
    // Found by itself, and named in the settings.
    for engine in [Engine::Latexmk(None), Engine::Latexmk(Some(chosen))] {
        let builder = Builder::new(folder.path(), &main).unwrap();
        let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        assert!(output.pdf.is_some(), "{engine:?}: {:?}", output.console);
        assert!(output.bibliography.is_some_and(|it| it.contains("BibTeX")));
    }
}
