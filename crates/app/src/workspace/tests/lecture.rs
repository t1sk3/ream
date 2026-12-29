//! The lecture of the guide docs/how-to/taking-notes.md, key by key. Change
//! the guide together with these tests.

use std::time::Instant;

use super::{
    notes::{active, compiles, draw, notebook},
    *,
};
use crate::dates;

const GUIDE: &str = include_str!("../../../../../docs/how-to/taking-notes.md");

const LANGUAGES: [(&str, &str); 2] = [("Typst", "typ"), ("LaTeX", "tex")];

/// Something that is not one colour, so that its file has a real size.
fn screenshot(width: u32, height: u32) -> image::RgbaImage {
    image::RgbaImage::from_fn(width, height, |x, y| {
        let is_text = (y / 9) % 3 == 0 && (x * 7919 + (y / 27) * 104_729) % 13 < 5;
        let shade = (x * 255 / width) as u8;
        let noise = (x.wrapping_mul(y) % 7) as u8;
        if is_text {
            image::Rgba([noise * 9, 20, 30, 255])
        } else {
            image::Rgba([shade, 200 + noise, 230, 255])
        }
    })
}

fn copy(picture: &image::RgbaImage, format: gpui_kit::ImageFormat, cx: &mut TestAppContext) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let as_format = match format {
        gpui_kit::ImageFormat::Bmp => image::ImageFormat::Bmp,
        _ => image::ImageFormat::Png,
    };
    picture.write_to(&mut bytes, as_format).unwrap();
    let picture = gpui_kit::Image::from_bytes(format, bytes.into_inner());
    cx.update(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&picture)));
}

fn chord(fixture: &Fixture, second: &str, cx: &mut TestAppContext) {
    fixture.press(key!("k"), cx);
    fixture.press(second, cx);
}

/// Out of a block, to a new line below it.
fn leave_block(fixture: &Fixture, cx: &mut TestAppContext) {
    fixture.press("down", cx);
    fixture.press(key!("enter"), cx);
}

/// Types the lecture of the guide. Returns the name of the note.
fn take_notes(fixture: &Fixture, language: &str, ending: &str, cx: &mut TestAppContext) -> String {
    let is_typst = language == "Typst";
    // Each key on its own, as from a keyboard.
    let write = |text: &str, cx: &mut TestAppContext| {
        for letter in text.chars() {
            fixture.type_text(letter.encode_utf8(&mut [0; 4]), cx);
        }
    };
    fixture.open(
        &format!("linear-algebra/2026-09-14-linear-maps.{ending}"),
        cx,
    );
    chord(fixture, "n", cx);
    draw(fixture, cx);
    write("Eigenvalues", cx);
    fixture.press("enter", cx);
    draw(fixture, cx);

    // A list.
    if is_typst {
        write("- directions that a matrix keeps", cx);
    } else {
        write("\\begin{itemize}", cx);
        fixture.press("enter", cx);
        write("directions that a matrix keeps", cx);
    }
    fixture.press("enter", cx);
    write("needed: determinants", cx);
    fixture.press("enter", cx);
    fixture.press("enter", cx);

    // A definition.
    chord(fixture, "d", cx);
    write("Eigenvalue", cx);
    fixture.press("tab", cx);
    if is_typst {
        write("A number $lambda$ with $A v = lambda v$ and $v != 0$.", cx);
    } else {
        write(
            "A number $\\lambda$ with $A v = \\lambda v$ and $v \\neq 0$.",
            cx,
        );
    }
    leave_block(fixture, cx);

    // A formula with short codes.
    let [start, sign, end] = if is_typst {
        ["$ lambda = ", " plus.minus ", " $"]
    } else {
        ["\\[ \\lambda = ", " \\pm ", " \\]"]
    };
    write(start, cx);
    write("ff", cx);
    fixture.press("tab", cx);
    write("t", cx);
    write(sign, cx);
    write("sq", cx);
    fixture.press("tab", cx);
    write("tsr", cx);
    fixture.press("tab", cx);
    write(" - 4 d", cx);
    fixture.press("tab", cx);
    fixture.press("tab", cx);
    write("2", cx);
    fixture.press("tab", cx);
    write(end, cx);
    fixture.press("enter", cx);

    // Something to come back to.
    chord(fixture, "q", cx);
    write("Can a matrix have no eigenvalue?", cx);
    leave_block(fixture, cx);
    chord(fixture, "t", cx);
    write("Proof of 3.2, page 214", cx);
    leave_block(fixture, cx);

    // A slide.
    copy(&screenshot(320, 180), gpui_kit::ImageFormat::Png, cx);
    fixture.press(key!("v"), cx);
    fixture.finish_build(cx);
    fixture.press("enter", cx);
    chord(fixture, "s", cx);
    write("Eigenvalues are the zeros of a polynomial.", cx);
    fixture.press(key!("s"), cx);
    let today = dates::sortable(dates::today());
    let note = format!("linear-algebra/{today}-eigenvalues.{ending}");
    assert_eq!(fixture.disk(&note), active(fixture, cx).1);
    note
}

