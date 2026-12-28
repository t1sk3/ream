//! Takes up the way in which the open folder was shared last time, and keeps
//! trying when that does not work at once.

use std::{
    hash::{BuildHasher as _, Hasher as _, RandomState},
    net::IpAddr,
    path::Path,
    time::Duration,
};

use gpui_kit::{
    Context, SharedString, Task, Window,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};
use ream_collab::{Reach, local_addresses};

use super::Workspace;
use crate::{session, settings::Settings};

const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(300);

/// Longer and longer, up to a limit.
pub(super) struct Pauses(Duration);

impl Pauses {
    pub fn new() -> Self {
        Self(FIRST_PAUSE)
    }

    /// A little shorter or longer than planned, so that many who lost the
    /// same connection do not all come back in the same moment.
    pub fn next(&mut self) -> Duration {
        let pause = self.0;
        self.0 = (pause * 2).min(LONGEST_PAUSE);
        let random = RandomState::new().build_hasher().finish();
        pause.mul_f64(0.75 + (random % 1000) as f64 / 2000.)
    }
}

/// How the open folder goes on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// It belongs to a server.
    Server,
    /// The user shares it.
    Sharing,
    /// Someone else shares it.
    Joined,
}

/// The open folder goes on by itself, now or after a pause.
pub(super) struct Return {
    pub way: Way,
    pauses: Pauses,
    /// Why it did not work last time.
    told: Option<SharedString>,
    waiting: Option<Task<()>>,
}

impl Return {
    pub fn new(way: Way) -> Self {
        Self {
            way,
            pauses: Pauses::new(),
            told: None,
            waiting: None,
        }
    }

    pub fn stop_waiting(&mut self) {
        self.waiting = None;
    }

    /// It worked, so the next loss is a new one.
    pub fn start_anew(&mut self) {
        self.pauses = Pauses::new();
        self.told = None;
    }

    /// Whether this reason is news.
    pub fn tells(&mut self, reason: &SharedString) -> bool {
        self.told.replace(reason.clone()).as_ref() != Some(reason)
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }
}

