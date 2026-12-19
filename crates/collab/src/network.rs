//! Connects the members of a session. The host passes messages on, so guests
//! only need to reach the host. Connections are encrypted, also over a relay.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::{Context as _, Result, bail, ensure};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use futures_channel::mpsc as events;
use iroh::{
    Endpoint, EndpointAddr, RelayMode,
    endpoint::{Connection, Incoming, RecvStream, SendStream, presets},
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::wire::{self, MAX_MESSAGE, Message};

const ALPN: &[u8] = b"rustex/session/0";
const INVITE_PREFIX: &str = "rustex-";
const MAX_HELLO: usize = 4096;
const MAX_NAME: usize = 60;
/// People who wait for the host's decision at the same time.
const MAX_WAITING: usize = 16;
/// Messages to one member that are not sent yet. Whoever falls behind this far
/// is disconnected, so that memory stays bounded.
const MAX_QUEUE: usize = 20_000;

/// A member, as the host numbers them. The host itself is 0.
pub type Peer = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Relays help where no direct connection is possible.
    Internet,
    /// Uses no outside service.
    LocalNetwork,
}

#[derive(Debug)]
pub enum Event {
    /// The session is open. This text lets others ask to join.
    Invite(String),
    /// Someone with the invite wants to join. See [`Host::admit`].
    Asks {
        peer: Peer,
        name: String,
    },
    /// An admitted peer is connected, and gets what is sent from now on.
    Joined(Peer),
    Message {
        from: Peer,
        message: Message,
    },
    Left(Peer),
    /// The last event.
    Ended(String),
}

pub type Events = events::UnboundedReceiver<Event>;
type EventSender = events::UnboundedSender<Event>;

#[derive(Serialize, Deserialize)]
struct Invite {
    host: EndpointAddr,
    secret: [u8; 16],
}

impl Invite {
    fn to_text(&self) -> Result<String> {
        let bytes = postcard::to_stdvec(self)?;
        Ok(format!(
            "{INVITE_PREFIX}{}",
            BASE64_URL_SAFE_NO_PAD.encode(bytes)
        ))
    }

    fn parse(text: &str) -> Result<Self> {
        // Mail programs like to break long lines.
        let text: String = text.split_whitespace().collect();
        let code = text
            .strip_prefix(INVITE_PREFIX)
            .context("this is not a Rustex invite")?;
        let bytes = BASE64_URL_SAFE_NO_PAD.decode(code).ok();
        bytes
            .and_then(|it| postcard::from_bytes(&it).ok())
            .context("the invite is incomplete")
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    secret: [u8; 16],
    name: String,
}

#[derive(Serialize, Deserialize)]
enum Answer {
    Admitted,
    Refused(String),
}

type Outbox = mpsc::Sender<Arc<Message>>;

#[derive(Default)]
struct Members {
    waiting: HashMap<Peer, oneshot::Sender<bool>>,
    joined: HashMap<Peer, Outbox>,
}

type Shared = Arc<Mutex<Members>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The host's side of a session. Dropping it ends the session for everyone.
pub struct Host {
    members: Shared,
    _open: oneshot::Sender<()>,
}

impl Host {
    /// Answers [`Event::Asks`]. [`Event::Joined`] follows.
    pub fn admit(&self, peer: Peer) {
        self.decide(peer, true);
    }

    pub fn refuse(&self, peer: Peer) {
        self.decide(peer, false);
    }

    fn decide(&self, peer: Peer, admit: bool) {
        if let Some(waiting) = lock(&self.members).waiting.remove(&peer) {
            waiting.send(admit).ok();
        }
    }

    pub fn remove(&self, peer: Peer) {
        lock(&self.members).joined.remove(&peer);
    }

    pub fn send(&self, to: Peer, message: Message) {
        self.send_where(message, |peer| peer == to);
    }

    /// Sends to everyone except the one it came from.
    pub fn broadcast(&self, message: Message, except: Option<Peer>) {
        self.send_where(message, |peer| Some(peer) != except);
    }

