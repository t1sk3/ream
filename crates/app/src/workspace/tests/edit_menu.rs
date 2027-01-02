//! Which items of *Edit* are grey.

use gpui_kit::{MenuItem, base::input::Copy};

use super::*;
use crate::{menus, menus::EditState};

const NOTHING: [&str; 0] = [];

impl Fixture {
    /// Those of the four items that can be used now.
    fn usable(&self, cx: &mut TestAppContext) -> Vec<&'static str> {
        cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        let state = self.workspace.read_with(cx, |it, _| it.menu_state.clone());
        let menus = cx.update(|cx| menus::native(&state.unwrap(), cx));
        let mut items = menus.into_iter().flat_map(|it| it.items);
        let names = ["Undo", "Redo", "Cut", "Copy"];
        let mut usable = Vec::new();
        for name in names {
            let item =
                items.find(|it| matches!(it, MenuItem::Action { name: it, .. } if *it == name));
            let Some(MenuItem::Action {
                action, disabled, ..
            }) = item
            else {
                panic!("no {name}");
            };
            // This is all that macOS asks.
            let is_usable = if cfg!(target_os = "macos") {
                cx.update_window(self.window, |_, window, cx| {
                    window.is_action_available(action.as_ref(), cx)
                })
                .unwrap()
            } else {
                !disabled
            };
            if is_usable {
                usable.push(name);
            }
        }
        usable
    }
}

#[gpui_kit::test]
fn undo_and_redo_follow_the_history_of_the_document(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "text"), ("b.txt", "other")], cx);
    assert_eq!(fixture.usable(cx), NOTHING);
    fixture.open("a.txt", cx);
    assert_eq!(fixture.usable(cx), NOTHING);

    fixture.type_text("new ", cx);
    assert_eq!(fixture.usable(cx), ["Undo"]);
    fixture.press(key!("z"), cx);
    assert_eq!(fixture.usable(cx), ["Redo"]);
    fixture.press(key!("shift-z"), cx);
    assert_eq!(fixture.usable(cx), ["Undo"]);

    // Each document has its own.
    fixture.open("b.txt", cx);
    assert_eq!(fixture.usable(cx), NOTHING);
    fixture.open("a.txt", cx);
    assert_eq!(fixture.usable(cx), ["Undo"]);
}

#[gpui_kit::test]
fn cut_and_copy_need_a_selection(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "text")], cx);
    fixture.open("a.txt", cx);
    fixture.press(key!("a"), cx);
    assert_eq!(fixture.usable(cx), ["Cut", "Copy"]);
    fixture.press("right", cx);
    assert_eq!(fixture.usable(cx), NOTHING);

    // Of a text that only others may change, there is only a copy to take.
    fixture.press(key!("a"), cx);
    fixture.update(cx, |this, _, cx| {
        let editor = this.tabs.documents[0].document.read(cx).editor.clone();
        editor.update(cx, |it, cx| it.set_read_only(true, cx));
    });
    assert_eq!(fixture.usable(cx), ["Copy"]);
}

#[gpui_kit::test]
fn other_fields_keep_their_commands(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "text")], cx);
    fixture.open("a.txt", cx);
    assert_eq!(fixture.usable(cx), NOTHING);

    // The line number has a history that Ream cannot see.
    fixture.update(cx, |this, window, cx| this.ask_for_line(window, cx));
    assert_eq!(fixture.usable(cx), ["Undo", "Redo"]);
    fixture.type_text("12", cx);
    fixture.press(key!("a"), cx);
    assert_eq!(fixture.usable(cx), ["Undo", "Redo", "Cut", "Copy"]);
    fixture.press(key!("x"), cx);
    let taken = cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(taken.as_deref(), Some("12"));
}

#[gpui_kit::test]
fn an_open_menu_is_about_the_text(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "text")], cx);
    fixture.open("a.txt", cx);
    fixture.press(key!("a"), cx);
    fixture.usable(cx);
    let bar = fixture.workspace.read_with(cx, |it, _| it.menu_bar.clone());
    cx.update_window(fixture.window, |_, window, cx| {
        bar.update(cx, |it, cx| it.open_first(window, cx));
    })
    .unwrap();
    fixture.usable(cx);
    // It has the focus now, and must not close by itself.
    assert!(bar.read_with(cx, |it, _| it.is_open()));
    let edit = fixture
        .workspace
        .read_with(cx, |it, _| it.menu_state.as_ref().unwrap().edit);
    let selected = EditState {
        can_cut: true,
        can_copy: true,
        ..EditState::default()
    };
    assert_eq!(edit, selected);
}

#[gpui_kit::test]
fn grey_items_show_their_keys(cx: &mut TestAppContext) {
    Fixture::new(&[], cx);
    cx.update(|cx| {
        let Some(grey) = crate::shortcuts::Unavailable::instead_of(&Copy) else {
            panic!("no stand-in");
        };
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let keys = |action: &dyn gpui_kit::Action| {
            let first = keymap.bindings_for_action(action).next();
            first.map(|it| format!("{:?}", it.keystrokes()))
        };
        assert!(keys(&Copy).is_some());
        if cfg!(target_os = "macos") {
            assert_eq!(keys(&grey), keys(&Copy));
        }
    });
}
