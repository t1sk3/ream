//! Connects the members of a session. The host passes messages on, so guests
//! only need to reach the host. Connections are encrypted, also over a relay.

use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket},
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail, ensure};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use futures_channel::mpsc as events;
use iroh::{
    Endpoint, EndpointAddr, RelayMode, RelayUrl,
    address_lookup::{DnsAddressLookup, PkarrResolver},
    endpoint::{BindOpts, Connection, ConnectionError, Incoming, RecvStream, SendStream, presets},
};
use serde::{Deserialize, Deserializer, Serialize};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::{
    Door, ProjectId,
    identity::{Friend, Identity, PersonKey},
    version,
    wire::{self, Message},
};

const ALPN: &[u8] = b"ream/session/6";
const INVITE_PREFIX: &str = "ream-";
const MAX_HELLO: usize = 4096;
const MAX_NAME: usize = 60;
/// People who wait for the host's decision at the same time.
const MAX_WAITING: usize = 16;
/// Messages to one member that are not sent yet. Whoever falls behind this far
/// is disconnected, so that memory stays bounded.
const MAX_QUEUE: usize = 20_000;
/// How long to wait in all for the ports that old invites name. The session
/// before this one leaves whichever it had in this time, so the ports after
/// the first one need no time of their own.
const PORT_PATIENCE: Duration = Duration::from_secs(3);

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
        /// Which of the host's secrets their invite has. Friends need none.
        secret: Option<usize>,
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
    /// Someone with this version of Ream, which cannot share with this
    /// one, tried to join.
    OtherVersion(String),
    /// The last event.
    Ended(String),
}

pub type Events = events::UnboundedReceiver<Event>;
type EventSender = events::UnboundedSender<Event>;

/// Why a session ended for someone who may not take part.
/// Sent in English, as all reasons for refusing, and translated where shown.
pub const REFUSED: &str = tr_mark!("The host did not let you in");

/// The host's other reasons for refusing, after which coming back later can
/// still help.
const TOO_MANY: &str = tr_mark!("Too many people are waiting to join");
const OTHER_PROJECT: &str = tr_mark!("The host shares another project now");
const LEFT: &str = tr_mark!("The host ended the session");

const STOPPED: &str = tr_mark!("The host stopped sharing the project");
const REMOVED: &str = tr_mark!("The host removed you from the session");

/// Why the host closes a connection, as the code of that. Versions before
/// 0.11 always say 0, and do not look at it.
const CLOSED_FOR_NOW: u32 = 0;
const CLOSED_FOR_YOU: u32 = 1;
const CLOSED_FOR_GOOD: u32 = 2;

/// Whoever knows one may ask to join.
pub type Secret = [u8; 16];

pub fn new_secret() -> Result<Secret> {
    let mut secret = [0; 16];
    getrandom::fill(&mut secret).context("no random numbers")?;
    Ok(secret)
}

