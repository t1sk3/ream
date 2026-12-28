use super::*;

const TYPST: &str = include_str!("../../../app/templates/notebook-typst/main.typ");
const LATEX: &str = include_str!("../../../app/templates/notebook-latex/main.tex");

/// The text after adding the note `n` to the course at `index`.
fn add(text: &str, language: &'static str, index: usize) -> Option<String> {
    let notebook = Notebook::read(text, language);
    let course = &notebook.courses[index];
    let folder = course.folder.clone();
    let folder = folder.unwrap_or_else(|| notebook.folder_for(&course.title, |_| false));
    notebook.add_note(index, &folder, "n").text
}

fn titles(notebook: &Notebook) -> Vec<&str> {
    notebook
        .courses
        .iter()
        .map(|it| it.title.as_str())
        .collect()
}

#[test]
fn templates_have_courses() {
    for (text, language) in [(TYPST, "typst"), (LATEX, "latex")] {
        let notebook = Notebook::read(text, language);
        assert_eq!(titles(&notebook), ["Linear Algebra", "Mechanics"]);
        assert_eq!(
            notebook.courses[0].folder.as_deref(),
            Some("linear-algebra")
        );
        assert_eq!(notebook.courses[0].notes.len(), 2);
        assert!(notebook.has_dated_notes());
        assert_eq!(notebook.latest(), Some(0));
    }
}

#[test]
fn notes_go_below_the_last_one_of_their_course() {
    let new = add(TYPST, "typst", 0).unwrap();
    let last = "#include \"linear-algebra/2026-09-14-linear-maps.typ\"\n";
    let added = format!("{last}#include \"linear-algebra/n.typ\"\n");
    assert_eq!(new, TYPST.replace(last, &added));
    let new = add(LATEX, "latex", 1).unwrap();
    let last = "\\input{mechanics/2026-09-08-motion}\n";
    let added = format!("{last}\\input{{mechanics/n}}\n");
    assert_eq!(new, LATEX.replace(last, &added));
}

#[test]
fn edited_main_files_keep_the_rest() {
    let typst = [
        // Text between the notes, and no line break at the end.
        (
            "= A\nHello\n#include \"a/1.typ\"\nMore\n#include \"a/2.typ\"",
            "= A\nHello\n#include \"a/1.typ\"\nMore\n#include \"a/2.typ\"\n#include \"a/n.typ\"",
        ),
        // Without the notes in comments.
        (
            "= A\n#include \"a/1.typ\" // one\n// #include \"a/2.typ\"\n",
            "= A\n#include \"a/1.typ\" // one\n#include \"a/n.typ\"\n// #include \"a/2.typ\"\n",
        ),
        (
            "= A\r\n#include \"a/1.typ\"\r\nMore\r\n",
            "= A\r\n#include \"a/1.typ\"\r\n#include \"a/n.typ\"\r\nMore\r\n",
        ),
        // Pictures and tables of the creators are no notes.
        (
            "= A\n  #include \"./a/1.typ\"\n#include \"created/table.typ\"\n",
            "= A\n  #include \"./a/1.typ\"\n  #include \"./a/n.typ\"\n#include \"created/table.typ\"\n",
        ),
        ("= A", "= A\n\n#include \"a/n.typ\""),
        // What is said about the course stays above its notes.
        (
            "= A <a>\nBy Zoë.\n\nOn Monday.\n\n#pagebreak()\n",
            "= A <a>\nBy Zoë.\n\nOn Monday.\n\n#include \"a/n.typ\"\n\n#pagebreak()\n",
        ),
        (
            "= A\n// About B:\n= B\n",
            "= A\n\n#include \"a/n.typ\"\n\n// About B:\n= B\n",
        ),
        // Not into the middle of something.
        (
            "= A\nSee #footnote[\n\nhere\n]\n",
            "= A\n\n#include \"a/n.typ\"\n\nSee #footnote[\n\nhere\n]\n",
        ),
        // Below a heading of its own.
        (
            "= Term\n== A\n#include \"a/1.typ\"\n",
            "= Term\n== A\n#include \"a/1.typ\"\n#include \"a/n.typ\"\n",
        ),
    ];
    for (old, new) in typst {
        assert_eq!(add(old, "typst", 0).as_deref(), Some(new), "{old}");
    }
    let latex = [
        (
            "\\chapter{A}\n\\include{a/1}\n% \\include{a/2}\n",
            "\\chapter{A}\n\\include{a/1}\n\\include{a/n}\n% \\include{a/2}\n",
        ),
        (
            "\\chapter[a]{A}\\label{a}\n\\input{a/1.tex} \\newpage % one\n",
            "\\chapter[a]{A}\\label{a}\n\\input{a/1.tex} \\newpage % one\n\\input{a/n.tex}\n",
        ),
        (
            "\\begin{document}\n\\chapter{A\n B}\n\\label{a}\n\\end{document}\n",
            "\\begin{document}\n\\chapter{A\n B}\n\\label{a}\n\n\\input{a-b/n}\n\n\\end{document}\n",
        ),
        (
            "\\chapter{A}\n\\input{a/1}\n\\iffalse\n\\input{a/2}\n\\fi\n",
            "\\chapter{A}\n\\input{a/1}\n\\input{a/n}\n\\iffalse\n\\input{a/2}\n\\fi\n",
        ),
        (
            "\\newcommand{\\course}[1]{\\chapter{#1}}\n\\course{A}\n\\input{a/1}\n",
            "\\newcommand{\\course}[1]{\\chapter{#1}}\n\\course{A}\n\\input{a/1}\n\\input{a/n}\n",
        ),
    ];
    for (old, new) in latex {
        assert_eq!(add(old, "latex", 0).as_deref(), Some(new), "{old}");
    }
}

