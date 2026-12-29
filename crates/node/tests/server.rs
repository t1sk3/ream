//! People and a server on this computer, without relays or internet.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use futures_util::stream::FusedStream as _;
use ream_collab::{
    Event, Events, Invites, Link, Manage, Message, Person, Reach, Role, SharedProject, host, join,
    node::{Kept, Reply, Request, ask, is_code},
};
use ream_node::{Server, code_file};
use tokio::sync::oneshot;

fn wait<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn next(events: &mut Events) -> Event {
    wait("event", || events.try_recv().ok())
}

struct Running {
    code: String,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    fn start(data: &Path) -> Self {
        let data = data.to_path_buf();
        let (stop, stopped) = oneshot::channel::<()>();
        let (ready, code) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let ready = |code: &str| ready.send(code.to_string()).unwrap();
            let stopped = async { drop(stopped.await) };
            let run = Server::run(&data, Reach::LocalNetwork, ready, stopped);
            runtime.block_on(run).unwrap();
        });
        Self {
            code: code.recv().unwrap(),
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn ask(&self, request: Request) -> anyhow::Result<Reply> {
        let mut answer = ask(&self.code, request, Reach::LocalNetwork);
        wait("answer", || answer.try_recv().unwrap())
    }

    fn projects(&self) -> Vec<Kept> {
        match self.ask(Request::List).unwrap() {
            Reply::Projects(projects) => projects,
            other => panic!("{other:?}"),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.take();
        let result = self.thread.take().unwrap().join();
        assert!(result.is_ok() || std::thread::panicking());
    }
}

/// Someone with a copy of the project, like Ream without its window.
struct Guest {
    folder: PathBuf,
    link: Link,
    events: Events,
    project: SharedProject,
    role: Role,
    me: u64,
    people: Vec<Person>,
    remarks: Vec<String>,
    invites: Option<Invites>,
}

impl Guest {
    fn join(folder: &Path, invite: &str, name: &str) -> Result<Self, String> {
        let identity = Some(folder.join("identity"));
        let (link, mut events) = join(invite, name, Reach::LocalNetwork, identity).unwrap();
        loop {
            let message = match next(&mut events) {
                Event::Message { message, .. } => message,
                Event::Ended(reason) => return Err(reason),
                _ => continue,
            };
            let Message::Welcome {
                id,
                you,
                role,
                is_server,
                ..
            } = message
            else {
                panic!("{message:?}");
            };
            assert!(is_server);
            let files = folder.join("files");
            let new_folder = || {
                fs::create_dir_all(&files)?;
                Ok(files.clone())
            };
            let mut project =
                SharedProject::join(id, Some(&folder.join("store")), new_folder).unwrap();
            project.discard = |path| fs::remove_file(path);
            let mut this = Self {
                folder: files.clone(),
                link,
                events,
                project,
                role,
                me: you,
                people: Vec::new(),
                remarks: Vec::new(),
                invites: None,
            };
            while !this.step() {}
            for news in this.project.arrived().unwrap() {
                this.link.send(news);
            }
            return Ok(this);
        }
    }

    /// Takes one message. Returns whether everything is here.
    fn step(&mut self) -> bool {
        let event = next(&mut self.events);
        self.handle(event)
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Message { message, .. } => match message {
                Message::Ready => return true,
                Message::People(people) => self.people = people,
                Message::Remark(remark) => self.remarks.push(remark.text),
                Message::Remarks(remarks) => {
                    self.remarks.extend(remarks.into_iter().map(|it| it.text));
                }
                Message::Invites(invites) => self.invites = Some(invites),
                Message::Role(role) => {
                    self.role = role;
                    self.link.send(Message::Role(role));
                }
                message => {
                    self.project.take(message).unwrap();
                    self.project.write_files(&BTreeSet::new()).unwrap();
                }
            },
            Event::Ended(reason) => panic!("{reason}"),
            _ => {}
        }
        false
    }

    fn until(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        wait(what, || {
            while let Ok(event) = self.events.try_recv() {
                self.handle(event);
            }
            is_so(self).then_some(())
        });
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.folder.join(file)).unwrap_or_default()
    }

    fn write(&mut self, file: &str, text: &str) {
        fs::write(self.folder.join(file), text).unwrap();
        for news in self.project.read_files(&BTreeSet::new()).unwrap() {
            self.link.send(news);
        }
    }

    /// Once what it sent has arrived.
    fn leave(mut self) {
        self.project.write_files(&BTreeSet::new()).unwrap();
        self.project.save(true).unwrap();
        let Self { link, events, .. } = self;
        drop(link);
        let mut events = events;
        wait("the end", || match events.try_recv() {
            Ok(Event::Ended(_)) => Some(()),
            Ok(_) => None,
            Err(_) => events.is_terminated().then_some(()),
        });
    }
}

