use gpui_kit::Action;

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

/// The names of the fields to type in, with a mark if they have none.
fn fields(fixture: &Fixture, cx: &mut TestAppContext) -> Vec<String> {
    // An empty field without a name is read by its hint, which is a name in
    // these. Others only give an example.
    let hints = [
        "A DOI, ISBN or arXiv number, or a link to one",
        "Author",
        "Line number",
        "Name in the legend",
        "Paste or type the code, or the steps of the algorithm",
        "Search",
        "Search...",
        "Search, for example: diagram, thesis, chart",
        "Subtitle",
        "Text on the picture",
        "Title",
        "Your name, as others see it",
    ];
    let names = nodes(fixture, cx).into_iter().filter_map(|it| {
        let aria = |name: &str| it["aria"][name].as_str().unwrap_or_default().to_string();
        let role = aria("role");
        if !["TextInput", "MultilineTextInput", "SpinButton"].contains(&role.as_str()) {
            return None;
        }
        let (name, hint) = (aria("label"), aria("placeholder"));
        // In the settings, the box around a number has the name.
        if name.is_empty() && aria("value").parse::<f64>().is_ok() {
            return None;
        }
        let is_name = !name.is_empty() && (name != hint || hints.contains(&name.as_str()));
        Some(if is_name { name } else { format!("? {hint}") })
    });
    names.collect()
}

