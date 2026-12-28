use super::*;

/// What a screen reader was told last, and how often it was told something.
fn told(fixture: &Fixture, cx: &mut TestAppContext) -> (String, usize) {
    fixture.workspace.read_with(cx, |this, _| this.news.last())
}

fn wait(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn problems_are_told_when_they_come_and_go(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "text\n")], cx);
    fixture.open("a.typ", cx);
    fixture.finish_build(cx);
    wait(cx);
    assert_eq!(told(&fixture, cx), (String::new(), 0));
    // Only after a pause, and not for each letter.
    fixture.type_text("#no", cx);
    fixture.finish_build(cx);
    assert_eq!(told(&fixture, cx).1, 0);
    fixture.type_text("pe ", cx);
    fixture.finish_build(cx);
    assert_eq!(told(&fixture, cx).1, 0);
    wait(cx);
    let error = "Error: unknown variable: nope, a.typ:1".to_string();
    assert_eq!(told(&fixture, cx), (error, 1));
    // The same problem a line further is no news.
    fixture.press("home", cx);
    fixture.type_text("\n", cx);
    fixture.finish_build(cx);
    wait(cx);
    assert_eq!(told(&fixture, cx).1, 1);
    // F8 says it again, with where it is now.
    fixture.press("f8", cx);
    let moved = "Error: unknown variable: nope, a.typ:2".to_string();
    assert_eq!(told(&fixture, cx), (moved, 2));
    fixture.press(key!("a"), cx);
    fixture.type_text("fine", cx);
    fixture.finish_build(cx);
    wait(cx);
    assert_eq!(told(&fixture, cx), ("No problems".to_string(), 3));
}
