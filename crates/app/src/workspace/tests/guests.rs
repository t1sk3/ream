//! Who comes back to a shared project, with and without the host being asked.

use std::path::Path;

use gpui_kit::{AppContext as _, Entity, TestAppContext, test::TestWindowExt as _};
use ream_collab::{Event, Friend, Peer, PersonKey, Returning, Role};

use super::Fixture;
use crate::{session::Session, settings::Settings};

fn ada() -> PersonKey {
    format!("58{}", "66".repeat(31)).parse().unwrap()
}

fn bob() -> PersonKey {
    "00".repeat(32).parse().unwrap()
}

/// Shares the folder of the fixture, as after a restart.
fn share(fixture: &Fixture, store: &Path, cx: &mut TestAppContext) -> Entity<Session> {
    fixture.update(cx, |this, window, cx| {
        this.end_session(cx);
        let root = this.folder.clone().unwrap();
        let session = cx.new(|_| Session::offline(&root, &[]).with_guestbook(store));
        this.use_session(session.clone(), window, cx);
        session
    })
}

/// Someone knocks. Whoever is let in is there when this returns.
fn knock(
    fixture: &Fixture,
    session: &Entity<Session>,
    (peer, key): (Peer, Option<PersonKey>),
    cx: &mut TestAppContext,
) {
    let asks = Event::Asks {
        peer,
        name: "Ada".into(),
        key,
        secret: Some(0),
    };
    deliver(fixture, session, asks, cx);
}

fn deliver(fixture: &Fixture, session: &Entity<Session>, event: Event, cx: &mut TestAppContext) {
    fixture.update(cx, |_, window, cx| {
        session.update(cx, |it, cx| it.deliver(event, window, cx));
    });
}

/// Who was let in without a question, with their role.
fn let_in(session: &Entity<Session>, peer: Peer, cx: &TestAppContext) -> Option<Role> {
    session.read_with(cx, |it, _| it.opened().get(&peer).copied())
}

fn is_asking(session: &Entity<Session>, peer: Peer, cx: &TestAppContext) -> bool {
    session.read_with(cx, |it, _| it.asking().iter().any(|it| it.id == peer))
}

#[gpui_kit::test]
fn whoever_was_let_in_comes_back_without_a_question(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one")], cx);
    let store = tempfile::tempdir().unwrap();
    let session = share(&fixture, store.path(), cx);
    knock(&fixture, &session, (5, Some(ada())), cx);
    assert_eq!(let_in(&session, 5, cx), None);
    session.update(cx, |it, cx| it.admit(5, Role::Editor, cx));
    deliver(&fixture, &session, Event::Joined(5), cx);
    // The role that they have at the end is the one they come back with.
    session.update(cx, |it, cx| it.set_role(5, Role::Viewer, cx));

    let session = share(&fixture, store.path(), cx);
    let away = session.read_with(cx, |it, _| it.away());
    assert_eq!((away[0].key, away[0].role), (ada(), Role::Viewer));
    knock(&fixture, &session, (1000, Some(ada())), cx);
    assert_eq!(let_in(&session, 1000, cx), Some(Role::Viewer));
    deliver(&fixture, &session, Event::Joined(1000), cx);
    session.read_with(cx, |it, _| {
        assert!(it.away().is_empty());
        let mut people = it.people().iter();
        assert_eq!(people.find(|it| it.id == 1000).unwrap().role, Role::Viewer);
    });
    // The same name and invite with another key, or with none, is a stranger.
    for (peer, key) in [(1001, Some(bob())), (1002, None)] {
        knock(&fixture, &session, (peer, key), cx);
        assert_eq!(let_in(&session, peer, cx), None);
        assert!(is_asking(&session, peer, cx));
    }
}