    fn send_where(&self, message: Message, wanted: impl Fn(Peer) -> bool) {
        let message = Arc::new(message);
        lock(&self.members)
            .joined
            .retain(|peer, outbox| !wanted(*peer) || outbox.try_send(message.clone()).is_ok());
    }
}

/// A guest's side of a session. Dropping it leaves.
pub struct Link(Outbox);

impl Link {
    pub fn send(&self, message: Message) {
        // A lost connection shows up as `Event::Ended`.
        self.0.try_send(Arc::new(message)).ok();
    }
}

/// Opens a session. [`Event::Invite`] follows once others can join.
pub fn host(reach: Reach) -> (Host, Events) {
    let (events, receiver) = events::unbounded();
    let (open, closed) = oneshot::channel();
    let members = Shared::default();
    let host = Host {
        members: members.clone(),
        _open: open,
    };
    run(events.clone(), async move {
        serve(reach, members, events, closed).await
    });
    (host, receiver)
}

/// Asks to join. Messages follow once the host agrees.
pub fn join(invite: &str, name: &str, reach: Reach) -> Result<(Link, Events)> {
    let invite = Invite::parse(invite)?;
    let hello = Hello {
        secret: invite.secret,
        name: tidy_name(name),
    };
    let (events, receiver) = events::unbounded();
    let (outbox, outgoing) = mpsc::channel(MAX_QUEUE);
    run(events.clone(), async move {
        let endpoint = bind(reach, false).await?;
        let result = visit(&endpoint, invite.host, &hello, outgoing, &events).await;
        endpoint.close().await;
        result
    });
    Ok((Link(outbox), receiver))
}

/// Runs a session on a thread of its own, so that callers need no runtime.
fn run(events: EventSender, session: impl Future<Output = Result<()>> + Send + 'static) {
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let result = match runtime {
            Ok(runtime) => runtime.block_on(session),
            Err(error) => Err(error.into()),
        };
        let reason = match result {
            Ok(()) => "The session ended".to_string(),
            Err(error) => format!("{error:#}"),
        };
        events.unbounded_send(Event::Ended(reason)).ok();
    });
}

async fn bind(reach: Reach, accepts: bool) -> Result<Endpoint> {
    let builder = match reach {
        Reach::Internet => Endpoint::builder(presets::N0),
        Reach::LocalNetwork => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let protocols = if accepts { vec![ALPN.to_vec()] } else { vec![] };
    let endpoint = builder.alpns(protocols).bind().await;
    endpoint.context("cannot use the network")
}

async fn serve(
    reach: Reach,
    members: Shared,
    events: EventSender,
    mut closed: oneshot::Receiver<()>,
) -> Result<()> {
    let endpoint = bind(reach, true).await?;
    if reach == Reach::Internet {
        // Without a relay, the same network may still work.
        timeout(Duration::from_secs(10), endpoint.online())
            .await
            .ok();
    }
    let mut secret = [0; 16];
    getrandom::fill(&mut secret).context("no random numbers")?;
    let invite = Invite {
        host: endpoint.addr(),
        secret,
    };
    events.unbounded_send(Event::Invite(invite.to_text()?)).ok();
    let next = Arc::new(AtomicU64::new(1));
    let mut guests = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut closed => break,
            incoming = endpoint.accept() => {
                let Some(incoming) = incoming else { break };
                let (members, events, next) = (members.clone(), events.clone(), next.clone());
                guests.spawn(async move {
                    // Whatever goes wrong here concerns only this guest.
                    receive_guest(incoming, secret, &next, &members, &events).await.ok();
                });
            }
            Some(_) = guests.join_next() => {}
        }
    }
    // What was said last still arrives, if it can be sent soon.
    *lock(&members) = Members::default();
    let rest = async { while guests.join_next().await.is_some() {} };
    timeout(Duration::from_secs(2), rest).await.ok();
    endpoint.close().await;
    Ok(())
}

async fn receive_guest(
    incoming: Incoming,
    secret: [u8; 16],
    next: &AtomicU64,
    members: &Shared,
    events: &EventSender,
) -> Result<()> {
    let greeting = async {
        let connection = incoming.await?;
        let (send, mut recv) = connection.accept_bi().await?;
        let hello: Hello = wire::read(&mut recv, MAX_HELLO).await?;
        anyhow::Ok((connection, send, recv, hello))
    };
    let (connection, mut send, recv, hello) = timeout(Duration::from_secs(20), greeting).await??;
    // Takes the same time wherever the first difference is.
    let difference = secret
        .iter()
        .zip(&hello.secret)
        .fold(0, |found, (a, b)| found | (a ^ b));
    if difference != 0 {
        return refuse(&mut send, "The invite is no longer valid").await;
    }
    let peer = next.fetch_add(1, Ordering::Relaxed);
    let (decision, mut decided) = oneshot::channel();
    let is_full = {
        let mut members = lock(members);
        let is_full = members.waiting.len() >= MAX_WAITING;
        if !is_full {
            members.waiting.insert(peer, decision);
        }
        is_full
    };
    if is_full {
        return refuse(&mut send, "Too many people are waiting to join").await;
    }
    let name = tidy_name(&hello.name);
    events.unbounded_send(Event::Asks { peer, name }).ok();
    let admitted = tokio::select! {
        decision = &mut decided => decision.unwrap_or(false),
        _ = connection.closed() => {
            lock(members).waiting.remove(&peer);
            events.unbounded_send(Event::Left(peer)).ok();
            return Ok(());
        }
    };
    if !admitted {
        return refuse(&mut send, "The host did not let you in").await;
    }
    let (outbox, outgoing) = mpsc::channel(MAX_QUEUE);
    lock(members).joined.insert(peer, outbox);
    let result = async {
        wire::write(&mut send, &Answer::Admitted).await?;
        events.unbounded_send(Event::Joined(peer)).ok();
        talk(&connection, send, recv, outgoing, events, peer).await
    };
    let result = result.await;
    lock(members).joined.remove(&peer);
    events.unbounded_send(Event::Left(peer)).ok();
    result
}