#[test]
fn uncertain_places_are_left_alone() {
    for (text, language) in [
        // A comment that goes on.
        ("= A\n#include \"a/1.typ\" /* old\n*/\n", "typst"),
        ("= A\n#block[#include \"a/1.typ\"]\n", "typst"),
        ("= A\n#include \"a/1.typ\" #block[\n]\n", "typst"),
        ("\\chapter{A}\n{\\small\\input{a/1}\n}\n", "latex"),
        ("\\chapter{A}\n\\subfile{a/1}\n", "latex"),
    ] {
        let notebook = Notebook::read(text, language);
        assert_eq!(notebook.courses.len(), 1, "{text}");
        let added = notebook.add_note(0, "a", "n");
        assert_eq!(added.text, None, "{text}");
        assert!(added.lines.contains("a/n"), "{added:?}");
    }
}

#[test]
fn only_courses_count() {
    let titles = |text, language| -> Vec<String> {
        let notebook = Notebook::read(text, language);
        titles(&notebook).into_iter().map(str::to_owned).collect()
    };
    // A thesis, with one part per chapter and no headings.
    let thesis = "#include \"chapters/one.typ\"\n#include \"chapters/two.typ\"\n";
    assert!(titles(thesis, "typst").is_empty());
    let text = "\\chapter*{Preface}\n\\chapter{A}\n\\section{x}\n\\chapter{B}\n";
    assert_eq!(titles(text, "latex"), ["A", "B"]);
    assert_eq!(titles("\\section{A}\n\\subsection{B}", "latex"), ["A"]);
    // Notes without a heading for their course.
    let text = "#include \"a/2026-01-02-x.typ\"\n#include \"../a/2026-01-02.typ\"\n";
    assert_eq!(titles(text, "typst"), ["a"]);
    assert!(titles("", "typst").is_empty());
    assert_eq!(Notebook::read("", "latex").latest(), None);
}

