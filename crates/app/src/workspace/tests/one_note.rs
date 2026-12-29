//! Building only the open note. A stand-in for LaTeX makes a page for each
//! note that the main file brings in.

use super::*;

const MAIN: &str = "\\documentclass{report}\n\\begin{document}\n\\input{one}\n\\input{two}\n\
    \\input{three}\n\\end{document}\n";

fn program_for_pages() -> tempfile::TempDir {
    const SOURCE: &str = r#"
        use std::{env, fs, path::Path};
        fn main() {
            let options: Vec<_> = env::args().collect();
            let folder = options.iter().find_map(|it| it.strip_prefix("-outdir=")).unwrap();
            let main = fs::read_to_string(options.last().unwrap()).unwrap();
            let count = main.lines().filter(|it| it.contains("\\input{") && !it.contains("report")).count();
            let mut log = String::new();
            for note in 0..count {
                log += &format!("ream-note:{note}:page=1\n");
            }
            let broken = ["one", "two", "three"].iter().any(|it| {
                main.contains(&format!("\\input{{{it}}}"))
                    && fs::read_to_string(format!("{it}.tex")).unwrap().contains("wrong")
            });
            if broken {
                log += "./three.tex:1: Undefined control sequence.\n";
            }
            let folder = Path::new(folder);
            fs::write(folder.join("main.log"), log).unwrap();
            fs::write(folder.join("main.aux"), "\\relax\n").unwrap();
            if broken {
                std::process::exit(1);
            }
            let pages: String = (0..count).map(|it| format!("{} 0 R ", it + 3)).collect();
            let mut parts = vec![
                "<</Type/Catalog/Pages 2 0 R>>".to_string(),
                format!("<</Type/Pages/Count {count}/Kids[{pages}]>>"),
            ];
            for _ in 0..count {
                parts.push("<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>".into());
            }
            let mut pdf = String::from("%PDF-1.4\n");
            let mut places = Vec::new();
            for (index, part) in parts.iter().enumerate() {
                places.push(pdf.len());
                pdf += &format!("{} 0 obj\n{part}\nendobj\n", index + 1);
            }
            let start = pdf.len();
            pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
            for place in places {
                pdf += &format!("{place:010} 00000 n \n");
            }
            pdf += &format!(
                "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
                parts.len() + 1
            );
            fs::write(folder.join("main.pdf"), pdf).unwrap();
        }
    "#;
    super::waiting::compiled("latexmk", SOURCE)
}

struct Notebook {
    fixture: Fixture,
    _programs: tempfile::TempDir,
}

impl Notebook {
    fn new(cx: &mut TestAppContext) -> Self {
        let files = [
            ("main.tex", MAIN),
            ("one.tex", "One\n"),
            ("two.tex", "Two\n"),
            ("three.tex", "Three\n"),
        ];
        let programs = program_for_pages();
        let fixture = Fixture::new(&files, cx);
        let tools = cx.update(|cx| crate::tools::Tools::shared(cx));
        tools.update(cx, |it, cx| {
            it.use_latex_folder(programs.path().to_str().unwrap(), cx);
        });
        Self {
            fixture,
            _programs: programs,
        }
    }

    fn open(&self, name: &str, cx: &mut TestAppContext) {
        self.fixture.open(name, cx);
        self.fixture.finish_build(cx);
    }

    fn toggle(&self, cx: &mut TestAppContext) {
        self.fixture
            .update(cx, |this, _, cx| this.toggle_one_note(cx));
        self.fixture.finish_build(cx);
    }

    /// The number of pages, the note if it is alone, and the status.
    fn shown(&self, cx: &mut TestAppContext) -> (usize, Option<String>, String) {
        self.fixture.update(cx, |this, _, cx| {
            let preview = this.active_preview(cx).unwrap();
            let preview = preview.read(cx);
            let note = preview.only().and_then(|it| it.file_name());
            let note = note.map(|it| it.to_string_lossy().into_owned());
            (preview.page_count(), note, preview.status.to_string())
        })
    }

    fn pages(&self, cx: &mut TestAppContext) -> (usize, Option<String>) {
        let (pages, note, _) = self.shown(cx);
        (pages, note)
    }
}

