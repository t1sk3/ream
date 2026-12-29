//! New notes in notebooks, from the real templates.

use std::{fs, path::Path};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, component::WindowExt as _, test::TestWindowExt as _,
};
use ream_collab::Message;

use super::{Fixture, share};
use crate::{
    dates, key,
    settings::Settings,
    templates::TEMPLATES,
    workspace::{
        Workspace,
        new_note::{NoteForm, Target, Wanted},
    },
};

const DAY: dates::Date = (2026, 9, 21);

/// Opens a notebook in "Typst" or "LaTeX".
pub(super) fn notebook(language: &str, cx: &mut TestAppContext) -> Fixture {
    let fixture = Fixture::new(&[], cx);
    let title = format!("Notebook in {language}");
    let template = TEMPLATES.iter().find(|it| it.title == title).unwrap();
    template
        .create(fixture.folder.path(), "Ada", "en-gb")
        .unwrap();
    fixture.update(cx, |this, _, cx| this.scan_folder(cx));
    fixture
}

fn ask(fixture: &Fixture, cx: &mut TestAppContext) -> Entity<NoteForm> {
    let form = fixture.update(cx, |this, window, cx| {
        this.ask_for_new_note(None, window, cx)
    });
    draw(fixture, cx);
    form.expect("this is a notebook")
}

pub(super) fn draw(fixture: &Fixture, cx: &mut TestAppContext) {
    cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
}

fn course(title: &str, folder: Option<&str>) -> Target {
    Target::Course {
        title: title.into(),
        folder: folder.map(str::to_owned),
    }
}

/// Makes a note without the dialog. Returns the lines that are missing in the
/// main file.
fn make(
    fixture: &Fixture,
    main: &str,
    (target, new_course): (Target, &str),
    title: &str,
    cx: &mut TestAppContext,
) -> anyhow::Result<Option<String>> {
    let main = fixture.folder.path().canonicalize().unwrap().join(main);
    let wanted = Wanted {
        target,
        course: new_course.into(),
        title: title.into(),
        today: DAY,
    };
    fixture.update(cx, |this, window, cx| {
        let made = this.make_note(&main, &wanted, window, cx)?;
        let missing = made.missing.clone();
        this.show_new_note(made, &main, DAY, window, cx);
        Ok(missing)
    })
}

fn status(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    let status = |this: &Workspace, _: &_| this.status.to_string();
    fixture.workspace.read_with(cx, status)
}

pub(super) fn active(fixture: &Fixture, cx: &mut TestAppContext) -> (String, String, usize) {
    fixture.workspace.read_with(cx, |this, cx| {
        let document = this.active_document().unwrap().read(cx);
        let caret = document.editor.read(cx).caret(cx).0;
        (document.title().to_string(), document.text(cx), caret)
    })
}

pub(super) fn compiles(folder: &Path) {
    let main = folder.join("main.typ");
    let mut compiler = ream_typeset::typst::Compiler::new(folder, &main).unwrap();
    let output = compiler.compile(&[]);
    assert!(output.problems.is_empty(), "{:?}", output.problems);
}

#[gpui_kit::test]
fn a_title_and_enter_make_a_note(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    for (language, ending) in [("Typst", "typ"), ("LaTeX", "tex")] {
        let fixture = notebook(language, cx);
        fixture.open(&format!("mechanics/2026-09-08-motion.{ending}"), cx);
        let form = ask(&fixture, cx);
        let target = form.read_with(cx, |it, _| it.target.clone());
        assert_eq!(target, course("Mechanics", Some("mechanics")));
        fixture.type_text("Newton's Laws", cx);
        let today = dates::sortable(dates::today());
        fixture.press("enter", cx);
        draw(&fixture, cx);
        assert!(!fixture.update(cx, |_, window, cx| window.has_active_dialog(cx)));

        let name = format!("{today}-newtons-laws");
        let (title, text, caret) = active(&fixture, cx);
        assert_eq!(title, format!("{name}.{ending}"));
        assert_eq!(caret, text.len());
        let main = fixture.disk(&format!("main.{ending}"));
        let line = if language == "Typst" {
            format!("motion.typ\"\n#include \"mechanics/{name}.typ\"\n")
        } else {
            format!("motion}}\n\\input{{mechanics/{name}}}\n")
        };
        assert!(main.contains(&line), "{main}");
        let added = format!("Added {name}.{ending} to main.{ending}");
        let status = status(&fixture, cx);
        assert!(status.starts_with(&added), "{status}");
        // Ready to type, below the title.
        fixture.type_text("Force", cx);
        assert!(active(&fixture, cx).1.ends_with("\n\nForce"));
        // The preview is that of the whole notebook.
        fixture.workspace.read_with(cx, |this, cx| {
            let document = this.active_document().unwrap().read(cx);
            let shown = this.main_file_of(document, cx).unwrap();
            assert!(shown.ends_with(format!("main.{ending}")));
        });
    }
}