/// Ada shares a project for a moment, and gives it to the server.
fn hand_over(ada: &Path, server: &Running) -> Kept {
    let files = ada.join("files");
    let (host, mut events) = host(Reach::LocalNetwork, None);
    let Event::Invite(invite) = next(&mut events) else {
        panic!("no invite");
    };
    let mut project = SharedProject::share(&files, &[], Some(&ada.join("store"))).unwrap();
    let mut answer = ask(&server.code, Request::Keep { invite }, Reach::LocalNetwork);
    let Event::Asks { peer, .. } = next(&mut events) else {
        panic!("the server does not ask");
    };
    host.admit(peer);
    while !matches!(next(&mut events), Event::Joined(_)) {}
    host.send(
        peer,
        Message::Welcome {
            project: "Thesis".into(),
            id: project.id(),
            you: peer,
            main: Some("main.tex".into()),
            role: Role::Viewer,
            is_server: false,
        },
    );
    for message in project.text_messages().unwrap() {
        host.send(peer, message);
    }
    for id in project.binaries() {
        let content = fs::read(project.location(id).unwrap()).unwrap();
        host.send(peer, project.binary_message(id, content).unwrap());
    }
    host.send(peer, Message::Ready);
    let reply = wait("answer", || answer.try_recv().unwrap()).unwrap();
    project.save(true).unwrap();
    match reply {
        Reply::Kept(kept) => kept,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_server_keeps_a_project_available() {
    let folder = tempfile::tempdir().unwrap();
    let [data, ada, bob] = ["data", "ada", "bob"].map(|it| folder.path().join(it));
    fs::create_dir_all(ada.join("files")).unwrap();
    fs::create_dir(&bob).unwrap();
    fs::write(ada.join("files/main.tex"), "one\ntwo\n").unwrap();
    fs::write(ada.join("files/image.png"), [0, 255, 1]).unwrap();

    let server = Running::start(&data);
    let kept = hand_over(&ada, &server);
    assert_eq!(kept.name, "Thesis");
    assert_eq!(server.projects(), std::slice::from_ref(&kept));

    // Ada is the owner, and gets invites for others.
    let mut at_ada = Guest::join(&ada, &kept.invite, "Ada").unwrap();
    at_ada.until("invites", |it| it.invites.is_some());
    let invites = at_ada.invites.clone().unwrap();
    at_ada.write("main.tex", "one\ntwo\nthree\n");
    at_ada.link.send(Message::Remark(ream_collab::Remark {
        person: 0,
        name: String::new(),
        text: "Please read it".into(),
    }));
    at_ada.until("remark", |it| !it.remarks.is_empty());
    at_ada.leave();

    // Nobody is there when Bob comes.
    let mut at_bob = Guest::join(&bob, &invites.to_edit, "Bob").unwrap();
    assert_eq!(at_bob.read("main.tex"), "one\ntwo\nthree\n");
    assert_eq!(
        fs::read(at_bob.folder.join("image.png")).unwrap(),
        [0, 255, 1]
    );
    assert_eq!(at_bob.remarks, ["Please read it"]);
    assert!(at_bob.invites.is_none());
    at_bob.write("main.tex", "zero\none\ntwo\nthree\n");
    at_bob.write("new.tex", "by Bob");
    at_bob.until("people", |it| it.people.len() == 1);
    // Only owners decide.
    at_bob.link.send(Message::Manage(Manage::Remove(at_bob.me)));
    at_bob.leave();

    // It forgets nothing when it stops, and the invites stay valid.
    let code = server.code.clone();
    drop(server);
    let server = Running::start(&data);
    assert_eq!(fs::read_to_string(code_file(&data)).unwrap(), server.code);
    assert!(is_code(&code));
    // Meanwhile, Ada worked without the others.
    fs::write(ada.join("files/main.tex"), "one\ntwo\nthree\nfour\n").unwrap();
    let mut at_ada = Guest::join(&ada, &kept.invite, "Ada").unwrap();
    assert_eq!(at_ada.read("main.tex"), "zero\none\ntwo\nthree\nfour\n");
    assert_eq!(at_ada.read("new.tex"), "by Bob");

    // Bob may only view now, and is removed later.
    at_ada.until("invites", |it| it.invites.is_some());
    let invites = at_ada.invites.take().unwrap();
    let mut at_bob = Guest::join(&bob, &invites.to_edit, "Bob").unwrap();
    assert_eq!(at_bob.read("main.tex"), "zero\none\ntwo\nthree\nfour\n");
    let bobs = at_bob.me;
    at_ada.until("Bob", |it| it.people.iter().any(|it| it.id == bobs));
    let demote = Manage::Role(bobs, Role::Viewer);
    at_ada.link.send(Message::Manage(demote));
    at_bob.until("role", |it| it.role == Role::Viewer);
    at_bob.write("new.tex", "not allowed");
    at_bob.leave();
    at_ada.until("leaving", |it| it.people.len() == 1);
    let at_bob = Guest::join(&bob, &invites.to_edit, "Bob").unwrap();
    assert_eq!(at_bob.role, Role::Viewer);
    let bobs = at_bob.me;
    at_ada.until("Bob again", |it| it.people.iter().any(|it| it.id == bobs));
    assert_eq!(at_ada.read("new.tex"), "by Bob");
    at_ada.link.send(Message::Manage(Manage::Remove(bobs)));
    at_ada.until("new invites", |it| it.invites.is_some());
    drop(at_bob);
    let new = at_ada.invites.clone().unwrap();
    for invite in [&invites.to_edit, &new.to_edit] {
        assert!(Guest::join(&bob, invite, "Bob").is_err());
    }
    at_ada.leave();

    // Handing it over again changes nothing, and it can be taken back.
    let again = hand_over(&ada, &server);
    assert_eq!(server.projects(), std::slice::from_ref(&again));
    assert_eq!(
        server.ask(Request::Forget(again.id)).unwrap(),
        Reply::Forgotten
    );
    assert!(server.projects().is_empty());
    assert_eq!(fs::read_dir(data.join("projects")).unwrap().count(), 0);
}

/// Through the real connection, and a server that has no hidden files itself.
#[test]
fn hidden_files_go_along_with_a_folder() {
    let folder = tempfile::tempdir().unwrap();
    let [data, ada, bob] = ["data", "ada", "bob"].map(|it| folder.path().join(it));
    fs::create_dir_all(ada.join("files/parts")).unwrap();
    fs::create_dir(&bob).unwrap();
    fs::write(ada.join("files/parts/a.tex"), "a").unwrap();
    let server = Running::start(&data);
    let kept = hand_over(&ada, &server);
    let mut at_ada = Guest::join(&ada, &kept.invite, "Ada").unwrap();
    at_ada.until("invites", |it| it.invites.is_some());
    let invites = at_ada.invites.clone().unwrap();
    // Someone who stays sees when the server has all that Ada sent.
    let cleo = folder.path().join("cleo");
    fs::create_dir(&cleo).unwrap();
    let mut at_cleo = Guest::join(&cleo, &invites.to_edit, "Cleo").unwrap();
    let mut at_bob = Guest::join(&bob, &invites.to_edit, "Bob").unwrap();
    fs::write(at_bob.folder.join("parts/.gitignore"), "bob").unwrap();

    let mut rename = |old: &str, new: &str| {
        let (old, new) = (at_ada.folder.join(old), at_ada.folder.join(new));
        fs::rename(&old, &new).unwrap();
        for news in at_ada.project.moved(&old, &new) {
            at_ada.link.send(news);
        }
    };
    rename("parts", "chapters");
    at_bob.until("the hidden file", |it| {
        it.read("chapters/.gitignore") == "bob"
    });
    assert!(!at_bob.folder.join("parts").exists());

    // While Bob is away, and the server restarts.
    at_bob.leave();
    rename("chapters", "sections");
    at_ada.leave();
    at_cleo.until("Ada leaving", |it| {
        it.read("sections/a.tex") == "a" && it.people.len() == 1
    });
    drop(server);
    let _server = Running::start(&data);
    let at_bob = Guest::join(&bob, &invites.to_edit, "Bob").unwrap();
    assert_eq!(at_bob.read("sections/a.tex"), "a");
    assert_eq!(at_bob.read("sections/.gitignore"), "bob");
    assert!(!at_bob.folder.join("chapters").exists());
}

#[test]
fn strangers_get_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let [one, two] = ["one", "two"].map(|it| folder.path().join(it));
    let first = Running::start(&one);
    let code = first.code.clone();
    drop(first);
    // The same server, but with another secret.
    fs::create_dir(&two).unwrap();
    fs::copy(one.join("identity"), two.join("identity")).unwrap();
    let mut server = Running::start(&two);
    assert_ne!(server.code, code);
    assert!(server.ask(Request::List).is_ok());
    server.code = code;
    let error = server.ask(Request::List).unwrap_err().to_string();
    assert!(error.contains("not valid"), "{error}");
}

#[test]
fn a_server_keeps_what_it_cannot_read() {
    use ream_collab::{
        new_secret,
        node::{NodeStore, place_of},
        vault::{Key, Vault},
    };
    let folder = tempfile::tempdir().unwrap();
    let [data, ada, bob] = ["data", "ada", "bob"].map(|it| folder.path().join(it));
    fs::create_dir_all(&ada).unwrap();
    fs::write(ada.join("main.typ"), "secret plans").unwrap();
    fs::write(ada.join("plot.png"), b"\0secret picture").unwrap();
    let server = Running::start(&data);
    let place = place_of(&server.code).unwrap();
    assert!(!is_code(&place));

    let key = Key::new().unwrap();
    let mut at_ada = Vault::create(&ada, &folder.path().join("ada.state"), key.clone()).unwrap();
    let project = at_ada.project();
    let store =
        |key: &Key| NodeStore::new(&place, project, key.access(), Reach::LocalNetwork).unwrap();
    let ours = store(&key);
    // Only with the server's code.
    let owner = new_secret().unwrap();
    assert!(ours.create(&place, owner).is_err());
    ours.create(&server.code, owner).unwrap();
    at_ada.sync(&ours).unwrap();

    let mut at_bob = Vault::join(
        at_ada.project(),
        &bob,
        &folder.path().join("bob.state"),
        key.clone(),
    )
    .unwrap();
    at_bob.discard = |path| fs::remove_file(path);
    let theirs = store(&key);
    at_bob.sync(&theirs).unwrap();
    assert_eq!(
        fs::read_to_string(bob.join("main.typ")).unwrap(),
        "secret plans"
    );
    fs::write(bob.join("main.typ"), "secret plans, better").unwrap();
    at_bob.sync(&theirs).unwrap();

    // The server stops; nothing is lost.
    drop(server);
    for entry in walk(&data.join("sealed")) {
        let bytes = fs::read(entry).unwrap();
        assert!(!bytes.windows(6).any(|it| it == b"secret"));
    }
    let server = Running::start(&data);
    at_ada.sync(&ours).unwrap();
    assert_eq!(
        fs::read_to_string(ada.join("main.typ")).unwrap(),
        "secret plans, better"
    );

    // Without the key, or after the key changed, there is no way in.
    let stranger = store(&Key::new().unwrap());
    assert!(ream_collab::vault::Store::changes(&stranger).is_err());
    let new = Key::new().unwrap();
    assert!(theirs.rotate(new_secret().unwrap(), new.access()).is_err());
    ours.rotate(owner, new.access()).unwrap();
    at_ada.rotate(new.clone()).unwrap();
    fs::write(bob.join("main.typ"), "very secret plans, better").unwrap();
    fs::write(bob.join("plot.png"), b"\0another secret picture").unwrap();
    assert!(at_bob.sync(&theirs).is_err());

    // What could not go out goes with the new key, also after a restart.
    let mut at_bob = Vault::open(&folder.path().join("bob.state")).unwrap();
    at_bob.add_key(new.clone()).unwrap();
    at_bob.sync(&store(&new)).unwrap();
    at_ada.sync(&store(&new)).unwrap();
    assert_eq!(
        fs::read_to_string(ada.join("main.typ")).unwrap(),
        "very secret plans, better"
    );
    let picture = fs::read(ada.join("plot.png")).unwrap();
    assert_eq!(picture, b"\0another secret picture");
    drop(server);
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}