#[gpui_kit::test]
fn only_the_open_note_is_built_where_the_user_wants_it(cx: &mut TestAppContext) {
    let notebook = Notebook::new(cx);
    notebook.open("one.tex", cx);
    let (pages, note, status) = notebook.shown(cx);
    assert_eq!((pages, note), (3, None));
    assert!(!status.contains("document"), "{status}");

    notebook.toggle(cx);
    let (pages, note, status) = notebook.shown(cx);
    assert_eq!((pages, note.as_deref()), (1, Some("one.tex")));
    assert!(status.ends_with("Only this note"), "{status}");

    // It follows the tabs, and the main file shows the whole.
    notebook.open("two.tex", cx);
    assert_eq!(notebook.pages(cx), (1, Some("two.tex".into())));
    notebook.open("main.tex", cx);
    assert_eq!(notebook.pages(cx), (3, None));
    notebook.open("two.tex", cx);
    assert_eq!(notebook.pages(cx), (1, Some("two.tex".into())));

    notebook.toggle(cx);
    assert_eq!(notebook.pages(cx), (3, None));
}

#[gpui_kit::test]
fn new_latex_notebooks_build_only_the_open_note(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[], cx);
    for (title, is_on) in [
        ("Notebook in LaTeX", true),
        ("Notebook in Typst", false),
        ("Thesis in LaTeX", false),
    ] {
        let mut templates = crate::templates::TEMPLATES.iter();
        let template = templates.find(|it| it.title == title).unwrap();
        let folder = fixture.folder.path().join(title);
        fixture.update(cx, |this, window, cx| {
            let start = new_project::Start::Own(template);
            this.create_project(start, folder.clone(), window, cx);
        });
        fixture.finish_build(cx);
        fixture.workspace.read_with(cx, |this, cx| {
            assert_eq!(this.folder, Some(folder.canonicalize().unwrap()));
            assert_eq!(this.builds_one_note(cx), is_on, "{title}");
        });
    }
}

/// Its preview follows each key, and shows the whole.
#[gpui_kit::test]
fn a_part_in_typst_is_not_built_again_when_it_comes_to_the_front(cx: &mut TestAppContext) {
    let files = [("main.typ", "#include \"part.typ\""), ("part.typ", "Part")];
    let fixture = Fixture::new(&files, cx);
    fixture.update(cx, |this, _, cx| this.toggle_one_note(cx));
    for name in ["main.typ", "part.typ", "main.typ"] {
        fixture.open(name, cx);
        fixture.finish_build(cx);
    }
    let preview = fixture.update(cx, |this, _, cx| {
        let preview = this.active_preview(cx).unwrap();
        // A build would write its own status.
        preview.update(cx, |it, _| it.status = "Untouched".into());
        preview
    });
    fixture.open("part.typ", cx);
    fixture.finish_build(cx);
    fixture.update(cx, |this, _, cx| {
        assert_eq!(this.active_preview(cx), Some(preview.clone()));
        assert_eq!(preview.read(cx).status.as_ref(), "Untouched");
    });
}

#[gpui_kit::test]
fn what_leaves_the_preview_is_the_whole_document(cx: &mut TestAppContext) {
    let notebook = Notebook::new(cx);
    let fixture = &notebook.fixture;
    notebook.toggle(cx);
    notebook.open("one.tex", cx);
    assert_eq!(notebook.pages(cx), (1, Some("one.tex".into())));
    let pages_of = |pdf: Vec<u8>| {
        let pdf = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
        pdf.page_sizes().len()
    };

    let target = fixture.folder.path().join("out.pdf");
    fixture.press(key!("e"), cx);
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    fixture.finish_build(cx);
    assert_eq!(pages_of(fs::read(&target).unwrap()), 3);

    // The next build is of the note again.
    fixture.press(key!("s"), cx);
    fixture.update(cx, |this, window, cx| this.build_now(window, cx));
    fixture.finish_build(cx);
    assert_eq!(notebook.pages(cx), (1, Some("one.tex".into())));
    fixture.update(cx, |this, _, cx| {
        let preview = this.active_preview(cx).unwrap();
        assert!(preview.read(cx).whole_pdf().is_none());
    });

    // What needs the whole, such as printing and presenting, waits for it.
    let got = std::rc::Rc::new(std::cell::Cell::new(0));
    fixture.update(cx, |this, window, cx| {
        let preview = this.active_preview(cx).unwrap();
        let got = got.clone();
        this.with_whole(&preview, window, cx, move |_, pdf, _, _| {
            got.set(pages_of(pdf.to_vec()));
        });
    });
    fixture.finish_build(cx);
    assert_eq!(got.get(), 3);

    // With a mistake in another note, there is no whole, and nothing is
    // written.
    fs::remove_file(&target).unwrap();
    fs::write(fixture.folder.path().join("three.tex"), "\\wrong\n").unwrap();
    fixture.press(key!("e"), cx);
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    fixture.finish_build(cx);
    assert!(!target.exists());
    fixture.workspace.read_with(cx, |this, _| {
        assert!(
            this.status.contains("could not be built"),
            "{}",
            this.status
        );
    });
}