impl Workspace {
    /// After the folder was opened, or a pause.
    pub(super) fn go_on_sharing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_membership();
        self.return_to_server(false, window, cx);
        if self.sharing.returning.is_none() && self.sharing.session.is_none() {
            self.join_again(window, cx);
        }
        if self.sharing.returning.is_none() && self.sharing.session.is_none() {
            self.share_again(window, cx);
        }
    }

    /// How the open folder is to be shared without being asked, if it is. It
    /// is not when others get it in another way, which would share it twice.
    fn wants_sharing(&self, cx: &gpui_kit::App) -> Option<Reach> {
        let folder = self.folder.as_ref()?;
        let settings = cx.global::<Settings>();
        let is_off = settings.no_sharing_again || settings.name.is_empty();
        if is_off || self.has_other_way(folder, cx) {
            return None;
        }
        session::shared_before(&self.sharing.store, folder)
    }

    /// Whether the project in `folder` is on a server or in a shared folder.
    pub(super) fn has_other_way(&self, folder: &Path, cx: &gpui_kit::App) -> bool {
        let settings = cx.global::<Settings>();
        self.sharing.sealed.is_some()
            || settings.sealed.iter().any(|it| it.folder == folder)
            || settings
                .server_projects
                .iter()
                .any(|it| it.folder == folder)
    }

    fn share_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reach) = self.wants_sharing(cx) else {
            return;
        };
        let name = cx.global::<Settings>().name.clone();
        if let Err(error) = self.share_with(self.setup(&name, true), reach, window, cx) {
            // Such as when another Ream has it open, which shares it.
            self.status = tr!(
                "This project is not shared again: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
            cx.notify();
        }
    }

    /// Others can join from now on.
    pub(super) fn is_open_to_others(&mut self, is_again: bool) {
        self.sharing.returning = None;
        if is_again {
            self.status = tr!(
                "This project is shared again, as last time. Stop sharing in the status bar ends \
                 that."
            )
            .into();
        }
    }

    /// Tries again after a pause, if the folder goes on by itself.
    pub(super) fn try_later(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Way> {
        if self.sharing.returning.is_none() {
            self.read_membership();
            let way = if self.membership(cx).is_some() {
                Way::Joined
            } else {
                self.wants_sharing(cx).map(|_| Way::Sharing)?
            };
            self.sharing.returning = Some(Return::new(way));
        }
        let Some(returning) = &mut self.sharing.returning else {
            return None;
        };
        let way = Some(returning.way);
        let pause = returning.pauses.next();
        returning.waiting = Some(cx.spawn_in(window, async move |this, cx| {
            wait_or_network(pause, cx).await;
            this.update_in(cx, |this, window, cx| this.try_now(window, cx))
                .ok();
        }));
        way
    }

    pub(super) fn try_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sharing.session.is_some() {
            return;
        }
        Settings::look_again(cx);
        match self.sharing.returning.as_ref().map(|it| it.way) {
            Some(Way::Server) => self.return_to_server(true, window, cx),
            Some(Way::Joined) => self.join_again(window, cx),
            Some(Way::Sharing) => {
                // The pauses go on where they were.
                self.share_again(window, cx);
                if self.sharing.session.is_none() {
                    self.sharing.returning = None;
                }
            }
            None => {}
        }
    }

    /// Instead of the people, while there is no connection.
    pub(super) fn render_returning(&self, cx: &mut Context<Self>) -> Option<Button> {
        let returning = self.sharing.returning.as_ref()?;
        if !returning.is_waiting() {
            return None;
        }
        let label = match returning.way {
            Way::Server => tr!("Server not reached").to_string(),
            Way::Sharing => tr!("Not shared at the moment").to_string(),
            Way::Joined => {
                let label = self.waiting_label();
                let button = Button::new("people").xsmall().ghost().label(label);
                let open = cx.listener(|this, _, window, cx| this.open_sharing(window, cx));
                return Some(button.on_click(open));
            }
        };
        Some(
            Button::new("people")
                .xsmall()
                .ghost()
                .label(label)
                .tooltip(tr!("Ream keeps trying. Click to try now."))
                .on_click(cx.listener(|this, _, window, cx| this.try_now(window, cx))),
        )
    }

    /// Ends sharing until the user shares the project again. Closing it only
    /// pauses.
    pub(super) fn stop_sharing(&mut self, cx: &mut Context<Self>) {
        if self.waits_to_share()
            && let Some(folder) = &self.folder
        {
            session::stop_sharing(&self.sharing.store, folder);
            self.sharing.returning = None;
            self.status = tr!("The session ended. Everyone keeps their copy.").into();
            cx.notify();
            return;
        }
        let session = self.sharing.session.as_ref().map(|it| it.session.clone());
        let problem = session.and_then(|it| it.update(cx, |it, _| it.stop_for_good()));
        self.end_session(cx);
        if let Some(problem) = problem {
            self.status = problem;
            cx.notify();
        }
    }

    /// The connection was lost, and sharing goes on after a pause.
    fn waits_to_share(&self) -> bool {
        let returning = self.sharing.returning.as_ref();
        self.sharing.session.is_none()
            && returning.is_some_and(|it| it.way == Way::Sharing && it.is_waiting())
    }

    /// While others can join, or soon can, so that it is never far away.
    pub(super) fn render_stop(&self, cx: &mut Context<Self>) -> Option<Button> {
        let is_shared = self.sharing.session.as_ref().is_some_and(|it| {
            let session = it.session.read(cx);
            session.is_host() && !session.is_handing_over()
        });
        if !is_shared && !self.waits_to_share() {
            return None;
        }
        Some(
            Button::new("stop-sharing")
                .xsmall()
                .ghost()
                .label(tr!("Stop sharing"))
                .tooltip(tr!(
                    "Nobody can join any more, until you share the project again"
                ))
                .on_click(cx.listener(|this, _, _, cx| this.stop_sharing(cx))),
        )
    }
}

/// How often to look whether the network is back.
const STEP: Duration = Duration::from_secs(10);

/// Waits this long, or until the computer is on a network again or on another
/// one.
async fn wait_or_network(pause: Duration, cx: &gpui_kit::AsyncApp) {
    let mut waited = Duration::ZERO;
    let mut before = local_addresses();
    while waited < pause {
        let step = STEP.min(pause - waited);
        cx.background_executor().timer(step).await;
        waited += step;
        if has_come_back(&mut before, local_addresses()) {
            break;
        }
    }
}

fn has_come_back(before: &mut Vec<IpAddr>, now: Vec<IpAddr>) -> bool {
    let is_new = !now.is_empty() && *before != now;
    *before = now;
    is_new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_that_returns_is_noticed() {
        let home: IpAddr = "10.0.0.2".parse().unwrap();
        let train: IpAddr = "172.16.0.9".parse().unwrap();
        let mut before = vec![home];
        assert!(!has_come_back(&mut before, vec![home]));
        assert!(!has_come_back(&mut before, vec![]));
        assert!(!has_come_back(&mut before, vec![]));
        assert!(has_come_back(&mut before, vec![home]));
        assert!(!has_come_back(&mut before, vec![home]));
        assert!(has_come_back(&mut before, vec![train]));
    }

    #[test]
    fn pauses_grow_up_to_a_limit() {
        let mut pauses = Pauses::new();
        let first = pauses.next();
        assert!(first >= FIRST_PAUSE.mul_f64(0.75) && first <= FIRST_PAUSE.mul_f64(1.25));
        let later: Vec<_> = (0..50).map(|_| pauses.next()).collect();
        let last = &later[40..];
        assert!(last.iter().all(|it| *it >= LONGEST_PAUSE.mul_f64(0.75)));
        assert!(last.iter().all(|it| *it <= LONGEST_PAUSE.mul_f64(1.25)));
        assert!(last.iter().any(|it| it != &last[0]));
    }
}
