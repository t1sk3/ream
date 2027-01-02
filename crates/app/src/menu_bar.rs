//! The menus in the window, for Windows and Linux.
//!
//! The menu bar of the interface library is not used here. It presses what a
//! screen reader asks for with a click in the middle of it, which misses the
//! items that a long menu has scrolled out of sight, such as *Settings…* and
//! *Quit*. Here an item knows itself that it is pressed.

use std::rc::Rc;

use gpui_kit::{
    AccessibleAction, Action, Anchor, AnyElement, App, AppContext as _, ClickEvent, Context,
    Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    OwnedMenu, OwnedMenuItem, ParentElement as _, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, anchored,
    base::{
        A11yDisabledExt as _, POPUP_PRIORITY,
        actions::{Cancel, Confirm, SelectDown, SelectLeft, SelectRight, SelectUp},
    },
    component::{
        ActiveTheme as _, GlobalState, Icon, IconName, Selectable as _, Sizable as _,
        ThemeStyled as _,
        button::{Button, ButtonVariants as _},
        kbd::Kbd,
    },
    deferred, div,
    prelude::FluentBuilder as _,
    px, rems, transparent_white,
};

/// The interface library has the keys for this, such as the arrows.
const KEYS: &str = "PopupMenu";

/// What is open. A menu is one or two deep: a submenu has no submenus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Open {
    menu: usize,
    item: Option<usize>,
    /// The submenu of `item` is open, with this item chosen in it.
    inner: Option<Option<usize>>,
}

pub struct MenuBar {
    menus: Rc<[OwnedMenu]>,
    open: Option<Open>,
    focus: FocusHandle,
    /// What had the focus before a menu opened. Commands go there.
    before: Option<FocusHandle>,
    bar: ScrollHandle,
    items: ScrollHandle,
    inner_items: ScrollHandle,
}