/// Takes the same time wherever the first difference is.
pub fn is_same_secret(a: &Secret, b: &Secret) -> bool {
    a.iter().zip(b).fold(0, |found, (a, b)| found | (a ^ b)) == 0
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Invite {
    pub host: EndpointAddr,
    pub secret: Secret,
}

impl Invite {
    pub fn to_text(&self, prefix: &str) -> Result<String> {
        let bytes = postcard::to_stdvec(self)?;
        Ok(format!("{prefix}{}", BASE64_URL_SAFE_NO_PAD.encode(bytes)))
    }

    pub fn parse(text: &str, prefix: &str) -> Result<Self> {
        // Mail programs like to break long lines.
        let text: String = text.split_whitespace().collect();
        let code = text
            .strip_prefix(prefix)
            .with_context(|| format!("this does not start with {prefix}"))?;
        let bytes = BASE64_URL_SAFE_NO_PAD.decode(code).ok();
        bytes
            .and_then(|it| postcard::from_bytes(&it).ok())
            .context("the invite is incomplete")
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    /// From the invite. Friends need none.
    secret: Option<Secret>,
    name: String,
    /// Whether the key of the connection is the same in other sessions.
    is_lasting: bool,
    /// Which project they come back to, if they had one from this host. This
    /// comes last, as versions before 0.11 do not send it, and ignore it.
    #[serde(deserialize_with = "or_none")]
    project: Option<ProjectId>,
}

/// What an older version did not send counts as nothing.
fn or_none<'de, D: Deserializer<'de>>(from: D) -> Result<Option<ProjectId>, D::Error> {
    Ok(Option::deserialize(from).unwrap_or(None))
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
    secrets: Vec<Secret>,
    /// Where others find us, once that is known.
    address: Option<EndpointAddr>,
    /// Which one is shared, for those who come back.
    project: Option<ProjectId>,
    /// Whom the host sent away.
    removed: HashSet<Peer>,
    /// Coming back later does not help, as this project is shared no more.
    is_stopped: bool,
}

impl Members {
    /// The code to close the connection of someone with.
    fn farewell(&self, peer: Peer) -> u32 {
        if self.removed.contains(&peer) {
            CLOSED_FOR_YOU
        } else if self.is_stopped {
            CLOSED_FOR_GOOD
        } else {
            CLOSED_FOR_NOW
        }
    }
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
        let mut members = lock(&self.members);
        members.removed.insert(peer);
        members.joined.remove(&peer);
    }

    /// Guests hear at the end that coming back does not help.
    pub fn stop(&self) {
        lock(&self.members).is_stopped = true;
    }

    /// Whoever comes back for another project is not let in.
    pub fn set_project(&self, project: ProjectId) {
        lock(&self.members).project = Some(project);
    }

    /// The invite with one of the secrets, once others can reach us.
    pub fn invite(&self, secret: usize) -> Option<String> {
        let members = lock(&self.members);
        let invite = Invite {
            host: members.address.clone()?,
            secret: *members.secrets.get(secret)?,
        };
        invite.to_text(INVITE_PREFIX).ok()
    }

    /// Makes invites with the old secrets useless.
    pub fn set_secrets(&self, secrets: Vec<Secret>) {
        lock(&self.members).secrets = secrets;
    }

    /// Replaces the first invite, so that the one people had stops working.
    /// Others, such as that of a server, stay.
    pub fn renew_invite(&self, secret: Secret) -> Result<String> {
        {
            let mut members = lock(&self.members);
            match members.secrets.first_mut() {
                Some(first) => *first = secret,
                None => members.secrets.push(secret),
            }
        }
        self.invite(0).context("not reachable yet")
    }

    /// Another invite, and the number of its secret.
    pub fn new_invite(&self) -> Result<(usize, String)> {
        let number = {
            let mut members = lock(&self.members);
            members.secrets.push(new_secret()?);
            members.secrets.len() - 1
        };
        let invite = self.invite(number).context("not reachable yet")?;
        Ok((number, invite))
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
pub struct Link {
    outbox: Outbox,
    is_refused: Arc<AtomicBool>,
}

impl Link {
    /// Once it ended: whether trying again with the same invite is useless.
    pub fn is_refused(&self) -> bool {
        self.is_refused.load(Ordering::Relaxed)
    }

    pub fn send(&self, message: Message) {
        // A lost connection shows up as `Event::Ended`.
        self.outbox.try_send(Arc::new(message)).ok();
    }
}

/// Opens a session. [`Event::Invite`] follows once others can join. The file
/// keeps the user's key; without one they are a stranger to everybody.
pub fn host(reach: Reach, identity: Option<PathBuf>) -> (Host, Events) {
    host_with(reach, identity, Vec::new())
}

/// Like [`host`], with secrets from before, so that old invites stay useful.
pub fn host_with(reach: Reach, identity: Option<PathBuf>, secrets: Vec<Secret>) -> (Host, Events) {
    let (events, receiver) = events::unbounded();
    let (open, closed) = oneshot::channel();
    let members = Shared::default();
    lock(&members).secrets = secrets;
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
    let invite = Invite::parse(invite, INVITE_PREFIX)?;
    let reach = reach_of(&invite.host, reach);
    let secret = Some(invite.secret);
    Ok(enter(invite.host, secret, name, reach, identity, None))
}

/// Like [`join`] and [`join_friend`], for someone who has a copy of this
/// project from before and wants no other.
pub fn join_again(
    door: &Door,
    project: ProjectId,
    name: &str,
    reach: Reach,
    identity: Option<PathBuf>,
) -> Result<(Link, Events)> {
    let project = Some(project);
    Ok(match door {
        Door::Invite(invite) => {
            let invite = Invite::parse(invite, INVITE_PREFIX)?;
            let reach = reach_of(&invite.host, reach);
            let secret = Some(invite.secret);
            enter(invite.host, secret, name, reach, identity, project)
        }
        Door::Friend(friend) => {
            let (host, reach) = way_to(friend);
            enter(host, None, name, reach, identity, project)
        }
    })
}

/// Asks to join the session of a friend, who must know the user as one too.
pub fn join_friend(friend: &Friend, name: &str, identity: Option<PathBuf>) -> (Link, Events) {
    let (host, reach) = way_to(friend);
    enter(host, None, name, reach, identity, None)
}

fn way_to(friend: &Friend) -> (EndpointAddr, Reach) {
    let mut host = EndpointAddr::new(friend.key);
    let mut reach = Reach::Internet;
    if let Some(relay) = &friend.relay {
        host = host.with_relay_url(relay.clone());
        reach = Reach::Relay(relay.clone());
    }
    (host, reach)
}

/// Hosts with a relay of their own do not want the public ones involved.
pub(crate) fn reach_of(host: &EndpointAddr, reach: Reach) -> Reach {
    let public = RelayMode::Default.relay_map();
    let own = host.relay_urls().find(|it| !public.contains(it));
    match own {
        Some(relay) if reach == Reach::Internet => Reach::Relay(relay.clone()),
        _ => reach,
    }
}

fn enter(
    host: EndpointAddr,
    secret: Option<Secret>,
    name: &str,
    reach: Reach,
    identity: Option<PathBuf>,
    project: Option<ProjectId>,
) -> (Link, Events) {
    let name = tidy_name(name);
    let is_refused = Arc::new(AtomicBool::new(false));
    let link_refused = is_refused.clone();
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
            project,
        };
        let endpoint = bind(reach, &me, false).await?;
        let visit = visit(
            &endpoint,
            host,
            relay,
            &hello,
            outgoing,
            &events,
            &is_refused,
        );
        let result = visit.await;
        endpoint.close().await;
        result
    });
    let link = Link {
        outbox,
        is_refused: link_refused,
    };
    (link, receiver)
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
            Ok(()) => tr!("The session ended").to_string(),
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
    bind_for(ALPN, reach, me, accepts).await
}

