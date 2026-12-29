//! Hosts one project, like Ream does, but without anybody at the keyboard.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use futures_util::{FutureExt as _, Stream, StreamExt as _};
use ream_collab::{
    Caret, Event, Events, Host, Invites, Manage, Message, Peer, Person, PersonKey, Place as Spot,
    ProjectId, Reach, Remark, Role, SharedProject, comments::Comments, host_with, join,
};
use tokio::{runtime::Runtime, sync::oneshot, time::timeout};

use crate::record::{Place, Rank, Record, set_aside};

/// How long typed text may be in memory only.
const PAUSE: Duration = Duration::from_secs(2);
/// How long changes still count that someone made before learning that they may
/// only view.
const GRACE: Duration = Duration::from_secs(10);
const MAX_REMARK: usize = 4000;
const MAX_REMARKS: usize = 500;

fn runtime() -> Result<Runtime> {
    let builder = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    builder.context("cannot start")
}

/// Copies the project of a session into `projects`.
pub fn copy(invite: &str, projects: &Path, reach: Reach) -> Result<(ProjectId, Place)> {
    let (link, mut events) = join(invite, "Server", reach, None)?;
    let mut next = {
        let runtime = runtime()?;
        move || {
            let event = async { timeout(Duration::from_secs(120), events.next()).await };
            let event = runtime.block_on(event).ok().flatten();
            match event.context("the session does not answer")? {
                Event::Ended(reason) => bail!(reason),
                event => anyhow::Ok(event),
            }
        }
    };
    let (id, name, main) = loop {
        if let Event::Message {
            message: Message::Welcome {
                project, id, main, ..
            },
            ..
        } = next()?
        {
            break (id, project, main);
        }
    };
    let place = Place::new(projects, id);
    if place.load().is_ok() {
        // It is here already, and what is new arrives like after working
        // apart.
        return Ok((id, place));
    }
    // Something incomplete from before.
    if place.path().exists() {
        fs::remove_dir_all(place.path())?;
    }
    let result = (|| {
        let files = place.files();
        fs::create_dir_all(&files)?;
        let mut project = SharedProject::join(id, Some(&place.store()), || Ok(files))?;
        loop {
            match next()? {
                Event::Message {
                    message: Message::Ready,
                    ..
                } => break,
                Event::Message { message, .. } => {
                    project.take(message)?;
                }
                _ => {}
            }
        }
        project.arrived()?;
        project.save(true)?;
        drop(link);
        // It counts from here on.
        place.save(&Record::new(&name, main)?)
    })();
    if result.is_err() {
        fs::remove_dir_all(place.path()).ok();
    }
    result.map(|()| (id, place))
}

/// A project that is being hosted. Dropping it stops that.
pub struct Keeper {
    pub name: String,
    /// For the owner.
    pub invite: String,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    has_ended: Arc<AtomicBool>,
}

impl Keeper {
    /// Returns once others can join.
    pub fn start(place: Place, reach: Reach) -> Result<Self> {
        let record = place.load()?;
        let name = record.name.clone();
        let (stop, stopped) = oneshot::channel();
        let (ready, started) = std::sync::mpsc::channel();
        let has_ended = Arc::new(AtomicBool::new(false));
        let ended = has_ended.clone();
        let thread = thread::spawn(move || {
            let name = record.name.clone();
            let work = Work::open(place, record, reach).and_then(|(mut work, events)| {
                let runtime = runtime()?;
                runtime.block_on(work.run(events, stopped, &ready))
            });
            if let Err(error) = work {
                eprintln!("{name}: {error:#}");
                ready.send(Err(error)).ok();
            }
            ended.store(true, Ordering::Relaxed);
        });
        let invite = started.recv().context("the project was not started")??;
        Ok(Self {
            name,
            invite,
            stop: Some(stop),
            thread: Some(thread),
            has_ended,
        })
    }