const TYPST: &str = r#"- directions that a matrix keeps
- needed: determinants
#definition[Eigenvalue][
  A number $lambda$ with $A v = lambda v$ and $v != 0$.
]
$ lambda = frac(t plus.minus sqrt(t^2 - 4 d), 2) $
#question[
  Can a matrix have no eigenvalue?
]
#todo[
  Proof of 3.2, page 214
]
#image("picture.png")
#summary[
  Eigenvalues are the zeros of a polynomial.
]"#;

const LATEX: &str = r"\begin{itemize}
  \item directions that a matrix keeps
  \item needed: determinants
\end{itemize}
\begin{definition}[Eigenvalue]
  A number $\lambda$ with $A v = \lambda v$ and $v \neq 0$.
\end{definition}
\[ \lambda = \frac{t \pm \sqrt{t^2 - 4 d}}{2} \]
\begin{question}
  Can a matrix have no eigenvalue?
\end{question}
\begin{todo}
  Proof of 3.2, page 214
\end{todo}
\includegraphics[width=\linewidth]{picture.png}
\begin{summary}
  Eigenvalues are the zeros of a polynomial.
\end{summary}";

#[gpui_kit::test]
fn the_lecture_of_the_guide(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    for ((language, ending), wanted) in LANGUAGES.into_iter().zip([TYPST, LATEX]) {
        let fixture = notebook(language, cx);
        let note = take_notes(&fixture, language, ending, cx);
        let text = fixture.disk(&note);
        let (body, wanted) = (text.trim_end(), format!("\n\n{wanted}"));
        assert!(body.ends_with(&wanted), "{body}");
        // The guide has the result before the summary is written.
        let end = wanted.rfind("picture.png").unwrap();
        let shown = wanted[..end].trim_start();
        assert!(GUIDE.replace("\r\n", "\n").contains(shown), "{shown}");
        // Paths start at the note in Typst, and at the main file in LaTeX.
        let picture = match language {
            "Typst" => "linear-algebra/picture.png",
            _ => "picture.png",
        };
        assert!(fixture.folder.path().join(picture).is_file());
        if language == "Typst" {
            compiles(fixture.folder.path());
        }
    }
}

/// On Windows, the clipboard has a bitmap. Only the PNG stays.
#[gpui_kit::test]
fn slides_go_into_the_folder_for_pictures(cx: &mut TestAppContext) {
    for (language, ending) in LANGUAGES {
        let fixture = notebook(language, cx);
        let figures = fixture.folder.path().join("figures");
        fs::create_dir(&figures).unwrap();
        fixture.open(&format!("mechanics/2026-09-08-motion.{ending}"), cx);
        for width in [320, 321, 320] {
            let picture = screenshot(width, 180);
            copy(&picture, gpui_kit::ImageFormat::Bmp, cx);
            fixture.press(key!("v"), cx);
            fixture.finish_build(cx);
        }
        let mut names: Vec<_> = fs::read_dir(&figures)
            .unwrap()
            .map(|it| it.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["picture-2.png", "picture.png"]);
        let text = active(&fixture, cx).1;
        let code = match language {
            "Typst" => "#image(\"../figures/picture-2.png\")",
            _ => "\\includegraphics[width=\\linewidth]{figures/picture-2.png}",
        };
        assert!(text.contains(code), "{text}");
        assert_eq!(text.matches("figures/picture.png").count(), 2);
        if language == "Typst" {
            fixture.press(key!("s"), cx);
            compiles(fixture.folder.path());
        }
    }
}

