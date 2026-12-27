//! For a guest: going on with a project that someone else hosts, whenever
//! they have it open.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
    },
    div,
};
use ream_collab::Membership;

use super::{
    Workspace,
    again::{Return, Way},
    git_panel::ago,
    sharing::SharingPanel,
};
use crate::{
    session::{Expected, Session, forget_membership, membership_of, save_membership},
    settings::Settings,
};

/// How long ago the others' changes came last.
fn heard(member: &Membership) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |it| it.as_secs());
    ago(now as i64, member.heard as i64)
}

impl Workspace {
    /// Has to be called when the open folder or what is remembered about it
    /// may have changed.
    pub(super) fn read_membership(&mut self) {
        let folder = self.folder.as_ref();
        self.sharing.member = folder.and_then(|it| membership_of(&self.sharing.store, it));
    }

    /// The project of someone else that the open folder is a copy of, if it
    /// is to go on with it.
    pub(super) fn membership(&self, cx: &App) -> Option<Membership> {
        let folder = self.folder.as_ref()?;
        if self.has_other_way(folder, cx) || cx.global::<Settings>().name.is_empty() {
            return None;
        }
        self.sharing.member.clone().filter(|it| !it.only_by_hand)
    }

    /// Looks whether the host is there, if the user wants that.
    pub(super) fn join_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_membership();
        match self.membership(cx) {
            Some(member) => self.join_as(&member, window, cx),
            None => self.sharing.returning = None,
        }
    }

    /// Looks whether the host is there, because the user asks for it.
    pub(super) fn look_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_membership();
        let member = self.sharing.member.clone();
        if let Some(member) = member.filter(|_| self.sharing.session.is_none()) {
            self.join_as(&member, window, cx);
        }
    }

    fn join_as(&mut self, member: &Membership, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        if !member.only_by_hand {
            self.sharing
                .returning
                .get_or_insert_with(|| Return::new(Way::Joined));
        }
        let name = cx.global::<Settings>().name.clone();
        let setup = self.setup(&name, true);
        let expected = Expected {
            root,
            project: Some(member.project),
        };
        if let Err(error) = self.join_with(&member.door, setup, Some(expected), window, cx) {
            self.sharing.returning = None;
            self.status = tr!(
                "Ream cannot go on with this shared project: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
            cx.notify();
        }
    }

    /// Whether Ream goes on with the open project by itself, for the user who
    /// changes that while it waits.
    pub(super) fn set_going_on(
        &mut self,
        is_on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_membership();
        if let Some(member) = &mut self.sharing.member {
            member.only_by_hand = !is_on;
            save_membership(&self.sharing.store, member);
        }
        if self.sharing.session.is_none() {
            self.sharing.returning = None;
            if is_on {
                self.join_again(window, cx);
            }
        }
        cx.notify();
    }

    /// Ends going on with the open project, until the user joins again.
    fn stop_waiting_for_host(&mut self, cx: &mut Context<Self>) {
        if let Some(folder) = &self.folder {
            forget_membership(&self.sharing.store, folder);
        }
        self.sharing.member = None;
        self.sharing.returning = None;
        cx.notify();
    }

    /// What the status bar says while the host is not there.
    pub(super) fn waiting_label(&self) -> String {
        match &self.sharing.member {
            Some(member) => tr!(
                "Waiting for the host, last changes {time}",
                time = heard(member)
            ),
            None => tr!("Waiting for the host").into(),
        }
    }

    /// Next to it, while Ream waits.
    pub(super) fn render_look_now(&self, cx: &mut Context<Self>) -> Option<Button> {
        let returning = self.sharing.returning.as_ref()?;
        if returning.way != Way::Joined || !returning.is_waiting() {
            return None;
        }
        Some(
            Button::new("look-now")
                .xsmall()
                .ghost()
                .label(tr!("Look now"))
                .tooltip(tr!("Look whether the host is there"))
                .on_click(cx.listener(|this, _, window, cx| this.try_now(window, cx))),
        )
    }
}

impl SharingPanel {
    /// For a copy of a project that someone else hosts, while they are not
    /// there or Ream does not look for them.
    pub(super) fn render_waiting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let workspace = self.workspace.read(cx);
        let folder = workspace.folder.as_ref()?;
        if workspace.has_other_way(folder, cx) {
            return None;
        }
        let member = workspace.sharing.member.as_ref()?;
        let is_on = !member.only_by_hand;
        let label = if is_on {
            tr!(
                "This is your copy of a project that someone else shares. Ream looks now and then \
                 whether they have it open. The last changes of the others came {time}.",
                time = heard(member)
            )
        } else {
            tr!(
                "This is your copy of a project that someone else shares. The last changes of the \
                 others came {time}.",
                time = heard(member)
            )
        };
        let entity = self.workspace.clone();
        let choice = Checkbox::new("go-on")
            .label(tr!("Go on with this project when I open it"))
            .checked(is_on)
            .on_change(move |on: &bool, window, cx| {
                entity.update(cx, |it, cx| it.set_going_on(*on, window, cx));
            });
        let (look, stop) = (self.workspace.clone(), self.workspace.clone());
        let buttons = div()
            .flex()
            .gap_2()
            .child(
                Button::new("look-now")
                    .small()
                    .label(tr!("Look now"))
                    .on_click(move |_, window, cx| {
                        look.update(cx, |it, cx| it.look_now(window, cx));
                    }),
            )
            .child(
                Button::new("leave-project")
                    .small()
                    .ghost()
                    .label(tr!("Leave the project"))
                    .tooltip(tr!("Ream does not go on with it. You keep your copy"))
                    .on_click(move |_, _, cx| {
                        stop.update(cx, Workspace::stop_waiting_for_host);
                    }),
            );
        let part = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(choice)
            .child(buttons)
            .child(div().border_t_1().border_color(cx.theme().border));
        Some(part.into_any_element())
    }
}

/// The choice for a guest, during a session.
pub(super) fn render_going_on(session: &gpui_kit::Entity<Session>, cx: &App) -> Option<AnyElement> {
    let is_on = session.read(cx).is_going_on()?;
    let session = session.clone();
    let choice = Checkbox::new("go-on")
        .label(tr!("Go on with this project when I open it"))
        .checked(is_on)
        .on_change(move |on: &bool, _, cx| {
            session.update(cx, |session, cx| session.set_going_on(*on, cx));
        });
    let note = div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(tr!(
            "Closing the project or Ream only pauses. Leave ends it."
        ));
    let part = div().flex().flex_col().gap_1().child(choice).child(note);
    Some(part.into_any_element())
}