pub(crate) async fn bind_for(
    protocol: &[u8],
    reach: Reach,
    me: &Identity,
    accepts: bool,
) -> Result<Endpoint> {
    let builder = || {
        let builder = match &reach {
            Reach::Internet if accepts => Endpoint::builder(presets::N0),
            // Guests look for others, but nobody needs to find them.
            Reach::Internet => Endpoint::builder(presets::N0)
                .clear_address_lookup()
                .address_lookup(PkarrResolver::n0_dns())
                .address_lookup(DnsAddressLookup::n0_dns()),
            Reach::Relay(relay) => {
                Endpoint::builder(presets::Minimal).relay_mode(RelayMode::custom([relay.clone()]))
            }
            Reach::LocalNetwork => {
                Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
            }
        };
        let protocols = if accepts {
            vec![protocol.to_vec(), version::ALPN.to_vec()]
        } else {
            vec![]
        };
        builder.secret_key(me.key.clone()).alpns(protocols)
    };
    if accepts && me.is_lasting() {
        // Old invites then work again without a relay that knows where we are.
        let start = Instant::now();
        for port in ports_of(me.key.public()) {
            loop {
                let optional = BindOpts::default().set_is_required(false);
                let fixed = builder()
                    .bind_addr((Ipv4Addr::UNSPECIFIED, port))?
                    .bind_addr_with_opts((Ipv6Addr::UNSPECIFIED, port), optional)?;
                if let Ok(endpoint) = fixed.bind().await {
                    return Ok(endpoint);
                }
                // The session before this one may still have it for a moment.
                if is_forbidden(port) || start.elapsed() >= PORT_PATIENCE {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        eprintln!("The usual ports are taken, so old invites may need a relay to work");
    }
    let endpoint = builder().bind().await;
    endpoint.context("cannot use the network")
}

/// Some of those that no known service has, always the same for a key and
/// tried in this order, so that a session after a restart has the same port
/// again also where the first one cannot be used.
fn ports_of(key: PersonKey) -> [u16; 4] {
    let bytes = key.as_bytes();
    [0, 2, 4, 6].map(|it| 0xc000 | u16::from_le_bytes([bytes[it], bytes[it + 1]]))
}

/// Whether the system keeps the port for itself, as Windows does with whole
/// blocks of them. Waiting does not help then.
fn is_forbidden(port: u16) -> bool {
    UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))
        .is_err_and(|it| it.kind() == std::io::ErrorKind::PermissionDenied)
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
    wait_until_reachable(&endpoint, &reach).await?;
    let invite = {
        let mut members = lock(&members);
        if members.secrets.is_empty() {
            members.secrets.push(new_secret()?);
        }
        members.address = Some(endpoint.addr());
        Invite {
            host: endpoint.addr(),
            secret: members.secrets[0],
        }
    };
    let invite = invite.to_text(INVITE_PREFIX)?;
    events.unbounded_send(Event::Invite(invite)).ok();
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
                    receive_guest(incoming, is_lasting, &next, &members, &events).await.ok();
                });
            }
            Some(_) = guests.join_next() => {}
        }
    }
    // What was said last still arrives, if it can be sent soon.
    {
        let mut members = lock(&members);
        members.waiting.clear();
        members.joined.clear();
        members.secrets.clear();
        members.friends.clear();
    }
    let rest = async { while guests.join_next().await.is_some() {} };
    timeout(Duration::from_secs(2), rest).await.ok();
    endpoint.close().await;
    Ok(())
}

