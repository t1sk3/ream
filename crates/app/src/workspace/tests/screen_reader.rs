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

/// Replaces all of the text, and builds it.
fn write(fixture: &Fixture, text: &str, cx: &mut TestAppContext) {
    fixture.press(key!("a"), cx);
    fixture.type_text(text, cx);
    fixture.finish_build(cx);
}

#[gpui_kit::test]
fn half_words_are_no_news(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "text")], cx);
    fixture.open("a.typ", cx);
    fixture.finish_build(cx);
    // Something was told before, and there is nothing wrong now.
    write(&fixture, "#one ", cx);
    wait(cx);
    write(&fixture, "fine", cx);
    wait(cx);
    assert_eq!(told(&fixture, cx), ("No problems".to_string(), 2));
    // It comes and goes within the pause.
    write(&fixture, "#tw ", cx);
    write(&fixture, "fine", cx);
    wait(cx);
    assert_eq!(told(&fixture, cx).1, 2);
    // Also next to one that was told.
    write(&fixture, "#one ", cx);
    wait(cx);
    assert_eq!(told(&fixture, cx).1, 3);
    write(&fixture, "#tw #one ", cx);
    write(&fixture, "#one ", cx);
    wait(cx);
    assert_eq!(told(&fixture, cx).1, 3);
}

#[gpui_kit::test]
fn going_to_a_problem_hides_no_other(cx: &mut TestAppContext) {
    let files = [("a.typ", "#set text(font: \"No Such Font\")\ntext")];
    let fixture = Fixture::new(&files, cx);
    fixture.open("a.typ", cx);
    fixture.finish_build(cx);
    wait(cx);
    let (first, count) = told(&fixture, cx);
    assert!(first.starts_with("Warning: unknown font family"), "{first}");
    assert_eq!(count, 1);
    // F8 says the only problem, so it is not told again.
    write(&fixture, "#one ", cx);
    fixture.press("f8", cx);
    let one = "Error: unknown variable: one, a.typ:1".to_string();
    assert_eq!(told(&fixture, cx), (one.clone(), 2));
    wait(cx);
    assert_eq!(told(&fixture, cx), (one, 2));
    // With two, those that F8 did not say are still told.
    let two = "#set text(font: \"No Such Font\")\n#set text(font: \"Nor This\")\ntext";
    write(&fixture, two, cx);
    fixture.press("f8", cx);
    assert_eq!(told(&fixture, cx).1, 3);
    wait(cx);
    let (all, count) = told(&fixture, cx);
    assert!(all.starts_with("2 problems. "), "{all}");
    assert_eq!(count, 4);
}

fn labels(fixture: &Fixture, role: &str, cx: &mut TestAppContext) -> Vec<String> {
    let nodes = nodes(fixture, cx).into_iter();
    let nodes = nodes.filter(|it| it["aria"]["role"] == role);
    nodes
        .map(|it| it["aria"]["label"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[gpui_kit::test]
fn enter_goes_to_a_page_of_the_settings(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "")], cx);
    fixture.update(cx, Workspace::open_preferences);
    let is_there = |cx: &mut TestAppContext| {
        let labels = labels(&fixture, "Switch", cx);
        labels.iter().any(|it| it == "Look for new versions")
    };
    assert!(!is_there(cx));
    for key in ["tab", "end", "enter"] {
        cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        fixture.press(key, cx);
    }
    assert!(fixture.update(cx, |_, window, cx| window.has_active_dialog(cx)));
    assert!(is_there(cx), "{:?}", labels(&fixture, "Switch", cx));
}

#[gpui_kit::test]
fn the_fields_of_a_table_have_names(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "\n")], cx);
    fixture.open("a.typ", cx);
    cx.update_window(fixture.window, |_, window, cx| {
        window.dispatch_action(Box::new(InsertTable), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let labels = labels(&fixture, "TextInput", cx);
    assert!(
        labels.iter().any(|it| it == "Row 1, column 2"),
        "{labels:?}"
    );
    assert!(labels.iter().all(|it| !it.is_empty()), "{labels:?}");
}
