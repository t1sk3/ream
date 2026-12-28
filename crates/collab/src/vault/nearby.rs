//! Those who have a sealed project open at the same time find each other
//! through a note in the shared folder, and then pass their changes straight
//! to each other instead of waiting for the sync program. The changes are the
//! same sealed ones that go into the folder, so nothing arrives twice.
//!
//! Carets and what people write to each other go the same way, and nowhere
//! else.
//!
//! The note holds the network address, sealed with the project's key. Only
//! those with the key can read it, and a connection is only used once the
//! other side has shown that it has the key too.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result, ensure};
use futures_channel::mpsc as events;
use iroh::{
    Endpoint, EndpointAddr, EndpointId,
    endpoint::{Connection, RecvStream, SendStream},
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use super::{Keyring, is_plain};
use crate::{
    Reach,
    identity::Identity,
    network::{bind_for, is_other_version, wait_until_reachable},
    version,
    wire::{self, MAX_MESSAGE},
};

const ALPN: &[u8] = b"ream/nearby/2";
const MAX_HELLO: usize = 4096;
/// How often the note is written again, and the folder read.
const REFRESH: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(10);
/// A note older than this is from someone who left without removing it.
const STALE: Duration = Duration::from_secs(3 * 60);
const MAX_PEOPLE: usize = 16;
const HELLO: &[u8] = b"ream nearby hello";

/// What the note in the folder says, sealed.
#[derive(Serialize, Deserialize)]
struct Note {
    writer: u64,
    address: EndpointAddr,
    /// Milliseconds since 1970.
    time: u64,
}

/// Shows the other side that we have the key: only then do they listen.
#[derive(Serialize, Deserialize)]
struct Hello {
    sealed: Vec<u8>,
}

#[derive(Clone, Serialize, Deserialize)]
enum Passed {
    Change {
        name: String,
        sealed: Vec<u8>,
    },
    /// Where someone is: a file of the project and a selection in bytes.
    Caret {
        name: String,
        place: Option<(String, usize, usize)>,
    },
    Remark {
        name: String,
        text: String,
    },
}

/// Longer remarks are cut.
const MAX_REMARK: usize = 4000;

#[derive(Debug)]
pub enum NearbyEvent {
    /// A sealed change from someone, for [`super::Vault::sync_with`].
    Arrived {
        name: String,
        sealed: Vec<u8>,
    },
    /// How many others have the project open and are connected.
    People(usize),
    /// Where someone is now, with the name they go by.
    Caret {
        writer: u64,
        name: String,
        place: Option<(String, usize, usize)>,
    },
    Remark {
        writer: u64,
        name: String,
        text: String,
    },
    /// Someone with this version of Ream has it open too, but the two cannot
    /// connect. The folder still brings what they save.
    OtherVersion(String),
    /// Someone closed the project, or cannot be reached any more.
    Left(u64),
    Ended(String),
}

pub type NearbyEvents = events::UnboundedReceiver<NearbyEvent>;
type EventSender = events::UnboundedSender<NearbyEvent>;

/// Ends when dropped, and takes its note out of the folder.
pub struct Nearby {
    outbox: mpsc::UnboundedSender<Passed>,
    _closed: oneshot::Sender<()>,
}

impl Nearby {
    /// Passes one of our sealed changes to everyone connected.
    pub fn pass(&self, name: String, sealed: Vec<u8>) {
        self.outbox.send(Passed::Change { name, sealed }).ok();
    }

    /// For carets and remarks, which may come from elsewhere.
    pub fn talker(&self) -> Talker {
        Talker(self.outbox.clone())
    }
}

/// Sends carets and remarks to those connected, as long as [`Nearby`] lives.
#[derive(Clone)]
pub struct Talker(mpsc::UnboundedSender<Passed>);

impl Talker {
    /// Tells everyone connected where we are: a file and a selection.
    pub fn caret(&self, name: String, place: Option<(String, usize, usize)>) {
        self.0.send(Passed::Caret { name, place }).ok();
    }

    pub fn say(&self, name: String, text: String) {
        self.0.send(Passed::Remark { name, text }).ok();
    }
}

/// Starts to look for others in `mailbox`, on a thread of its own.
pub fn nearby(mailbox: &Path, keys: Keyring, writer: u64, reach: Reach) -> (Nearby, NearbyEvents) {
    let (outbox, inbox) = mpsc::unbounded_channel();
    let (closed, on_close) = oneshot::channel();
    let (events, receiver) = events::unbounded();
    let notes = mailbox.join("here");
    let ending = events.clone();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let work = Work {
            notes,
            keys,
            writer,
            events,
            strangers: Mutex::default(),
        };
        let result = match runtime {
            Ok(runtime) => runtime.block_on(work.run(reach, inbox, on_close)),
            Err(error) => Err(error.into()),
        };
        let reason = match result {
            Ok(()) => "Stopped".to_string(),
            Err(error) => format!("{error:#}"),
        };
        ending.unbounded_send(NearbyEvent::Ended(reason)).ok();
    });
    (
        Nearby {
            outbox,
            _closed: closed,
        },
        receiver,
    )
}

