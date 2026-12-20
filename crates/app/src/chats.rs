//! Several conversations with AI agents next to each other. Each has an agent
//! of its own, so that they can work at the same time.

use std::path::PathBuf;

use crate::access::Reachable as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, component::ActiveTheme as _, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    chat::{Chat, ChatEvent},
    workspace::Workspace,
};

struct OpenChat {
    chat: Entity<Chat>,
    _subscriptions: [Subscription; 2],
}

pub struct Chats {
    root: PathBuf,
    workspace: WeakEntity<Workspace>,
    /// Never empty.
    chats: Vec<OpenChat>,
    active: usize,
}

impl Chats {
    pub fn new(
        root: PathBuf,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            root,
            workspace,
            chats: Vec::new(),
            active: 0,
        };
        this.add(window, cx);
        this
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Chat> {
        let (root, workspace) = (self.root.clone(), self.workspace.clone());
        let chat = cx.new(|cx| Chat::new(root, workspace, window, cx));
        let subscriptions = [
            cx.observe(&chat, |_, _, cx| cx.notify()),
            cx.subscribe_in(&chat, window, Self::on_event),
        ];
        self.chats.push(OpenChat {
            chat: chat.clone(),
            _subscriptions: subscriptions,
        });
        self.active = self.chats.len() - 1;
        cx.notify();
        chat
    }

    fn on_event(
        &mut self,
        chat: &Entity<Chat>,
        event: &ChatEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ChatEvent::Open(opening) => {
                let choice = chat.read(cx).choice();
                let new = self.add(window, cx);
                if let Some(choice) = choice {
                    new.update(cx, |new, cx| {
                        new.start(&choice, opening.clone(), window, cx);
                    });
                }
                window.focus(&new.focus_handle(cx), cx);
            }
            ChatEvent::Choose => {
                let new = self.add(window, cx);
                window.focus(&new.focus_handle(cx), cx);
            }
            ChatEvent::Close => self.close(chat, window, cx),
        }
    }

    fn close(&mut self, chat: &Entity<Chat>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.chats.iter().position(|it| &it.chat == chat) else {
            return;
        };
        if self.chats.len() == 1 && chat.read(cx).choice().is_none() {
            // There is nothing to close but the panel.
            let workspace = self.workspace.clone();
            return window.defer(cx, move |window, cx| {
                workspace
                    .update(cx, |it, cx| it.toggle_chat(window, cx))
                    .ok();
            });
        }
        self.chats.remove(index);
        if self.chats.is_empty() {
            self.add(window, cx);
        } else if self.active > index || self.active == self.chats.len() {
            self.active -= 1;
        }
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    /// Shows a conversation, for example because it needs an answer.
    pub fn select(&mut self, chat: &Entity<Chat>, cx: &mut Context<Self>) {
        if let Some(index) = self.chats.iter().position(|it| &it.chat == chat) {
            self.active = index;
            cx.notify();
        }
    }

    pub fn is_working(&self, cx: &App) -> bool {
        self.chats.iter().any(|it| it.chat.read(cx).is_working())
    }

    #[cfg(test)]
    pub fn all(&self) -> Vec<Entity<Chat>> {
        self.chats.iter().map(|it| it.chat.clone()).collect()
    }

    #[cfg(test)]
    pub fn active(&self) -> &Entity<Chat> {
        &self.chats[self.active].chat
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tabs: Vec<_> = self
            .chats
            .iter()
            .enumerate()
            .map(|(index, open)| {
                let chat = open.chat.read(cx);
                let is_active = index == self.active;
                let mark = if chat.needs_answer() {
                    Some(theme.warning)
                } else if chat.is_working() {
                    Some(theme.info)
                } else {
                    None
                };
                div()
                    .id(("chat", index))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .max_w(px(150.))
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .reachable(Role::Tab, chat.title(), cx)
                    .aria_selected(is_active)
                    .text_color(theme.muted_foreground)
                    .when(is_active, |tab| {
                        tab.bg(theme.muted).text_color(theme.foreground)
                    })
                    .hover(|tab| tab.bg(theme.accent))
                    .children(mark.map(|color| div().flex_none().size_2().rounded_full().bg(color)))
                    .child(div().min_w_0().truncate().child(chat.title()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active = index;
                        window.focus(&this.focus_handle(cx), cx);
                        cx.notify();
                    }))
            })
            .collect();
        div()
            .id("chats")
            .flex()
            .flex_none()
            .gap_1()
            .p_1()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .children(tabs)
    }
}

impl Focusable for Chats {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.chats[self.active].chat.focus_handle(cx)
    }
}

impl Render for Chats {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(self.chats.len() > 1, |panel| {
                panel.child(self.render_tabs(cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.chats[self.active].chat.clone()),
            )
    }
}
