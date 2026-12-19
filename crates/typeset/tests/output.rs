use std::path::Path;

use rustex_typeset::{
    pdf::{PageImage, render_pages},
    typst::Compiler,
};

fn fixtures() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}

fn ink(page: &PageImage) -> f64 {
    let dark = page.rgba.chunks(4).filter(|pixel| pixel[0] < 200).count();
    dark as f64 / f64::from(page.width * page.height)
}

#[test]
fn renders_a_latex_pdf() {
    let pdf = std::fs::read(fixtures().join("sample.pdf")).unwrap();
    let pages = render_pages(pdf, 1.0).unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!((pages[0].width, pages[0].height), (612, 792));
    assert!(ink(&pages[0]) > 0.01);
}

#[test]
fn unreadable_pdfs_are_errors() {
    assert!(render_pages(b"not a pdf".to_vec(), 1.0).is_err());
}

#[test]
fn typst_compiles_and_renders() {
    let main = fixtures().join("sample.typ");
    let text = std::fs::read_to_string(&main).unwrap();
    let output = Compiler::new(fixtures(), &main).unwrap().compile(&text);
    assert_eq!(output.problems, []);
    let pages = render_pages(output.pdf.unwrap(), 1.0).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(ink(&pages[0]) > 0.01);
}

#[test]
fn typst_errors_point_at_the_source() {
    let main = fixtures().join("sample.typ");
    let mut compiler = Compiler::new(fixtures(), &main).unwrap();
    let text = "é\n#missing";
    let output = compiler.compile(text);
    assert!(output.pdf.is_none());
    let place = output.problems[0].place.clone().unwrap();
    assert_eq!(
        (place.file.as_path(), place.line),
        (Path::new("sample.typ"), 2)
    );
    assert_eq!(&text[place.range.unwrap()], "missing");

    let output = compiler.compile("fixed");
    assert!(output.pdf.is_some() && output.problems.is_empty());
}

#[test]
fn typst_cannot_read_outside_the_project() {
    let main = fixtures().join("sample.typ");
    let mut compiler = Compiler::new(fixtures(), &main).unwrap();
    let output = compiler.compile("#read(\"../output.rs\")");
    assert!(output.pdf.is_none());
}
