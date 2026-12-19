//! Connects the members of a session. The host passes messages on, so guests
//! only need to reach the host. Connections are encrypted, also over a relay.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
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
    Endpoint, EndpointAddr, RelayMode, RelayUrl,
    address_lookup::{DnsAddressLookup, PkarrResolver},
    endpoint::{Connection, Incoming, RecvStream, SendStream, presets},
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::{
    identity::{Friend, Identity, PersonKey},
    wire::{self, MAX_MESSAGE, Message},
};

const ALPN: &[u8] = b"rustex/session/3";
const INVITE_PREFIX: &str = "rustex-";
const MAX_HELLO: usize = 4096;
const MAX_NAME: usize = 60;
/// People who wait for the host's decision at the same time.
const MAX_WAITING: usize = 16;
/// Messages to one member that are not sent yet. Whoever falls behind this far
/// is disconnected, so that memory stays bounded.
const MAX_QUEUE: usize = 20_000;

/// Reads the address of a relay as people write it.
pub fn relay_address(text: &str) -> Result<RelayUrl> {
    let text = text.trim();
    let has_scheme = text.contains("://");
    let address = if has_scheme {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    ensure!(
        address.starts_with("https://") || address.starts_with("http://"),
        "the address of a relay starts with https://"
    );
    address
        .parse()
        .ok()
        .filter(|it: &RelayUrl| it.host_str().is_some())
        .context("this is not the address of a relay")
}

/// A member, as the host numbers them. The host itself is 0.
pub type Peer = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// Public relays help where no direct connection is possible.
    Internet,
    /// Only this relay helps, and no other service is asked.
    Relay(RelayUrl),
    /// Uses no outside service.
    LocalNetwork,
}

#[derive(Debug)]
pub enum Event {
    /// The session is open. This text lets others ask to join.
    Invite(String),
    /// Someone with the invite or a friend wants to join. See [`Host::admit`].
    Asks {
        peer: Peer,
        name: String,
        /// Missing if it is not the one they have in other sessions.
        key: Option<PersonKey>,
    },
    /// For a guest: the host agreed.
    Admitted {
        host: Option<PersonKey>,
        /// The host's own relay.
        relay: Option<RelayUrl>,
    },
    /// Another session of the user has their key, so that friends do not
    /// recognize them in this one.
    Anonymous,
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
    /// From the invite. Friends need none.
    secret: Option<[u8; 16]>,
    name: String,
    /// Whether the key of the connection is the same in other sessions.
    is_lasting: bool,
}

#[derive(Serialize, Deserialize)]
enum Answer {
    Admitted { is_lasting: bool },
    Refused(String),
}

type Outbox = mpsc::Sender<Arc<Message>>;

#[derive(Default)]
struct Members {
    waiting: HashMap<Peer, oneshot::Sender<bool>>,
    joined: HashMap<Peer, Outbox>,
    friends: HashSet<PersonKey>,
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

