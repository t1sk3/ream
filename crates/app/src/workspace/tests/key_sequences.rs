//! Shortcuts of several keys after each other.

use super::*;
use crate::shortcuts;

const SAVE: &str = "ream::Save";
const BOLD: &str = "editor::Bold";

fn chosen(shortcuts: &[(&str, &str)]) -> Settings {
    let mut settings = Settings::default();
    for (name, keys) in shortcuts {
        settings
            .shortcuts
            .insert(name.to_string(), keys.to_string());
    }
    settings
}

/// A file with `text` in it, and these shortcuts.
fn with_keys(shortcuts: &[(&str, &str)], cx: &mut TestAppContext) -> Fixture {
    let fixture = Fixture::with_settings(chosen(shortcuts), &[("note.txt", "text")], cx);
    fixture.open("note.txt", cx);
    fixture
}

fn waiting(fixture: &Fixture, cx: &mut TestAppContext) -> Option<String> {
    fixture.update(cx, |_, window, _| shortcuts::waiting(window))
}

fn text(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    fixture.press(key!("s"), cx);
    fixture.disk("note.txt")
}

/// Only one, so that Ctrl+S still saves.
const KEYS: [(&str, &str); 1] = [("editor::DuplicateLineDown", key!("k d"))];

#[gpui_kit::test]
fn the_second_key_runs_the_command(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    fixture.press(key!("k"), cx);
    assert!(waiting(&fixture, cx).is_some());
    fixture.press("d", cx);
    assert_eq!(waiting(&fixture, cx), None);
    assert_eq!(text(&fixture, cx), "text\ntext");
}

#[gpui_kit::test]
fn waiting_takes_as_long_as_needed(cx: &mut TestAppContext) {
    let three = [("editor::DuplicateLineDown", key!("k d e"))];
    let fixture = with_keys(&three, cx);
    for key in [key!("k"), "d"] {
        fixture.press(key, cx);
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert!(waiting(&fixture, cx).is_some());
    }
    fixture.press("e", cx);
    assert_eq!(text(&fixture, cx), "text\ntext");
}

#[gpui_kit::test]
fn other_keys_are_not_lost(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    fixture.press(key!("k"), cx);
    fixture.type_text("x", cx);
    assert_eq!(waiting(&fixture, cx), None);
    // Without the first key, the second one is text at once.
    fixture.type_text("d", cx);
    assert_eq!(text(&fixture, cx), "xdtext");
}

#[gpui_kit::test]
fn escape_ends_the_wait(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    fixture.press(key!("k"), cx);
    fixture.press("escape", cx);
    assert_eq!(waiting(&fixture, cx), None);
    fixture.type_text("d", cx);
    assert_eq!(text(&fixture, cx), "dtext");
}

