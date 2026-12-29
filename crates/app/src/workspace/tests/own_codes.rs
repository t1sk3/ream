//! Short codes of the user's own: using them, and changing them in the
//! settings.

use std::collections::BTreeMap;

use ream_language::short_codes::Where;

use super::*;
use crate::settings::OwnCode;

fn own(place: Where, typst: &str, latex: &str) -> OwnCode {
    OwnCode {
        name: String::new(),
        place,
        typst: typst.into(),
        latex: latex.into(),
    }
}

fn text(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    fixture.workspace.read_with(cx, |this, cx| {
        this.active_document().unwrap().read(cx).text(cx)
    })
}

fn draw(fixture: &Fixture, cx: &mut TestAppContext) {
    cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn codes(cx: &mut TestAppContext) -> BTreeMap<String, OwnCode> {
    cx.update(|cx| cx.global::<Settings>().short_codes.clone())
}

#[gpui_kit::test]
fn own_codes_work_at_once_in_open_documents(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", ""), ("b.tex", "")], cx);
    fixture.open("b.tex", cx);
    fixture.open("a.typ", cx);
    fixture.type_text("é  see pf", cx);
    let proof = own(
        Where::Text,
        "$x$\n  #proof[$1]",
        "$x$\r\n\\begin{proof}\n\t$1\n\\end{proof}$0",
    );
    cx.update(|cx| {
        Settings::update(cx, |it| {
            it.short_codes.insert("pf".into(), proof);
        });
    });
    fixture.press("tab", cx);
    fixture.type_text("one", cx);
    fixture.press("tab", cx);
    fixture.type_text(".", cx);
    assert_eq!(text(&fixture, cx), "é  see $x$\n  #proof[one].");
    for _ in 0..2 {
        fixture.press(key!("z"), cx);
    }
    assert_eq!(text(&fixture, cx), "é  see pf");

    fixture.open("b.tex", cx);
    fixture.type_text("  pf", cx);
    fixture.press("tab", cx);
    fixture.type_text("two", cx);
    let latex = "  $x$\n  \\begin{proof}\n    two\n  \\end{proof}";
    assert_eq!(text(&fixture, cx), latex);

    // Gone again.
    cx.update(|cx| Settings::update(cx, |it| it.short_codes.clear()));
    fixture.press("tab", cx);
    fixture.type_text(" pf", cx);
    fixture.press("tab", cx);
    assert!(text(&fixture, cx).starts_with(&format!("{latex} pf")));
}

#[gpui_kit::test]
fn own_codes_are_in_the_list(cx: &mut TestAppContext) {
    let mut settings = Settings::default();
    let codes = [
        // Not translated, and instead of the one of Ream.
        ("def", own(Where::Text, "Mine: $1", "")),
        ("tex", own(Where::Text, "", "Only there")),
        ("zz", own(Where::Formula, "zeta", "\\zeta")),
    ];
    settings.short_codes = codes.map(|(code, it)| (code.to_string(), it)).into();
    let fixture = Fixture::with_settings(settings, &[("a.typ", "")], cx);
    fixture.open("a.typ", cx);
    fixture.update(cx, Workspace::pick_short_code);
    let shown: Vec<_> = nodes(&fixture, cx)
        .iter()
        .flat_map(|it| ["label", "value"].map(|name| it["aria"][name].as_str().map(String::from)))
        .flatten()
        .collect();
    let all = shown.join("\n");
    assert!(all.contains("Mine: …"), "{all}");
    assert!(all.contains("Theorem"), "{all}");
    assert!(!all.contains("Definition"), "{all}");
    assert!(!all.contains("Only there"), "{all}");
    fixture.type_text("zeta", cx);
    fixture.press("enter", cx);
    draw(&fixture, cx);
    assert_eq!(text(&fixture, cx), "$zeta$");
}

/// Only the page with the short codes.
struct CodesPage(Entity<preferences::Preferences>);

impl gpui_kit::Render for CodesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let page = preferences::Preferences::short_codes(&self.0, cx);
        gpui_kit::component::setting::Settings::new("codes").page(page)
    }
}

fn open_page(fixture: &mut Fixture, cx: &mut TestAppContext) {
    let preferences = fixture.update(cx, |_, _, cx| {
        preferences::Preferences::for_test(cx.weak_entity(), cx)
    });
    let window = cx.add_window(|window, cx| {
        let page = cx.new(|cx| {
            cx.observe(&preferences, |_, _, cx| cx.notify()).detach();
            CodesPage(preferences)
        });
        Root::new(page, window, cx)
    });
    fixture.window = window.into();
    cx.run_until_parked();
}

fn has(fixture: &Fixture, words: &str, cx: &mut TestAppContext) -> bool {
    let nodes = nodes(fixture, cx);
    let mut texts = nodes
        .iter()
        .flat_map(|it| ["label", "value"].map(|name| it["aria"][name].as_str()));
    texts.any(|it| it.is_some_and(|it| it.contains(words)))
}