#[gpui_kit::test]
fn notes_are_like_those_of_the_template(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    let algebra = || (course("Linear Algebra", Some("linear-algebra")), "");
    let missing = make(&fixture, "main.typ", algebra(), "Bases & [more]", cx).unwrap();
    assert_eq!(missing, None);
    assert_eq!(
        fixture.disk("linear-algebra/2026-09-21-bases-more.typ"),
        "#import \"../notebook.typ\": *\n\n== Bases & \\[more\\]\n\n_21 September 2026_\n\n"
    );
    // Without a title, and twice.
    for name in ["2026-09-21", "2026-09-21-2"] {
        make(&fixture, "main.typ", algebra(), "", cx).unwrap();
        assert_eq!(
            fixture.disk(&format!("linear-algebra/{name}.typ")),
            "#import \"../notebook.typ\": *\n\n== 21 September 2026\n\n"
        );
    }
    assert!(fixture.disk("main.typ").contains(
        "maps.typ\"\n#include \"linear-algebra/2026-09-21-bases-more.typ\"\n\
         #include \"linear-algebra/2026-09-21.typ\"\n#include \"linear-algebra/2026-09-21-2.typ\"\n\n= Mech"
    ));

    let fixture = notebook("LaTeX", cx);
    make(&fixture, "main.tex", algebra(), "50% \"off\"", cx).unwrap();
    assert_eq!(
        fixture.disk("linear-algebra/2026-09-21-50-off.tex"),
        "\\section{50\\% ``off''}\n\n\\emph{21 September 2026}\n\n"
    );
}

/// What people may call a lecture.
const TITLES: [&str; 14] = [
    "",
    "1. März",
    "= x",
    "- x",
    "+ x",
    "/ x: y",
    "a // b /* c -- d",
    "#let $x_1^2$ *y* `z` <a> @b [c] {d} \\e ~f & 50%",
    "Zoë's \"quotes\" \"",
    "https://example.org/a_b",
    "...",
    "é à ü ß ł",
    "C:\\new",
    "2.5",
];

#[gpui_kit::test]
fn any_title_compiles_in_typst(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    for title in TITLES.into_iter().chain(["線形代数", "Анализ"]) {
        let target = (Target::New, "Course: #1 [x]");
        make(&fixture, "main.typ", target, title, cx).unwrap();
        compiles(fixture.folder.path());
    }
    let main = fixture.disk("main.typ");
    // The same course each time.
    assert_eq!(main.matches("\n= Course").count(), 1, "{main}");
    let headings = |title: &str| {
        let root = fixture.folder.path().join("main.typ");
        let read = |path: &Path| fs::read_to_string(path).ok();
        let (headings, _) = ream_language::structure::outline(&root, "typst", &read);
        headings.iter().any(|it| it.level == 2 && it.title == title)
    };
    assert!(headings("é à ü ß ł"));
}

#[gpui_kit::test]
#[ignore = "needs latexmk"]
fn any_title_compiles_in_latex(cx: &mut TestAppContext) {
    let fixture = notebook("LaTeX", cx);
    for title in TITLES {
        let target = (Target::New, "Course: #1 [x]");
        make(&fixture, "main.tex", target, title, cx).unwrap();
    }
    for engine in ["-pdf", "-pdfxe", "-pdflua"] {
        let output = std::process::Command::new("latexmk")
            .args([
                engine,
                "-interaction=nonstopmode",
                "-halt-on-error",
                "main.tex",
            ])
            .current_dir(fixture.folder.path())
            .output()
            .unwrap();
        let log = fs::read(fixture.folder.path().join("main.log")).unwrap();
        let log = String::from_utf8_lossy(&log);
        assert!(output.status.success(), "{engine}: {log}");
    }
}