#[gpui_kit::test]
fn a_click_ends_the_wait(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    fixture.press(key!("k"), cx);
    cx.update_window(fixture.window, |_, window, cx| {
        window.click("input-state", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(waiting(&fixture, cx), None);
    fixture.type_text("d", cx);
    // The click put the caret behind the text.
    assert_eq!(text(&fixture, cx), "textd");
}

#[gpui_kit::test]
fn the_first_key_does_nothing_by_itself(cx: &mut TestAppContext) {
    // The text field itself indents with this key.
    let keys = [("editor::DuplicateLineDown", key!("] d"))];
    let fixture = with_keys(&keys, cx);
    fixture.press(key!("]"), cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    fixture.type_text("x", cx);
    assert_eq!(text(&fixture, cx), "xtext");
}

#[gpui_kit::test]
fn vim_leaves_the_second_key_alone(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    cx.update(|cx| cx.global_mut::<Settings>().vim = true);
    fixture.press(key!("k"), cx);
    fixture.press("d", cx);
    fixture.press(key!("k"), cx);
    // Not the second key of a shortcut, so it is for Vim.
    fixture.press("x", cx);
    assert_eq!(waiting(&fixture, cx), None);
    let text = text(&fixture, cx);
    assert_eq!(text.len(), "text\ntext".len() - 1, "{text}");
}

#[gpui_kit::test]
fn many_commands_share_a_first_key(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    let keys = |second: &str| {
        let os = cx.update(|cx| cx.platform_info().os);
        [key!("k"), second].map(|it| gpui_kit::Keystroke::parse_with_os(it, os).unwrap())
    };
    let (for_save, for_bold) = (keys("a"), keys("b"));
    cx.update(|cx| {
        assert!(shortcuts::set(SAVE, &for_save, cx).unwrap().is_empty());
        assert!(shortcuts::set(BOLD, &for_bold, cx).unwrap().is_empty());
        // Older versions of Ream read this form too.
        assert_eq!(cx.global::<Settings>().shortcuts[SAVE], key!("k a"));
        let shown = shortcuts::keys_of(SAVE, cx);
        assert_eq!(shown, [shortcuts::display(&for_save)]);
        let label = shortcuts::label("Save", &crate::workspace::Save, cx);
        assert_eq!(label, format!("Save  [{}]", shown[0]));
    });
    fixture.press(key!("k"), cx);
    fixture.press("d", cx);
    fixture.press(key!("k"), cx);
    fixture.press("a", cx);
    assert_eq!(fixture.disk("note.txt"), "text\ntext");
}

#[gpui_kit::test]
fn recording_says_what_clashes(cx: &mut TestAppContext) {
    let fixture = with_keys(&KEYS, cx);
    let preferences = fixture.update(cx, |_, _, cx| {
        preferences::Preferences::for_test(cx.weak_entity(), cx)
    });
    let press = |keys: &[&str], cx: &mut TestAppContext| {
        for key in keys {
            fixture.press(key, cx);
        }
        preferences.read_with(cx, |it, _| it.note().unwrap_or_default().to_string())
    };
    let record = |name: &'static str, keys: &[&str], cx: &mut TestAppContext| {
        preferences.update(cx, |it, _| it.record(name));
        press(keys, cx)
    };
    let of = |name: &str, cx: &mut TestAppContext| cx.update(|cx| shortcuts::keys_of(name, cx));

    // One is the beginning of the other, both ways.
    let note = record(SAVE, &[key!("k")], cx);
    assert!(note.contains("Longer shortcuts start") && note.contains("Duplicate Line"));
    let note = press(&["backspace", key!("b")], cx);
    assert!(note.contains("the keys of: Bold"), "{note}");
    let note = press(&["x"], cx);
    assert!(note.contains("first keys are the shortcut of: Bold"));
    // Nothing changes before it is saved.
    let before = of(SAVE, cx);
    press(&["escape"], cx);
    assert_eq!(of(SAVE, cx), before);
    assert_eq!(of(BOLD, cx).len(), 1);

    let note = record(SAVE, &[key!("b"), "x", "enter"], cx);
    assert_eq!(note, "Bold now has no shortcut.");
    assert!(of(BOLD, cx).is_empty());
    assert_ne!(of(SAVE, cx), before);

    // Its own keys come back, and take the longer ones away.
    let lost = cx.update(|cx| shortcuts::reset(BOLD, cx));
    assert_eq!(lost, [SAVE]);

    // Alt writes letters on some keyboards.
    let note = record(SAVE, &["alt-j", "x"], cx);
    assert!(note.starts_with("Several keys"), "{note}");
    let note = record(SAVE, &[key!("k"), "a", "b", "c", "d"], cx);
    assert!(note.contains("at most 4"), "{note}");
}

#[gpui_kit::test]
fn keys_that_the_user_chose_come_before_ours(cx: &mut TestAppContext) {
    // As if Ctrl+B were new in this version of Ream.
    let fixture = with_keys(&[("editor::DuplicateLineDown", key!("b"))], cx);
    fixture.press(key!("b"), cx);
    assert_eq!(text(&fixture, cx), "text\ntext");
    cx.update(|cx| assert!(shortcuts::keys_of(BOLD, cx).is_empty()));
}

#[gpui_kit::test]
fn bad_settings_do_no_harm(cx: &mut TestAppContext) {
    let keys = [
        (SAVE, "ctrl-k nonsense-x"),
        ("ream::NotThere", key!("k q")),
        // Written by hand: the shorter one cannot work.
        (BOLD, key!("j")),
        ("editor::DuplicateLineDown", key!("j d")),
    ];
    let fixture = with_keys(&keys, cx);
    cx.update(|cx| {
        assert!(shortcuts::keys_of(SAVE, cx).is_empty());
        assert!(shortcuts::keys_of(BOLD, cx).is_empty());
    });
    fixture.press(key!("j"), cx);
    fixture.press("d", cx);
    fixture.press("ctrl-tab", cx);
    fixture.type_text("x", cx);
    assert_eq!(fixture.disk("note.txt"), "text");
}
