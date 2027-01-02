//! A project that several people work on at the same time.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use anyhow::Result;
use futures_util::StreamExt as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Hsla, SharedString, Subscription, Task,
    Window, hsla,
};
pub use ream_collab::Door;
use ream_collab::{
    Caret, Change, Event, Events, FileId, Friend, Guestbook, Host, Invites, Link, Manage,
    Membership, Message, Peer, Person, PersonKey, Place, ProjectId, Reach, RelayUrl, Remark, Role,
    SharedProject, SharedText, Verdict,
    comments::Comment,
    host, host_with, join, join_again, join_friend,
    node::{Kept, Reply, Request, ask},
};

mod guests;
mod members;
pub use guests::{shared_before, stop_sharing};
pub use members::{Expected, forget_membership, membership_of, save_membership};

use crate::settings::Settings;
use crate::shared_editor::{Changed, PeerCaret, SharedEditor};

/// The host in every session.
const HOST: Peer = 0;
/// How long changes still count that a person made before learning that they
/// may only view.
const GRACE: Duration = Duration::from_secs(10);
const MAX_REMARK: usize = 4000;
const MAX_REMARKS: usize = 500;

pub enum SessionEvent {
    /// The host let us in. Nothing of the others is here yet: each message is
    /// handled after the events of the one before.
    LetIn,
    /// A joined project is complete.
    Arrived {
        /// The file to build.
        main: Option<PathBuf>,
        /// Whether it goes on with the copy from an earlier session.
        is_old: bool,
    },
    /// Files on disk changed: new ones, images, or texts that are not open.
    Files,
    /// Someone renamed a file.
    Moved { from: PathBuf, to: PathBuf },
    /// Someone deleted a file.
    Removed(PathBuf),
    /// Someone new has all files.
    Welcomed(Peer),
    /// Comments from someone, to be checked and passed on.
    Comments { from: Peer, comments: Vec<Comment> },
    /// Others can join the project that we share.
    Shared { is_again: bool },
    /// A server has the project now, and goes on as the host.
    Kept(Kept),
    /// Someone else goes on as the host. Everyone joins them with this
    /// invite and their copy.
    MoveTo(String),
    /// Why it is over. Nothing is sent afterwards.
    Ended(SharedString),
}

impl EventEmitter<SessionEvent> for Session {}

/// Someone who was in a session before it was handed over: their key if
/// known, their name, and their role.
type Follower = (Option<PersonKey>, String, Role);

/// How a session starts.
pub struct Setup {
    /// Of the user, as others see it.
    pub name: String,
    /// Where sessions are remembered.
    pub store: PathBuf,
    /// The project goes on by itself: the user did not ask for it just now.
    pub is_again: bool,
}