#[gpui_kit::test]
fn a_removed_guest_does_not_come_back(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one")], cx);
    let store = tempfile::tempdir().unwrap();
    let session = share(&fixture, store.path(), cx);
    for (peer, key) in [(5, ada()), (6, bob())] {
        knock(&fixture, &session, (peer, Some(key)), cx);
        session.update(cx, |it, cx| it.admit(peer, Role::Editor, cx));
        deliver(&fixture, &session, Event::Joined(peer), cx);
    }
    session.update(cx, |it, cx| it.remove(5, cx));
    deliver(&fixture, &session, Event::Left(5), cx);
    deliver(&fixture, &session, Event::Left(6), cx);
    knock(&fixture, &session, (7, Some(ada())), cx);
    assert!(let_in(&session, 7, cx).is_none() && !is_asking(&session, 7, cx));

    // Also after a restart, and someone who is not there can be removed.
    let session = share(&fixture, store.path(), cx);
    session.update(cx, |it, cx| it.remove_known(bob(), cx));
    for (peer, key) in [(1000, ada()), (1001, bob())] {
        knock(&fixture, &session, (peer, Some(key)), cx);
        assert!(let_in(&session, peer, cx).is_none() && !is_asking(&session, peer, cx));
    }

    // Someone who is on their way in when they are removed.
    let other: PersonKey = format!("01{}", "00".repeat(31)).parse().unwrap();
    knock(&fixture, &session, (1002, Some(other)), cx);
    session.update(cx, |it, cx| it.admit(1002, Role::Editor, cx));
    session.update(cx, |it, cx| it.remove_known(other, cx));
    deliver(&fixture, &session, Event::Joined(1002), cx);
    session.read_with(cx, |it, _| {
        assert!(!it.people().iter().any(|it| it.id == 1002));
    });
}

#[gpui_kit::test]
fn the_host_chooses_who_comes_back(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one")], cx);
    let store = tempfile::tempdir().unwrap();
    let session = share(&fixture, store.path(), cx);
    for (peer, key) in [(5, ada()), (6, bob())] {
        knock(&fixture, &session, (peer, Some(key)), cx);
        session.update(cx, |it, cx| it.admit(peer, Role::Editor, cx));
        deliver(&fixture, &session, Event::Joined(peer), cx);
    }
    cx.update(|cx| {
        Settings::update(cx, |it| {
            it.friends = vec![Friend {
                key: ada(),
                name: "Ada".into(),
                relay: None,
            }];
        });
    });
    session.update(cx, |it, cx| it.set_returning(Returning::Friends, cx));
    let session = share(&fixture, store.path(), cx);
    knock(&fixture, &session, (1000, Some(ada())), cx);
    knock(&fixture, &session, (1001, Some(bob())), cx);
    assert_eq!(let_in(&session, 1000, cx), Some(Role::Editor));
    assert!(is_asking(&session, 1001, cx));
    assert_eq!(let_in(&session, 1001, cx), None);

    // The dialog shows the choice, and who may come back.
    fixture.update(cx, |this, window, cx| this.open_sharing(window, cx));
    cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    session.update(cx, |it, cx| it.set_returning(Returning::Nobody, cx));
    let session = share(&fixture, store.path(), cx);
    knock(&fixture, &session, (1000, Some(ada())), cx);
    assert!(is_asking(&session, 1000, cx));
    assert_eq!(let_in(&session, 1000, cx), None);
}

#[gpui_kit::test]
fn handing_the_project_over_ends_the_old_invite(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one")], cx);
    let store = tempfile::tempdir().unwrap();
    let session = share(&fixture, store.path(), cx);
    let files = || std::fs::read_dir(store.path()).unwrap().count();
    session.update(cx, |it, cx| it.set_returning(Returning::Everyone, cx));
    assert_eq!(files(), 1);
    session.update(cx, |it, cx| it.hand_over_to(1, cx));
    let message = ream_collab::Message::NewHost {
        invite: "elsewhere".into(),
    };
    let event = Event::Message { from: 1, message };
    deliver(&fixture, &session, event, cx);
    assert_eq!(files(), 0);
}