/// The name of what has the focus.
fn focused(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    let mut cx = gpui_kit::VisualTestContext::from_window(fixture.window, cx);
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json()
    });
    let json: serde_json::Value = serde_json::from_str(&json.unwrap()).unwrap();
    let focus = json["gpui_focus"].as_str().unwrap_or_default();
    let label = &json["nodes"][focus]["aria"]["label"];
    label.as_str().unwrap_or_default().to_string()
}

/// Goes to the button with this name with Tab, and presses it.
fn press_button(fixture: &Fixture, name: &str, cx: &mut TestAppContext) {
    let mut seen = Vec::new();
    for _ in 0..30 {
        let found = focused(fixture, cx);
        if found == name {
            fixture.press("enter", cx);
            draw(fixture, cx);
            return;
        }
        seen.push(found);
        fixture.press("tab", cx);
    }
    panic!("Tab does not reach {name}: {seen:?}");
}

fn is_open(fixture: &Fixture, cx: &mut TestAppContext) -> bool {
    cx.update_window(fixture.window, |_, window, cx| window.has_active_dialog(cx))
        .unwrap()
}

#[gpui_kit::test]
fn codes_are_added_changed_and_removed_with_the_keyboard(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new(&[("a.txt", "")], cx);
    open_page(&mut fixture, cx);
    assert_eq!(unreachable(&fixture, cx), Vec::<String>::new());
    press_button(&fixture, "Add a short code", cx);
    assert!(is_open(&fixture, cx));
    assert_eq!(focused(&fixture, cx), "Code");
    assert_eq!(unreachable(&fixture, cx), Vec::<String>::new());

    // Nothing wrong is kept.
    fixture.press("enter", cx);
    assert!(has(&fixture, "Type a code first", cx));
    fixture.type_text("a b", cx);
    assert!(!has(&fixture, "Type a code first", cx));
    fixture.press("enter", cx);
    assert!(has(&fixture, "no spaces", cx));
    fixture.press(key!("a"), cx);
    fixture.type_text("def", cx);
    fixture.press("enter", cx);
    assert!(has(&fixture, "Type a text for Typst", cx));
    assert!(codes(cx).is_empty());

    fixture.press("tab", cx);
    assert_eq!(focused(&fixture, cx), "Name, if you like");
    fixture.type_text("My definition", cx);
    press_button(&fixture, "Anywhere", cx);
    press_button(&fixture, "In text", cx);
    for _ in 0..3 {
        fixture.press("tab", cx);
    }
    assert_eq!(focused(&fixture, cx), "Text for Typst");
    fixture.type_text("*Def* $1", cx);
    fixture.press("enter", cx);
    fixture.type_text("$x$", cx);
    assert!(has(&fixture, "*Def* …\n$x$", cx));
    assert!(has(
        &fixture,
        "This goes before Ream's own def: Definition.",
        cx
    ));
    fixture.press("tab", cx);
    assert_eq!(focused(&fixture, cx), "Text for LaTeX");
    press_button(&fixture, "Save", cx);
    assert!(!is_open(&fixture, cx));
    let mine = OwnCode {
        name: "My definition".into(),
        ..own(Where::Text, "*Def* $1\n$x$", "")
    };
    assert_eq!(codes(cx)["def"], mine);
    assert!(has(&fixture, "def — My definition", cx));

    // The same code again.
    press_button(&fixture, "Add a short code", cx);
    fixture.type_text("def", cx);
    fixture.press("enter", cx);
    assert!(has(&fixture, "You already have the code def.", cx));
    press_button(&fixture, "Cancel", cx);
    assert!(!is_open(&fixture, cx));

    // Another code for it, saved from any field.
    press_button(&fixture, "Change def", cx);
    fixture.press(key!("a"), cx);
    fixture.type_text("->", cx);
    fixture.press(key!("enter"), cx);
    assert!(!is_open(&fixture, cx));
    assert_eq!(
        codes(cx).into_iter().collect::<Vec<_>>(),
        [("->".into(), mine)]
    );

    press_button(&fixture, "Remove ->", cx);
    assert!(codes(cx).is_empty());
    assert_eq!(focused(&fixture, cx), "Put back ->");
    fixture.press("enter", cx);
    assert_eq!(codes(cx).len(), 1);
    assert_eq!(focused(&fixture, cx), "Remove ->");
}

#[gpui_kit::test]
fn the_window_for_a_code_closes_and_leaves_the_settings_open(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "")], cx);
    fixture.update(cx, Workspace::open_preferences);
    fixture.update(cx, |_, window, cx| {
        crate::workspace::own_codes::open(None, window, cx);
    });
    fixture.type_text("eg", cx);
    fixture.press("shift-tab", cx);
    fixture.press("tab", cx);
    assert_eq!(focused(&fixture, cx), "Code");
    for _ in 0..5 {
        fixture.press("tab", cx);
    }
    assert_eq!(focused(&fixture, cx), "Text for Typst");
    fixture.type_text("for example", cx);
    fixture.press(key!("enter"), cx);
    assert_eq!(codes(cx)["eg"], own(Where::Text, "for example", ""));
    assert!(is_open(&fixture, cx));
    assert!(!has(&fixture, "Text for Typst", cx));
    fixture.press("escape", cx);
    assert!(!is_open(&fixture, cx));
}