enum Line {
    Host(Host),
    Guest(Link),
    /// Nothing is sent any more, or in tests: what would have been.
    Closed(Vec<Message>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// Looking for a way that others can reach us, or for the host.
    Connecting,
    /// Files are arriving: how many so far.
    Receiving(usize),
    Live,
}

struct OpenText {
    id: FileId,
    editor: Entity<SharedEditor>,
    _subscriptions: [Subscription; 2],
}

/// While the project is being copied to a server.
struct Handover {
    code: String,
    reach: Reach,
    /// The number of the secret that only the server knows.
    secret: Option<usize>,
    _work: Option<Task<()>>,
}

pub struct Session {
    line: Line,
    stage: Stage,
    project: Option<SharedProject>,
    /// The file to build.
    main: Option<String>,
    /// Where a joined project goes.
    destination: PathBuf,
    invite: Option<SharedString>,
    renewed: usize,
    me: Peer,
    /// What we may do.
    role: Role,
    /// For the host: whose last changes may still be on their way, until when.
    demoted: BTreeMap<Peer, Instant>,
    remarks: Vec<Remark>,
    /// How many there have been, also those that are forgotten.
    remark_count: usize,
    /// Others do not see our caret while it only follows someone.
    is_following: bool,
    people: Vec<Person>,
    /// Who wants to join.
    asking: Vec<Person>,
    /// Of those we are connected to, if they are the same next time.
    keys: BTreeMap<Peer, PersonKey>,
    /// The host's own relay.
    relay: Option<RelayUrl>,
    /// The way in which we joined.
    door: Option<Door>,
    /// What to go on with, if this started by itself.
    expected: Option<Expected>,
    /// For a guest who can go on with the project later.
    member: Option<Membership>,
    /// When we last got something from the host.
    heard: SystemTime,
    is_refused: bool,
    /// Where files were before we heard from the host again.
    places: Vec<(FileId, PathBuf)>,
    /// The host is a server, which stays.
    is_server: bool,
    /// From a server, for its owner.
    invites: Option<Invites>,
    handover: Option<Handover>,
    /// For the host: who can come back. Missing for one who took over.
    book: Option<Guestbook>,
    /// For the host: how others reach us.
    reach: Option<Reach>,
    /// The project goes on by itself, without being asked.
    is_again: bool,
    /// Where sessions are remembered. Missing in tests without a network.
    store: Option<PathBuf>,
    /// Another session has our usual key.
    is_anonymous: bool,
    /// For the host: the editor who was asked to take over.
    handing_to: Option<Peer>,
    /// For the one who takes over: the line to the old host, to tell where
    /// the session goes on.
    old_host: Option<Link>,
    /// For the one who took over: the invite that those who follow use, and
    /// the roles they keep.
    followers: Option<(usize, Vec<Follower>)>,
    moving: Option<Task<()>>,
    carets: BTreeMap<Peer, Place>,
    /// Texts in an editor.
    open: Vec<OpenText>,
    /// The file that the user looks at.
    active: Option<FileId>,
    /// What the others know about our caret.
    sent: Option<Place>,
    writing: Option<Task<()>>,
    remembering: Option<Task<()>>,
    problem: Option<SharedString>,
    /// Who was let in, and as what.
    #[cfg(test)]
    opened: BTreeMap<Peer, Role>,
    _events: Task<()>,
}

impl Session {
    /// Opens the project in `root` to others. `open` has the texts in editors.
    pub fn share(
        root: &Path,
        main: Option<&Path>,
        setup: Setup,
        reach: Reach,
        open: &[(PathBuf, Vec<u8>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self> {
        let project = SharedProject::share(root, open, Some(&setup.store))?;
        let mut this = Self::new(Line::Closed(Vec::new()), root.to_path_buf());
        this.open_guestbook(&setup.store, root)?;
        this.reach = Some(reach.clone());
        this.is_again = setup.is_again;
        let secrets = this.book.iter().map(Guestbook::secret).collect();
        let (host, events) = host_with(reach, Some(identity_file(&setup.store)), secrets);
        host.set_friends(friend_keys(cx));
        host.set_project(project.id());
        // The user shares their copy now, rather than wait for someone.
        forget_membership(&setup.store, root);
        this.line = Line::Host(host);
        this._events = Self::listen(events, window, cx);
        this.main = main.and_then(|it| project.name_of(it));
        this.project = Some(for_tests(project));
        this.people = vec![Person {
            id: HOST,
            name: setup.name,
            role: Role::Editor,
        }];
        this.store = Some(setup.store);
        Ok(this)
    }

    /// Goes on by copying the project to the server with this code, which takes
    /// over then.
    pub fn hand_over(&mut self, code: String, reach: Reach) {
        // Also if Ream stops before we hear that the server has it.
        self.stop_for_good();
        self.handover = Some(Handover {
            code,
            reach,
            secret: None,
            _work: None,
        });
    }

    /// Once others can reach us.
    fn call_server(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let (Some(handover), Line::Host(host)) = (&mut self.handover, &self.line) else {
            return Ok(());
        };
        let (secret, invite) = host.new_invite()?;
        handover.secret = Some(secret);
        let request = Request::Keep { invite };
        let answer = ask(&handover.code, request, handover.reach.clone());
        handover._work = Some(cx.spawn(async move |this, cx| {
            let result = answer.await;
            this.update(cx, |this, cx| match result {
                Ok(Ok(Reply::Kept(kept))) => {
                    this.give_up_guestbook();
                    cx.emit(SessionEvent::Kept(kept));
                }
                Ok(Err(error)) => this.end(format!("{error:#}").into(), cx),
                _ => this.end(tr!("The server gave no useful answer").into(), cx),
            })
            .ok();
        }));
        Ok(())
    }

    pub fn is_handing_over(&self) -> bool {
        self.handover.is_some() || self.handing_to.is_some()
    }

    /// Asks an editor to go on as the host, so that the session goes on
    /// when we leave. Everyone follows them, we too.
    pub fn hand_over_to(&mut self, peer: Peer, cx: &mut Context<Self>) {
        let is_editor = |it: &Person| it.id == peer && it.role == Role::Editor;
        if !self.is_host() || peer == HOST || !self.people.iter().any(is_editor) {
            return;
        }
        let others = self
            .people
            .iter()
            .filter(|it| it.id != peer && it.id != HOST);
        let roles = others
            .map(|it| (self.keys.get(&it.id).copied(), it.name.clone(), it.role))
            .collect();
        self.handing_to = Some(peer);
        self.send_to(peer, Message::HandOver { roles });
        cx.notify();
    }

    /// The editor we asked is ready: everyone goes there.
    fn pass_on_host(&mut self, to: Peer, invite: String, cx: &mut Context<Self>) {
        self.give_up_guestbook();
        let people = self.people.iter().map(|it| it.id);
        let others: Vec<_> = people.filter(|it| *it != to && *it != HOST).collect();
        for peer in others {
            self.send_to(
                peer,
                Message::NewHost {
                    invite: invite.clone(),
                },
            );
        }
        // Once the others have it, we follow them.
        self.moving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |_, cx| cx.emit(SessionEvent::MoveTo(invite)))
                .ok();
        }));
    }

    /// Goes on as the host, with our copy of the project.
    fn take_over(
        &mut self,
        roles: Vec<Follower>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(project) = &mut self.project else {
            return Ok(());
        };
        project.become_host();
        if let Some(store) = &self.store {
            forget_membership(store, project.root());
        }
        self.member = None;
        let reach = self.relay.clone().map_or(Reach::Internet, Reach::Relay);
        let (host, events) = if cfg!(test) {
            (None, None)
        } else {
            let (host, events) = host(reach, None);
            (Some(host), Some(events))
        };
        let name = self.people.iter().find(|it| it.id == self.me);
        let name = name.map(|it| it.name.clone()).unwrap_or_default();
        let old = std::mem::replace(
            &mut self.line,
            host.map_or_else(|| Line::Closed(Vec::new()), Line::Host),
        );
        if let Line::Guest(link) = old {
            self.old_host = Some(link);
        }
        if let Some(events) = events {
            self._events = Self::listen(events, window, cx);
        }
        if cfg!(test) {
            self.invite = Some("invite".into());
        }
        self.followers = Some((usize::MAX, roles));
        self.me = HOST;
        self.people = vec![Person {
            id: HOST,
            name,
            role: Role::Editor,
        }];
        self.carets.clear();
        self.show_carets(cx);
        self.stage = Stage::Connecting;
        Ok(())
    }

    /// Once others can reach us as the host, the old host passes on how.
    fn call_followers(&mut self) -> Result<()> {
        let (Some(link), Line::Host(host)) = (&self.old_host, &self.line) else {
            return Ok(());
        };
        let (door, invite) = host.new_invite()?;
        link.send(Message::NewHost { invite });
        if let Some((secret, _)) = &mut self.followers {
            *secret = door;
        }
        Ok(())
    }

