//! Projects that are shared again when they are opened. These sessions use
//! the network of this computer, and a store of their own.

use std::{path::PathBuf, time::Duration};

use gpui_kit::TestAppContext;
use ream_collab::{Guestbook, Reach, SharedProject};

use super::{Fixture, Workspace};
use crate::{
    session::{Stage, shared_before},
    settings::{ServerProject, Settings},
};

pub(super) struct Shared {
    pub fixture: Fixture,
    pub root: PathBuf,
    /// Another project, to open instead.
    pub other: tempfile::TempDir,
    /// Of Ream itself.
    pub data: tempfile::TempDir,
}

impl Shared {
    pub fn new(cx: &mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        let data = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.name = "Ada".into();
        let fixture = Fixture::with_settings(settings, &[("a.txt", "one")], cx);
        fixture.update(cx, |this, _, _| {
            this.sharing.store = data.path().join("sessions");
        });
        Self {
            root: fixture.folder.path().canonicalize().unwrap(),
            fixture,
            other: tempfile::tempdir().unwrap(),
            data,
        }
    }

    pub fn share(&self, cx: &mut TestAppContext) {
        self.fixture.update(cx, |this, window, cx| {
            let setup = this.setup("Ada", false);
            this.share_with(setup, Reach::LocalNetwork, window, cx)
                .unwrap();
        });
        self.wait(cx, "session", is_live);
    }

