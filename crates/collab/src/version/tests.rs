//! What both sides hear when two versions of Ream cannot share.

use futures_util::StreamExt as _;
use tokio::task::JoinHandle;

use super::*;
use crate::{
    Event, Events, Reach, host,
    identity::Identity,
    join,
    network::{Callee, Invite, bind_for, connect},
    node::{Desk, NodeStore, Reply, Request, ask as ask_server},
    vault::Store as _,
};

/// A protocol of sharing that this Ream does not know.
const OTHER: &[u8] = b"ream/other/99";

/// A Ream with other protocols, that says it has the version `ream`.
pub(crate) async fn stranger(ream: &'static str) -> (Endpoint, JoinHandle<()>) {
    let me = Identity::take(None).await.unwrap();
    let endpoint = bind_for(OTHER, Reach::LocalNetwork, &me, true)
        .await
        .unwrap();
    let accepting = endpoint.clone();
    let task = tokio::spawn(async move {
        while let Some(incoming) = accepting.accept().await {
            // Refused ones fail here.
            let Ok(connection) = incoming.await else {
                continue;
            };
            assert_eq!(connection.alpn(), ALPN);
            tokio::spawn(async move {
                let (mut send, mut recv) = connection.accept_bi().await.unwrap();
                let theirs: About = wire::read(&mut recv, 1024).await.unwrap();
                assert_eq!(theirs.ream, THIS);
                wire::write(&mut send, &About { ream: ream.into() })
                    .await
                    .unwrap();
                send.finish().unwrap();
                connection.closed().await;
            });
        }
    });
    (endpoint, task)
}

/// Asks for the version as a Ream with the version `ream` does.
pub(crate) async fn ask_as(ream: &str, endpoint: &Endpoint, address: EndpointAddr) -> String {
    let connection = endpoint.connect(address, ALPN).await.unwrap();
    let (mut send, mut recv) = connection.open_bi().await.unwrap();
    wire::write(&mut send, &About { ream: ream.into() })
        .await
        .unwrap();
    send.finish().unwrap();
    let theirs: About = wire::read(&mut recv, 1024).await.unwrap();
    connection.close(VarInt::from_u32(0), b"thanks");
    theirs.ream
}

async fn next(events: &mut Events) -> Event {
    let next = timeout(Duration::from_secs(60), events.next()).await;
    next.expect("an event").expect("still open")
}

fn invite_to(endpoint: &Endpoint, prefix: &str) -> String {
    let invite = Invite {
        host: endpoint.addr(),
        secret: [3; 16],
    };
    invite.to_text(prefix).unwrap()
}

#[test]
fn only_the_numbers_of_a_version_count() {
    assert_eq!(tidy("0.11.0").unwrap(), "0.11.0");
    assert_eq!(tidy("98.0.0-visit.example.org").unwrap(), "98.0.0");
    assert!(tidy("Visit example.org").is_err());
}

#[tokio::test]
async fn a_guest_hears_which_version_the_host_needs() {
    for (theirs, advice) in [
        ("99.1.2", "Install Ream 99.1.2 to join".to_string()),
        ("0.8.1", format!("The host needs Ream {THIS}")),
    ] {
        let (host, task) = stranger(theirs).await;
        let invite = invite_to(&host, "ream-");
        let (_link, mut events) = join(&invite, "Ada", Reach::LocalNetwork, None).unwrap();
        let Event::Ended(reason) = next(&mut events).await else {
            panic!("let in");
        };
        let expected = format!("The host has Ream {theirs}");
        assert!(reason.contains(&expected), "{reason}");
        assert!(reason.contains(&advice), "{reason}");
        task.abort();
    }
}

#[tokio::test]
async fn a_host_hears_who_could_not_join() {
    let (_host, mut events) = host(Reach::LocalNetwork, None);
    let Event::Invite(invite) = next(&mut events).await else {
        panic!("no invite");
    };
    let address = Invite::parse(&invite, "ream-").unwrap().host;
    let me = Identity::take(None).await.unwrap();
    let guest = bind_for(OTHER, Reach::LocalNetwork, &me, false)
        .await
        .unwrap();
    // As a guest does: first the session, then the question.
    let error = connect(&guest, address.clone(), OTHER, Callee::Host)
        .await
        .unwrap_err();
    assert!(error.to_string().contains(THIS), "{error}");
    let event = next(&mut events).await;
    assert!(matches!(event, Event::OtherVersion(it) if it == THIS));
    for theirs in ["99.1.2", "0.8.1"] {
        assert_eq!(ask_as(theirs, &guest, address.clone()).await, THIS);
        let event = next(&mut events).await;
        assert!(matches!(event, Event::OtherVersion(it) if it == theirs));
    }
}

#[test]
fn a_host_is_told_who_needs_which_version() {
    let newer = tried_to_join("99.1.2");
    assert!(newer.contains("Install Ream 99.1.2 to let them in"));
    let older = tried_to_join("0.8.1");
    assert!(older.contains(&format!("This session needs Ream {THIS}")));
    let newer = tried_to_use_server("99.1.2");
    assert!(newer.contains("This server needs Ream 99.1.2"));
    let older = tried_to_use_server("0.8.1");
    assert!(older.contains(&format!("They need Ream {THIS}")));
}

#[tokio::test]
async fn the_owner_of_a_server_hears_which_version_is_needed() {
    for (theirs, advice) in [
        ("99.1.2", "Install Ream 99.1.2".to_string()),
        ("0.8.1", format!("The server needs Ream {THIS}")),
    ] {
        let (server, task) = stranger(theirs).await;
        let code = invite_to(&server, "ream-server-");
        // For the projects on it, and for one that is sealed.
        let asked = ask_server(&code, Request::List, Reach::LocalNetwork).await;
        let listed = asked.unwrap().unwrap_err();
        let store = NodeStore::new(&code, [1; 16], [2; 16], Reach::LocalNetwork).unwrap();
        let sealed = tokio::task::spawn_blocking(move || store.changes().unwrap_err());
        for error in [listed, sealed.await.unwrap()] {
            let error = format!("{error:#}");
            let expected = format!("The server has Ream {theirs}");
            assert!(error.contains(&expected), "{error}");
            assert!(error.contains(&advice), "{error}");
        }
        task.abort();
    }
}

#[tokio::test]
async fn a_server_tells_its_version_and_goes_on() {
    let folder = tempfile::tempdir().unwrap();
    let identity = folder.path().join("identity");
    let desk = Desk::open(Reach::LocalNetwork, identity, [3; 16])
        .await
        .unwrap();
    let code = desk.code().unwrap();
    let address = Invite::parse(&code, "ream-server-").unwrap().host;
    let working = tokio::spawn(async move { desk.work(|_, _| Reply::Projects(vec![])).await });
    let me = Identity::take(None).await.unwrap();
    let other = bind_for(OTHER, Reach::LocalNetwork, &me, false)
        .await
        .unwrap();
    let error = connect(&other, address.clone(), OTHER, Callee::Server)
        .await
        .unwrap_err();
    let expected = format!("The server has Ream {THIS}");
    assert!(error.to_string().contains(&expected), "{error}");
    assert_eq!(ask_as("0.8.1", &other, address).await, THIS);
    let reply = ask_server(&code, Request::List, Reach::LocalNetwork).await;
    assert_eq!(reply.unwrap().unwrap(), Reply::Projects(vec![]));
    working.abort();
}