pub(crate) async fn wait_until_reachable(endpoint: &Endpoint, reach: &Reach) -> Result<()> {
    if *reach == Reach::LocalNetwork {
        return Ok(());
    }
    let online = timeout(Duration::from_secs(10), endpoint.online()).await;
    // Without a public relay, the same network may still work. But someone who
    // chose a relay should know that it does not.
    if let (Reach::Relay(relay), Err(_)) = (reach, &online) {
        endpoint.close().await;
        bail!(tr!("The relay {relay} cannot be reached", relay = relay));
    }
    Ok(())
}

async fn receive_guest(
    incoming: Incoming,
    is_lasting: bool,
    next: &AtomicU64,
    members: &Shared,
    events: &EventSender,
) -> Result<()> {
    let connection = timeout(Duration::from_secs(20), incoming).await??;
    if connection.alpn() == version::ALPN {
        let theirs = version::answer(&connection).await?;
        events.unbounded_send(Event::OtherVersion(theirs)).ok();
        return Ok(());
    }
    let greeting = async {
        let (send, mut recv) = connection.accept_bi().await?;
        let hello: Hello = wire::read(&mut recv, MAX_HELLO).await?;
        anyhow::Ok((connection, send, recv, hello))
    };
    let (connection, mut send, recv, hello) = timeout(Duration::from_secs(20), greeting).await??;
    // Before the secret, as each project has its own: theirs may well be right
    // for the other one.
    let is_other = {
        let shared = lock(members).project;
        hello
            .project
            .is_some_and(|it| shared.is_some_and(|shared| it != shared))
    };
    if is_other {
        return refuse(&mut send, OTHER_PROJECT).await;
    }
    // The connection proves that they have it.
    let key = hello.is_lasting.then(|| connection.remote_id());
    let is_friend = key.is_some_and(|it| lock(members).friends.contains(&it));
    let secret = hello.secret.and_then(|theirs| {
        let members = lock(members);
        let mut secrets = members.secrets.iter();
        secrets.position(|it| is_same_secret(it, &theirs))
    });
    if !is_friend && secret.is_none() {
        let reason = if hello.secret.is_some() {
            tr_mark!("The invite is no longer valid")
        } else {
            tr_mark!("They do not have you as a friend yet. Ask them for an invite")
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
        return refuse(&mut send, TOO_MANY).await;
    }
    let name = tidy_name(&hello.name);
    let asks = Event::Asks {
        peer,
        name,
        key,
        secret,
    };
    events.unbounded_send(asks).ok();
    let admitted = tokio::select! {
        decision = &mut decided => decision,
        _ = connection.closed() => {
            lock(members).waiting.remove(&peer);
            events.unbounded_send(Event::Left(peer)).ok();
            return Ok(());
        }
    };
    match admitted {
        Ok(true) => {}
        Ok(false) => return refuse(&mut send, REFUSED).await,
        // The session ended before the host decided.
        Err(_) => {
            let is_stopped = lock(members).is_stopped;
            return refuse(&mut send, if is_stopped { STOPPED } else { LEFT }).await;
        }
    }
    let (outbox, outgoing) = mpsc::channel(MAX_QUEUE);
    lock(members).joined.insert(peer, outbox);
    let result = async {
        wire::write(&mut send, &Answer::Admitted { is_lasting }).await?;
        events.unbounded_send(Event::Joined(peer)).ok();
        let farewell = || lock(members).farewell(peer);
        talk(&connection, send, recv, outgoing, events, peer, farewell).await
    };
    let result = result.await;
    lock(members).joined.remove(&peer);
    lock(members).removed.remove(&peer);
    events.unbounded_send(Event::Left(peer)).ok();
    result.map(drop)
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
    is_refused: &AtomicBool,
) -> Result<()> {
    let connection = connect(endpoint, host, ALPN, Callee::Host).await?;
    let (mut send, mut recv) = connection.open_bi().await?;
    wire::write(&mut send, hello).await?;
    let answer = tokio::select! {
        answer = wire::read(&mut recv, MAX_HELLO) => answer,
        // The user may give up while the host thinks about it.
        () = until_dropped(&outgoing) => return Ok(()),
    };
    match answer.context(tr!("The host ended the session"))? {
        Answer::Admitted { is_lasting } => {
            let host = is_lasting.then(|| connection.remote_id());
            events.unbounded_send(Event::Admitted { host, relay }).ok();
        }
        Answer::Refused(reason) => {
            let may_help = [TOO_MANY, OTHER_PROJECT, LEFT].contains(&reason.as_str());
            is_refused.store(!may_help, Ordering::Relaxed);
            bail!("{}", ream_i18n::lookup(&reason))
        }
    }
    let talk = talk(&connection, send, recv, outgoing, events, 0, || {
        CLOSED_FOR_NOW
    });
    let reason = match talk.await? {
        CLOSED_FOR_YOU => REMOVED,
        CLOSED_FOR_GOOD => STOPPED,
        _ => return Ok(()),
    };
    is_refused.store(true, Ordering::Relaxed);
    bail!("{}", ream_i18n::lookup(reason))
}

/// Who is called, for what to say when that fails.
#[derive(Clone, Copy)]
pub(crate) enum Callee {
    Host,
    Server,
}

/// Connects within 40 seconds. Two versions of Ream that cannot work together
/// have protocols of different names, which the other side then refuses.
pub(crate) async fn connect(
    endpoint: &Endpoint,
    address: EndpointAddr,
    protocol: &[u8],
    callee: Callee,
) -> Result<Connection> {
    // Tries again until then: a server that just started, or a host that
    // just came on the network, may not be found at once.
    let attempts = async {
        loop {
            match endpoint.connect(address.clone(), protocol).await {
                Ok(connection) => return Ok(connection),
                Err(error) if is_other_version(&error) => return Err(error),
                Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
    };
    match timeout(Duration::from_secs(40), attempts).await {
        Ok(Ok(connection)) => Ok(connection),
        Ok(Err(error)) if is_other_version(&error) => {
            let theirs = version::ask(endpoint, address).await;
            bail!("{}", other_version(callee, theirs.as_deref()))
        }
        _ => bail!(
            "{}",
            match callee {
                Callee::Host => tr!("The host cannot be reached. Is the session still open?"),
                Callee::Server => tr!("The server cannot be reached"),
            }
        ),
    }
}

/// What to do when the other side has a Ream that cannot work with this
/// one: `theirs` is its version, if it said.
fn other_version(callee: Callee, theirs: Option<&str>) -> String {
    let mine = version::THIS;
    match (callee, theirs) {
        (Callee::Host, Some(theirs)) if version::is_theirs_newer(theirs) => tr!(
            "The host has Ream {theirs}, which cannot share with this Ream {mine}. Install Ream {theirs} to join.",
            theirs = theirs,
            mine = mine
        ),
        (Callee::Host, Some(theirs)) => tr!(
            "The host has Ream {theirs}, which cannot share with this Ream {mine}. The host needs Ream {mine}.",
            theirs = theirs,
            mine = mine
        ),
        (Callee::Host, None) => tr!(
            "The host has an older version of Ream, which cannot share with this Ream {mine}. The host needs Ream {mine}.",
            mine = mine
        ),
        (Callee::Server, Some(theirs)) if version::is_theirs_newer(theirs) => tr!(
            "The server has Ream {theirs}, which cannot work with this Ream {mine}. Install Ream {theirs}.",
            theirs = theirs,
            mine = mine
        ),
        (Callee::Server, Some(theirs)) => tr!(
            "The server has Ream {theirs}, which cannot work with this Ream {mine}. The server needs Ream {mine}.",
            theirs = theirs,
            mine = mine
        ),
        (Callee::Server, None) => tr!(
            "The server has an older version of Ream, which cannot work with this Ream {mine}. The server needs Ream {mine}.",
            mine = mine
        ),
    }
}

/// The other side knows none of the protocols asked for: TLS alert 120.
pub(crate) fn is_other_version(error: &iroh::endpoint::ConnectError) -> bool {
    use iroh::endpoint::{ConnectError, ConnectingError, TransportErrorCode};
    let closed = match error {
        ConnectError::Connection { source, .. }
        | ConnectError::Connecting {
            source: ConnectingError::ConnectionError { source, .. },
            ..
        } => source,
        _ => return false,
    };
    matches!(closed, ConnectionError::ConnectionClosed(close)
        if close.error_code == TransportErrorCode::crypto(120))
}

async fn until_dropped(outgoing: &mpsc::Receiver<Arc<Message>>) {
    while outgoing.sender_strong_count() > 0 {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Passes messages both ways until one side stops. Returns the code with which
/// the other side closed the connection. `farewell` is ours.
async fn talk(
    connection: &Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    mut outgoing: mpsc::Receiver<Arc<Message>>,
    events: &EventSender,
    peer: Peer,
    farewell: impl Fn() -> u32,
) -> Result<u32> {
    let sending = async {
        while let Some(message) = outgoing.recv().await {
            wire::write_message(&mut send, &message).await?;
        }
        send.finish()?;
        timeout(Duration::from_secs(2), send.stopped()).await.ok();
        anyhow::Ok(())
    };
    let receiving = async {
        loop {
            let message = wire::read_message(&mut recv).await?;
            let event = Event::Message {
                from: peer,
                message,
            };
            ensure!(events.unbounded_send(event).is_ok(), "nobody listens");
        }
        #[expect(unreachable_code, reason = "names the type of the block")]
        anyhow::Ok(())
    };
    let (result, is_theirs) = tokio::select! {
        result = sending => (result, false),
        // The other side left, which is no error.
        _ = receiving => (Ok(()), true),
    };
    // A host says why, right after its last message arrived.
    let mut code = CLOSED_FOR_NOW;
    if is_theirs
        && peer == 0
        && let Ok(ConnectionError::ApplicationClosed(close)) =
            timeout(Duration::from_secs(3), connection.closed()).await
    {
        code = u32::try_from(close.error_code.into_inner()).unwrap_or(CLOSED_FOR_NOW);
    }
    connection.close(farewell().into(), b"done");
    result.map(|()| code)
}

/// The addresses that this computer has now for reaching others. Nothing is
/// sent: the system only looks up which way a packet would go, and these
/// addresses belong to nobody.
pub fn local_addresses() -> Vec<IpAddr> {
    let ways = [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")];
    let address = |(from, to): (&str, &str)| {
        let socket = UdpSocket::bind(from).ok()?;
        socket.connect(to).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    ways.into_iter().filter_map(address).collect()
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
        let text = invite.to_text(INVITE_PREFIX).unwrap();
        let (start, end) = text.split_at(30);
        let parsed = Invite::parse(&format!(" {start}\r\n{end}\n"), INVITE_PREFIX).unwrap();
        assert_eq!((parsed.host, parsed.secret), (invite.host, invite.secret));
        assert!(Invite::parse(&text[..text.len() - 8], INVITE_PREFIX).is_err());
        assert!(Invite::parse("hello", INVITE_PREFIX).is_err());
    }

    #[tokio::test]
    async fn another_version_is_told_apart() {
        let older = Identity::take(None).await.unwrap();
        let newer = Identity::take(None).await.unwrap();
        let host = bind_for(b"ream/session/0", Reach::LocalNetwork, &older, true)
            .await
            .unwrap();
        let accepting = tokio::spawn({
            let host = host.clone();
            async move {
                while let Some(incoming) = host.accept().await {
                    if let Ok(connection) = incoming.await
                        && connection.alpn() == version::ALPN
                    {
                        tokio::spawn(async move { version::answer(&connection).await });
                    }
                }
            }
        });
        let guest = bind_for(ALPN, Reach::LocalNetwork, &newer, false)
            .await
            .unwrap();
        let error = connect(&guest, host.addr(), ALPN, Callee::Host)
            .await
            .unwrap_err();
        // The host says which Ream it has.
        let mine = version::THIS;
        assert!(
            error
                .to_string()
                .contains(&format!("The host needs Ream {mine}")),
            "{error}"
        );
        let error = connect(&guest, host.addr(), ALPN, Callee::Server)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("The server has Ream"), "{error}");
        // The same version is let in.
        assert!(
            connect(&guest, host.addr(), b"ream/session/0", Callee::Host)
                .await
                .is_ok()
        );
        accepting.abort();
    }

    /// Takes a port as soon as whoever has it is gone.
    async fn take_port(port: u16) -> UdpSocket {
        for _ in 0..20 {
            if let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
                return socket;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("port {port} stays taken");
    }

    /// Gives a port back later.
    fn leave_after(millis: u64, taken: UdpSocket) {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(millis)).await;
            drop(taken);
        });
    }

    /// Someone whose first two ports nobody has, with these ports taken. Other
    /// tests may use any port, and Windows keeps whole blocks for itself.
    async fn with_free_ports(folder: &std::path::Path) -> (Identity, [UdpSocket; 2]) {
        for number in 0..100 {
            let file = folder.join(number.to_string());
            let me = Identity::take(Some(&file)).await.unwrap();
            let [first, second, ..] = ports_of(me.key.public());
            let take = |port| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port));
            if let (Ok(first), Ok(second)) = (take(first), take(second)) {
                return (me, [first, second]);
            }
        }
        panic!("no free ports");
    }

    #[tokio::test]
    async fn the_port_of_old_invites_is_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let (me, [first, mut second]) = with_free_ports(folder.path()).await;
        let port_of = |socket: &UdpSocket| socket.local_addr().unwrap().port();
        let (first_port, second_port) = (port_of(&first), port_of(&second));
        let ports = |endpoint: &Endpoint| {
            let sockets = endpoint.bound_sockets();
            sockets.iter().map(|it| it.port()).collect::<Vec<_>>()
        };
        // Whoever had it before is a moment late.
        leave_after(500, first);
        let endpoint = bind(Reach::LocalNetwork, &me, true).await.unwrap();
        assert!(ports(&endpoint).contains(&first_port));
        endpoint.close().await;
        drop(endpoint);
        // If someone keeps it, the next one is as good, and the same each time.
        // Whoever had that one can be late too: the wait for the first port is
        // time for all of them.
        let _first = take_port(first_port).await;
        for _ in 0..2 {
            leave_after(2000, second);
            let endpoint = bind(Reach::LocalNetwork, &me, true).await.unwrap();
            let now = ports(&endpoint);
            assert!(now.contains(&second_port), "{now:?}, not {second_port}");
            endpoint.close().await;
            drop(endpoint);
            second = take_port(second_port).await;
        }
    }

    #[test]
    fn the_message_says_who_needs_which_version() {
        let mine = version::THIS;
        let newer = other_version(Callee::Host, Some("99.0.0"));
        assert!(newer.contains("Install Ream 99.0.0"), "{newer}");
        let older = other_version(Callee::Host, Some("0.1.0"));
        assert!(
            older.contains(&format!("The host needs Ream {mine}")),
            "{older}"
        );
        let silent = other_version(Callee::Server, None);
        assert!(silent.contains("an older version"), "{silent}");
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
    fn a_new_invite_retires_the_old_one() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, relay) = start_relay(&runtime);
        let reach = Reach::Relay(relay);
        let (host, mut at_host) = host(reach, None);
        let old = match next(&mut at_host) {
            Event::Invite(invite) => invite,
            other => panic!("{other:?}"),
        };
        let (_, kept) = host.new_invite().unwrap();
        let new = host.renew_invite([5; 16]).unwrap();
        assert_ne!(new, old);
        let ended = |mut events: Events| match next(&mut events) {
            Event::Ended(reason) => reason,
            other => panic!("{other:?}"),
        };
        let (_link, events) = join(&old, "Eve", Reach::Internet, None).unwrap();
        assert!(ended(events).contains("no longer valid"));
        // The new one and other invites, such as that of a server, work.
        for invite in [new, kept] {
            let (_link, _events) = join(&invite, "Ada", Reach::Internet, None).unwrap();
            assert!(matches!(next(&mut at_host), Event::Asks { .. }));
        }
        runtime.block_on(server.shutdown()).ok();
    }

    /// One session of a host who goes by the guestbook, and one guest who
    /// tries this invite. Returns whether they came in without a question, or
    /// what they were told, and the invite of this session.
    fn try_to_come_back(
        reach: &Reach,
        folder: &std::path::Path,
        guest: &str,
        invite: Option<&str>,
    ) -> (Result<crate::Verdict, String>, String) {
        let book = crate::Guestbook::open(&folder.join("hosting"), folder).unwrap();
        book.save().unwrap();
        let (host, mut at_host) = host_with(
            reach.clone(),
            Some(folder.join("host")),
            vec![book.secret()],
        );
        let Event::Invite(now) = next(&mut at_host) else {
            panic!("no invite");
        };
        let identity = Some(folder.join(guest));
        let invite = invite.unwrap_or(&now);
        let (_link, mut at_guest) = join(invite, "Ada", Reach::Internet, identity).unwrap();
        // Whichever comes first: the host hears of them, or they are refused.
        for _ in 0..6000 {
            if let Ok(Event::Asks { key, peer, .. }) = at_host.try_recv() {
                let verdict = book.verdict(key, false);
                host.refuse(peer);
                return (Ok(verdict), now);
            }
            if let Ok(Event::Ended(reason)) = at_guest.try_recv() {
                return (Err(reason), now);
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("nothing happens");
    }

    #[test]
    fn an_old_invite_works_after_a_restart_until_there_is_a_new_one() {
        use crate::{Guestbook, Known, Returning, Role, Verdict};

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, relay) = start_relay(&runtime);
        let reach = Reach::Relay(relay);
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let open = || Guestbook::open(&folder.join("hosting"), folder).unwrap();
        let key = |name: &str| {
            let file = folder.join(name);
            let me = Identity::take(Some(&file));
            runtime.block_on(me).unwrap().key.public()
        };

        let (first, invite) = try_to_come_back(&reach, folder, "ada", None);
        assert_eq!(first, Ok(Verdict::Ask));
        let ada = Known {
            key: key("ada"),
            name: "Ada".into(),
            role: Role::Viewer,
        };
        open().let_in(ada.clone()).unwrap();
        let again = |guest| try_to_come_back(&reach, folder, guest, Some(&invite)).0;
        assert_eq!(again("ada"), Ok(Verdict::LetIn(Role::Viewer)));
        // Someone else with the same invite.
        assert_eq!(again("eve"), Ok(Verdict::Ask));

        open().renew(new_secret().unwrap()).unwrap();
        assert!(again("ada").unwrap_err().contains("no longer valid"));
        let (with_new, _) = try_to_come_back(&reach, folder, "ada", None);
        assert_eq!(with_new, Ok(Verdict::LetIn(Role::Viewer)));

        for returning in [Returning::Friends, Returning::Nobody] {
            open().set_returning(Returning::Everyone, vec![]).unwrap();
            let invite = try_to_come_back(&reach, folder, "ada", None).1;
            open().set_returning(returning, vec![]).unwrap();
            let (result, _) = try_to_come_back(&reach, folder, "ada", Some(&invite));
            assert!(result.unwrap_err().contains("no longer valid"));
        }
        runtime.block_on(server.shutdown()).ok();
    }

    #[test]
    fn greetings_of_older_versions_are_read() {
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Old {
            secret: Option<Secret>,
            name: String,
            is_lasting: bool,
        }
        let old = Old {
            secret: Some([4; 16]),
            name: "Ada".into(),
            is_lasting: true,
        };
        let bytes = postcard::to_stdvec(&old).unwrap();
        let mut hello: Hello = postcard::from_bytes(&bytes).unwrap();
        assert_eq!((hello.name.as_str(), hello.project), ("Ada", None));
        // And they read ours.
        hello.project = Some([7; 16]);
        let bytes = postcard::to_stdvec(&hello).unwrap();
        assert_eq!(postcard::from_bytes::<Old>(&bytes).unwrap(), old);
        let again: Hello = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(again.project, Some([7; 16]));
    }

    #[test]
    fn guests_hear_whether_coming_back_helps() {
        let visit = |project: Option<ProjectId>, act: &dyn Fn(Host, Peer)| {
            let (host, mut at_host) = host(Reach::LocalNetwork, None);
            let Event::Invite(invite) = next(&mut at_host) else {
                panic!("no invite");
            };
            host.set_project([1; 16]);
            if project == Some([2; 16]) {
                // Another project has another secret.
                host.renew_invite(new_secret().unwrap()).unwrap();
                thread::sleep(Duration::from_millis(100));
            }
            let (link, mut at_guest) = match project {
                Some(project) => {
                    let door = Door::Invite(invite);
                    join_again(&door, project, "Ada", Reach::LocalNetwork, None).unwrap()
                }
                None => join(&invite, "Ada", Reach::LocalNetwork, None).unwrap(),
            };
            if project != Some([2; 16]) {
                let Event::Asks { peer, .. } = next(&mut at_host) else {
                    panic!("nobody asks");
                };
                act(host, peer);
            }
            loop {
                if let Event::Ended(reason) = next(&mut at_guest) {
                    return (link.is_refused(), reason);
                }
            }
        };
        let come_in = |host: &Host, peer| {
            host.admit(peer);
            thread::sleep(Duration::from_millis(300));
        };
        // The host closes the project.
        let (is_refused, _) = visit(None, &|host, peer| come_in(&host, peer));
        assert!(!is_refused);
        let (is_refused, _) = visit(Some([1; 16]), &|host, _| drop(host));
        assert!(!is_refused);
        // The host shares something else now.
        let (is_refused, reason) = visit(Some([2; 16]), &|_, _| {});
        assert!(
            !is_refused && reason.contains("another project"),
            "{reason}"
        );

        let (is_refused, reason) = visit(None, &|host, peer| {
            come_in(&host, peer);
            host.stop();
        });
        assert!(is_refused && reason.contains("stopped"), "{reason}");
        let (is_refused, reason) = visit(None, &|host, peer| {
            come_in(&host, peer);
            host.remove(peer);
            // The session goes on for the others.
            thread::sleep(Duration::from_millis(500));
        });
        assert!(is_refused && reason.contains("removed you"), "{reason}");
        let (is_refused, _) = visit(None, &|host, peer| {
            host.refuse(peer);
            thread::sleep(Duration::from_millis(300));
        });
        assert!(is_refused);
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
        let mut invite = Invite::parse(&invite, INVITE_PREFIX).unwrap();
        assert_eq!(invite.host.relay_urls().collect::<Vec<_>>(), [&relay]);
        invite.host = EndpointAddr::new(invite.host.id).with_relay_url(relay);
        let (link, mut at_guest) = join(
            &invite.to_text(INVITE_PREFIX).unwrap(),
            "Ada",
            Reach::Internet,
            None,
        )
        .unwrap();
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
