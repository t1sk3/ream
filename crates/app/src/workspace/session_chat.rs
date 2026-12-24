//! What the people in a session write to each other, live or with a
//! project shared through a folder that others have open too.

use std::collections::BTreeMap;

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

use ream_collab::{Remark, vault::nearby::Talker};

use super::Workspace;
use crate::session::{Session, Stage, color_of};

/// Where the remarks come from and go to.
#[derive(Clone)]
pub(super) enum Talk {
    Session(Entity<Session>),
    Folder(Entity<FolderTalk>),
}

impl Talk {
    fn remarks(&self, cx: &App) -> Vec<Remark> {
        match self {
            Self::Session(it) => it.read(cx).remarks().to_vec(),
            Self::Folder(it) => it.read(cx).remarks.clone(),
        }
    }

    fn me(&self, cx: &App) -> u64 {
        match self {
            Self::Session(it) => it.read(cx).me(),
            Self::Folder(it) => it.read(cx).me,
        }
    }

    fn count(&self, cx: &App) -> usize {
        match self {
            Self::Session(it) => it.read(cx).remark_count(),
            Self::Folder(it) => it.read(cx).count,
        }
    }

    fn say(&self, text: &str, cx: &mut App) {
        match self {
            Self::Session(it) => it.update(cx, |it, cx| it.say(text, cx)),
            Self::Folder(it) => it.update(cx, |it, cx| it.say(text, cx)),
        }
    }
}

/// A file of the project, and a selection in it in bytes.
pub(super) type FolderPlace = (String, usize, usize);

/// Carets and remarks of others who have a project open that is shared
/// through a folder.
pub(super) struct FolderTalk {
    talker: Talker,
    /// Our writer in the vault, which tells us apart.
    pub me: u64,
    pub name: String,
    remarks: Vec<Remark>,
    pub count: usize,
    /// Their name, and a file of the project with a selection in bytes.
    pub carets: BTreeMap<u64, (String, Option<FolderPlace>)>,
    /// What they know of ours.
    sent: Option<FolderPlace>,
}

/// Older remarks are forgotten.
const KEPT_REMARKS: usize = 200;

impl FolderTalk {
    pub fn new(talker: Talker, me: u64, name: String) -> Self {
        Self {
            talker,
            me,
            name,
            remarks: Vec::new(),
            count: 0,
            carets: BTreeMap::new(),
            sent: None,
        }
    }

    fn say(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.trim().to_string();
        self.talker.say(self.name.clone(), text.clone());
        let (person, name) = (self.me, self.name.clone());
        self.hear(Remark { person, name, text }, cx);
    }

    pub fn hear(&mut self, remark: Remark, cx: &mut Context<Self>) {
        let text: String = remark
            .text
            .chars()
            .filter(|it| *it == '\n' || !it.is_control())
            .collect();
        if text.trim().is_empty() {
            return;
        }
        self.remarks.push(Remark { text, ..remark });
        if self.remarks.len() > KEPT_REMARKS {
            self.remarks.remove(0);
        }
        self.count += 1;
        cx.notify();
    }

    /// Tells the others where we are, if that changed.
    pub fn send_caret(&mut self, place: Option<FolderPlace>) {
        if self.sent != place {
            self.sent.clone_from(&place);
            self.talker.caret(self.name.clone(), place);
        }
    }

    pub fn has_talk(&self) -> bool {
        self.count > 0 || !self.carets.is_empty()
    }
}

pub(super) struct SessionChat {
    talk: Talk,
    input: Entity<TextareaState>,
    scroll: ScrollHandle,
    /// How many remarks the user has seen.
    seen: usize,
    /// How many were there when we last scrolled to the end.
    shown: usize,
    _subscriptions: [Subscription; 2],
}

impl SessionChat {
    pub fn new(talk: Talk, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
            match &talk {
                Talk::Session(it) => cx.observe(it, |_, _, cx| cx.notify()),
                Talk::Folder(it) => cx.observe(it, |_, _, cx| cx.notify()),
            },
        ];
        Self {
            talk,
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
            self.talk.say(&text, cx);
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    pub fn unseen(&self, cx: &App) -> usize {
        self.talk.count(cx) - self.seen
    }
}

impl Focusable for SessionChat {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for SessionChat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.seen = self.talk.count(cx);
        let (remarks, me) = (self.talk.remarks(cx), self.talk.me(cx));
        if self.shown != self.seen {
            self.shown = self.seen;
            self.scroll.scroll_to_bottom();
        }
        let theme = cx.theme();
        let rows: Vec<_> = remarks
            .iter()
            .map(|remark| {
                let name = if remark.person == me {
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
        if self.sharing.session.is_none() {
            return self.toggle_folder_chat(window, cx);
        }
        let Some(open) = &mut self.sharing.session else {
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

    /// With others who have a project open that is shared through a folder.
    fn toggle_folder_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        let Some(talk) = sealed.talk.clone() else {
            return;
        };
        let chat = sealed
            .chat
            .get_or_insert_with(|| cx.new(|cx| SessionChat::new(Talk::Folder(talk), window, cx)))
            .clone();
        sealed.chat_is_shown = !sealed.chat_is_shown;
        if sealed.chat_is_shown {
            chat.read(cx).focus_handle(cx).focus(window, cx);
        } else if let Some(document) = self.active_document() {
            window.focus(&document.read(cx).editor.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// The chat that is shown beside the text, if any.
    pub(super) fn shown_talk(&self) -> Option<Entity<SessionChat>> {
        match (&self.sharing.session, &self.sharing.sealed) {
            (Some(open), _) => open.chat_is_shown.then(|| open.chat.clone()),
            (None, Some(sealed)) => sealed.chat.clone().filter(|_| sealed.chat_is_shown),
            _ => None,
        }
    }

    /// Opens the chat, and stands out if there is something new.
    pub(super) fn render_session_chat_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        use gpui_kit::component::{Selectable as _, button::ButtonVariants as _};

        let (unseen, is_shown) = match (&self.sharing.session, &self.sharing.sealed) {
            (Some(open), _) => {
                if open.session.read(cx).stage() != &Stage::Live {
                    return None;
                }
                (open.chat.read(cx).unseen(cx), open.chat_is_shown)
            }
            (None, Some(sealed)) => {
                let talk = sealed.talk.as_ref()?.read(cx);
                if sealed.people == 0 && !talk.has_talk() {
                    return None;
                }
                let unseen = match &sealed.chat {
                    Some(chat) => chat.read(cx).unseen(cx),
                    None => talk.count,
                };
                (unseen, sealed.chat_is_shown)
            }
            _ => return None,
        };
        let unseen = if is_shown { 0 } else { unseen };
        let button = Button::new("session-chat").xsmall();
        let button = if unseen > 0 {
            button
                .primary()
                .label(tr!("Chat: {unseen} new", unseen = unseen))
        } else {
            button.ghost().label(tr!("Chat")).selected(is_shown)
        };
        Some(button.on_click(cx.listener(|this, _, window, cx| {
            this.toggle_session_chat(window, cx);
        })))
    }
}