/// The preview of the open note, once it is built with the LaTeX of this
/// computer.
fn built(fixture: &Fixture, cx: &mut TestAppContext) -> Entity<crate::preview::Preview> {
    fixture.finish_build(cx);
    let preview = fixture.update(cx, |this, _, cx| this.active_preview(cx).unwrap());
    preview.read_with(cx, |it, _| {
        assert!(it.page_count() > 0, "{}", it.status);
    });
    preview
}

#[gpui_kit::test]
#[ignore = "needs latexmk"]
fn the_lecture_of_the_guide_builds_in_latex(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = notebook("LaTeX", cx);
    // As in a new notebook, whose preview shows only the open note.
    fixture.update(cx, |this, _, cx| this.toggle_one_note(cx));
    let note = take_notes(&fixture, "LaTeX", "tex", cx);
    let preview = built(&fixture, cx);
    preview.read_with(cx, |it, _| {
        assert!(it.whole_pdf().is_none());
        assert!(it.only().is_some_and(|it| it.ends_with(&note)));
        assert!(it.status.ends_with("Only this note"), "{}", it.status);
    });
    // Exporting builds the whole.
    let target = fixture.folder.path().join("out.pdf");
    fixture.press(key!("e"), cx);
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    fixture.finish_build(cx);
    let pdf = std::sync::Arc::new(fs::read(target).unwrap());
    let pdf = ream_typeset::pdf::Document::open(pdf).unwrap();
    let pages = 0..pdf.page_sizes().len();
    let text = pages.filter_map(|it| pdf.text(it)).collect::<String>();
    for note in ["Rank and nullity", "Eigenvalues are the zeros", "Velocity"] {
        assert!(text.contains(note), "{text}");
    }
}

/// From the key to the code in the note.
#[gpui_kit::test]
#[ignore = "measures the time, with --nocapture"]
fn screenshots_are_pasted_quickly(cx: &mut TestAppContext) {
    use gpui_kit::ImageFormat::{Bmp, Png};
    cx.executor().allow_parking();
    for (language, ending) in LANGUAGES {
        let fixture = notebook(language, cx);
        let note = format!("mechanics/2026-09-08-motion.{ending}");
        fixture.open(&note, cx);
        for (size, (width, height)) in [("full HD", (1920, 1080)), ("4K", (3840, 2160))] {
            let picture = screenshot(width, height);
            for format in [Png, Bmp] {
                copy(&picture, format, cx);
                let start = Instant::now();
                cx.update_window(fixture.window, |_, window, cx| window.press(key!("v"), cx))
                    .unwrap();
                let blocked = start.elapsed();
                cx.run_until_parked();
                let pasted = start.elapsed();
                assert!(active(&fixture, cx).1.contains("picture"));
                println!("{language}, {size}, {format:?}: window {blocked:?}, pasted {pasted:?}");
            }
        }
        if language == "Typst" {
            let main = fixture.folder.path().join("main.typ");
            fixture.press(key!("s"), cx);
            let mut compiler =
                ream_typeset::typst::Compiler::new(fixture.folder.path(), &main).unwrap();
            for round in ["first", "next"] {
                let start = Instant::now();
                assert!(compiler.compile(&[]).problems.is_empty());
                println!("Typst, {round} pages: {:?}", start.elapsed());
            }
        } else {
            let start = Instant::now();
            fixture.press(key!("s"), cx);
            built(&fixture, cx);
            println!("LaTeX, all four pictures: {:?}", start.elapsed());
        }
        let folder = fs::read_dir(fixture.folder.path()).unwrap();
        let course = fs::read_dir(fixture.folder.path().join("mechanics")).unwrap();
        let mut names = folder.chain(course).map(|it| it.unwrap().file_name());
        assert!(!names.any(|it| it.to_string_lossy().ends_with(".bmp")));
    }
}
