//! Brackets that the editor closes by itself.

use gpui_kit::TestAppContext;

use super::Session;

/// Each key on its own, as from a keyboard.
fn write(session: &Session, text: &str, cx: &mut TestAppContext) {
    for letter in text.chars() {
        session.type_text(letter.encode_utf8(&mut [0; 4]), cx);
    }
}

#[gpui_kit::test]
fn escaped_brackets_leave_nothing_behind(cx: &mut TestAppContext) {
    for text in [
        "é \\[ x_{1} \\]",
        "\\[\\alpha\\]",
        "$\\{ x \\}$",
        "\\( x \\)",
        "$\\left\\{ x \\right\\}$",
        // As before.
        "a \\\\[2pt]",
        "\\frac{a}{b}[c](d)",
        "\\left[ x \\right]",
    ] {
        let mut session = Session::start("", cx);
        write(&session, text, cx);
        session.expect(text, cx);
    }
    let mut session = Session::start_in("typst", "", cx);
    write(&session, "\\[a\\] $f(x)$", cx);
    session.expect("\\[a\\] $f(x)$", cx);

    // The others get theirs, and one undo takes all back.
    let mut session = Session::start("", cx);
    write(&session, "\\[", cx);
    session.expect("\\[", cx);
    session.press(crate::key!("z"), cx);
    session.expect("", cx);
    let mut session = Session::start("\\frac", cx);
    session.caret(5, cx);
    write(&session, "{", cx);
    session.expect("\\frac{}", cx);
}

#[gpui_kit::test]
fn escaped_brackets_with_vim_keys(cx: &mut TestAppContext) {
    let mut session = Session::start("a\n", cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    session.caret(0, cx);
    session.keys("A", cx);
    write(&session, " \\[x\\]", cx);
    session.keys("escape", cx);
    session.expect("a \\[x\\]\n", cx);
    session.keys(".", cx);
    session.expect("a \\[x\\] \\[x\\]\n", cx);
}