#[gpui_kit::test]
fn all_fields_of_the_windows_have_names(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "= One\n"), ("b.bib", "")], cx);
    fixture.open("a.typ", cx);
    // With what to click for more fields, and one of those.
    let windows: [(Box<dyn Action>, &[&str], &str); 16] = [
        (Box::new(InsertTable), &["advanced"], "Notes"),
        (
            Box::new(InsertDiagram),
            &["add", "advanced"],
            "Distance down, in cm",
        ),
        (
            Box::new(InsertPlot),
            &["advanced", "kind-0-Both"],
            "Size of the marks",
        ),
        (Box::new(InsertPlot), &["kind-0-Histogram"], "Bins"),
        (
            Box::new(InsertFigure),
            &["advanced"],
            "Width in % of the text",
        ),
        (Box::new(InsertListing), &[], "First line"),
        (Box::new(InsertEquation), &["place-Numbered"], "Label"),
        (Box::new(DesignPages), &["title-page"], "Supervisor"),
        (Box::new(NewSource), &[], "Authors"),
        (Box::new(InsertSlides), &["add-slide"], "Text"),
        (Box::new(ShowPackages), &[], "Search"),
        (Box::new(ShowFonts), &[], "Search"),
        (Box::new(ShowHistory), &[], "Name of the version"),
        (
            Box::new(ShowSharing),
            &["relay"],
            "Address of your own relay",
        ),
        (
            Box::new(ShowSpelling),
            &[],
            "Address of a LanguageTool server",
        ),
        (Box::new(ShowSettings), &[], "Size of the source text"),
    ];
    let mut nameless = Vec::new();
    for (action, clicks, expected) in windows {
        let name = action.name();
        cx.update_window(fixture.window, |_, window, cx| {
            window.dispatch_action(action, cx);
        })
        .unwrap();
        cx.run_until_parked();
        for click in clicks {
            cx.update_window(fixture.window, |_, window, cx| {
                window.render_frame(cx);
                window.click(*click, cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        let found = fields(&fixture, cx);
        assert!(
            found.iter().any(|it| it.starts_with(expected)),
            "{name}: {found:?}"
        );
        let found = found.into_iter().filter(|it| it.starts_with('?'));
        nameless.extend(found.map(|it| format!("{name}{it}")));
        nameless.extend(unreachable(&fixture, cx));
        fixture.update(cx, |_, window, cx| window.close_all_dialogs(cx));
    }
    let new_file = files::Naming::NewFile(fixture.folder.path().into());
    fixture.update(cx, |it, window, cx| it.ask_for_name(new_file, window, cx));
    cx.run_until_parked();
    let found = fields(&fixture, cx);
    assert!(found.iter().any(|it| it == "Name"), "{found:?}");
    fixture.update(cx, |_, window, cx| window.close_all_dialogs(cx));
    let folder = fixture.folder.path();
    std::fs::write(folder.join("main.typ"), "= A\n").unwrap();
    std::fs::write(folder.join("notebook.typ"), "").unwrap();
    fixture.update(cx, |it, window, cx| {
        let form = it.ask_for_new_note(None, window, cx).unwrap();
        form.update(cx, |it, cx| it.choose(new_note::Target::New, window, cx));
    });
    let found = fields(&fixture, cx);
    for name in ["Title", "Name of the course"] {
        assert!(found.iter().any(|it| it.starts_with(name)), "{found:?}");
    }
    nameless.extend(found.into_iter().filter(|it| it.starts_with('?')));
    nameless.extend(unreachable(&fixture, cx));
    assert!(nameless.is_empty(), "{nameless:#?}");
}

#[gpui_kit::test]
fn a_screen_reader_can_press_the_lists_of_the_settings(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "")], cx);
    fixture.update(cx, Workspace::open_preferences);
    let names = [
        "Appearance: Same as system",
        "Light theme: Ream Light",
        "Dark theme: Ream Dark",
        "Font of the source text: Usual",
    ];
    let nodes = nodes(&fixture, cx);
    for name in names {
        let node = nodes.iter().find(|it| it["aria"]["label"] == name);
        let actions = node.unwrap()["aria"]["on_action"].as_array().unwrap();
        assert!(actions.iter().any(|it| it == "Click"), "{name}");
    }
    // The mouse and the keyboard still open them.
    let has_dark = |cx: &mut TestAppContext| {
        let labels = labels(&fixture, "MenuItem", cx);
        labels.iter().any(|it| it.contains("Dark"))
    };
    assert!(!has_dark(cx));
    cx.update_window(fixture.window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find_all("choice")[0].bounds().center();
        let (button, click_count) = (MouseButton::Left, 1);
        let down = MouseDownEvent {
            button,
            position: place,
            click_count,
            ..Default::default()
        };
        let up = MouseUpEvent {
            button,
            position: place,
            click_count,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(has_dark(cx), "{:?}", labels(&fixture, "MenuItem", cx));
    for key in ["down", "down", "down", "enter"] {
        fixture.press(key, cx);
    }
    cx.update(|cx| assert_eq!(cx.global::<Settings>().appearance, Appearance::Dark));
    // Each has its own focus: the keys open the one that Tab went to.
    let list = |cx: &mut TestAppContext| labels(&fixture, "MenuItem", cx);
    for key in ["space", "enter"] {
        fixture.update(cx, |_, window, cx| window.close_all_dialogs(cx));
        fixture.update(cx, Workspace::open_preferences);
        for _ in 0..10 {
            fixture.press("tab", cx);
            fixture.press(key, cx);
            if !list(cx).is_empty() {
                break;
            }
        }
        let found = list(cx);
        assert!(found.iter().any(|it| it == "Dark"), "{key}: {found:?}");
    }
}

#[gpui_kit::test]
fn a_theme_from_a_file_is_in_the_list(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "")], cx);
    let themes = tempfile::tempdir().unwrap();
    let dusk = r#"{"name": "Dusk", "mode": "dark"}"#;
    fs::write(themes.path().join("dusk.json"), dusk).unwrap();
    fs::write(themes.path().join("wrong.json"), "{\n\"txt\": 1}").unwrap();
    cx.update(|cx| crate::themes::own::init(Some(themes.path().into()), cx));
    fixture.update(cx, Workspace::open_preferences);
    // What is wrong is text below the setting, which a search finds.
    let shown = |cx: &mut TestAppContext| {
        let nodes = nodes(&fixture, cx).into_iter();
        let texts = nodes.filter_map(|it| Some(it["aria"]["value"].as_str()?.to_string()));
        texts.collect::<Vec<_>>()
    };
    assert!(shown(cx).iter().any(|it| it == "Dark theme"));
    fixture.type_text("wrong.json", cx);
    let found = shown(cx);
    assert!(found.iter().any(|it| it == "Your own themes"), "{found:?}");
    assert!(!found.iter().any(|it| it == "Dark theme"), "{found:?}");
    fixture.update(cx, |_, window, cx| window.close_all_dialogs(cx));
    fixture.update(cx, Workspace::open_preferences);
    let list = |cx: &mut TestAppContext| labels(&fixture, "MenuItem", cx);
    let mut lists = Vec::new();
    // Tab goes from one list to the next.
    for _ in 0..12 {
        fixture.press("tab", cx);
        fixture.press("space", cx);
        let found = list(cx);
        if !found.is_empty() {
            if found.iter().any(|it| it == "Ream Dark") {
                assert!(found.iter().any(|it| it == "Dusk"), "{found:?}");
                // It is the last one.
                for _ in 0..found.len() {
                    fixture.press("down", cx);
                }
                fixture.press("enter", cx);
                let chosen = cx.update(|cx| cx.global::<Settings>().dark_theme.clone());
                assert_eq!(chosen, "Dusk");
                let is_shown = labels(&fixture, "Button", cx);
                let name = "Dark theme: Dusk";
                assert!(is_shown.iter().any(|it| it == name), "{is_shown:?}");
                return;
            }
            assert!(!found.iter().any(|it| it == "Dusk"), "{found:?}");
            fixture.press("escape", cx);
            lists.push(found);
        }
    }
    panic!("{lists:?}");
}
