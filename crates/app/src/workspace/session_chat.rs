//! What the people in a session write to each other.

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        input::{InputEvent, Textarea, TextareaState},
    },
    div,
    prelude::FluentBuilder as _,
};

use super::Workspace;
use crate::session::{Session, Stage, color_of};

pub(super) struct SessionChat {
    session: Entity<Session>,
    input: Entity<TextareaState>,
    scroll: ScrollHandle,
    /// How many remarks the user has seen.
    seen: usize,
    /// How many were there when we last scrolled to the end.
    shown: usize,
    _subscriptions: [Subscription; 2],
}

impl SessionChat {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
                .placeholder(tr!("Write to everyone"))
        });
        let subscriptions = [
            cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    this.submit(window, cx);
                }
            }),
            cx.observe(&session, |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            input,
            scroll: ScrollHandle::new(),
            seen: 0,
            shown: 0,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        if !text.trim().is_empty() {
            self.session.update(cx, |it, cx| it.say(&text, cx));
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    pub fn unseen(&self, cx: &App) -> usize {
        self.session.read(cx).remark_count() - self.seen
    }
}

impl Focusable for SessionChat {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for SessionChat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        self.seen = session.remark_count();
        if self.shown != self.seen {
            self.shown = self.seen;
            self.scroll.scroll_to_bottom();
        }
        let theme = cx.theme();
        let rows: Vec<_> = session
            .remarks()
            .iter()
            .map(|remark| {
                let name = if remark.person == session.me() {
                    tr!("You").to_string()
                } else {
                    remark.name.clone()
                };
                div()
                    .text_sm()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(theme.muted_foreground)
                            .child(
                                div()
                                    .size_2()
                                    .flex_none()
                                    .rounded_full()
                                    .bg(color_of(remark.person)),
                            )
                            .child(div().min_w_0().truncate().child(name)),
                    )
                    .child(div().child(remark.text.clone()))
            })
            .collect();
        let is_empty = rows.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(tr!("Session chat")),
            )
            .child(
                div()
                    .id("remarks")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(rows)
                    .when(is_empty, |list| {
                        list.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(tr!("Everyone in the session reads this. It is not saved.")),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .p_3()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Textarea::new(&self.input)))
                    .child(
                        Button::new("say")
                            .small()
                            .label(tr!("Send"))
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }
}

impl Workspace {
    pub(super) fn toggle_session_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.session else {
            return;
        };
        open.chat_is_shown = !open.chat_is_shown;
        if open.chat_is_shown {
            open.chat.read(cx).focus_handle(cx).focus(window, cx);
        } else if let Some(document) = self.active_document() {
            window.focus(&document.read(cx).editor.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Opens the chat, and stands out if there is something new.
    pub(super) fn render_session_chat_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        use gpui_kit::component::{Selectable as _, button::ButtonVariants as _};

        let open = self.session.as_ref()?;
        if open.session.read(cx).stage() != &Stage::Live {
            return None;
        }
        let unseen = if open.chat_is_shown {
            0
        } else {
            open.chat.read(cx).unseen(cx)
        };
        let button = Button::new("session-chat").xsmall();
        let button = if unseen > 0 {
            button
                .primary()
                .label(tr!("Chat: {unseen} new", unseen = unseen))
        } else {
            button
                .ghost()
                .label(tr!("Chat"))
                .selected(open.chat_is_shown)
        };
        Some(button.on_click(cx.listener(|this, _, window, cx| {
            this.toggle_session_chat(window, cx);
        })))
    }
}
