//! People the user worked with before, in the dialog for working together.

use gpui_kit::{
    App, Context, Entity, IntoElement, ParentElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
};
use ream_collab::{Friend, PersonKey};

use super::sharing::{SharingPanel, Start};
use crate::{session::Session, settings::Settings};

/// Changes the list, also for a running session.
fn change_friends(
    session: Option<&Entity<Session>>,
    cx: &mut App,
    change: impl FnOnce(&mut Vec<Friend>),
) {
    Settings::update(cx, |settings| change(&mut settings.friends));
    if let Some(session) = session {
        session.update(cx, |it, cx| it.use_friends(cx));
    }
    cx.refresh_windows();
}

pub(super) fn is_friend(key: PersonKey, cx: &App) -> bool {
    let friends = &cx.global::<Settings>().friends;
    friends.iter().any(|it| it.key == key)
}

/// Tells who is asking. People choose their names themselves, so a name alone
/// proves nothing.
pub(super) fn describe(key: Option<PersonKey>, cx: &App) -> String {
    let friends = &cx.global::<Settings>().friends;
    match friends.iter().find(|it| Some(it.key) == key) {
        Some(friend) => tr!("Your friend {name}", name = friend.name),
        None => tr!("Not in your friends list").into(),
    }
}

/// Offered for people who can be recognized next time.
pub(super) fn add_button(
    person: u64,
    session: &Entity<Session>,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let friend = session.read(cx).as_friend(person)?;
    if is_friend(friend.key, cx) {
        return None;
    }
    let session = session.clone();
    Some(
        Button::new(("add-friend", person))
            .small()
            .label(tr!("Add friend"))
            .tooltip(tr!(
                "Once you have added each other, you can ask to join their projects without an \
                 invite, and they yours"
            ))
            .on_click(move |_, _, cx| {
                let friend = friend.clone();
                change_friends(Some(&session), cx, |friends| friends.push(friend));
            }),
    )
}

impl SharingPanel {
    pub(super) fn render_friends(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let friends = cx.global::<Settings>().friends.clone();
        if friends.is_empty() {
            return None;
        }
        let rows: Vec<_> = friends
            .into_iter()
            .enumerate()
            .map(|(index, friend)| {
                let key = friend.key;
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(friend.name.clone()),
                    )
                    .child(
                        Button::new(("forget-friend", index))
                            .small()
                            .ghost()
                            .label(tr!("Remove"))
                            .on_click(move |_, _, cx| {
                                change_friends(None, cx, |it| it.retain(|it| it.key != key));
                            }),
                    )
                    .child(
                        Button::new(("join-friend", index))
                            .small()
                            .label(tr!("Ask to join"))
                            .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
                                this.start(Start::Friend(friend.clone()), window, cx);
                            })),
                    )
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr!(
                            "Join a friend who is sharing a project. You need no invite."
                        )),
                )
                .children(rows),
        )
    }
}
