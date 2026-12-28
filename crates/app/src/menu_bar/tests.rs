use gpui_kit::{
    AnyWindowHandle, Menu, MenuItem, TestAppContext, base::Root, size, test::TestWindowExt as _,
};

use super::*;
use crate::{settings::Settings, workspace as ws};

/// A window with only the menu bar, which notes the commands it gets.
struct Holder {
    bar: Entity<MenuBar>,
    focus: FocusHandle,
    seen: Vec<&'static str>,
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("holder")
            .role(Role::Document)
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ws::NewDocument, _, _| this.seen.push("new")))
            .on_action(
                cx.listener(|this, _: &ws::recent::ClearRecent, _, _| this.seen.push("clear")),
            )
            .on_action(cx.listener(|this, _: &ws::ShowSettings, _, _| this.seen.push("settings")))
            .child(self.bar.clone())
    }
}

struct Fixture {
    window: AnyWindowHandle,
    holder: Entity<Holder>,
}

impl Fixture {
    /// A first menu that is far too long for the window.
    fn new(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| crate::init(Settings::default(), cx));
        let mut items = vec![
            MenuItem::action("Save", ws::Save).disabled(true),
            MenuItem::action("New", ws::NewDocument),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Recent").items([
                MenuItem::action("None", ws::Save).disabled(true),
                MenuItem::action("Clear", ws::recent::ClearRecent),
            ])),
        ];
        items.extend((0..40).map(|_| MenuItem::action("Quit", ws::Quit)));
        items.push(MenuItem::action("Settings", ws::ShowSettings));
        let help = [MenuItem::action("New", ws::NewDocument)];
        let menus = [
            Menu::new("File").items(items),
            Menu::new("Help").items(help),
        ];
        let mut holder = None;
        let window = cx.add_window(|window, cx| {
            let menus = menus.into_iter().map(Menu::owned).collect();
            cx.global_mut::<GlobalState>().set_app_menus(menus);
            let view = cx.new(|cx| Holder {
                bar: MenuBar::new(cx),
                focus: cx.focus_handle(),
                seen: Vec::new(),
            });
            view.read(cx).focus.clone().focus(window, cx);
            holder = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.simulate_window_resize(window.into(), size(px(600.), px(400.)));
        cx.run_until_parked();
        Self {
            window: window.into(),
            holder: holder.unwrap(),
        }
    }

    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut MenuBar, &mut Window, &mut Context<MenuBar>) -> R,
    ) -> R {
        let bar = self.holder.read_with(cx, |it, _| it.bar.clone());
        let result = cx
            .update_window(self.window, |_, window, cx| {
                bar.update(cx, |it, cx| f(it, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        result
    }

    fn keys(&self, keys: &[&str], cx: &mut TestAppContext) {
        for key in keys {
            cx.update_window(self.window, |_, window, cx| window.press(key, cx))
                .unwrap();
            cx.run_until_parked();
        }
    }

    fn open(&self, cx: &mut TestAppContext) -> Option<Open> {
        self.update(cx, |it, _, _| it.open)
    }

    fn seen(&self, cx: &mut TestAppContext) -> Vec<&'static str> {
        self.holder.read_with(cx, |it, _| it.seen.clone())
    }

    fn has_focus_back(&self, cx: &mut TestAppContext) -> bool {
        let focus = self.holder.read_with(cx, |it, _| it.focus.clone());
        cx.update_window(self.window, |_, window, _| focus.is_focused(window))
            .unwrap()
    }
}

#[gpui_kit::test]
fn a_screen_reader_presses_what_is_scrolled_out_of_sight(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
    // The menu ends at the edge of the window, and the last item is below it.
    let (menu, last) = fixture.update(cx, |it, _, _| {
        let last = it.items.bounds_for_item(44).unwrap();
        (it.items.bounds(), last)
    });
    assert!(menu.bottom() <= px(400.), "{menu:?}");
    assert!(last.top() > menu.bottom(), "{last:?}");
    fixture.update(cx, |it, window, cx| it.press(44, false, window, cx));
    assert_eq!(fixture.seen(cx), ["settings"]);
    assert_eq!(fixture.open(cx), None);
    assert!(fixture.has_focus_back(cx));
}

/// The items say themselves what pressing them does.
#[gpui_kit::test]
fn items_say_what_they_are(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let window = &mut gpui_kit::VisualTestContext::from_window(fixture.window, cx);
    window.simulate_accessibility_activation();
    fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
    fixture.keys(&["down"], cx);
    let tree = cx.update_window(fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&tree.unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let named = |name: &str, role: &str| {
        let is_it =
            |it: &&serde_json::Value| it["aria"]["label"] == name && it["aria"]["role"] == role;
        nodes.values().find(is_it).unwrap()["aria"].clone()
    };
    let presses = |it: &serde_json::Value| {
        let actions = it["on_action"].as_array();
        actions.is_some_and(|it| it.iter().any(|it| it == "Click"))
    };
    assert!(presses(&named("Settings", "MenuItem")));
    assert!(!presses(&named("Save", "MenuItem")));
    let new = named("New", "MenuItem");
    assert_eq!(new["selected"], true);
    assert_eq!(
        (&new["position_in_set"], &new["size_of_set"]),
        (&2.into(), &44.into())
    );
    // It is where the screen reader is.
    let current = tree["active_descendant_focus"].as_str().unwrap();
    assert_eq!(nodes[current]["aria"]["label"], "New");
}

#[gpui_kit::test]
fn the_keyboard_goes_through_the_menus(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let at = |menu, item, inner| Some(Open { menu, item, inner });
    fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
    // Past what is not available, and past the line.
    fixture.keys(&["down"], cx);
    assert_eq!(fixture.open(cx), at(0, Some(1), None));
    fixture.keys(&["down"], cx);
    assert_eq!(fixture.open(cx), at(0, Some(3), None));
    // Into the submenu and back.
    fixture.keys(&["right"], cx);
    assert_eq!(fixture.open(cx), at(0, Some(3), Some(Some(1))));
    fixture.keys(&["left"], cx);
    assert_eq!(fixture.open(cx), at(0, Some(3), None));
    fixture.keys(&["right", "enter"], cx);
    assert_eq!(fixture.seen(cx), ["clear"]);
    assert_eq!(fixture.open(cx), None);
    // To the other menus, around the end.
    fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
    fixture.keys(&["left"], cx);
    assert_eq!(fixture.open(cx), at(1, None, None));
    fixture.keys(&["right"], cx);
    assert_eq!(fixture.open(cx), at(0, None, None));
    // The last item is scrolled into view.
    fixture.keys(&["up"], cx);
    assert_eq!(fixture.open(cx), at(0, Some(44), None));
    let (menu, last) = fixture.update(cx, |it, _, _| {
        (it.items.bounds(), it.items.bounds_for_item(44).unwrap())
    });
    let top = last.top() + fixture.update(cx, |it, _, _| it.items.offset().y);
    assert!(top < menu.bottom(), "{top:?} {menu:?}");
    fixture.keys(&["escape"], cx);
    assert_eq!(fixture.open(cx), None);
    assert!(fixture.has_focus_back(cx));
    assert_eq!(fixture.seen(cx), ["clear"]);
}

#[gpui_kit::test]
fn what_is_not_available_does_nothing(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
    fixture.update(cx, |it, window, cx| it.press(0, false, window, cx));
    assert!(fixture.open(cx).is_some());
    // The menus changed meanwhile, so what is pressed is no longer there.
    fixture.update(cx, |it, window, cx| it.reload(window, cx));
    fixture.update(cx, |it, window, cx| it.press(44, false, window, cx));
    fixture.update(cx, |it, window, cx| it.open_menu(1, window, cx));
    fixture.update(cx, |it, window, cx| it.press(44, false, window, cx));
    assert!(fixture.seen(cx).is_empty());
}

#[gpui_kit::test]
fn the_mouse_opens_and_closes(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let click = |x: f32, y: f32, cx: &mut TestAppContext| {
        let window = &mut gpui_kit::VisualTestContext::from_window(fixture.window, cx);
        window.simulate_click(gpui_kit::point(px(x), px(y)), Default::default());
        cx.run_until_parked();
    };
    let middle = fixture.update(cx, |it, _, _| it.bar.bounds_for_item(0).unwrap().center());
    let (x, y) = (middle.x.into(), middle.y.into());
    click(x, y, cx);
    assert!(fixture.open(cx).is_some());
    // The second click on the name closes the menu.
    click(x, y, cx);
    assert_eq!(fixture.open(cx), None);
    click(x, y, cx);
    let row = fixture.update(cx, |it, _, _| it.items.bounds_for_item(1).unwrap().center());
    click(row.x.into(), row.y.into(), cx);
    assert_eq!(fixture.seen(cx), ["new"]);
    assert_eq!(fixture.open(cx), None);
    // A click elsewhere closes it too.
    click(x, y, cx);
    click(590., 390., cx);
    assert_eq!(fixture.open(cx), None);
}

/// The submenu is beside the menu, so a press there is outside of the menu.
#[gpui_kit::test]
fn the_mouse_uses_a_submenu(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    // Points at the submenu, and gives where it and its items are.
    let open = |scrolled: f32, cx: &mut TestAppContext| {
        fixture.update(cx, |it, window, cx| it.open_menu(0, window, cx));
        fixture.update(cx, |it, _, cx| {
            it.items.set_offset(gpui_kit::point(px(0.), px(-scrolled)));
            cx.notify();
        });
        let row = fixture.update(cx, |it, _, _| it.items.bounds_for_item(3).unwrap());
        let window = &mut gpui_kit::VisualTestContext::from_window(fixture.window, cx);
        let at = row.center() - gpui_kit::point(px(0.), px(scrolled));
        window.simulate_mouse_move(at, None, Default::default());
        fixture.update(cx, |_, _, _| ());
        fixture.update(cx, |it, _, _| {
            let item = |index| it.inner_items.bounds_for_item(index).unwrap().center();
            (it.inner_items.bounds(), item(0), item(1))
        })
    };
    let click = |at, cx: &mut TestAppContext| {
        let window = &mut gpui_kit::VisualTestContext::from_window(fixture.window, cx);
        window.simulate_click(at, Default::default());
        cx.run_until_parked();
    };
    let is_open = |cx: &mut TestAppContext| fixture.open(cx).is_some_and(|it| it.inner.is_some());

    let (submenu, none, clear) = open(0., cx);
    assert!(is_open(cx));
    // On what is not available, and on the edge.
    click(none, cx);
    assert!(is_open(cx));
    click(submenu.origin + gpui_kit::point(px(2.), px(2.)), cx);
    assert!(is_open(cx));
    click(clear, cx);
    assert_eq!(fixture.seen(cx), ["clear"]);
    assert_eq!(fixture.open(cx), None);

    // Also when the menu has scrolled: the submenu is not cut off by it.
    let (_, _, clear) = open(20., cx);
    click(clear, cx);
    assert_eq!(fixture.seen(cx), ["clear", "clear"]);

    // Outside of both, everything closes.
    open(0., cx);
    assert!(is_open(cx));
    click(gpui_kit::point(px(590.), px(390.)), cx);
    assert_eq!(fixture.open(cx), None);
}
