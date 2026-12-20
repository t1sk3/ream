//! LaTeX cannot read SVG, but it can read what Typst makes of it.

use std::{fs, path::Path};

use anyhow::{Context as _, Result};

use crate::typst::Compiler;

/// A PDF file with the size of the picture, which stays sharp at any size.
pub fn to_pdf(file: &Path) -> Result<Vec<u8>> {
    let root = tempfile::tempdir()?;
    fs::copy(file, root.path().join("figure.svg"))?;
    let main = root.path().join("main.typ");
    let mut compiler = Compiler::new(root.path(), &main)?;
    let text = "#set page(width: auto, height: auto, margin: 0pt)\n#image(\"figure.svg\")";
    let output = compiler.compile(&[(main, text.to_string())]);
    output.pdf.with_context(|| {
        let problem = output.problems.first();
        problem.map_or("it has no picture".to_string(), |it| it.message.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_keep_their_size() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.svg");
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='96' height='48'>\
                   <rect width='50' height='20'/></svg>";
        fs::write(&file, svg).unwrap();
        let pdf = to_pdf(&file).unwrap();
        let document = crate::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
        let sizes = document.page_sizes();
        assert!((sizes[0].0 - 72.).abs() < 0.1 && (sizes[0].1 - 36.).abs() < 0.1);
        fs::write(&file, "no").unwrap();
        assert!(to_pdf(&file).is_err());
    }
}
