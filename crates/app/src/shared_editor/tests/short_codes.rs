//! Tab with a short code before the caret.

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use ream_language::Builtin;
use ream_project::TextEdit;

use super::Session;
use crate::language_server::{LanguageFeatures, Offered};

fn carets(session: &Session, places: &[usize], cx: &mut TestAppContext) {
    session.with_window(cx, |editor, _, cx| {
        let state = editor.read(cx).state.clone();
        let places = places.iter().map(|it| (*it..*it, false)).collect();
        state.update(cx, |state, cx| state.set_selections(places, cx));
    });
}

#[gpui_kit::test]
fn a_code_inside_of_another_one(cx: &mut TestAppContext) {
    let mut session = Session::start_in("typst", "é $$", cx);
    session.caret(4, cx);
    session.type_text("ff", cx);
    session.press("tab", cx);
    session.expect("é $frac(a, b)$", cx);
    session.type_text("xsr", cx);
    session.press("tab", cx);
    session.expect("é $frac(x^2, b)$", cx);
    // To the next place, and on from the code in there.
    session.press("tab", cx);
    session.type_text("sq", cx);
    session.press("tab", cx);
    session.type_text("y", cx);
    session.expect("é $frac(x^2, sqrt(y))$", cx);
    session.press("shift-tab", cx);
    session.expect("é $frac(x^2, sqrt(y))$", cx);
    session.press("tab", cx);
    session.press("tab", cx);
    session.type_text(" = 1", cx);
    session.expect("é $frac(x^2, sqrt(y)) = 1$", cx);
}

#[gpui_kit::test]
fn tab_indents_without_a_code(cx: &mut TestAppContext) {
    let mut session = Session::start_in("typst", "undef", cx);
    session.caret(5, cx);
    session.press("tab", cx);
    session.expect("undef  ", cx);
    // Selected text is indented, also if it is a code.
    let session = Session::start_in("typst", "def", cx);
    session.with_window(cx, |editor, _, cx| {
        editor.update(cx, |it, cx| it.select_bytes(0..3, cx));
    });
    session.press("tab", cx);
    session.editor.read_with(cx, |editor, _| {
        assert!(!editor.text().contains("Definition"));
    });
    // Back is always back.
    session.caret(3, cx);
    session.press("shift-tab", cx);
    session.editor.read_with(cx, |editor, _| {
        assert!(!editor.text().contains("Definition"));
    });
}

#[gpui_kit::test]
fn undo_gives_the_code_back(cx: &mut TestAppContext) {
    let mut session = Session::start("a\n\n\nb", cx);
    session.caret(2, cx);
    session.type_text("def", cx);
    session.press("tab", cx);
    session.type_text("A set", cx);
    session.expect("a\n\\textbf{Definition.} A set\n\nb", cx);
    session.press(crate::key!("z"), cx);
    session.expect("a\n\\textbf{Definition.} \n\nb", cx);
    session.press(crate::key!("z"), cx);
    session.expect("a\ndef\n\nb", cx);
    assert_eq!(session.selection(cx), 5..5);
    session.press(crate::key!("shift-z"), cx);
    session.expect("a\n\\textbf{Definition.} \n\nb", cx);
}

#[gpui_kit::test]
fn several_carets_fill_in_together(cx: &mut TestAppContext) {
    let mut session = Session::start("$ff$ é $ff$", cx);
    carets(&session, &[11, 3], cx);
    session.press("tab", cx);
    session.type_text("1", cx);
    session.press("tab", cx);
    session.type_text("2", cx);
    session.expect("$\\frac{1}{2}$ é $\\frac{1}{2}$", cx);
    session.press(crate::key!("z"), cx);
    session.press(crate::key!("z"), cx);
    session.press(crate::key!("z"), cx);
    session.expect("$ff$ é $ff$", cx);

    // Not if they have different ones.
    let mut session = Session::start("$ff$ $sq$", cx);
    carets(&session, &[3, 8], cx);
    session.press("tab", cx);
    session.expect("$ff  $ $sq  $", cx);
}

#[gpui_kit::test]
fn others_type_while_a_code_is_filled_in(cx: &mut TestAppContext) {
    let mut session = Session::start("$ff$", cx);
    session.caret(3, cx);
    session.press("tab", cx);
    session.type_text("1", cx);
    session.peer_edits(TextEdit::new(0..0, "één "), cx);
    session.press("tab", cx);
    session.type_text("2", cx);
    session.expect("één $\\frac{1}{2}$", cx);
}

