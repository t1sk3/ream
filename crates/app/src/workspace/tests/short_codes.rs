//! Short codes in projects, whose blocks are in other files.

use super::*;

const NOTEBOOK: &str = "#let note-block(word, ..parts) = block(parts.pos().last())
#let definition = note-block.with(\"Definition\")";

const STYLE: &str = "\\newcommand{\\notebookblock}[3]{\\newenvironment{#1}[1][]{}{}}
\\notebookblock{definition}{Definition}{1F4E9C}";

const MAIN: &str = "\\documentclass{report}\n\\usepackage{notebook}\n\\begin{document}
\\input{course/note}\n\\end{document}";

fn text(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    fixture.workspace.read_with(cx, |this, cx| {
        this.active_document().unwrap().read(cx).text(cx)
    })
}

fn go_to_end(fixture: &Fixture, cx: &mut TestAppContext) {
    let end = text(fixture, cx).len();
    fixture.update(cx, |this, _, cx| {
        let editor = this.active_document().unwrap().read(cx).editor.clone();
        editor.update(cx, |it, cx| it.select_bytes(end..end, cx));
    });
}

#[gpui_kit::test]
fn notes_use_the_blocks_of_their_notebook(cx: &mut TestAppContext) {
    let files = [
        ("notebook.typ", NOTEBOOK),
        ("main.typ", "#include \"course/note.typ\""),
        ("course/note.typ", ""),
        ("notebook.sty", STYLE),
        ("main.tex", MAIN),
        ("course/note.tex", ""),
    ];
    let fixture = Fixture::new(&files, cx);
    fixture.finish_build(cx);
    fixture.open("course/note.typ", cx);
    fixture.type_text("#import \"../notebook.typ\": *\n\ndef", cx);
    fixture.press("tab", cx);
    fixture.type_text("Set", cx);
    fixture.press("tab", cx);
    fixture.type_text("Things", cx);
    assert_eq!(
        text(&fixture, cx),
        "#import \"../notebook.typ\": *\n\n#definition[Set][\n  Things\n]"
    );

    fixture.open("course/note.tex", cx);
    fixture.type_text("def", cx);
    fixture.press("tab", cx);
    fixture.press("tab", cx);
    fixture.type_text("Things", cx);
    assert_eq!(
        text(&fixture, cx),
        "\\begin{definition}[]\n  Things\n\\end{definition}"
    );

    // Unsaved text of another file counts.
    fixture.open("main.tex", cx);
    let plain = MAIN.replace("\\usepackage{notebook}\n", "");
    fixture.update(cx, |this, window, cx| {
        let editor = this.active_document().unwrap().read(cx).editor.clone();
        editor.update(cx, |it, cx| it.replace_text(&plain, window, cx));
    });
    fixture.open("course/note.tex", cx);
    go_to_end(&fixture, cx);
    fixture.type_text("\n\ndef", cx);
    fixture.press("tab", cx);
    assert!(text(&fixture, cx).ends_with("\\textbf{Definition.} "));
}

#[gpui_kit::test]
fn short_codes_are_in_a_list(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "")], cx);
    fixture.open("a.typ", cx);
    fixture.type_text("Text ", cx);
    let choose = |words: &str, cx: &mut TestAppContext| {
        fixture.update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(InsertShortCode), cx);
        });
        cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        fixture.type_text(words, cx);
        fixture.press("enter", cx);
        cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
    };
    choose("fraction", cx);
    fixture.type_text("1", cx);
    assert_eq!(text(&fixture, cx), "Text $frac(1, b)$");
    fixture.press("tab", cx);
    fixture.type_text("2", cx);
    choose("squared", cx);
    assert_eq!(text(&fixture, cx), "Text $frac(1, 2^2)$");
    choose("question", cx);
    // Not in the formula, where it would be a mistake.
    assert_eq!(text(&fixture, cx), "Text $frac(1, 2^2)$\n*Question.* ");
}