#[gpui_kit::test]
fn unsaved_changes_in_the_main_file_stay(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    fixture.open("main.typ", cx);
    fixture.type_text("// mine\n", cx);
    let before = active(&fixture, cx).1;
    // What follows typing at once is undone together with it.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let disk = fixture.disk("main.typ");
    let target = (course("Mechanics", Some("mechanics")), "");
    make(&fixture, "main.typ", target, "Force", cx).unwrap();
    // Not saved behind the back of the user.
    assert_eq!(fixture.disk("main.typ"), disk);
    fixture.open("main.typ", cx);
    let after = active(&fixture, cx).1;
    let line = "#include \"mechanics/2026-09-21-force.typ\"\n";
    assert_eq!(after, format!("{before}{line}"));
    fixture.press(key!("z"), cx);
    assert_eq!(active(&fixture, cx).1, before);
}

#[gpui_kit::test]
fn a_saved_main_file_that_is_open_stays_saved(cx: &mut TestAppContext) {
    let fixture = notebook("LaTeX", cx);
    fixture.open("main.tex", cx);
    let target = (Target::New, "Größen & Maße");
    make(&fixture, "main.tex", target, "", cx).unwrap();
    let main = fixture.disk("main.tex");
    assert!(
        main.contains("\\chapter{Größen \\& Maße}\n\n\\input{grossen-masse/2026-09-21}\n\n\\end"),
        "{main}"
    );
    fixture.workspace.read_with(cx, |this, cx| {
        let mut documents = this.tabs.documents.iter();
        assert!(documents.all(|it| !it.document.read(cx).is_dirty()));
    });
}

#[gpui_kit::test]
fn windows_line_ends_stay(cx: &mut TestAppContext) {
    let main = "= A\r\n#include \"a/2026-01-02.typ\"\r\n";
    let fixture = Fixture::new(&[("main.typ", main), ("a/2026-01-02.typ", "x")], cx);
    let target = (course("A", Some("a")), "");
    make(&fixture, "main.typ", target, "B", cx).unwrap();
    assert_eq!(
        fixture.disk("main.typ"),
        format!("{main}#include \"a/2026-09-21-b.typ\"\r\n")
    );
    // There is no notebook.typ to import.
    let note = fixture.disk("a/2026-09-21-b.typ");
    assert_eq!(note, "== B\n\n_21 September 2026_\n\n");
}

#[gpui_kit::test]
fn without_a_safe_place_the_line_is_shown(cx: &mut TestAppContext) {
    let main = "= A\n#block[#include \"a/2026-01-02.typ\"]\n";
    let fixture = Fixture::new(&[("main.typ", main), ("a/2026-01-02.typ", "x")], cx);
    let target = (course("A", Some("a")), "");
    let missing = make(&fixture, "main.typ", target, "B", cx).unwrap();
    assert_eq!(missing.as_deref(), Some("#include \"a/2026-09-21-b.typ\""));
    assert_eq!(fixture.disk("main.typ"), main);
    assert_eq!(active(&fixture, cx).0, "2026-09-21-b.typ");
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(detail.contains("#include \"a/2026-09-21-b.typ\""));
    cx.simulate_prompt_answer("Copy");
    cx.run_until_parked();
    let copied = cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied, missing);
}

#[gpui_kit::test]
fn notes_reach_the_others(cx: &mut TestAppContext) {
    for is_open in [false, true] {
        let fixture = notebook("Typst", cx);
        let session = share(&fixture, cx);
        if is_open {
            fixture.open("main.typ", cx);
        }
        session.update(cx, |it, _| it.sent());
        let target = (course("Mechanics", Some("mechanics")), "");
        make(&fixture, "main.typ", target, "Force", cx).unwrap();
        let sent = session.update(cx, |it, _| it.sent());
        assert!(
            sent.iter().any(|it| matches!(it, Message::Update { .. })),
            "{sent:?}"
        );
        let root = fixture.folder.path().canonicalize().unwrap();
        session.read_with(cx, |it, _| {
            let text = |name: &str| {
                let project = it.project();
                let id = project.id_of(&root.join(name)).unwrap();
                project.text(id).unwrap().text()
            };
            assert!(text("mechanics/2026-09-21-force.typ").contains("== Force"));
            assert!(text("main.typ").contains("mechanics/2026-09-21-force.typ"));
        });
    }
}

