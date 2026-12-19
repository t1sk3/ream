use std::time::{Duration, Instant};

use rustex_collab::{Event, Events, Message, Reach, SharedText, host, join};
use rustex_project::TextEdit;

fn next(events: &mut Events) -> Event {
    let start = Instant::now();
    loop {
        match events.try_recv() {
            Ok(event) => return event,
            Err(_) if start.elapsed() < Duration::from_secs(60) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("no event: {error}"),
        }
    }
}

fn message(events: &mut Events) -> Message {
    match next(events) {
        Event::Message { message, .. } => message,
        other => panic!("{other:?}"),
    }
}

fn meet(reach: Reach) {
    let (host, mut at_host) = host(reach.clone(), None);
    let Event::Invite(invite) = next(&mut at_host) else {
        panic!("no invite");
    };
    let enter = |name: &str, at_host: &mut Events| {
        let (link, events) = join(&invite, name, reach.clone(), None).unwrap();
        let Event::Asks {
            peer, name: asking, ..
        } = next(at_host)
        else {
            panic!("nobody asks");
        };
        assert_eq!(asking, name);
        (link, events, peer)
    };

    let (_link, mut refused, peer) = enter("Eve", &mut at_host);
    host.refuse(peer);
    assert!(matches!(next(&mut refused), Event::Ended(reason) if reason.contains("let you in")));

    let (ada, mut at_ada, ada_id) = enter("Ada", &mut at_host);
    host.admit(ada_id);
    assert!(matches!(next(&mut at_ada), Event::Admitted { .. }));
    assert!(matches!(next(&mut at_host), Event::Joined(peer) if peer == ada_id));
    let (bob, mut at_bob, bob_id) = enter("Bob", &mut at_host);
    host.admit(bob_id);
    assert!(matches!(next(&mut at_bob), Event::Admitted { .. }));
    assert!(matches!(next(&mut at_host), Event::Joined(peer) if peer == bob_id));

    // Ada and the host type at the same time; large enough to cross.
    let mut ours = SharedText::new("shared").unwrap();
    let snapshot = ours.snapshot().unwrap();
    let text = Message::Text {
        id: 7,
        path: "main.typ".into(),
        snapshot,
    };
    host.broadcast(text.clone(), None);
    assert_eq!(
        (message(&mut at_ada), message(&mut at_bob)),
        (text.clone(), text)
    );
    let mut hers = SharedText::from_snapshot(&ours.snapshot().unwrap()).unwrap();
    let long = "é".repeat(400_000);
    let start = ours.version();
    ours.apply_local(&[TextEdit::new(0..0, format!("host{long} "))])
        .unwrap();
    hers.apply_local(&[TextEdit::new(6..6, format!(" {long}ada"))])
        .unwrap();
    let update = |text: &SharedText| Message::Update {
        id: 7,
        update: text.news_for(&start).unwrap().unwrap(),
    };
    host.send(ada_id, update(&ours));
    ada.send(update(&hers));
    let Message::Update { update: theirs, .. } = message(&mut at_ada) else {
        panic!("no update");
    };
    hers.import(&theirs).unwrap();
    let from_ada = message(&mut at_host);
    host.broadcast(from_ada.clone(), Some(ada_id));
    assert_eq!(message(&mut at_bob), from_ada);
    let Message::Update { update: theirs, .. } = from_ada else {
        panic!("no update");
    };
    ours.import(&theirs).unwrap();
    assert_eq!(ours.text(), format!("host{long} shared {long}ada"));
    assert_eq!(ours.text(), hers.text());

    drop(bob);
    assert!(matches!(next(&mut at_host), Event::Left(peer) if peer == bob_id));
    host.broadcast(Message::Ready, None);
    drop(host);
    assert_eq!(message(&mut at_ada), Message::Ready);
    assert!(matches!(next(&mut at_ada), Event::Ended(_)));
    assert!(matches!(next(&mut at_host), Event::Left(peer) if peer == ada_id));
    assert!(matches!(next(&mut at_host), Event::Ended(_)));
}

/// On this computer, without relays, discovery or internet.
#[test]
fn people_meet_directly() {
    meet(Reach::LocalNetwork);
}

/// `cargo test -p rustex-collab --test session -- --ignored`
#[test]
#[ignore = "needs internet and the public iroh services"]
fn people_meet_over_the_internet() {
    meet(Reach::Internet);
}