    /// Such as when the network failed.
    pub fn has_ended(&self) -> bool {
        self.has_ended.load(Ordering::Relaxed)
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

type Ready = std::sync::mpsc::Sender<Result<String>>;

struct Work {
    place: Place,
    record: Record,
    project: SharedProject,
    comments: Comments,
    host: Host,
    people: Vec<Person>,
    asking: BTreeMap<Peer, Asking>,
    keys: BTreeMap<Peer, PersonKey>,
    owners: BTreeSet<Peer>,
    demoted: BTreeMap<Peer, Instant>,
    carets: BTreeMap<Peer, Spot>,
    /// Since when something waits to be written.
    unsaved: Option<Instant>,
}

struct Asking {
    name: String,
    rank: Rank,
}

impl Work {
    fn open(place: Place, record: Record, reach: Reach) -> Result<(Self, Events)> {
        let mut project = SharedProject::keep(&place.files(), &place.store())?;
        project.discard = set_aside;
        let comments = Comments::load(&place.files())?;
        let (host, events) = host_with(reach, Some(place.identity()), record.secrets());
        host.set_friends(record.members.iter().map(|it| it.key));
        let this = Self {
            place,
            record,
            project,
            comments,
            host,
            people: Vec::new(),
            asking: BTreeMap::new(),
            keys: BTreeMap::new(),
            owners: BTreeSet::new(),
            demoted: BTreeMap::new(),
            carets: BTreeMap::new(),
            unsaved: None,
        };
        Ok((this, events))
    }

    async fn run(
        &mut self,
        mut events: impl Stream<Item = Event> + Unpin,
        mut stopped: oneshot::Receiver<()>,
        ready: &Ready,
    ) -> Result<()> {
        loop {
            let wait = self.unsaved.map_or(Duration::from_secs(3600), |since| {
                PAUSE.saturating_sub(since.elapsed())
            });
            let event = tokio::select! {
                _ = &mut stopped => {
                    // Those who sent it know that it arrived, and may be gone.
                    while let Some(Some(event)) = events.next().now_or_never() {
                        self.take_last(event);
                    }
                    break;
                }
                event = events.next() => event,
                () = tokio::time::sleep(wait) => {
                    self.save()?;
                    continue;
                }
            };
            match event {
                Some(Event::Invite(invite)) => {
                    ready.send(Ok(invite)).ok();
                }
                Some(Event::Anonymous) => bail!("another program uses the key of this project"),
                Some(Event::Ended(reason)) => {
                    self.save()?;
                    bail!(reason);
                }
                Some(event) => {
                    // What one of them sends must not disturb the others.
                    if let Err(error) = self.handle(event) {
                        eprintln!("{}: {error:#}", self.record.name);
                    }
                }
                None => break,
            }
            if self.unsaved.is_some_and(|it| it.elapsed() >= PAUSE) {
                self.save()?;
            }
        }
        self.save()
    }

    /// Takes what still came in before the end. Nobody new gets in.
    fn take_last(&mut self, event: Event) {
        if let Event::Message { .. } | Event::Left(_) = event
            && let Err(error) = self.handle(event)
        {
            eprintln!("{}: {error:#}", self.record.name);
        }
    }

    fn save(&mut self) -> Result<()> {
        if self.unsaved.take().is_some() {
            // In this order: after a crash, the memory counts.
            self.project.save(true)?;
            self.project.write_files(&BTreeSet::new())?;
            self.place.save(&self.record)?;
        }
        Ok(())
    }

    fn save_soon(&mut self) {
        self.unsaved.get_or_insert_with(Instant::now);
    }

    fn handle(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Asks {
                peer,
                name,
                key,
                secret,
            } => {
                let Some(rank) = self.record.admit(&name, key, secret) else {
                    self.host.refuse(peer);
                    return Ok(());
                };
                self.place.save(&self.record)?;
                self.use_members();
                self.keys.extend(key.map(|it| (peer, it)));
                self.asking.insert(peer, Asking { name, rank });
                self.host.admit(peer);
            }
            Event::Joined(peer) => {
                if let Some(Asking { name, rank }) = self.asking.remove(&peer) {
                    println!("{}: {name} joined", self.record.name);
                    self.people.push(Person {
                        id: peer,
                        name,
                        role: rank.role(),
                    });
                    if rank == Rank::Owner {
                        self.owners.insert(peer);
                    }
                    self.welcome(peer, rank.role())?;
                }
            }
            Event::Left(peer) => {
                self.asking.remove(&peer);
                self.keys.remove(&peer);
                self.owners.remove(&peer);
                self.demoted.remove(&peer);
                self.carets.remove(&peer);
                if let Some(index) = self.people.iter().position(|it| it.id == peer) {
                    let person = self.people.remove(index);
                    println!("{}: {} left", self.record.name, person.name);
                    self.tell_people();
                }
            }
            Event::Message { from, message } => self.receive(from, message)?,
            Event::OtherVersion(theirs) => {
                let what = ream_collab::version::tried_to_join(&theirs);
                println!("{}: {what}", self.record.name);
            }
            _ => {}
        }
        Ok(())
    }

    fn use_members(&self) {
        let members = self.record.members.iter().map(|it| it.key);
        self.host.set_friends(members);
    }

    fn tell_people(&self) {
        self.host
            .broadcast(Message::People(self.people.clone()), None);
    }

    fn tell_owners(&self, owner: Peer) {
        if let (Some(to_edit), Some(to_view)) = (self.host.invite(1), self.host.invite(2)) {
            let invites = Invites { to_edit, to_view };
            self.host.send(owner, Message::Invites(invites));
        }
    }

    fn welcome(&self, peer: Peer, role: Role) -> Result<()> {
        let send = |message| self.host.send(peer, message);
        send(Message::Welcome {
            project: self.record.name.clone(),
            id: self.project.id(),
            you: peer,
            main: self.record.main.clone(),
            role,
            is_server: true,
        });
        send(Message::Remarks(self.record.remarks.clone()));
        for message in self.project.text_messages()? {
            send(message);
        }
        for id in self.project.binaries() {
            let place = self.project.location(id).context("no such file")?;
            match fs::read(&place) {
                Ok(content) => {
                    if let Some(message) = self.project.binary_message(id, content) {
                        send(message);
                    }
                }
                Err(error) => eprintln!("{}: {error}", place.display()),
            }
        }
        send(Message::Ready);
        send(Message::Comments(self.comments.all().to_vec()));
        self.tell_people();
        for (person, place) in &self.carets {
            send(Message::Caret(Caret {
                person: *person,
                place: Some(place.clone()),
            }));
        }
        if self.owners.contains(&peer) {
            self.tell_owners(peer);
        }
        Ok(())
    }

    fn may_change(&self, peer: Peer) -> bool {
        let person = self.people.iter().find(|it| it.id == peer);
        let demoted = self.demoted.get(&peer);
        person.is_some_and(|it| it.role == Role::Editor)
            || demoted.is_some_and(|it| *it > Instant::now())
    }

    fn receive(&mut self, from: Peer, message: Message) -> Result<()> {
        let Some(person) = self.people.iter().find(|it| it.id == from) else {
            return Ok(());
        };
        let (name, is_viewer) = (person.name.clone(), person.role == Role::Viewer);
        match message {
            Message::Text { .. }
            | Message::Binary { .. }
            | Message::Update { .. }
            | Message::Moved { .. }
            | Message::Removed { .. }
            | Message::Folder { .. }
            | Message::FolderMoved(_) => {
                if self.may_change(from) {
                    self.take(from, message)?;
                }
            }
            Message::Caret(Caret { place, .. }) => {
                match place.clone() {
                    Some(place) => self.carets.insert(from, place),
                    None => self.carets.remove(&from),
                };
                let caret = Caret {
                    person: from,
                    place,
                };
                self.host.broadcast(Message::Caret(caret), Some(from));
            }
            Message::Remark(remark) => {
                if let Some(text) = tidy(&remark.text) {
                    let remark = Remark {
                        person: from,
                        name,
                        text,
                    };
                    self.host.broadcast(Message::Remark(remark.clone()), None);
                    // Next time, that number is someone else.
                    let remark = Remark {
                        person: 0,
                        ..remark
                    };
                    self.record.remarks.push(remark);
                    let extra = self.record.remarks.len().saturating_sub(MAX_REMARKS);
                    self.record.remarks.drain(..extra);
                    self.save_soon();
                }
            }
            Message::Comments(theirs) => {
                let theirs = if is_viewer {
                    self.comments.only_new_notes(theirs, &name)
                } else {
                    theirs
                };
                let changed = self.comments.merge(theirs);
                if !changed.is_empty() {
                    self.comments.save(&self.place.files())?;
                    self.host.broadcast(Message::Comments(changed), None);
                }
            }
            Message::Role(Role::Viewer) => {
                self.demoted.remove(&from);
            }
            Message::Manage(wish) if self.owners.contains(&from) => self.manage(wish)?,
            _ => {}
        }
        Ok(())
    }

    fn take(&mut self, from: Peer, message: Message) -> Result<()> {
        let is_typing = matches!(message, Message::Update { .. });
        let from_to = match &message {
            Message::Moved { id, .. } => self.project.location(*id),
            _ => None,
        };
        let taken = self.project.take(message)?;
        if is_typing {
            self.save_soon();
        } else {
            // Nobody may hear about a file that is gone after a crash.
            self.project.save(true)?;
        }
        if from_to.is_some() {
            self.follow_renames(&taken.changes)?;
        }
        for message in taken.relay {
            self.host.broadcast(message, Some(from));
        }
        for message in taken.reply {
            self.host.send(from, message);
        }
        Ok(())
    }

    /// Comments and the main file are known by their path.
    fn follow_renames(&mut self, changes: &[ream_collab::Change]) -> Result<()> {
        for change in changes {
            let ream_collab::Change::Moved { from, to } = change else {
                continue;
            };
            let names = (self.project.name_of(from), self.project.name_of(to));
            let (Some(from), Some(to)) = names else {
                continue;
            };
            if self.comments.moved(&from, &to) {
                self.comments.save(&self.place.files())?;
            }
            if self.record.main.as_ref() == Some(&from) {
                self.record.main = Some(to);
                self.place.save(&self.record)?;
            }
        }
        Ok(())
    }

    fn manage(&mut self, wish: Manage) -> Result<()> {
        match wish {
            Manage::Role(peer, role) if !self.owners.contains(&peer) => {
                let Some(person) = self.people.iter_mut().find(|it| it.id == peer) else {
                    return Ok(());
                };
                person.role = role;
                match role {
                    Role::Viewer => self.demoted.insert(peer, Instant::now() + GRACE),
                    Role::Editor => self.demoted.remove(&peer),
                };
                if let Some(key) = self.keys.get(&peer) {
                    self.record.set_role(*key, role);
                    self.place.save(&self.record)?;
                }
                self.host.send(peer, Message::Role(role));
                self.tell_people();
            }
            Manage::Remove(peer) if !self.owners.contains(&peer) => {
                if !self.people.iter().any(|it| it.id == peer) {
                    return Ok(());
                }
                self.record.remove(self.keys.get(&peer).copied())?;
                self.place.save(&self.record)?;
                self.use_members();
                self.host.set_secrets(self.record.secrets());
                self.host.remove(peer);
                for owner in &self.owners {
                    self.tell_owners(*owner);
                }
            }
            // Owners have the same rights, and cannot lock each other out.
            _ => {}
        }
        Ok(())
    }
}

fn tidy(text: &str) -> Option<String> {
    let letters = text.chars();
    let letters = letters.filter(|it| *it == '\n' || !it.is_control());
    let text: String = letters.take(MAX_REMARK).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use super::*;

    /// Someone renames a folder and leaves, and the server stops right then.
    #[test]
    fn what_arrived_counts_when_the_server_stops() {
        let folder = tempfile::tempdir().unwrap();
        let place = Place::new(folder.path(), [1; 16]);
        fs::create_dir_all(place.files()).unwrap();
        let mut project = SharedProject::share(&place.files(), &[], Some(&place.store())).unwrap();
        project.save(true).unwrap();
        drop(project);
        let record = Record::new("Thesis", None).unwrap();
        let (mut work, _events) = Work::open(place, record, Reach::LocalNetwork).unwrap();
        work.people.push(Person {
            id: 1,
            name: "Ada".into(),
            role: Role::Editor,
        });

        // So many that it is no luck if all are taken.
        let names: Vec<_> = (0..30).map(|it| format!("folder {it}")).collect();
        let news = names.iter().map(|path| Event::Message {
            from: 1,
            message: Message::Folder {
                path: path.clone(),
                is_there: true,
            },
        });
        let events = stream::iter(news.chain([Event::Left(1)]).collect::<Vec<_>>());
        let (stop, stopped) = oneshot::channel();
        drop(stop);
        let (ready, _started) = std::sync::mpsc::channel();
        let run = work.run(events.chain(stream::pending()), stopped, &ready);
        runtime().unwrap().block_on(run).unwrap();
        for name in names {
            assert!(work.place.files().join(&name).is_dir(), "{name}");
        }
        assert!(work.people.is_empty());
    }
}