async fn refuse(send: &mut SendStream, reason: &str) -> Result<()> {
    wire::write(send, &Answer::Refused(reason.into())).await?;
    send.finish()?;
    timeout(Duration::from_secs(5), send.stopped()).await.ok();
    Ok(())
}

async fn visit(
    endpoint: &Endpoint,
    host: EndpointAddr,
    hello: &Hello,
    outgoing: mpsc::Receiver<Arc<Message>>,
    events: &EventSender,
) -> Result<()> {
    let connection = timeout(Duration::from_secs(40), endpoint.connect(host, ALPN))
        .await
        .ok()
        .and_then(Result::ok)
        .context("The host cannot be reached. Is the session still open?")?;
    let (mut send, mut recv) = connection.open_bi().await?;
    wire::write(&mut send, hello).await?;
    let answer = tokio::select! {
        answer = wire::read(&mut recv, MAX_HELLO) => answer,
        // The user may give up while the host thinks about it.
        () = until_dropped(&outgoing) => return Ok(()),
    };
    match answer.context("The host ended the session")? {
        Answer::Admitted => {}
        Answer::Refused(reason) => bail!(reason),
    }
    talk(&connection, send, recv, outgoing, events, 0).await
}

async fn until_dropped(outgoing: &mpsc::Receiver<Arc<Message>>) {
    while outgoing.sender_strong_count() > 0 {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Passes messages both ways until one side stops.
async fn talk(
    connection: &Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    mut outgoing: mpsc::Receiver<Arc<Message>>,
    events: &EventSender,
    peer: Peer,
) -> Result<()> {
    let sending = async {
        while let Some(message) = outgoing.recv().await {
            wire::write(&mut send, &*message).await?;
        }
        send.finish()?;
        timeout(Duration::from_secs(2), send.stopped()).await.ok();
        anyhow::Ok(())
    };
    let receiving = async {
        loop {
            let message = wire::read(&mut recv, MAX_MESSAGE).await?;
            let event = Event::Message {
                from: peer,
                message,
            };
            ensure!(events.unbounded_send(event).is_ok(), "nobody listens");
        }
        #[expect(unreachable_code, reason = "names the type of the block")]
        anyhow::Ok(())
    };
    let result: Result<()> = tokio::select! {
        result = sending => result,
        // The other side left, which is no error.
        _ = receiving => Ok(()),
    };
    connection.close(0u32.into(), b"done");
    result
}

/// Names appear in the interface of others.
fn tidy_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|it| !it.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    if name.is_empty() { "Someone" } else { name }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_survive_line_breaks_and_nonsense_is_refused() {
        let key = iroh::SecretKey::from_bytes(&[7; 32]);
        let invite = Invite {
            host: EndpointAddr::new(key.public()),
            secret: [3; 16],
        };
        let text = invite.to_text().unwrap();
        let (start, end) = text.split_at(30);
        let parsed = Invite::parse(&format!(" {start}\r\n{end}\n")).unwrap();
        assert_eq!((parsed.host, parsed.secret), (invite.host, invite.secret));
        assert!(Invite::parse(&text[..text.len() - 8]).is_err());
        assert!(Invite::parse("hello").is_err());
    }

    #[test]
    fn names_are_tidied() {
        assert_eq!(tidy_name(" A\nda\u{7} "), "Ada");
        assert_eq!(tidy_name("\n"), "Someone");
        assert_eq!(tidy_name(&"x".repeat(500)).len(), MAX_NAME);
    }
}