    /// The invite with which we joined a server, to come back later.
    pub fn server_invite(&self) -> Option<&str> {
        match &self.door {
            Some(Door::Invite(invite)) if self.is_server => Some(invite),
            _ => None,
        }
    }

    pub fn is_on_server(&self) -> bool {
        self.is_server
    }

    /// For the owner of a project on a server.
    pub fn invites(&self) -> Option<&Invites> {
        self.invites.as_ref()
    }

    /// Whether we decide who may do what.
    pub fn is_in_charge(&self) -> bool {
        self.is_host() || self.invites.is_some()
    }

    pub fn project_id(&self) -> Option<ProjectId> {
        self.project.as_ref().map(SharedProject::id)
    }

    /// Asks to join a session. The project goes into a new folder in `folder`,
    /// unless there is a copy. `expected` is the only one that will do.
    pub fn join(
        door: &Door,
        setup: Setup,
        folder: PathBuf,
        expected: Option<Expected>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self> {
        let identity = Some(identity_file(&setup.store));
        let name = &setup.name;
        let reach = if cfg!(test) {
            Reach::LocalNetwork
        } else {
            Reach::Internet
        };
        let project = expected.as_ref().and_then(|it| it.project);
        let (link, events) = match (door, project) {
            (door, Some(project)) => join_again(door, project, name, reach, identity)?,
            (Door::Invite(invite), None) => join(invite, name, reach, identity)?,
            (Door::Friend(friend), None) => join_friend(friend, name, identity),
        };
        let mut this = Self::new(Line::Guest(link), folder);
        this.door = Some(match door {
            Door::Invite(invite) => Door::Invite(invite.trim().to_string()),
            Door::Friend(friend) => Door::Friend(friend.clone()),
        });
        this.expected = expected;
        this.is_again = setup.is_again;
        this.store = Some(setup.store);
        this._events = Self::listen(events, window, cx);
        Ok(this)
    }

    fn new(line: Line, destination: PathBuf) -> Self {
        Self {
            line,
            stage: Stage::Connecting,
            project: None,
            main: None,
            destination,
            invite: None,
            renewed: 0,
            me: HOST,
            role: Role::Editor,
            demoted: BTreeMap::new(),
            remarks: Vec::new(),
            remark_count: 0,
            is_following: false,
            people: Vec::new(),
            asking: Vec::new(),
            keys: BTreeMap::new(),
            relay: None,
            door: None,
            expected: None,
            member: None,
            heard: SystemTime::now(),
            is_refused: false,
            places: Vec::new(),
            is_server: false,
            invites: None,
            handover: None,
            book: None,
            reach: None,
            is_again: false,
            store: None,
            is_anonymous: false,
            handing_to: None,
            old_host: None,
            followers: None,
            moving: None,
            carets: BTreeMap::new(),
            open: Vec::new(),
            active: None,
            sent: None,
            writing: None,
            remembering: None,
            problem: None,
            #[cfg(test)]
            opened: BTreeMap::new(),
            _events: Task::ready(()),
        }
    }

    /// Stands in for a session that could not start.
    pub fn nowhere() -> Self {
        Self::new(Line::Closed(Vec::new()), PathBuf::new())
    }

    fn listen(mut events: Events, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                // Each in an update of its own, so that typed text comes first.
                let handled = this.update_in(cx, |this, window, cx| this.handle(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        })
    }

    pub fn is_host(&self) -> bool {
        self.invite.is_some() || matches!(self.line, Line::Host(_))
    }

    /// Whether the files on disk and those of the session belong together.
    pub fn is_complete(&self) -> bool {
        !matches!(self.stage, Stage::Receiving(_))
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// How often the invite was replaced.
    pub fn renewed_invites(&self) -> usize {
        self.renewed
    }

    pub fn invite(&self) -> Option<&SharedString> {
        self.invite.as_ref()
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn asking(&self) -> &[Person] {
        &self.asking
    }

    pub fn key_of(&self, peer: Peer) -> Option<PersonKey> {
        self.keys.get(&peer).copied()
    }

    /// What to remember about someone to find or recognize them later.
    pub fn as_friend(&self, peer: Peer) -> Option<Friend> {
        Some(Friend {
            key: self.key_of(peer)?,
            name: self.people.iter().find(|it| it.id == peer)?.name.clone(),
            relay: self.relay.clone(),
        })
    }

    /// Lets the friends from the settings ask to join.
    pub fn use_friends(&self, cx: &mut Context<Self>) {
        if let Line::Host(host) = &self.line {
            host.set_friends(friend_keys(cx));
        }
        cx.notify();
    }

    pub fn me(&self) -> Peer {
        self.me
    }

    /// Whether we may change nothing.
    pub fn is_viewer(&self) -> bool {
        self.role == Role::Viewer
    }

    pub fn remarks(&self) -> &[Remark] {
        &self.remarks
    }

    pub fn remark_count(&self) -> usize {
        self.remark_count
    }

    /// Tells the others something.
    pub fn say(&mut self, text: &str, cx: &mut Context<Self>) {
        let mine = self.people.iter().find(|it| it.id == self.me);
        let remark = Remark {
            person: self.me,
            name: mine.map_or_else(String::new, |it| it.name.clone()),
            text: text.to_string(),
        };
        if self.is_host() {
            self.pass_on(remark);
        } else {
            self.send(Message::Remark(remark), None);
        }
        cx.notify();
    }

    /// For the host, who decides about the order.
    fn pass_on(&mut self, remark: Remark) {
        if let Some(remark) = tidy(remark) {
            self.send(Message::Remark(remark.clone()), None);
            self.hear(remark);
        }
    }

    fn hear(&mut self, remark: Remark) {
        if let Some(remark) = tidy(remark) {
            self.remarks.push(remark);
            self.remark_count += 1;
            let extra = self.remarks.len().saturating_sub(MAX_REMARKS);
            self.remarks.drain(..extra);
        }
    }

    /// Changes what someone may do.
    pub fn set_role(&mut self, peer: Peer, role: Role, cx: &mut Context<Self>) {
        if !self.is_host() {
            return self.send(Message::Manage(Manage::Role(peer, role)), None);
        }
        if !self.people.iter().any(|it| it.id == peer) {
            return;
        }
        for peer in self.write_role(peer, role) {
            let everyone = self.people.iter_mut().chain(&mut self.asking);
            for person in everyone.filter(|it| it.id == peer) {
                person.role = role;
            }
            match role {
                Role::Viewer => self.demoted.insert(peer, Instant::now() + GRACE),
                Role::Editor => self.demoted.remove(&peer),
            };
            self.send_to(peer, Message::Role(role));
        }
        self.send(Message::People(self.people.clone()), None);
        cx.notify();
    }

    fn may_change(&self, peer: Peer) -> bool {
        let person = self.people.iter().find(|it| it.id == peer);
        person.is_some_and(|it| it.role == Role::Editor)
            || self
                .demoted
                .get(&peer)
                .is_some_and(|it| *it > Instant::now())
    }

    /// Whether the user's caret goes along with someone else's.
    pub fn set_following(&mut self, is_following: bool, cx: &mut Context<Self>) {
        self.is_following = is_following;
        self.send_caret(cx);
    }

    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// The folder of the project, once it is there.
    pub fn root(&self) -> Option<&Path> {
        self.project.as_ref().map(SharedProject::root)
    }

    fn send(&mut self, message: Message, except: Option<Peer>) {
        match &mut self.line {
            Line::Host(host) => host.broadcast(message, except),
            Line::Guest(link) => link.send(message),
            Line::Closed(sent) => {
                if cfg!(test) {
                    sent.push(message);
                }
            }
        }
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Invite(invite) => {
                self.invite = Some(invite.into());
                self.stage = Stage::Live;
                if let Err(error) = self.call_server(cx).and_then(|()| self.call_followers()) {
                    self.end(format!("{error:#}").into(), cx);
                } else if self.book.is_some() {
                    self.remember_sharing();
                    cx.emit(SessionEvent::Shared {
                        is_again: self.is_again,
                    });
                }
            }
            Event::Asks {
                peer,
                name,
                key,
                secret,
            } => {
                let server = self.handover.as_ref();
                let is_server = secret.is_some() && server.is_some_and(|it| it.secret == secret);
                self.keys.extend(key.map(|key| (peer, key)));
                self.asking.push(Person {
                    id: peer,
                    name,
                    role: Role::Editor,
                });
                if is_server {
                    self.open_door(peer, Role::Viewer, cx);
                } else if let Some((door, roles)) = &self.followers
                    && secret == Some(*door)
                {
                    // They were in the session before it was handed over. A
                    // key decides; without one, as when their last session
                    // still has it, the name does.
                    let by_key = key.and_then(|key| roles.iter().find(|it| it.0 == Some(key)));
                    let asker = self.asking.last().map(|it| it.name.clone());
                    let by_name = || roles.iter().find(|it| Some(&it.1) == asker.as_ref());
                    let role = by_key.or_else(by_name).map_or(Role::Viewer, |it| it.2);
                    self.open_door(peer, role, cx);
                } else {
                    match self.verdict(key, cx) {
                        Verdict::LetIn(role) => self.open_door(peer, role, cx),
                        Verdict::Refuse => self.turn_away(peer, cx),
                        Verdict::Ask => {}
                    }
                }
            }
            Event::Admitted { host, relay } => {
                self.keys.extend(host.map(|key| (HOST, key)));
                // It may have changed since we became friends.
                let is_old = |it: &Friend| Some(it.key) == host && it.relay != relay;
                if cx.global::<Settings>().friends.iter().any(is_old) {
                    Settings::update(cx, |settings| {
                        for friend in settings.friends.iter_mut().filter(|it| is_old(it)) {
                            friend.relay.clone_from(&relay);
                        }
                    });
                }
                self.relay = relay;
            }
            // Nobody would find us, as the invite they have names our key.
            Event::Anonymous if self.is_again => {
                let reason = if self.is_host() {
                    tr!("Another project of yours is shared now, so this one is not")
                } else {
                    tr!("Another session of yours is open, so this project has to wait")
                };
                self.end(reason.into(), cx);
            }
            Event::Anonymous => {
                self.is_anonymous = true;
                let problem = if self.is_host() {
                    tr!(
                        "Another session of yours is open. Friends and people with an earlier \
                         invite only find you in that one."
                    )
                } else {
                    tr!("Another session of yours is open. Friends only recognize you in that one.")
                };
                self.problem = Some(problem.into());
            }
            Event::Joined(peer) => {
                if let Some(index) = self.asking.iter().position(|it| it.id == peer) {
                    let person = self.asking.remove(index);
                    self.people.push(person);
                    if let Err(error) = self.welcome(peer, cx) {
                        self.problem = Some(
                            tr!(
                                "Cannot send the project: {error}",
                                error = crate::problem::explain(&error)
                            )
                            .into(),
                        );
                    }
                } else {
                    // Let in, but declined or removed before they were here.
                    self.decide(peer, Host::remove, cx);
                }
            }
            Event::Left(peer) => {
                self.asking.retain(|it| it.id != peer);
                self.people.retain(|it| it.id != peer);
                self.demoted.remove(&peer);
                self.keys.remove(&peer);
                self.send(Message::People(self.people.clone()), None);
                self.forget_lost_carets(cx);
            }
            Event::Message { from, message } => {
                if let Err(error) = self.receive(from, message, window, cx) {
                    self.problem = Some(format!("{error:#}").into());
                }
            }
            Event::OtherVersion(theirs) => {
                self.problem = Some(ream_collab::version::tried_to_join(&theirs).into());
            }
            Event::Ended(reason) => self.end(reason.into(), cx),
        }
        cx.notify();
    }

    /// Stops the session. Everyone keeps their copy.
    pub fn end(&mut self, reason: SharedString, cx: &mut Context<Self>) {
        self.is_refused |= matches!(&self.line, Line::Guest(link) if link.is_refused());
        self.remember_end();
        self.line = Line::Closed(Vec::new());
        self.write_files(cx);
        self.remember(true, cx);
        // Lets go of the folder, so that it can be shared again.
        self.project = None;
        self.carets.clear();
        self.show_carets(cx);
        // From now on it is everyone's own copy.
        self.role = Role::Editor;
        self.use_role(cx);
        self.open.clear();
        cx.emit(SessionEvent::Ended(reason));
    }

    /// Sends the whole project to someone who just joined.
    fn welcome(&mut self, peer: Peer, cx: &mut Context<Self>) -> Result<()> {
        let (Line::Host(host), Some(project)) = (&self.line, &self.project) else {
            return Ok(());
        };
        let name = project.root().file_name().unwrap_or_default();
        host.send(
            peer,
            Message::Welcome {
                project: name.to_string_lossy().into_owned(),
                id: project.id(),
                you: peer,
                main: self.main.clone(),
                role: self
                    .people
                    .iter()
                    .find(|it| it.id == peer)
                    .map_or(Role::Viewer, |it| it.role),
                is_server: false,
            },
        );
        host.send(peer, Message::Remarks(self.remarks.clone()));
        for message in project.text_messages()? {
            host.send(peer, message);
        }
        let files = project.binaries();
        cx.spawn(async move |this, cx| {
            for id in files {
                // It may be renamed or replaced while it is being read.
                for _ in 0..5 {
                    let place = this.read_with(cx, |this, _| this.project.as_ref()?.location(id));
                    let Ok(Some(place)) = place else { break };
                    let content = cx.background_spawn(async move { std::fs::read(place) });
                    let Ok(content) = content.await else { continue };
                    let sent = this.update(cx, |this, _| {
                        let message = this.project.as_ref()?.binary_message(id, content)?;
                        this.send_to(peer, message);
                        Some(())
                    });
                    if !matches!(sent, Ok(None)) {
                        break;
                    }
                }
            }
            this.update(cx, |this, cx| {
                this.send_to(peer, Message::Ready);
                cx.emit(SessionEvent::Welcomed(peer));
                this.send(Message::People(this.people.clone()), None);
                for (person, place) in &this.carets.clone() {
                    let caret = Caret {
                        person: *person,
                        place: Some(place.clone()),
                    };
                    this.send_to(peer, Message::Caret(caret));
                }
                // The new one does not know where we are.
                if let Some(place) = this.sent.clone() {
                    let caret = Caret {
                        person: HOST,
                        place: Some(place),
                    };
                    this.send_to(peer, Message::Caret(caret));
                }
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    pub fn send_comments(&mut self, comments: Vec<Comment>, to: Option<Peer>) {
        let message = Message::Comments(comments);
        match to {
            Some(peer) => self.send_to(peer, message),
            None => self.send(message, None),
        }
    }

    fn send_to(&mut self, peer: Peer, message: Message) {
        match &mut self.line {
            Line::Host(host) => host.send(peer, message),
            Line::Closed(sent) if cfg!(test) => sent.push(message),
            _ => {}
        }
    }

    fn receive(
        &mut self,
        from: Peer,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if !self.is_host() {
            self.heard = SystemTime::now();
        }
        // Guests may only change files, move their own caret and talk.
        let message = match message {
            Message::Comments(comments) => {
                cx.emit(SessionEvent::Comments { from, comments });
                return Ok(());
            }
            Message::Remark(remark) if self.is_host() => {
                if let Some(person) = self.people.iter().find(|it| it.id == from) {
                    self.pass_on(Remark {
                        person: from,
                        name: person.name.clone(),
                        ..remark
                    });
                }
                return Ok(());
            }
            Message::Role(Role::Viewer) if self.is_host() => {
                self.demoted.remove(&from);
                return Ok(());
            }
            Message::NewHost { invite } if self.is_host() => {
                if self.handing_to == Some(from) {
                    self.pass_on_host(from, invite, cx);
                }
                return Ok(());
            }
            Message::Caret(caret) if self.is_host() => Message::Caret(Caret {
                person: from,
                ..caret
            }),
            Message::Text { .. }
            | Message::Binary { .. }
            | Message::Update { .. }
            | Message::Moved { .. }
            | Message::Removed { .. }
            | Message::Folder { .. }
            | Message::FolderMoved(_)
                if !self.is_host() || self.may_change(from) =>
            {
                message
            }
            _ if self.is_host() => return Ok(()),
            message => message,
        };
        match message {
            Message::Welcome {
                project,
                id,
                you,
                main,
                role,
                is_server,
            } if self.project.is_none() => {
                if let Some(expected) = &self.expected
                    && let Err(error) = expected.check(id)
                {
                    self.end_with(&error, cx);
                    return Ok(());
                }
                self.is_server = is_server;
                self.role = role;
                self.me = you;
                self.main = main;
                let is_expected = self.expected.is_some();
                let new_folder = || {
                    // Only one who joins by hand gets a new copy.
                    anyhow::ensure!(
                        !is_expected,
                        tr!("Ream does not know this copy of the project any more. Join again")
                    );
                    new_folder(&self.destination, &project)
                };
                let store = self.store.clone();
                let project = if self.is_viewer() {
                    SharedProject::join_to_view(id, store.as_deref(), new_folder)
                } else {
                    SharedProject::join(id, store.as_deref(), new_folder)
                };
                let project = project.and_then(|it| {
                    if let Some(expected) = &self.expected {
                        expected.check_root(&it)?;
                    }
                    Ok(it)
                });
                let project = match project {
                    Ok(project) => project,
                    Err(error) if is_expected => {
                        self.end_with(&error, cx);
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                if project.is_old() {
                    self.places = project.places();
                }
                // It was ours to share perhaps, but now they are the host.
                if let Some(store) = &store {
                    stop_sharing(store, project.root());
                }
                self.project = Some(for_tests(project));
                self.stage = Stage::Receiving(0);
                cx.emit(SessionEvent::LetIn);
            }
            Message::Welcome { .. } => {}
            Message::Text { .. }
            | Message::Binary { .. }
            | Message::Update { .. }
            | Message::Moved { .. }
            | Message::Removed { .. }
            | Message::Folder { .. }
            | Message::FolderMoved(_) => {
                let Some(project) = &mut self.project else {
                    return Ok(());
                };
                if let (Stage::Receiving(count), Message::Text { .. } | Message::Binary { .. }) =
                    (&mut self.stage, &message)
                {
                    *count += 1;
                }
                let taken = project.take(message)?;
                for message in taken.relay {
                    self.send(message, Some(from));
                }
                for message in taken.reply {
                    self.send_to(from, message);
                }
                for change in taken.changes {
                    self.apply(change, window, cx)?;
                }
            }
            Message::Ready => {
                let Some(project) = &mut self.project else {
                    return Ok(());
                };
                let news = project.arrived()?;
                let is_old = project.is_old();
                let main = self.main.as_ref().map(|it| project.root().join(it));
                let main = main.filter(|it| it.is_file());
                self.stage = Stage::Live;
                self.send_all(news);
                self.remember_host();
                let places = std::mem::take(&mut self.places);
                self.tell_moves(places, cx);
                cx.emit(SessionEvent::Arrived { main, is_old });
            }
            Message::People(people) => {
                self.people = people;
                self.forget_lost_carets(cx);
            }
            Message::Role(role) => {
                if role == Role::Viewer {
                    self.read_files(cx);
                }
                self.role = role;
                self.use_role(cx);
                self.send(Message::Role(role), None);
            }
            Message::Invites(invites) => self.invites = Some(invites),
            Message::HandOver { roles } if !self.is_host() && self.role == Role::Editor => {
                self.take_over(roles, window, cx)?;
            }
            Message::NewHost { invite } if !self.is_host() => {
                // The one before does not come back.
                self.forget_host();
                cx.emit(SessionEvent::MoveTo(invite));
            }
            Message::HandOver { .. } | Message::NewHost { .. } => {}
            Message::Comments(_) | Message::Manage(_) => {}
            Message::Remark(remark) => self.hear(remark),
            Message::Remarks(remarks) => {
                for remark in remarks {
                    self.hear(remark);
                }
            }
            Message::Caret(caret) => {
                if self.is_host() {
                    self.send(Message::Caret(caret.clone()), Some(from));
                }
                if caret.person != self.me {
                    match caret.place {
                        Some(place) => self.carets.insert(caret.person, place),
                        None => self.carets.remove(&caret.person),
                    };
                    self.show_carets(cx);
                }
            }
        }
        Ok(())
    }

    /// Shows a change by someone else that is on disk already.
    fn apply(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        // Nobody looks at the files before all of them have arrived.
        let is_live = self.stage == Stage::Live;
        match change {
            Change::Text { id, update } => {
                if let Some(open) = self.open.iter().find(|it| it.id == id) {
                    open.editor
                        .update(cx, |editor, cx| editor.receive(update, window, cx))?;
                    // A caret right at the change may belong behind it.
                    self.show_carets(cx);
                } else if is_live {
                    self.write_soon(cx);
                }
                self.remember_soon(cx);
            }
            Change::Files if is_live => cx.emit(SessionEvent::Files),
            Change::Moved { from, to } if is_live => cx.emit(SessionEvent::Moved { from, to }),
            Change::Removed(path) if is_live => cx.emit(SessionEvent::Removed(path)),
            _ => {}
        }
        Ok(())
    }

    /// Lets the user type, or not.
    fn use_role(&self, cx: &mut Context<Self>) {
        let is_viewer = self.is_viewer();
        for open in &self.open {
            open.editor
                .update(cx, |editor, cx| editor.set_read_only(is_viewer, cx));
        }
    }

    /// Tells the others what the user renamed, or a folder above it.
    pub fn moved(&mut self, old: &Path, new: &Path) {
        if let Some(project) = &mut self.project {
            let news = project.moved(old, new);
            self.send_all(news);
        }
    }

    /// Tells the others what the user deleted.
    pub fn removed(&mut self, path: &Path) {
        if let Some(project) = &mut self.project {
            let news = project.removed(path);
            self.send_all(news);
        }
    }

    /// A file that went to the others as a whole is text from now on. Looking
    /// at the files next finds it as a new one.
    pub fn became_text(&mut self, path: &Path) {
        let project = self.project.as_ref();
        let was_whole = project.is_some_and(|it| {
            let id = it.id_of(path);
            id.is_some_and(|id| it.text(id).is_none())
        });
        if was_whole {
            self.removed(path);
        }
    }

    fn send_all(&mut self, messages: Vec<Message>) {
        for message in messages {
            self.send(message, None);
        }
    }

    /// Connects an editor to the shared text, if `file` is part of the session.
    pub fn attach(
        &mut self,
        file: &Path,
        editor: &Entity<SharedEditor>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(project) = self.project.as_ref().filter(|_| self.is_complete()) else {
            return Ok(());
        };
        let id = project.id_of(file);
        if let Some(index) = self.open.iter().position(|it| &it.editor == editor) {
            if id == Some(self.open[index].id) {
                return Ok(());
            }
            // Saved under another name, or deleted by someone.
            let old = self.open.remove(index).id;
            editor.update(cx, |editor, cx| editor.set_read_only(false, cx));
            if let Some(project) = &mut self.project {
                project.closed(old);
            }
        }
        let Some(project) = &self.project else {
            return Ok(());
        };
        let Some((id, text)) = id.and_then(|id| Some((id, project.text(id)?))) else {
            return Ok(());
        };
        // Editors that were open before have the same history already.
        let is_copy = editor.read(cx).document().version() == text.version();
        if !is_copy {
            let copy = SharedText::from_snapshot(&text.snapshot()?)?;
            editor.update(cx, |editor, _| editor.join(copy))?;
        }
        let subscriptions = [
            cx.subscribe(editor, |this, editor, _: &Changed, cx| {
                this.send_typed(&editor, cx);
            }),
            // Also tells when the caret moves.
            cx.observe(editor, |this, _, cx| this.send_caret(cx)),
        ];
        self.open.push(OpenText {
            id,
            editor: editor.clone(),
            _subscriptions: subscriptions,
        });
        let is_viewer = self.is_viewer();
        editor.update(cx, |editor, cx| editor.set_read_only(is_viewer, cx));
        self.send_typed(editor, cx);
        self.show_carets(cx);
        Ok(())
    }

    /// Lets go of editors that are not among `open` any more.
    pub fn detach_others(&mut self, open: &[Entity<SharedEditor>], cx: &mut Context<Self>) {
        let mut closed = Vec::new();
        self.open.retain(|it| {
            let stays = open.contains(&it.editor);
            if !stays {
                closed.push(it.id);
            }
            stays
        });
        if let Some(project) = &mut self.project {
            for id in &closed {
                project.closed(*id);
            }
        }
        if !closed.is_empty() {
            self.write_files(cx);
        }
    }

    /// Tells the others which file the user looks at.
    pub fn set_active(&mut self, editor: Option<&Entity<SharedEditor>>, cx: &mut Context<Self>) {
        let open = self.open.iter().find(|it| Some(&it.editor) == editor);
        self.active = open.map(|it| it.id);
        self.send_caret(cx);
    }

    fn send_typed(&mut self, editor: &Entity<SharedEditor>, cx: &mut Context<Self>) {
        if self.is_viewer() {
            return;
        }
        let Some(open) = self.open.iter().find(|it| &it.editor == editor) else {
            return;
        };
        let Some(project) = &mut self.project else {
            return;
        };
        match project.record(open.id, editor.read(cx).document()) {
            Ok(Some(message)) => {
                self.send(message, None);
                self.show_carets(cx);
                self.remember_soon(cx);
            }
            Ok(None) => {}
            Err(error) => {
                self.problem = Some(format!("A change was not shared: {error:#}").into());
                cx.notify();
            }
        }
    }

    fn send_caret(&mut self, cx: &mut Context<Self>) {
        let active = self.active.filter(|_| !self.is_following);
        let place = active.and_then(|id| {
            let open = self.open.iter().find(|it| it.id == id)?;
            let editor = open.editor.read(cx);
            let (anchor, head) = editor.selection(cx);
            Some(Place {
                file: id,
                anchor: editor.document().anchor(anchor)?,
                head: editor.document().anchor(head)?,
            })
        });
        // While text is being typed, the document may lag behind for a moment.
        if self.sent == place || (place.is_none() && active.is_some()) {
            return;
        }
        self.sent = place.clone();
        let person = self.me;
        self.send(Message::Caret(Caret { person, place }), None);
    }

    fn forget_lost_carets(&mut self, cx: &mut Context<Self>) {
        let people = &self.people;
        self.carets
            .retain(|person, _| people.iter().any(|it| it.id == *person));
        self.show_carets(cx);
    }

    fn show_carets(&self, cx: &mut Context<Self>) {
        for open in &self.open {
            let peers = self.carets.iter().filter(|(_, it)| it.file == open.id);
            let document = open.editor.read(cx).document();
            let peers = peers
                .filter_map(|(person, place)| {
                    let name = self.people.iter().find(|it| it.id == *person)?;
                    Some(PeerCaret {
                        anchor: document.offset_of(&place.anchor)?,
                        head: document.offset_of(&place.head)?,
                        color: color_of(*person),
                        name: name.name.clone().into(),
                    })
                })
                .collect();
            open.editor
                .update(cx, |editor, cx| editor.set_peers(peers, cx));
        }
    }

    /// Where a person is, for going there.
    pub fn file_of(&self, person: Peer) -> Option<(PathBuf, &Place)> {
        let place = self.carets.get(&person)?;
        Some((self.project.as_ref()?.location(place.file)?, place))
    }

    fn open_files(&self) -> BTreeSet<FileId> {
        self.open.iter().map(|it| it.id).collect()
    }

    fn write_soon(&mut self, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        self.writing = Some(cx.spawn(async move |this, cx| {
            let pause = cx.background_executor().timer(Duration::from_millis(500));
            pause.await;
            this.update(cx, |this, cx| this.write_files(cx)).ok();
        }));
    }

    fn remember_soon(&mut self, cx: &mut Context<Self>) {
        if self.remembering.is_some() {
            return;
        }
        self.remembering = Some(cx.spawn(async move |this, cx| {
            let pause = cx.background_executor().timer(Duration::from_secs(10));
            pause.await;
            this.update(cx, |this, cx| this.remember(false, cx)).ok();
        }));
    }

    /// Keeps what is needed to go on in a later session.
    fn remember(&mut self, is_over: bool, cx: &mut Context<Self>) {
        self.remembering = None;
        if let Some(project) = &mut self.project
            && let Err(error) = project.save(is_over)
        {
            self.problem = Some(format!("{error:#}").into());
            cx.notify();
        }
    }

    /// Brings files that are not in an editor up to date on disk.
    pub fn write_files(&mut self, cx: &mut Context<Self>) {
        self.writing = None;
        let open = self.open_files();
        // A copy from last time is merged as a whole.
        let Some(project) = self.project.as_mut().filter(|_| self.stage == Stage::Live) else {
            return;
        };
        match project.write_files(&open) {
            Ok(true) => cx.emit(SessionEvent::Files),
            Ok(_) => {}
            Err(error) => {
                self.problem = Some(
                    tr!(
                        "Cannot write a file: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                );
                cx.notify();
            }
        }
    }

    /// Shares what other programs changed on disk.
    pub fn read_files(&mut self, cx: &mut Context<Self>) {
        if self.is_viewer() {
            let open = self.open_files();
            let project = self.project.as_mut();
            if let Some(project) = project.filter(|_| self.stage == Stage::Live)
                && let Err(error) = project.set_changes_aside(&open)
            {
                self.problem = Some(format!("{error:#}").into());
            }
            return self.write_files(cx);
        }
        self.write_files(cx);
        let open = self.open_files();
        // A guest's copy is complete only then.
        let Some(project) = self.project.as_mut().filter(|_| self.stage == Stage::Live) else {
            return;
        };
        match project.read_files(&open) {
            Ok(news) => {
                self.send_all(news);
            }
            Err(error) => {
                self.problem = Some(format!("A change was not shared: {error:#}").into());
                cx.notify();
            }
        }
    }
}

/// Remarks come from others, and appear as plain text.
fn tidy(remark: Remark) -> Option<Remark> {
    let text: String = remark
        .text
        .chars()
        .filter(|it| *it == '\n' || !it.is_control())
        .take(MAX_REMARK)
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| Remark {
        person: remark.person,
        name: remark.name.chars().take(60).collect(),
        text: text.into(),
    })
}

/// Tests leave the system's trash alone.
fn for_tests(mut project: SharedProject) -> SharedProject {
    if cfg!(test) {
        project.discard = |path| std::fs::remove_file(path);
    }
    project
}

/// A new folder for a project. Its name comes from someone else.
pub(crate) fn new_folder(parent: &Path, project: &str) -> Result<PathBuf> {
    let name: String = project
        .chars()
        .filter(|it| it.is_alphanumeric() || " -_".contains(*it))
        .take(80)
        .collect();
    let name = match name.trim() {
        "" => tr!("Shared project"),
        name => name,
    };
    std::fs::create_dir_all(parent)?;
    for number in 1.. {
        let folder = if number == 1 {
            parent.join(name)
        } else {
            parent.join(format!("{name} {number}"))
        };
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder.canonicalize()?),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!("some number is free")
}

/// Readable below white text, in light and dark mode.
pub fn color_of(person: Peer) -> Hsla {
    const HUES: [f32; 7] = [0.58, 0.95, 0.38, 0.75, 0.07, 0.48, 0.85];
    hsla(HUES[(person % 7) as usize], 0.65, 0.42, 1.)
}

/// Where sessions are remembered.
pub(crate) fn store() -> PathBuf {
    let data = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    data.join("ream").join("sessions")
}

/// Keeps the user's key, by which friends recognize them.
fn identity_file(store: &Path) -> PathBuf {
    store.with_file_name("identity")
}

fn friend_keys(cx: &App) -> Vec<PersonKey> {
    let friends = &cx.global::<Settings>().friends;
    friends.iter().map(|it| it.key).collect()
}

/// Where joined projects go.
pub fn default_folder() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("Ream")
}

#[cfg(test)]
impl Session {
    /// Remembers who may come back, as a session with a network does.
    pub fn with_guestbook(mut self, store: &Path) -> Self {
        let root = self.root().unwrap().to_path_buf();
        self.book = Some(Guestbook::open(store, &root).unwrap());
        self
    }

    /// A host without a network, for tests.
    pub fn offline(root: &Path, open: &[(PathBuf, Vec<u8>)]) -> Self {
        let mut this = Self::new(Line::Closed(Vec::new()), root.to_path_buf());
        this.project = Some(for_tests(SharedProject::share(root, open, None).unwrap()));
        this.invite = Some("invite".into());
        this.people = [(HOST, "Host"), (1, "Guest")]
            .map(|(id, name)| Person {
                id,
                name: name.into(),
                role: Role::Editor,
            })
            .to_vec();
        this.stage = Stage::Live;
        this
    }

    /// Everyone in it has this name.
    pub fn name_all(&mut self, name: &str) {
        for person in &mut self.people {
            person.name = name.into();
        }
    }

    /// A guest without a network.
    pub fn offline_guest(folder: &Path) -> Self {
        let mut this = Self::new(Line::Closed(Vec::new()), folder.to_path_buf());
        this.door = Some(Door::Invite("invite".into()));
        this
    }

    pub fn opened(&self) -> &BTreeMap<Peer, Role> {
        &self.opened
    }

    pub fn sent(&mut self) -> Vec<Message> {
        match &mut self.line {
            Line::Closed(sent) => std::mem::take(sent),
            _ => Vec::new(),
        }
    }

    pub fn deliver(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        self.handle(event, window, cx);
    }

    /// As one that started without being asked.
    pub fn by_itself(mut self) -> Self {
        self.is_again = true;
        self
    }

    /// As the connection tells it after the host refused.
    pub fn be_refused(&mut self) {
        self.is_refused = true;
    }

    pub fn project(&self) -> &SharedProject {
        self.project.as_ref().unwrap()
    }
}