/// A Typst document whose menu with suggestions opens while typing.
fn with_suggestions(text: &str, cx: &mut TestAppContext) -> Session {
    let session = Session::start_in("typst", text, cx);
    session.with_window(cx, |editor, _, cx| {
        let builtin = Builtin {
            project: None,
            file: "/none/a.typ".into(),
            language: "typst",
        };
        let features = LanguageFeatures {
            server: None,
            builtin,
            offered: Offered::default(),
        };
        editor.update(cx, |it, cx| it.set_language_features(Some(features), cx));
    });
    session
}

fn has_menu(session: &Session, cx: &mut TestAppContext) -> bool {
    session.with_window(cx, |_, window, cx| window.render_frame(cx));
    session.editor.read_with(cx, |editor, cx| {
        editor.state.read(cx).completion_menu_state().open
    })
}

#[gpui_kit::test]
fn a_variable_in_a_place_is_no_suggestion(cx: &mut TestAppContext) {
    let mut session = with_suggestions("$$", cx);
    session.caret(1, cx);
    session.keys("f f tab x", cx);
    assert!(has_menu(&session, cx));
    session.keys("tab", cx);
    assert!(!has_menu(&session, cx));
    session.keys("y tab", cx);
    session.expect("$frac(x, y)$", cx);
    assert_eq!(session.selection(cx), 11..11);

    // One that was looked for is taken, and so is one for more letters.
    for (word, keys) in [("x", "down tab"), ("a l", "tab")] {
        let session = with_suggestions("$$", cx);
        session.caret(1, cx);
        session.keys(&format!("f f tab {word}"), cx);
        assert!(has_menu(&session, cx));
        session.keys(keys, cx);
        session.editor.read_with(cx, |editor, _| {
            let text = editor.text();
            assert!(!text.contains("(x,") && !text.contains("(al,"), "{text}");
        });
    }
}

#[gpui_kit::test]
fn a_code_comes_before_the_suggestions(cx: &mut TestAppContext) {
    let mut session = with_suggestions("$$", cx);
    session.caret(1, cx);
    session.keys("s q", cx);
    assert!(has_menu(&session, cx));
    session.keys("tab", cx);
    session.expect("$sqrt(x)$", cx);
    assert!(!has_menu(&session, cx));
    session.press(crate::key!("z"), cx);
    session.press(crate::key!("z"), cx);
    session.expect("$$", cx);

    // One that was looked for goes first.
    session.caret(1, cx);
    session.keys("s q", cx);
    assert!(has_menu(&session, cx));
    session.keys("down", cx);
    assert!(session.editor.read_with(cx, |it, _| it.seeks_suggestion));
    session.keys("tab", cx);
    session.editor.read_with(cx, |editor, _| {
        assert_ne!(editor.text(), "$sqrt(x)$");
        assert_ne!(editor.text(), "$sq$");
    });
}

#[gpui_kit::test]
fn codes_with_vim_keys(cx: &mut TestAppContext) {
    let mut session = Session::start("a\n\n", cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    session.caret(2, cx);
    session.keys("i", cx);
    session.type_text("def", cx);
    session.keys("tab", cx);
    session.type_text("A", cx);
    session.keys("escape", cx);
    session.expect("a\n\\textbf{Definition.} A\n", cx);
    session.keys("j .", cx);
    session.expect("a\n\\textbf{Definition.} A\n\\textbf{Definition.} A", cx);
    // Also with places that are filled in, and in a macro.
    for again in [".", "@ a"] {
        let mut session = Session::start("$$\n$$", cx);
        cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
        session.caret(0, cx);
        session.keys("q a a", cx);
        session.type_text("ff", cx);
        session.keys("tab", cx);
        session.type_text("1", cx);
        session.keys("tab", cx);
        session.type_text("2", cx);
        session.keys("escape q", cx);
        session.expect("$\\frac{1}{2}$\n$$", cx);
        session.keys("j 0", cx);
        session.keys(again, cx);
        session.expect("$\\frac{1}{2}$\n$\\frac{1}{2}$", cx);
        session.keys("u", cx);
        session.expect("$\\frac{1}{2}$\n$$", cx);
    }
    // In normal mode, Tab changes nothing.
    let mut session = Session::start("def", cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    session.caret(3, cx);
    session.keys("tab", cx);
    session.expect("def", cx);
}