impl MenuBar {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            menus: GlobalState::global(cx).app_menus().into(),
            open: None,
            focus: cx.focus_handle(),
            before: None,
            bar: ScrollHandle::new(),
            items: ScrollHandle::new(),
            inner_items: ScrollHandle::new(),
        })
    }

    #[cfg(test)]
    pub fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(0, window, cx);
    }

    /// While it is, the focus is here and not in the text.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Shows the menus as they are now. An open menu closes, because its items
    /// may have moved.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus = GlobalState::global(cx).app_menus().into();
        self.close(window, cx);
        cx.notify();
    }

    fn open_menu(&mut self, menu: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.is_none() {
            self.before = window.focused(cx);
        }
        self.open = Some(Open {
            menu,
            item: None,
            inner: None,
        });
        self.items = ScrollHandle::new();
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn toggle(&mut self, menu: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.is_some_and(|open| open.menu == menu) {
            self.close(window, cx);
        } else {
            self.open_menu(menu, window, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.take().is_none() {
            return;
        }
        // A command may have moved the focus already.
        if let Some(before) = self.before.take()
            && self.focus.is_focused(window)
        {
            before.focus(window, cx);
        }
        cx.notify();
    }

    /// The submenu is beside the menu, not in it.
    fn is_in_submenu(&self, event: &MouseDownEvent) -> bool {
        let is_open = self.open.is_some_and(|open| open.inner.is_some());
        is_open && self.inner_items.bounds().contains(&event.position)
    }

    fn items_of(&self, open: Open) -> &[OwnedMenuItem] {
        self.menus.get(open.menu).map_or(&[], |menu| &menu.items)
    }

    fn inner_items_of(&self, open: Open) -> &[OwnedMenuItem] {
        let item = open.item.and_then(|item| self.items_of(open).get(item));
        match item {
            Some(OwnedMenuItem::Submenu(menu)) => &menu.items,
            _ => &[],
        }
    }

    /// Points at an item of the menu, or with `inner` of the open submenu.
    fn choose(&mut self, item: usize, inner: bool, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        if inner {
            open.inner = Some(Some(item));
        } else if open.item != Some(item) {
            open.item = Some(item);
            open.inner = None;
        }
        cx.notify();
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(open) = self.open else { return };
        let (items, current, scroll) = match open.inner {
            Some(current) => (self.inner_items_of(open), current, &self.inner_items),
            None => (self.items_of(open), open.item, &self.items),
        };
        if let Some(next) = next_item(items, current, back) {
            scroll.scroll_to_item(next);
            self.choose(next, open.inner.is_some(), cx);
        }
    }

    fn turn(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open else { return };
        if back && open.inner.is_some() {
            self.open = Some(Open {
                inner: None,
                ..open
            });
            cx.notify();
        } else if !back && open.inner.is_none() && !self.inner_items_of(open).is_empty() {
            self.open_inner(cx);
        } else {
            let count = self.menus.len();
            let step = if back { count - 1 } else { 1 };
            self.open_menu((open.menu + step) % count, window, cx);
        }
    }

    fn open_inner(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.open else { return };
        let first = next_item(self.inner_items_of(open), None, false);
        self.inner_items = ScrollHandle::new();
        self.open = Some(Open {
            inner: Some(first),
            ..open
        });
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open else { return };
        match (open.item, open.inner) {
            (_, Some(Some(item))) => self.press(item, true, window, cx),
            (Some(item), None) => self.press(item, false, window, cx),
            _ => {}
        }
    }

    /// Does what an item is for, wherever it is on the screen.
    fn press(&mut self, item: usize, inner: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(item, inner, cx);
        let Some(open) = self.open else { return };
        let items = if inner {
            self.inner_items_of(open)
        } else {
            self.items_of(open)
        };
        match items.get(item) {
            Some(OwnedMenuItem::Action {
                action,
                disabled: false,
                ..
            }) => {
                let action = action.boxed_clone();
                if let Some(before) = &self.before {
                    before.focus(window, cx);
                }
                window.dispatch_action(action, cx);
                self.close(window, cx);
            }
            Some(OwnedMenuItem::Submenu(_)) => self.open_inner(cx),
            _ => {}
        }
    }

    fn render_menu(&self, menu: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let name: SharedString = self.menus[menu].name.clone();
        let open = self.open.filter(|open| open.menu == menu);
        div()
            .id(menu)
            .relative()
            .flex_none()
            .child(
                Button::new("menu")
                    .small()
                    .py_0p5()
                    .compact()
                    .ghost()
                    .label(name.clone())
                    .open(open.is_some())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            // Do not drag the window.
                            window.prevent_default();
                            cx.stop_propagation();
                            this.toggle(menu, window, cx);
                        }),
                    )
                    // With the mouse, it opened already.
                    .on_click(cx.listener(move |this, event, window, cx| {
                        if !matches!(event, ClickEvent::Mouse(_)) {
                            this.toggle(menu, window, cx);
                        }
                    })),
            )
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                if *hovered && this.open.is_some_and(|open| open.menu != menu) {
                    this.open_menu(menu, window, cx);
                }
            }))
            .children(open.map(|open| {
                let popup = self
                    .render_items(name, open, false, window, cx)
                    .track_focus(&self.focus)
                    .key_context(KEYS)
                    .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.step(true, cx)))
                    .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.step(false, cx)))
                    .on_action(cx.listener(|this, _: &SelectLeft, window, cx| {
                        this.turn(true, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &SelectRight, window, cx| {
                        this.turn(false, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &Confirm, window, cx| {
                        this.confirm(window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close(window, cx)))
                    .on_mouse_down_out(cx.listener(move |this, event, window, cx| {
                        if this.is_in_submenu(event) {
                            return;
                        }
                        // After the click itself: on the name of the menu, that
                        // closes it, and it must not open again.
                        cx.defer_in(window, move |this, window, cx| {
                            if this.open.is_some_and(|open| open.menu == menu) {
                                this.close(window, cx);
                            }
                        });
                    }));
                let place = anchored().snap_to_window_with_margin(px(8.));
                deferred(place.child(div().pt_1().child(popup))).with_priority(POPUP_PRIORITY)
            }))
            .into_any_element()
    }

    /// The items of the open menu, or with `inner` of its open submenu.
    fn render_items(
        &self,
        name: SharedString,
        open: Open,
        inner: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let (items, chosen, scroll) = if inner {
            (
                self.inner_items_of(open),
                open.inner.flatten(),
                &self.inner_items,
            )
        } else {
            (self.items_of(open), open.item, &self.items)
        };
        let is_item = |it: &&OwnedMenuItem| !matches!(it, OwnedMenuItem::Separator);
        let count = items.iter().filter(is_item).count();
        let has_checks = items
            .iter()
            .any(|it| matches!(it, OwnedMenuItem::Action { checked: true, .. }));
        let mut position = 0;
        let rows = items.iter().enumerate().map(|(index, item)| {
            if !is_item(&item) {
                return div()
                    .flex_none()
                    .my_0p5()
                    .mx_neg_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .into_any_element();
            }
            position += 1;
            let is_chosen = chosen == Some(index);
            // One item is where a screen reader is: the innermost.
            let is_current = is_chosen && (inner || open.inner.is_none());
            let row = self.render_item(index, item, (is_chosen, inner), has_checks, window, cx);
            row.aria_position_in_set(position)
                .aria_size_of_set(count)
                .when(is_current, |row| row.aria_active_descendant())
                .when(is_chosen && !inner && open.inner.is_some(), |row| {
                    let OwnedMenuItem::Submenu(menu) = item else {
                        return row;
                    };
                    let items = self.render_items(menu.name.clone(), open, true, window, cx);
                    let place = anchored()
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.));
                    // Next to the row, with its first item at the same height.
                    let place = place.child(div().pl_1().child(items));
                    let place = deferred(place).with_priority(POPUP_PRIORITY + 1);
                    row.child(div().absolute().left_full().top(px(-4.)).child(place))
                })
                .a11y_disabled(is_disabled(item))
                .into_any_element()
        });
        let rows: Vec<_> = rows.collect();
        let height = window.viewport_size().height - px(72.);
        div()
            .id(if inner { "submenu" } else { "items" })
            .role(Role::Menu)
            .aria_label(name)
            .occlude()
            .popover_style(cx)
            .flex()
            .flex_col()
            .gap_y_0p5()
            .p_1()
            .min_w(rems(8.))
            .max_w(rems(31.25))
            .max_h(height.max(px(120.)))
            .overflow_y_scroll()
            .track_scroll(scroll)
            .children(rows)
    }

    fn render_item(
        &self,
        index: usize,
        item: &OwnedMenuItem,
        (is_chosen, inner): (bool, bool),
        has_checks: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let (name, checked) = match item {
            OwnedMenuItem::Action { name, checked, .. } => (name.clone().into(), *checked),
            OwnedMenuItem::Submenu(menu) => (menu.name.clone(), false),
            _ => (SharedString::default(), false),
        };
        let theme = cx.theme();
        let is_disabled = is_disabled(item);
        div()
            .id(index)
            .role(Role::MenuItem)
            .aria_label(name.clone())
            .aria_selected(is_chosen)
            .when(checked, |row| row.aria_toggled(Toggled::True))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_x_1()
            .h(rems(1.625))
            .px_2()
            .text_sm()
            .rounded(theme.radius.min(px(8.)))
            .when(is_disabled, |row| row.text_color(theme.muted_foreground))
            .when(is_chosen && !is_disabled, |row| {
                row.bg(theme.accent).text_color(theme.accent_foreground)
            })
            .when(has_checks, |row| {
                let icon = if checked {
                    Icon::new(IconName::Check)
                } else {
                    Icon::empty()
                };
                row.child(icon.xsmall())
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .truncate()
                    .child(name),
            )
            .children(self.shortcut(item, window))
            .when(matches!(item, OwnedMenuItem::Submenu(_)), |row| {
                row.aria_expanded(is_chosen && self.open.is_some_and(|open| open.inner.is_some()))
                    .child(Icon::new(IconName::ChevronRight).xsmall())
            })
            .when(!is_disabled, |row| {
                let this = cx.weak_entity();
                row.on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.choose(index, inner, cx);
                        // A submenu opens when it is pointed at.
                        if let Some(open) = this.open
                            && open.inner.is_none()
                            && !this.inner_items_of(open).is_empty()
                        {
                            this.open = Some(Open {
                                inner: Some(None),
                                ..open
                            });
                        }
                    }
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.press(index, inner, window, cx);
                }))
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    this.update(cx, |this, cx| this.press(index, inner, window, cx))
                        .ok();
                })
            })
    }

    fn shortcut(&self, item: &OwnedMenuItem, window: &Window) -> Option<impl IntoElement> {
        let OwnedMenuItem::Action { action, .. } = item else {
            return None;
        };
        let action: &dyn Action = action.as_ref();
        let keys = (self.before.as_ref())
            .and_then(|before| Kbd::binding_for_action_in(action, before, window))
            .or_else(|| Kbd::binding_for_action_in(action, &self.focus, window))
            .or_else(|| Kbd::global_binding_for_action(action, window))?;
        let keys = keys.p_0().flex_nowrap().border_0().bg(transparent_white());
        Some(div().flex_none().pl_3().child(keys))
    }
}

fn is_disabled(item: &OwnedMenuItem) -> bool {
    match item {
        OwnedMenuItem::Action { disabled, .. } => *disabled,
        OwnedMenuItem::Submenu(menu) => menu.disabled,
        _ => true,
    }
}

/// The next item that can be chosen, around the end.
fn next_item(items: &[OwnedMenuItem], current: Option<usize>, back: bool) -> Option<usize> {
    let count = items.len();
    let start = match (current, back) {
        (Some(current), _) => current,
        (None, false) => count.checked_sub(1)?,
        (None, true) => 0,
    };
    (1..=count)
        .map(|step| if back { count - step } else { step })
        .map(|step| (start + step) % count)
        .find(|index| !is_disabled(&items[*index]))
}

impl Render for MenuBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menus: Vec<_> = (0..self.menus.len())
            .map(|menu| self.render_menu(menu, window, cx))
            .collect();
        div()
            .id("menu-bar")
            .role(Role::MenuBar)
            .aria_label(tr!("Menus"))
            .size_full()
            .flex()
            .items_center()
            .gap_x_1()
            .overflow_x_scroll()
            .track_scroll(&self.bar)
            .children(menus)
    }
}

#[cfg(test)]
mod tests;
