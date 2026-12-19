//! A project that several people work on at the same time.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Result;
use futures_util::StreamExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, Hsla, SharedString, Subscription, Task, Window,
    hsla,
};
use rustex_collab::{
    Caret, Change, Event, Events, FileId, Host, Link, Message, Peer, Person, Place, Reach,
    SharedProject, SharedText, host, join,
};

use crate::shared_editor::{Changed, PeerCaret, SharedEditor};

/// The host in every session.
const HOST: Peer = 0;

pub enum SessionEvent {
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
    /// Why it is over. Nothing is sent afterwards.
    Ended(SharedString),
}

impl EventEmitter<SessionEvent> for Session {}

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

pub struct Session {
    line: Line,
    stage: Stage,
    project: Option<SharedProject>,
    /// The file to build.
    main: Option<String>,
    /// Where a joined project goes.
    destination: PathBuf,
    invite: Option<SharedString>,
    me: Peer,
    people: Vec<Person>,
    /// Who wants to join.
    asking: Vec<Person>,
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
    _events: Task<()>,
}

impl Session {
    /// Opens the project in `root` to others. `open` has the texts in editors.
    pub fn share(
        root: &Path,
        main: Option<&Path>,
        name: &str,
        open: &[(PathBuf, Vec<u8>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self> {
        let project = SharedProject::share(root, open, Some(&store()))?;
        let (host, events) = host(Reach::Internet);
        let mut this = Self::new(Line::Host(host), root.to_path_buf());
        this._events = Self::listen(events, window, cx);
        this.main = main.and_then(|it| project.name_of(it));
        this.project = Some(project);
        this.people = vec![Person {
            id: HOST,
            name: name.to_string(),
        }];
        Ok(this)
    }

    /// Asks to join a session. The project goes into a new folder in `folder`.
    pub fn join(
        invite: &str,
        name: &str,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self> {
        let (link, events) = join(invite, name, Reach::Internet)?;
        let mut this = Self::new(Line::Guest(link), folder);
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
            me: HOST,
            people: Vec::new(),
            asking: Vec::new(),
            carets: BTreeMap::new(),
            open: Vec::new(),
            active: None,
            sent: None,
            writing: None,
            remembering: None,
            problem: None,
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

    pub fn invite(&self) -> Option<&SharedString> {
        self.invite.as_ref()
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn asking(&self) -> &[Person] {
        &self.asking
    }

    pub fn me(&self) -> Peer {
        self.me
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

    pub fn admit(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.decide(peer, Host::admit, cx);
    }

    pub fn refuse(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.decide(peer, Host::refuse, cx);
        self.asking.retain(|it| it.id != peer);
    }

    fn decide(&self, peer: Peer, act: fn(&Host, Peer), cx: &mut Context<Self>) {
        if let Line::Host(host) = &self.line {
            act(host, peer);
        }
        cx.notify();
    }

    pub fn remove(&self, peer: Peer, cx: &mut Context<Self>) {
        self.decide(peer, Host::remove, cx);
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Invite(invite) => {
                self.invite = Some(invite.into());
                self.stage = Stage::Live;
            }
            Event::Asks { peer, name } => self.asking.push(Person { id: peer, name }),
            Event::Joined(peer) => {
                if let Some(index) = self.asking.iter().position(|it| it.id == peer) {
                    let person = self.asking.remove(index);
                    self.people.push(person);
                    if let Err(error) = self.welcome(peer, cx) {
                        self.problem = Some(format!("Cannot send the project: {error:#}").into());
                    }
                }
            }
            Event::Left(peer) => {
                self.asking.retain(|it| it.id != peer);
                self.people.retain(|it| it.id != peer);
                self.send(Message::People(self.people.clone()), None);
                self.forget_lost_carets(cx);
            }
            Event::Message { from, message } => {
                if let Err(error) = self.receive(from, message, window, cx) {
                    self.problem = Some(format!("{error:#}").into());
                }
            }
            Event::Ended(reason) => self.end(reason.into(), cx),
        }
        cx.notify();
    }

    /// Stops the session. Everyone keeps their copy.
    pub fn end(&mut self, reason: SharedString, cx: &mut Context<Self>) {
        self.line = Line::Closed(Vec::new());
        self.write_files(cx);
        self.remember(true, cx);
        // Lets go of the folder, so that it can be shared again.
        self.project = None;
        self.carets.clear();
        self.show_carets(cx);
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
            },
        );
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
            this.update(cx, |this, _| {
                this.send_to(peer, Message::Ready);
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
        // Guests may only change files and move their own caret.
        let message = match message {
            Message::Caret(caret) if self.is_host() => Message::Caret(Caret {
                person: from,
                ..caret
            }),
            Message::Text { .. }
            | Message::Binary { .. }
            | Message::Update { .. }
            | Message::Moved { .. }
            | Message::Removed { .. } => message,
            _ if self.is_host() => return Ok(()),
            message => message,
        };
        match message {
            Message::Welcome {
                project,
                id,
                you,
                main,
            } if self.project.is_none() => {
                self.me = you;
                self.main = main;
                let new_folder = || new_folder(&self.destination, &project);
                let store = (!cfg!(test)).then(store);
                let project = SharedProject::join(id, store.as_deref(), new_folder)?;
                self.project = Some(for_tests(project));
                self.stage = Stage::Receiving(0);
            }
            Message::Welcome { .. } => {}
            Message::Text { .. }
            | Message::Binary { .. }
            | Message::Update { .. }
            | Message::Moved { .. }
            | Message::Removed { .. } => {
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
                cx.emit(SessionEvent::Arrived { main, is_old });
            }
            Message::People(people) => {
                self.people = people;
                self.forget_lost_carets(cx);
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
        let active = self.active;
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
                self.problem = Some(format!("Cannot write a file: {error:#}").into());
                cx.notify();
            }
        }
    }

    /// Shares what other programs changed on disk.
    pub fn read_files(&mut self, cx: &mut Context<Self>) {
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

/// Tests leave the system's trash alone.
fn for_tests(mut project: SharedProject) -> SharedProject {
    if cfg!(test) {
        project.discard = |path| std::fs::remove_file(path);
    }
    project
}

/// A new folder for a project. Its name comes from someone else.
fn new_folder(parent: &Path, project: &str) -> Result<PathBuf> {
    let name: String = project
        .chars()
        .filter(|it| it.is_alphanumeric() || " -_".contains(*it))
        .take(80)
        .collect();
    let name = match name.trim() {
        "" => "Shared project",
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
fn store() -> PathBuf {
    let data = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    data.join("rustex").join("sessions")
}

/// Where joined projects go.
pub fn default_folder() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("Rustex")
}

#[cfg(test)]
impl Session {
    /// A host without a network, for tests.
    pub fn offline(root: &Path, open: &[(PathBuf, Vec<u8>)]) -> Self {
        let mut this = Self::new(Line::Closed(Vec::new()), root.to_path_buf());
        this.project = Some(for_tests(SharedProject::share(root, open, None).unwrap()));
        this.invite = Some("invite".into());
        this.stage = Stage::Live;
        this
    }

    /// A guest without a network.
    pub fn offline_guest(folder: &Path) -> Self {
        Self::new(Line::Closed(Vec::new()), folder.to_path_buf())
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

    pub fn project(&self) -> &SharedProject {
        self.project.as_ref().unwrap()
    }
}
