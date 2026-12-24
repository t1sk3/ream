//! The example documents of the how-to guides, in `docs/how-to/examples`,
//! build: Typst here, always; LaTeX in `latex.rs`, with an installed LaTeX.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ream_typeset::typst::Compiler;

/// Every main file of that language, in a folder of its own per guide.
pub fn examples(extension: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/how-to/examples");
    let mut found = Vec::new();
    for entry in fs::read_dir(&folder).unwrap() {
        let main = entry.unwrap().path().join("main").with_extension(extension);
        if main.exists() {
            found.push(main);
        }
    }
    found.sort();
    found
}

#[test]
fn typst_examples_build() {
    let examples = examples("typ");
    assert!(examples.len() >= 2, "{examples:?}");
    for main in examples {
        let root = main.parent().unwrap();
        let output = Compiler::new(root, &main).unwrap().compile(&[]);
        let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
        assert!(
            output.pdf.is_some() && errors.is_empty(),
            "{}: {errors:?}",
            main.display()
        );
    }
}