    pub fn wait(
        &self,
        cx: &mut TestAppContext,
        what: &str,
        done: impl Fn(&Workspace, &gpui_kit::App) -> bool,
    ) {
        for _ in 0..3000 {
            cx.run_until_parked();
            if self.fixture.workspace.read_with(cx, &done) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no {what}");
    }

    pub fn close(&self, cx: &mut TestAppContext) {
        let other = self.other.path().to_path_buf();
        self.fixture
            .update(cx, |this, window, cx| this.open_folder(other, window, cx));
    }

    pub fn open(&self, cx: &mut TestAppContext) {
        let root = self.root.clone();
        self.fixture
            .update(cx, |this, window, cx| this.open_folder(root, window, cx));
    }

    /// Whether opening it would share it again.
    pub fn stays_shared(&self) -> bool {
        shared_before(&self.data.path().join("sessions"), &self.root).is_some()
    }

    pub fn is_shared(&self, cx: &TestAppContext) -> bool {
        self.fixture
            .workspace
            .read_with(cx, |this, _| this.sharing.session.is_some())
    }

    pub fn status(&self, cx: &TestAppContext) -> String {
        self.fixture
            .workspace
            .read_with(cx, |this, _| this.status.to_string())
    }
}

pub(super) fn is_live(this: &Workspace, cx: &gpui_kit::App) -> bool {
    let open = this.sharing.session.as_ref();
    open.is_some_and(|it| *it.session.read(cx).stage() == Stage::Live)
}

#[gpui_kit::test]
fn opening_a_shared_project_shares_it_again(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    // Nothing starts that the user did not share.
    assert!(!shared.is_shared(cx));
    shared.share(cx);
    let invite = |cx: &mut TestAppContext| {
        shared.fixture.workspace.read_with(cx, |this, cx| {
            let session = &this.sharing.session.as_ref().unwrap().session;
            session.read(cx).invite().unwrap().clone()
        })
    };
    let first = invite(cx);
    // Closing it is a pause.
    shared.close(cx);
    assert!(!shared.is_shared(cx));
    assert!(shared.stays_shared());
    shared.open(cx);
    shared.wait(cx, "session", is_live);
    assert!(shared.status(cx).contains("shared again"));
    // Its end depends on the addresses of the moment.
    assert_eq!(first[..60], invite(cx)[..60]);

    // Stopping ends it, also for later.
    shared
        .fixture
        .update(cx, |this, _, cx| this.stop_sharing(cx));
    assert!(!shared.is_shared(cx));
    shared.close(cx);
    shared.open(cx);
    assert!(!shared.is_shared(cx));
}

#[gpui_kit::test]
fn sharing_again_can_be_turned_off(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    shared.share(cx);
    let set = |is_on: bool, cx: &mut TestAppContext| {
        shared.fixture.update(cx, |this, _, cx| {
            let session = this.sharing.session.as_ref().unwrap().session.clone();
            session.update(cx, |it, cx| it.set_shared_again(is_on, cx));
        });
    };
    set(false, cx);
    shared.close(cx);
    shared.open(cx);
    assert!(!shared.is_shared(cx));
    shared.share(cx);
    set(true, cx);
    shared.close(cx);

    // For all projects.
    let all = |is_off: bool, cx: &mut TestAppContext| {
        cx.update(|cx| Settings::update(cx, |it| it.no_sharing_again = is_off));
    };
    all(true, cx);
    shared.open(cx);
    assert!(!shared.is_shared(cx));
    all(false, cx);
    shared.close(cx);
    shared.open(cx);
    assert!(shared.is_shared(cx));
}

#[gpui_kit::test]
fn what_another_ream_ended_counts_here(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    let path = shared.data.path().join("settings.json");
    let kept = shared.root.clone();
    cx.update(|cx| {
        cx.set_global(Settings::load(Some(path.clone())).0);
        Settings::update(cx, |it| {
            it.name = "Ada".into();
            it.trusted_shared.insert(kept.clone());
            it.kept_trust.insert(kept, [true; 3]);
        });
    });
    let runs_programs =
        |cx: &mut TestAppContext| cx.update(|cx| cx.global::<Settings>().shared_shell_escape);
    shared.share(cx);
    assert!(runs_programs(cx));
    shared.close(cx);

    // As another Ream writes it, while this one runs.
    let write = |name: &str, value: serde_json::Value| {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut all: serde_json::Value = serde_json::from_str(&text).unwrap();
        all[name] = value;
        std::fs::write(&path, all.to_string()).unwrap();
    };
    write("trusted_shared", serde_json::json!([]));
    shared.open(cx);
    assert!(shared.is_shared(cx));
    assert!(!runs_programs(cx));
    shared.close(cx);
    write("no_sharing_again", true.into());
    shared.open(cx);
    assert!(!shared.is_shared(cx));
    assert!(shared.stays_shared());
}

#[gpui_kit::test]
fn a_project_is_not_shared_twice(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    shared.share(cx);
    shared.close(cx);

    // Another Ream has it open.
    let store = shared.data.path().join("sessions");
    let theirs = SharedProject::share(&shared.root, &[], Some(&store)).unwrap();
    shared.open(cx);
    assert!(!shared.is_shared(cx));
    assert!(shared.status(cx).contains("is not shared again"));
    shared.close(cx);
    drop(theirs);

    // It belongs to a server now.
    let set = |projects: Vec<ServerProject>, cx: &mut TestAppContext| {
        cx.update(|cx| Settings::update(cx, |it| it.server_projects = projects));
    };
    let folder = shared.root.clone();
    set(
        vec![ServerProject {
            invite: "nonsense".into(),
            folder,
        }],
        cx,
    );
    shared.open(cx);
    assert!(!shared.is_shared(cx));
    shared.close(cx);
    set(Vec::new(), cx);

    // It has another host, or none.
    crate::session::stop_sharing(&store, &shared.root);
    shared.open(cx);
    assert!(!shared.is_shared(cx));
}

#[gpui_kit::test]
fn a_project_with_its_own_way_is_not_shared_by_its_guestbook(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    shared.share(cx);
    shared.fixture.update(cx, |this, _, cx| {
        let session = this.sharing.session.as_ref().unwrap().session.clone();
        // The server never answers, but may have the project.
        session.update(cx, |it, _| {
            it.hand_over("nonsense".into(), Reach::LocalNetwork);
        });
    });
    assert!(!shared.stays_shared());

    shared.close(cx);
    shared.open(cx);
    shared.share(cx);
    shared.fixture.update(cx, |this, _, cx| {
        this.end_session(cx);
        let mailbox = shared.other.path().to_path_buf();
        this.share_through(&mailbox, cx).unwrap();
    });
    assert!(!shared.stays_shared());
}

#[gpui_kit::test]
fn a_lost_session_is_shared_again_after_a_pause(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    shared.share(cx);
    let lose = |cx: &mut TestAppContext| {
        shared.fixture.update(cx, |this, _, cx| {
            let session = this.sharing.session.as_ref().unwrap().session.clone();
            session.update(cx, |it, cx| it.end("no network".into(), cx));
        });
        assert!(!shared.is_shared(cx));
    };
    lose(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    shared.wait(cx, "session", is_live);
    // It can be stopped while it waits.
    lose(cx);
    shared
        .fixture
        .update(cx, |this, _, cx| this.stop_sharing(cx));
    assert!(!shared.stays_shared());
    cx.executor().advance_clock(Duration::from_secs(20));
    cx.run_until_parked();
    assert!(!shared.is_shared(cx));

    // Also if something else ended it.
    shared.share(cx);
    lose(cx);
    let hosting = shared.data.path().join("hosting");
    Guestbook::stop_in(&hosting, &shared.root).unwrap();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert!(!shared.is_shared(cx));
}
