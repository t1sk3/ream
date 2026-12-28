use std::path::Path;

use ream_typeset::{
    Spot, Target,
    pdf::{PageImage, render_pages},
    typst::Compiler,
};

fn fixtures() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}

fn compile(text: &str) -> ream_typeset::Output {
    let main = fixtures().join("sample.typ");
    let mut compiler = Compiler::new(fixtures(), &main).unwrap();
    compiler.compile(&[(main, text.to_string())])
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
fn the_text_of_a_page_can_be_read() {
    let pdf = std::fs::read(fixtures().join("sample.pdf")).unwrap();
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    let text = document.text(0).unwrap();
    assert!(text.starts_with("Sample paper\n"), "{text}");
    assert!(
        text.contains("Ligatures fi ffl, accents é ü ø ł, dashes – —, and Small Caps."),
        "{text}"
    );
    assert!(text.contains("One 1.0 2.5\nTwo 3.1 4.2"), "{text}");
    assert!(document.text(1).is_none());

    let output = compile("= A heading\n\nSome words in a row, and a second paragraph.\n\nThe end.");
    let document =
        ream_typeset::pdf::Document::open(std::sync::Arc::new(output.pdf.unwrap())).unwrap();
    let text = document.text(0).unwrap();
    assert_eq!(
        text,
        "A heading\nSome words in a row, and a second paragraph.\nThe end."
    );
}

#[test]
fn words_have_places_on_the_page() {
    let pdf = std::fs::read(fixtures().join("sample.pdf")).unwrap();
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    let words = document.words(0);
    let texts: Vec<_> = words.iter().map(|it| it.plain.text.as_str()).collect();
    let all = texts.join(" ");
    assert!(all.starts_with("sample paper "), "{all}");
    assert!(
        all.contains("ligatures fi ffl accents e u o l dashes and small caps"),
        "{all}"
    );
    let source =
        "Ligatures fi ffl, accents \\'e \\\"u \\o{} \\l, dashes -- ---, and \\textsc{Small Caps}.";
    let index = texts.iter().position(|it| *it == "dashes").unwrap();
    let part = words[index].parts[0];
    let spot = |x: f64, y: f64| Spot {
        page: 0,
        x: x as f32,
        y: y as f32,
    };
    let middle = (part.left + part.right) / 2.;
    let clicked = document.word_at(spot(middle, part.baseline - 2.)).unwrap();
    assert_eq!(clicked.find_in(source, 1), source.find("dashes"));
    // Not in the margin, nor on a page that is not there.
    assert_eq!(document.word_at(spot(5., part.baseline)), None);
    assert!(document.words(1).is_empty());
}

#[test]
fn unreadable_pdfs_are_errors() {
    assert!(render_pages(b"not a pdf".to_vec(), 1.0).is_err());
}

#[test]
fn typst_compiles_and_renders() {
    let main = fixtures().join("sample.typ");
    let output = Compiler::new(fixtures(), &main).unwrap().compile(&[]);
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
    let output = compiler.compile(&[(main.clone(), text.into())]);
    assert!(output.pdf.is_none());
    let place = output.problems[0].place.clone().unwrap();
    assert_eq!(
        (place.file.as_path(), place.line),
        (Path::new("sample.typ"), 2)
    );
    assert_eq!(&text[place.range.unwrap()], "missing");

    let output = compiler.compile(&[(main, "fixed".into())]);
    assert!(output.pdf.is_some() && output.problems.is_empty());
}

#[test]
fn typst_cannot_read_outside_the_project() {
    let output = compile("#read(\"../output.rs\")");
    assert!(output.pdf.is_none());
}

#[test]
fn typst_uses_unsaved_text_of_included_files() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.typ");
    let part = folder.path().join("part.typ");
    std::fs::write(&main, "#include \"part.typ\"").unwrap();
    std::fs::write(&part, "fine").unwrap();
    let mut compiler = Compiler::new(folder.path(), &main).unwrap();
    assert!(compiler.compile(&[]).pdf.is_some());
    let output = compiler.compile(&[(part, "\n#broken".into())]);
    let place = output.problems[0].place.clone().unwrap();
    assert_eq!(
        (place.file.as_path(), place.line),
        (Path::new("part.typ"), 2)
    );
}