#[test]
fn the_newest_note_tells_the_course() {
    let text = "= A\n#include \"a/2026-09-14.typ\"\n= B\n#include \"b/2026-10-01-x.typ\"\n= C\n";
    assert_eq!(Notebook::read(text, "typst").latest(), Some(1));
}

#[test]
fn new_courses_come_last() {
    let add = |text, language| {
        let notebook = Notebook::read(text, language);
        notebook.add_course("New", "new", "n").text
    };
    let end = "#include \"mechanics/2026-09-08-motion.typ\"\n";
    assert_eq!(
        add(TYPST, "typst").unwrap(),
        TYPST.replace(end, &format!("{end}\n= New\n\n#include \"new/n.typ\"\n"))
    );
    let end = "\\input{mechanics/2026-09-08-motion}\n";
    assert_eq!(
        add(LATEX, "latex").unwrap(),
        LATEX.replace(
            end,
            &format!("{end}\n\\chapter{{New}}\n\n\\input{{new/n}}\n")
        )
    );
    for (old, new) in [
        ("", "= New\n\n#include \"new/n.typ\""),
        (
            "= A\n#include \"a/1.typ\"\nThe exam is in June.\n\n#bibliography(\"a.bib\")\n",
            "= A\n#include \"a/1.typ\"\nThe exam is in June.\n\n= New\n\n#include \"new/n.typ\"\n\n#bibliography(\"a.bib\")\n",
        ),
    ] {
        assert_eq!(add(old, "typst").as_deref(), Some(new));
    }
    let empty = "\\documentclass{article}\n\\begin{document}\n\\end{document}\n";
    assert_eq!(
        add(empty, "latex").unwrap(),
        "\\documentclass{article}\n\\begin{document}\n\n\\section{New}\n\n\\input{new/n}\n\n\\end{document}\n"
    );
    assert_eq!(add("nothing", "latex"), None);
}

#[test]
fn names_fit_everywhere() {
    for (title, name) in [
        ("Vector Spaces", "vector-spaces"),
        (
            "L'Hôpital’s  Régle — №2: ∇f & 50%",
            "lhopitals-regle-no2-f-50",
        ),
        (
            "Größe, Łódź, smørrebrød, İstanbul",
            "grosse-lodz-smorrebrod-istanbul",
        ),
        ("a/b\\c:d*e?\"<f>|{g}#$~^_%", "a-b-c-d-e-f-g"),
        ("../..", ""),
        ("Теорема Stokes", "stokes"),
        ("線形代数", ""),
        ("  ", ""),
    ] {
        assert_eq!(slug(title), name, "{title}");
    }
    let long = slug(&"many words ".repeat(20));
    assert!(long.len() <= MAX_NAME && long.ends_with("many"), "{long}");
    assert_eq!(slug(&"é".repeat(300)).len(), MAX_NAME);
    assert_eq!(note_name("2026-12-28", "?"), "2026-12-28");
    assert_eq!(note_name("2026-12-28", "A b"), "2026-12-28-a-b");
}

#[test]
fn folders_of_courses_are_their_own() {
    let notebook = Notebook::read("= A\n#include \"notes/a/1.typ\"\n", "typst");
    let folder = |title, taken: &[&str]| notebook.folder_for(title, |it| taken.contains(&it));
    assert_eq!(folder("B", &["notes/b"]), "notes/b");
    assert_eq!(folder("A", &[]), "notes/a-2");
    assert_eq!(folder("Aux", &[]), "notes/course-aux");
    assert_eq!(folder("Анализ", &["notes/course"]), "notes/course-2");
}

#[test]
fn dates_in_names() {
    assert_eq!(date_of("a/2026-09-07-x.typ"), Some("2026-09-07"));
    assert_eq!(date_of("2026-09-07"), Some("2026-09-07"));
    for name in [
        "2026-09",
        "2026-09-071.typ",
        "2026_09_07",
        "2026-é9-07",
        "x",
    ] {
        assert_eq!(date_of(name), None, "{name}");
    }
}