    /// Who may ask to join without an invite.
    pub fn set_friends(&self, friends: impl IntoIterator<Item = PersonKey>) {
        lock(&self.members).friends = friends.into_iter().collect();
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

/// Opens a session. [`Event::Invite`] follows once others can join. The file
/// keeps the user's key; without one they are a stranger to everybody.
pub fn host(reach: Reach, identity: Option<PathBuf>) -> (Host, Events) {
    let (events, receiver) = events::unbounded();
    let (open, closed) = oneshot::channel();
    let members = Shared::default();
    let host = Host {
        members: members.clone(),
        _open: open,
    };
    run(events.clone(), async move {
        serve(reach, identity, members, events, closed).await
    });
    (host, receiver)
}

/// Asks to join. Messages follow once the host agrees.
pub fn join(
    invite: &str,
    name: &str,
    reach: Reach,
    identity: Option<PathBuf>,
) -> Result<(Link, Events)> {
    let invite = Invite::parse(invite)?;
    // Hosts with a relay of their own do not want the public ones involved.
    let public = RelayMode::Default.relay_map();
    let own = invite.host.relay_urls().find(|it| !public.contains(it));
    let reach = match own {
        Some(relay) if reach == Reach::Internet => Reach::Relay(relay.clone()),
        _ => reach,
    };
    Ok(enter(
        invite.host,
        Some(invite.secret),
        name,
        reach,
        identity,
    ))
}

/// Asks to join the session of a friend, who must know the user as one too.
pub fn join_friend(friend: &Friend, name: &str, identity: Option<PathBuf>) -> (Link, Events) {
    let mut host = EndpointAddr::new(friend.key);
    let mut reach = Reach::Internet;
    if let Some(relay) = &friend.relay {
        host = host.with_relay_url(relay.clone());
        reach = Reach::Relay(relay.clone());
    }
    enter(host, None, name, reach, identity)
}

fn enter(
    host: EndpointAddr,
    secret: Option<[u8; 16]>,
    name: &str,
    reach: Reach,
    identity: Option<PathBuf>,
) -> (Link, Events) {
    let name = tidy_name(name);
    let (events, receiver) = events::unbounded();
    let (outbox, outgoing) = mpsc::channel(MAX_QUEUE);
    run(events.clone(), async move {
        let relay = match &reach {
            Reach::Relay(relay) => Some(relay.clone()),
            _ => None,
        };
        let me = identify(identity, &events).await?;
        let hello = Hello {
            secret,
            name,
            is_lasting: me.is_lasting(),
        };
        let endpoint = bind(reach, &me, false).await?;
        let result = visit(&endpoint, host, relay, &hello, outgoing, &events).await;
        endpoint.close().await;
        result
    });
    (Link(outbox), receiver)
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

async fn identify(file: Option<PathBuf>, events: &EventSender) -> Result<Identity> {
    let me = Identity::take(file.as_deref()).await?;
    if file.is_some() && !me.is_lasting() {
        events.unbounded_send(Event::Anonymous).ok();
    }
    Ok(me)
}

async fn bind(reach: Reach, me: &Identity, accepts: bool) -> Result<Endpoint> {
    let builder = match reach {
        Reach::Internet if accepts => Endpoint::builder(presets::N0),
        // Guests look for others, but nobody needs to find them.
        Reach::Internet => Endpoint::builder(presets::N0)
            .clear_address_lookup()
            .address_lookup(PkarrResolver::n0_dns())
            .address_lookup(DnsAddressLookup::n0_dns()),
        Reach::Relay(relay) => {
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::custom([relay]))
        }
        Reach::LocalNetwork => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let protocols = if accepts { vec![ALPN.to_vec()] } else { vec![] };
    let builder = builder.secret_key(me.key.clone()).alpns(protocols);
    let endpoint = builder.bind().await;
    endpoint.context("cannot use the network")
}

async fn serve(
    reach: Reach,
    identity: Option<PathBuf>,
    members: Shared,
    events: EventSender,
    mut closed: oneshot::Receiver<()>,
) -> Result<()> {
    let me = identify(identity, &events).await?;
    let is_lasting = me.is_lasting();
    let endpoint = bind(reach.clone(), &me, true).await?;
    if reach != Reach::LocalNetwork {
        let online = timeout(Duration::from_secs(10), endpoint.online()).await;
        // Without a public relay, the same network may still work. But someone
        // who chose a relay should know that it does not.
        if let (Reach::Relay(relay), Err(_)) = (&reach, &online) {
            endpoint.close().await;
            bail!("The relay {relay} cannot be reached");
        }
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
                    receive_guest(incoming, (secret, is_lasting), &next, &members, &events).await.ok();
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
    (secret, is_lasting): ([u8; 16], bool),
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
    // The connection proves that they have it.
    let key = hello.is_lasting.then(|| connection.remote_id());
    let is_friend = key.is_some_and(|it| lock(members).friends.contains(&it));
    let is_invited = hello.secret.is_some_and(|theirs| {
        // Takes the same time wherever the first difference is.
        let pairs = secret.iter().zip(&theirs);
        pairs.fold(0, |found, (a, b)| found | (a ^ b)) == 0
    });
    if !is_friend && !is_invited {
        let reason = if hello.secret.is_some() {
            "The invite is no longer valid"
        } else {
            "They do not have you as a friend yet. Ask them for an invite"
        };
        return refuse(&mut send, reason).await;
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
    events.unbounded_send(Event::Asks { peer, name, key }).ok();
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
        wire::write(&mut send, &Answer::Admitted { is_lasting }).await?;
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
    relay: Option<RelayUrl>,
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
        Answer::Admitted { is_lasting } => {
            let host = is_lasting.then(|| connection.remote_id());
            events.unbounded_send(Event::Admitted { host, relay }).ok();
        }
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
    fn relay_addresses_are_read() {
        let read = |text| relay_address(text).map(|it| it.to_string());
        assert_eq!(
            read(" relay.example.org ").unwrap(),
            "https://relay.example.org/"
        );
        assert!(read("http://10.0.0.2:3340").is_ok());
        for text in ["", "ftp://example.org", "two words", "https://"] {
            assert!(read(text).is_err(), "{text}");
        }
    }

    fn next(events: &mut Events) -> Event {
        for _ in 0..6000 {
            match events.try_recv() {
                Ok(event) => return event,
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        panic!("no event");
    }

    fn start_relay(runtime: &tokio::runtime::Runtime) -> (iroh_relay::server::Server, RelayUrl) {
        use iroh_relay::server::{RelayConfig, Server, ServerConfig};

        let server = runtime.block_on(async {
            let mut config = ServerConfig::default();
            config.relay = Some(RelayConfig::new((std::net::Ipv4Addr::LOCALHOST, 0)));
            Server::spawn(config).await.unwrap()
        });
        let relay = relay_address(&format!("http://{}", server.http_addr().unwrap())).unwrap();
        (server, relay)
    }

    #[test]
    fn friends_need_no_invite() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, relay) = start_relay(&runtime);
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str| Some(folder.path().join(name));
        let reach = Reach::Relay(relay.clone());
        let invite = |events: &mut Events| match next(events) {
            Event::Invite(invite) => invite,
            other => panic!("{other:?}"),
        };

        // They meet through an invite.
        let (first, mut at_first) = host(reach.clone(), file("host"));
        let old_invite = invite(&mut at_first);
        let (link, mut at_guest) = join(&old_invite, "Ada", Reach::Internet, file("ada")).unwrap();
        let Event::Asks { peer, key, .. } = next(&mut at_first) else {
            panic!("nobody asks");
        };
        let ada = key.unwrap();
        first.admit(peer);
        let Event::Admitted { host: key, relay } = next(&mut at_guest) else {
            panic!("not admitted");
        };
        let friend = Friend {
            key: key.unwrap(),
            name: "Host".into(),
            relay,
        };
        drop(link);
        drop(first);

        // Another session right after it has the same key.
        let (second, mut at_second) = host(reach, file("host"));
        invite(&mut at_second);
        let refused = |mut events: Events| match next(&mut events) {
            Event::Ended(reason) => reason,
            other => panic!("{other:?}"),
        };
        let (_link, events) = join_friend(&friend, "Ada", file("ada"));
        assert!(refused(events).contains("as a friend yet"));
        second.set_friends([ada]);
        // Someone else, who says the same name.
        let (_link, events) = join_friend(&friend, "Ada", file("eve"));
        assert!(refused(events).contains("as a friend yet"));
        let (_link, _events) = join_friend(&friend, "Ada", file("ada"));
        let Event::Asks { key, .. } = next(&mut at_second) else {
            panic!("nobody asks");
        };
        assert_eq!(key, Some(ada));
        runtime.block_on(server.shutdown()).ok();
    }

    #[test]
    fn people_meet_through_their_own_relay() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, relay) = start_relay(&runtime);

        let (host, mut at_host) = host(Reach::Relay(relay.clone()), None);
        let invite = match next(&mut at_host) {
            Event::Invite(invite) => invite,
            other => panic!("{other:?}"),
        };
        // Without other addresses, only the relay leads to the host.
        let mut invite = Invite::parse(&invite).unwrap();
        assert_eq!(invite.host.relay_urls().collect::<Vec<_>>(), [&relay]);
        invite.host = EndpointAddr::new(invite.host.id).with_relay_url(relay);
        let (link, mut at_guest) =
            join(&invite.to_text().unwrap(), "Ada", Reach::Internet, None).unwrap();
        let Event::Asks { peer, .. } = next(&mut at_host) else {
            panic!("nobody asks");
        };
        host.admit(peer);
        assert!(matches!(next(&mut at_host), Event::Joined(_)));
        host.send(peer, Message::Ready);
        assert!(matches!(
            next(&mut at_guest),
            Event::Admitted {
                host: None,
                relay: Some(_)
            }
        ));
        let arrived = next(&mut at_guest);
        assert!(matches!(
            arrived,
            Event::Message {
                message: Message::Ready,
                ..
            }
        ));
        drop(link);
        assert!(matches!(next(&mut at_host), Event::Left(_)));
        drop(host);
        runtime.block_on(server.shutdown()).ok();
    }

    #[test]
    fn an_unreachable_relay_is_reported() {
        let relay = relay_address("http://127.0.0.1:9").unwrap();
        let (_host, mut events) = host(Reach::Relay(relay), None);
        let event = next(&mut events);
        assert!(matches!(event, Event::Ended(reason) if reason.contains("cannot be reached")));
    }

    #[test]
    fn names_are_tidied() {
        assert_eq!(tidy_name(" A\nda\u{7} "), "Ada");
        assert_eq!(tidy_name("\n"), "Someone");
        assert_eq!(tidy_name(&"x".repeat(500)).len(), MAX_NAME);
    }
}
