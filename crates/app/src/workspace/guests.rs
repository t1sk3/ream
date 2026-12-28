//! Who can come back to a project that the user shares, in the dialog for
//! working together.

use gpui_kit::{
    AnyElement, App, Entity, IntoElement, ParentElement as _, Styled as _,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, button::Button, checkbox::Checkbox,
    },
    div,
};
use ream_collab::{Returning, Role};

use crate::{session::Session, settings::Settings};

/// What a choice means, below it.
fn describe(returning: Returning) -> &'static str {
    match returning {
        Returning::Everyone => tr!(
            "The invite stays valid, also the next time you share this project. Whoever you let in \
             before comes in without asking you, and may do what they could do before. You are \
             asked about everyone else."
        ),
        Returning::Friends => tr!(
            "The invite ends with this session. Friends whom you let in before come in without \
             asking you, and may do what they could do before. You are asked about everyone else."
        ),
        Returning::Nobody => {
            tr!("The invite ends with this session, and you are asked about everyone who joins.")
        }
    }
}

/// The choice, for the host.
pub(super) fn render_choice(session: &Entity<Session>, cx: &App) -> Option<AnyElement> {
    let chosen = session.read(cx).returning()?;
    let choices = [
        (Returning::Everyone, tr!("Everyone with the invite")),
        (Returning::Friends, tr!("Only friends")),
        (Returning::Nobody, tr!("Nobody")),
    ];
    let buttons = choices.into_iter().enumerate().map(|(index, (it, label))| {
        let session = session.clone();
        Button::new(("returning", index))
            .small()
            .label(label)
            .selected(it == chosen)
            .on_click(move |_, _, cx| {
                session.update(cx, |session, cx| session.set_returning(it, cx));
            })
    });
    let note = div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(describe(chosen));
    let part = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(tr!("Who can come back later"))
        .child(div().flex().flex_wrap().gap_2().children(buttons))
        .child(note);
    Some(part.into_any_element())
}

/// Whether opening the project is enough next time.
pub(super) fn render_again(session: &Entity<Session>, cx: &App) -> Option<AnyElement> {
    let state = session.read(cx);
    state.returning()?;
    let session = session.clone();
    let choice = Checkbox::new("share-again")
        .label(tr!("Share this project again when I open it"))
        .checked(state.is_shared_again())
        .on_change(move |on: &bool, _, cx| {
            session.update(cx, |session, cx| session.set_shared_again(*on, cx));
        });
    let is_off = cx.global::<Settings>().no_sharing_again;
    let note = if is_off {
        tr!("The settings turn this off for all projects.")
    } else {
        tr!("Closing the project or Ream only pauses. Stop sharing ends it.")
    };
    let note = div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(note);
    let part = div().flex().flex_col().gap_1().child(choice).child(note);
    Some(part.into_any_element())
}

/// Those who can come back but are not here, so that they can be removed too.
pub(super) fn render_away(session: &Entity<Session>, cx: &App) -> Vec<AnyElement> {
    let muted = cx.theme().muted_foreground;
    let away = session.read(cx).away().into_iter().enumerate();
    away.map(|(index, person)| {
        let session = session.clone();
        let state = if person.role == Role::Viewer {
            tr!("not here, may come back to view")
        } else {
            tr!("not here, may come back to edit")
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().truncate().child(person.name))
            .child(div().text_sm().text_color(muted).child(state))
            .child(
                Button::new(("remove-away", index))
                    .small()
                    .label(tr!("Remove"))
                    .on_click(move |_, _, cx| {
                        session.update(cx, |it, cx| it.remove_known(person.key, cx));
                    }),
            )
            .into_any_element()
    })
    .collect()
}