struct Work {
    /// The folder `here` in the mailbox.
    notes: PathBuf,
    keys: Keyring,
    writer: u64,
    events: EventSender,
    /// Those with another version, whom we do not call again. After an
    /// update they have another address.
    strangers: Mutex<HashSet<EndpointId>>,
}

type Peers = HashMap<u64, mpsc::UnboundedSender<Arc<Passed>>>;

impl Work {
    async fn run(
        self,
        reach: Reach,
        mut inbox: mpsc::UnboundedReceiver<Passed>,
        mut closed: oneshot::Receiver<()>,
    ) -> Result<()> {
        let me = Identity::take(None).await?;
        let endpoint = bind_for(ALPN, reach.clone(), &me, true).await?;
        wait_until_reachable(&endpoint, &reach).await?;
        let work = Arc::new(self);
        let (joined, mut joins) =
            mpsc::unbounded_channel::<(u64, Connection, SendStream, RecvStream)>();
        let mut peers: Peers = HashMap::new();
        let mut tasks = tokio::task::JoinSet::new();
        let mut refresh = tokio::time::interval(REFRESH);
        let mut look = tokio::time::interval(LOOK);
        let result = loop {
            tokio::select! {
                _ = &mut closed => break Ok(()),
                _ = refresh.tick() => {
                    if let Err(error) = work.write_note(&endpoint) {
                        break Err(error);
                    }
                }
                _ = look.tick() => {
                    for (writer, address) in work.read_notes() {
                        // One of the two calls, so that there is one connection.
                        if writer > work.writer && !peers.contains_key(&writer) {
                            let (work, endpoint, joined) = (work.clone(), endpoint.clone(), joined.clone());
                            tasks.spawn(async move {
                                if let Ok(link) = work.call(&endpoint, writer, address).await {
                                    joined.send(link).ok();
                                }
                            });
                        }
                    }
                }
                incoming = endpoint.accept() => {
                    let Some(incoming) = incoming else { break Ok(()) };
                    let (work, joined) = (work.clone(), joined.clone());
                    tasks.spawn(async move {
                        let answer = async {
                            let connection = incoming.await?;
                            if connection.alpn() == version::ALPN {
                                let theirs = version::answer(&connection).await?;
                                work.tell(NearbyEvent::OtherVersion(theirs));
                                anyhow::bail!("only asked for the version");
                            }
                            work.answer(connection).await
                        };
                        if let Ok(Ok(link)) = timeout(Duration::from_secs(20), answer).await {
                            joined.send(link).ok();
                        }
                    });
                }
                Some((writer, connection, send, recv)) = joins.recv() => {
                    if peers.len() >= MAX_PEOPLE || peers.contains_key(&writer) {
                        connection.close(0u32.into(), b"enough");
                        continue;
                    }
                    let (outgoing, to_send) = mpsc::unbounded_channel();
                    peers.insert(writer, outgoing);
                    work.tell_people(peers.len());
                    let work = work.clone();
                    tasks.spawn(async move {
                        // Its end closes their channel, which the loop notices.
                        work.talk(writer, &connection, send, recv, to_send).await.ok();
                        work.events.unbounded_send(NearbyEvent::Left(writer)).ok();
                    });
                }
                Some(passed) = inbox.recv() => {
                    let passed = Arc::new(passed);
                    let before = peers.len();
                    peers.retain(|_, it| it.send(passed.clone()).is_ok());
                    if peers.len() != before {
                        work.tell_people(peers.len());
                    }
                }
                Some(_) = tasks.join_next() => {
                    let before = peers.len();
                    peers.retain(|_, it| !it.is_closed());
                    if peers.len() != before {
                        work.tell_people(peers.len());
                    }
                }
            }
        };
        fs::remove_file(work.note_path()).ok();
        endpoint.close().await;
        result
    }