#[test]
fn typst_jumps_between_source_and_pages() {
    let main = fixtures().join("sample.typ");
    let text = "#let unused = 1\nFirst\n#pagebreak()\nSecond https://typst.app";
    let mut compiler = Compiler::new(fixtures(), &main).unwrap();
    compiler.compile(&[(main.clone(), text.into())]);
    let second = text.find("Second").unwrap();
    let spot = compiler.spot_of(&main, second + 2).unwrap();
    assert_eq!(spot.page, 1);
    // Just above the baseline, inside the first letter.
    let inside = Spot {
        x: spot.x + 1.0,
        y: spot.y - 2.0,
        ..spot
    };
    let Some(Target::Source(place)) = compiler.target_at(inside) else {
        panic!("no source");
    };
    assert_eq!((place.line, place.range), (4, Some(second..second)));
    // Code that shows nothing leads to the nearest text.
    assert_eq!(compiler.spot_of(&main, 3).unwrap().page, 0);
}

#[test]
#[ignore = "downloads a package into the cache folder of Typst"]
fn typst_packages_are_downloaded() {
    let output = compile("#import \"@preview/cetz:0.3.4\"\n#cetz.canvas(cetz.draw.circle((0, 0)))");
    assert_eq!(output.problems, []);
    // The error is inside the package, but the project caused it.
    let output = compile("#import \"@preview/cetz:0.3.4\"\n#cetz.vector.len(true)");
    assert_eq!(
        output.problems[0].hints,
        ["This comes from @preview/cetz:0.3.4"]
    );
    let place = output.problems[0].place.clone().unwrap();
    assert_eq!(
        (place.file.as_path(), place.line),
        (Path::new("sample.typ"), 2)
    );
    let output = compile("#import \"@preview/cetz:99.0.0\"");
    assert_eq!(output.problems[0].place.clone().unwrap().line, 1);
}

fn paragraphs(pdf: Vec<u8>, page: usize) -> Vec<String> {
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    let paragraphs = document.paragraphs(page).unwrap();
    let text = paragraphs.into_iter().map(|it| {
        if it.is_formula {
            format!("Formula: {}", it.text)
        } else {
            it.text
        }
    });
    text.collect()
}

#[test]
fn text_is_read_in_paragraphs_with_whole_words() {
    let text = r#"#set page(width: 7cm, height: auto)
#set text(lang: "en", hyphenate: true)
#set par(justify: true)
= The office
Internationalization of characteristically incomprehensible representations necessitates hyphenation, efficiently.

A naïve café, where $a^2 + b_i = c$ is in the text.
$ x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a) $
The end.
- First
- Second
#pagebreak()
#rect()"#;
    let pdf = compile(text).pdf.unwrap();
    let read = paragraphs(pdf.clone(), 0);
    assert_eq!(
        read,
        [
            "The office",
            "Internationalization of characteristically incomprehensible representations \
             necessitates hyphenation, efficiently.",
            "A naïve café, where a^2 + b_i = c is in the text.",
            "Formula: x = −b ± √ b^2 − 4ac 2a",
            "The end.",
            "• First",
            "• Second",
        ]
    );
    assert_eq!(paragraphs(pdf, 1), [""; 0]);
}

#[test]
fn a_latex_pdf_is_read_in_paragraphs() {
    let pdf = std::fs::read(fixtures().join("sample.pdf")).unwrap();
    let read = paragraphs(pdf, 0);
    let has = |text: &str| assert!(read.iter().any(|it| it == text), "{text}: {read:#?}");
    has("Sample paper");
    has("Ligatures fi ffl, accents é ü ø ł, dashes – —, and Small Caps.");
    has("One 1.0 2.5");
    has("1 A footnote with a link.");
    let formulas: Vec<_> = read
        .iter()
        .filter(|it| it.starts_with("Formula: "))
        .collect();
    // Two rows, however many pieces they are drawn in.
    assert_eq!(formulas.len(), 2, "{read:#?}");
}