#[gpui_kit::test]
fn the_newest_course_is_chosen_elsewhere(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    let form = ask(&fixture, cx);
    let target = form.read_with(cx, |it, _| it.target.clone());
    assert_eq!(target, course("Linear Algebra", Some("linear-algebra")));
    // From the menu of a folder.
    let folder = fixture
        .folder
        .path()
        .canonicalize()
        .unwrap()
        .join("mechanics");
    let form = fixture.update(cx, |this, window, cx| {
        window.close_all_dialogs(cx);
        assert!(this.main_files.note_folders().contains(&folder));
        this.ask_for_new_note(Some(folder), window, cx).unwrap()
    });
    let target = form.read_with(cx, |it, _| it.target.clone());
    assert_eq!(target, course("Mechanics", Some("mechanics")));
}

#[gpui_kit::test]
fn a_new_course_needs_a_name(cx: &mut TestAppContext) {
    let fixture = notebook("LaTeX", cx);
    let form = ask(&fixture, cx);
    fixture.update(cx, |_, window, cx| {
        form.update(cx, |it, cx| it.choose(Target::New, window, cx));
    });
    draw(&fixture, cx);
    fixture.press("enter", cx);
    assert!(fixture.update(cx, |_, window, cx| window.has_active_dialog(cx)));
    fixture.type_text("Calculus", cx);
    fixture.press("enter", cx);
    draw(&fixture, cx);
    let main = fixture.disk("main.tex");
    assert!(
        main.contains("\\chapter{Calculus}\n\n\\input{calculus/"),
        "{main}"
    );
}

#[gpui_kit::test]
fn elsewhere_nothing_happens(cx: &mut TestAppContext) {
    let files = [
        ("main.typ", "#include \"chapters/one.typ\"\n"),
        ("chapters/one.typ", "= One"),
    ];
    let fixture = Fixture::new(&files, cx);
    fixture.open("chapters/one.typ", cx);
    let form = fixture.update(cx, |this, window, cx| {
        this.ask_for_new_note(None, window, cx)
    });
    assert!(form.is_none());
    assert!(status(&fixture, cx).starts_with("No notebook here."));
}

#[gpui_kit::test]
fn an_older_encoding_keeps_its_letters(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[], cx);
    let folder = fixture.folder.path();
    let main = b"\\documentclass{report}\n\\usepackage[latin1]{inputenc}\n\\begin{document}\n\
        \\chapter{Caf\xe9}\n\\input{a/2026-01-02}\n\\end{document}\n";
    fs::write(folder.join("main.tex"), main).unwrap();
    fs::create_dir(folder.join("a")).unwrap();
    fs::write(folder.join("a/2026-01-02.tex"), "x").unwrap();
    fixture.update(cx, |this, _, cx| this.scan_folder(cx));
    let target = || (course("Café", Some("a")), "");
    make(&fixture, "main.tex", target(), "é", cx).unwrap();
    let note = fs::read(folder.join("a/2026-09-21-e.tex")).unwrap();
    assert!(note.starts_with(b"\\section{\xe9}"));
    // It cannot be written, so nothing is left behind.
    assert!(make(&fixture, "main.tex", target(), "x線", cx).is_err());
    assert!(!folder.join("a/2026-09-21-x.tex").exists());
}

#[gpui_kit::test]
fn vim_starts_a_note_in_normal_mode(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    cx.update(|cx| cx.global_mut::<Settings>().vim = true);
    let target = (course("Mechanics", Some("mechanics")), "");
    make(&fixture, "main.typ", target, "Force", cx).unwrap();
    draw(&fixture, cx);
    fixture.press("i", cx);
    fixture.type_text("x", cx);
    assert!(active(&fixture, cx).1.ends_with("_\n\nx"));
}

#[gpui_kit::test]
fn one_day_has_a_greeting(cx: &mut TestAppContext) {
    let fixture = notebook("Typst", cx);
    let main = fixture
        .folder
        .path()
        .canonicalize()
        .unwrap()
        .join("main.typ");
    let mut note_on = |today: dates::Date| {
        let wanted = Wanted {
            target: course("Mechanics", Some("mechanics")),
            course: String::new(),
            title: String::new(),
            today,
        };
        fixture.update(cx, |this, window, cx| {
            let made = this.make_note(&main, &wanted, window, cx).unwrap();
            this.show_new_note(made, &main, today, window, cx);
        });
        status(&fixture, cx).contains("Pi Day")
    };
    assert!(note_on((2027, 3, 14)));
    assert!(!note_on((2027, 3, 15)));
}