    fn note_path(&self) -> PathBuf {
        self.notes.join(format!("{:016x}", self.writer))
    }

    fn write_note(&self, endpoint: &Endpoint) -> Result<()> {
        let note = Note {
            writer: self.writer,
            address: endpoint.addr(),
            time: now(),
        };
        let sealed = self.keys.newest().seal(&postcard::to_stdvec(&note)?)?;
        fs::create_dir_all(&self.notes).context("cannot write in the shared folder")?;
        // Hidden while it is written, so that sync programs leave it out.
        let part = self.notes.join(format!(".{:016x}.part", self.writer));
        fs::write(&part, sealed)?;
        fs::rename(part, self.note_path())?;
        Ok(())
    }

    /// The others who wrote a note lately.
    fn read_notes(&self) -> Vec<(u64, EndpointAddr)> {
        let Ok(entries) = fs::read_dir(&self.notes) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_note = is_plain(&name) && name.len() == 16;
            let Ok(sealed) = fs::read(entry.path()).map_err(drop).and_then(|it| {
                if is_note && it.len() < MAX_HELLO {
                    Ok(it)
                } else {
                    Err(())
                }
            }) else {
                continue;
            };
            let Some(note) = self.open::<Note>(&sealed) else {
                continue;
            };
            let age = now().saturating_sub(note.time);
            // Its name must agree with what it says, so a copy cannot pose.
            if note.writer != self.writer
                && name == format!("{:016x}", note.writer)
                && age < STALE.as_millis() as u64
            {
                found.push((note.writer, note.address));
            }
        }
        found
    }

    fn open<T: for<'a> Deserialize<'a>>(&self, sealed: &[u8]) -> Option<T> {
        let plain = self.keys.open(sealed).ok()?;
        postcard::from_bytes(&plain).ok()
    }

    fn hello(&self) -> Result<Hello> {
        let mut plain = HELLO.to_vec();
        plain.extend(self.writer.to_le_bytes());
        let sealed = self.keys.newest().seal(&plain)?;
        Ok(Hello { sealed })
    }

    /// Who the hello is from, if they have the key. A note copied from the
    /// folder is no hello.
    fn check(&self, hello: &Hello) -> Option<u64> {
        let plain = self.keys.open(&hello.sealed).ok()?;
        let writer = plain.strip_prefix(HELLO)?;
        Some(u64::from_le_bytes(writer.try_into().ok()?))
    }

    async fn call(
        &self,
        endpoint: &Endpoint,
        writer: u64,
        address: EndpointAddr,
    ) -> Result<(u64, Connection, SendStream, RecvStream)> {
        let id = address.id;
        let is_stranger = self.strangers().contains(&id);
        ensure!(!is_stranger, "they have another version");
        let connecting = endpoint.connect(address.clone(), ALPN);
        let connection = match timeout(Duration::from_secs(30), connecting).await? {
            Ok(connection) => connection,
            Err(error) => {
                // Two calls may be on their way; one of them tells it.
                if is_other_version(&error)
                    && let Some(theirs) = version::ask(endpoint, address).await
                    && self.strangers().insert(id)
                {
                    self.tell(NearbyEvent::OtherVersion(theirs));
                }
                return Err(error.into());
            }
        };
        let (mut send, mut recv) = connection.open_bi().await?;
        wire::write(&mut send, &self.hello()?).await?;
        let theirs: Hello = wire::read(&mut recv, MAX_HELLO).await?;
        ensure!(
            self.check(&theirs) == Some(writer),
            "not the one in the note"
        );
        Ok((writer, connection, send, recv))
    }

    async fn answer(
        &self,
        connection: Connection,
    ) -> Result<(u64, Connection, SendStream, RecvStream)> {
        let (mut send, mut recv) = connection.accept_bi().await?;
        let theirs: Hello = wire::read(&mut recv, MAX_HELLO).await?;
        let writer = self.check(&theirs).context("they do not have the key")?;
        ensure!(writer != self.writer, "that is us");
        wire::write(&mut send, &self.hello()?).await?;
        Ok((writer, connection, send, recv))
    }

    async fn talk(
        &self,
        writer: u64,
        connection: &Connection,
        mut send: SendStream,
        mut recv: RecvStream,
        mut outgoing: mpsc::UnboundedReceiver<Arc<Passed>>,
    ) -> Result<()> {
        let sending = async {
            while let Some(passed) = outgoing.recv().await {
                wire::write(&mut send, &*passed).await?;
            }
            anyhow::Ok(())
        };
        let receiving = async {
            loop {
                let passed: Passed = wire::read(&mut recv, MAX_MESSAGE).await?;
                let event = match passed {
                    Passed::Change { name, sealed } if is_plain(&name) => {
                        NearbyEvent::Arrived { name, sealed }
                    }
                    Passed::Change { .. } => continue,
                    Passed::Caret { name, place } => NearbyEvent::Caret {
                        writer,
                        name: name.chars().take(60).collect(),
                        place,
                    },
                    Passed::Remark { name, text } => NearbyEvent::Remark {
                        writer,
                        name: name.chars().take(60).collect(),
                        text: text.chars().take(MAX_REMARK).collect(),
                    },
                };
                ensure!(self.events.unbounded_send(event).is_ok(), "nobody listens");
            }
            #[expect(unreachable_code, reason = "names the type of the block")]
            anyhow::Ok(())
        };
        let result = tokio::select! {
            result = sending => result,
            result = receiving => result,
        };
        connection.close(0u32.into(), b"done");
        result
    }

    fn strangers(&self) -> std::sync::MutexGuard<'_, HashSet<EndpointId>> {
        self.strangers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, event: NearbyEvent) {
        self.events.unbounded_send(event).ok();
    }

    fn tell_people(&self, count: usize) {
        self.tell(NearbyEvent::People(count));
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |it| it.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt as _;

    use super::*;
    use crate::{
        vault::Key,
        version::tests::{ask_as, stranger},
    };

    #[tokio::test]
    async fn both_hear_that_the_other_has_another_version() {
        let mailbox = tempfile::tempdir().unwrap();
        let keys = Keyring::new(Key::new().unwrap());
        let (theirs, task) = stranger("99.1.2").await;
        let (sender, _receiver) = events::unbounded();
        let work = Work {
            notes: mailbox.path().join("here"),
            keys: keys.clone(),
            writer: 2,
            events: sender,
            strangers: Mutex::default(),
        };
        work.write_note(&theirs).unwrap();
        // The one with the lower number calls.
        let (_nearby, mut events) = nearby(mailbox.path(), keys, 1, Reach::LocalNetwork);
        let mut next = async || {
            let event = timeout(Duration::from_secs(60), events.next()).await;
            event.expect("an event").expect("still open")
        };
        let event = next().await;
        assert!(matches!(&event, NearbyEvent::OtherVersion(it) if it == "99.1.2"));

        // And the other way round.
        let notes = work.read_notes();
        let (_, address) = notes.into_iter().find(|it| it.0 == 1).unwrap();
        assert_eq!(ask_as("0.8.1", &theirs, address).await, version::THIS);
        let event = next().await;
        assert!(matches!(&event, NearbyEvent::OtherVersion(it) if it == "0.8.1"));
        task.abort();

        let newer = version::cannot_connect("99.1.2");
        assert!(newer.contains("Install Ream 99.1.2"), "{newer}");
        let older = version::cannot_connect("0.8.1");
        let expected = format!("They need Ream {}", version::THIS);
        assert!(older.contains(&expected), "{older}");
    }
}
