use std::fs;

use tempfile::TempDir;

use super::*;

/// People who exchange changes through one folder.
pub(super) struct Mailbox {
    pub(super) store: TempDir,
    pub(super) folders: Vec<TempDir>,
    pub(super) states: TempDir,
    pub(super) vaults: Vec<Vault>,
}

impl Mailbox {
    pub(super) fn new(people: usize, files: &[(&str, &[u8])]) -> Self {
        let store = tempfile::tempdir().unwrap();
        let states = tempfile::tempdir().unwrap();
        let folders: Vec<_> = (0..people).map(|_| tempfile::tempdir().unwrap()).collect();
        for (name, content) in files {
            let place = folders[0].path().join(name);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(place, content).unwrap();
        }
        let key = Key::new().unwrap();
        let state = |it: usize| states.path().join(format!("{it}"));
        let mut first = Vault::create(folders[0].path(), &state(0), key.clone()).unwrap();
        first.discard = |path| fs::remove_file(path);
        let mut vaults = vec![first];
        for (number, folder) in folders.iter().enumerate().skip(1) {
            let project = vaults[0].project();
            let mut vault =
                Vault::join(project, folder.path(), &state(number), key.clone()).unwrap();
            vault.discard = |path| fs::remove_file(path);
            vaults.push(vault);
        }
        Self {
            store,
            folders,
            states,
            vaults,
        }
    }

    pub(super) fn sync(&mut self, who: usize) -> Synced {
        let store = FolderStore::new(self.store.path());
        self.sync_with(who, &store).unwrap()
    }

    pub(super) fn sync_with(&mut self, who: usize, store: &dyn Store) -> Result<Synced> {
        let synced = self.vaults[who].sync(store)?;
        // As the editor does.
        if !synced.comments.is_empty() {
            let root = self.folders[who].path();
            let mut comments = crate::comments::Comments::load(root).unwrap();
            comments.merge(synced.comments.clone());
            comments.save(root).unwrap();
        }
        Ok(synced)
    }

    /// Starts Ream again for one of them.
    pub(super) fn restart(&mut self, who: usize) {
        let state = self.states.path().join(format!("{who}"));
        self.vaults[who] = Vault::open(&state).unwrap();
        self.vaults[who].discard = |path| fs::remove_file(path);
    }

    /// Until nothing changes any more.
    pub(super) fn sync_all(&mut self) {
        for _ in 0..3 {
            for who in 0..self.vaults.len() {
                self.sync(who);
            }
        }
    }

    pub(super) fn path(&self, who: usize, name: &str) -> PathBuf {
        self.folders[who].path().join(name)
    }

    pub(super) fn write(&self, who: usize, name: &str, content: &str) {
        let place = self.path(who, name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, content).unwrap();
    }

    pub(super) fn files(&self, who: usize) -> BTreeMap<String, String> {
        let root = self.folders[who].path();
        let mut files = BTreeMap::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_string_lossy();
                    let content = String::from_utf8_lossy(&fs::read(&path).unwrap()).into();
                    files.insert(name.replace('\\', "/"), content);
                }
            }
        }
        files
    }

    pub(super) fn all_same(&self) -> BTreeMap<String, String> {
        let first = self.files(0);
        for who in 1..self.vaults.len() {
            assert_eq!(self.files(who), first, "copy {who}");
        }
        first
    }
}

pub(super) fn map(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn changes_meet_in_a_mailbox() {
    let mut mailbox = Mailbox::new(2, &[("main.tex", b"one\n"), ("fig/a.png", b"\0png")]);
    assert!(mailbox.sync(0).sent);
    let synced = mailbox.sync(1);
    assert!(!synced.sent);
    assert_eq!(synced.changed.len(), 2);
    assert_eq!(
        mailbox.all_same(),
        map(&[("main.tex", "one\n"), ("fig/a.png", "\0png")])
    );
    // Nothing in the mailbox can be read.
    for folder in ["changes", "files"] {
        for entry in fs::read_dir(mailbox.store.path().join(folder)).unwrap() {
            let bytes = fs::read(entry.unwrap().path()).unwrap();
            assert!(!bytes.windows(3).any(|it| it == b"one" || it == b"png"));
        }
    }

    // Both change things at the same time.
    mailbox.write(0, "main.tex", "zero\none\n");
    mailbox.write(1, "main.tex", "one\ntwo\n");
    mailbox.write(1, "fig/a.png", "\0new png");
    fs::rename(mailbox.path(0, "fig/a.png"), mailbox.path(0, "fig/b.png")).unwrap();
    mailbox.write(0, "notes.typ", "ada");
    mailbox.write(1, "Notes.typ", "bob");
    mailbox.sync_all();
    let files = mailbox.all_same();
    assert_eq!(files["main.tex"], "zero\none\ntwo\n");
    assert_eq!(files["fig/b.png"], "\0new png");
    assert!(!files.contains_key("fig/a.png"));
    let notes: BTreeSet<_> = files
        .iter()
        .filter(|it| it.0.to_lowercase().starts_with("notes"))
        .map(|it| it.1.as_str())
        .collect();
    assert_eq!(notes, BTreeSet::from(["ada", "bob"]));

    // Deleting, and going on after a restart.
    fs::remove_file(mailbox.path(1, "fig/b.png")).unwrap();
    mailbox.sync(1);
    let state = mailbox.states.path().join("0");
    let mut again = Vault::open(&state).unwrap();
    again.discard = |path| fs::remove_file(path);
    mailbox.vaults[0] = again;
    mailbox.sync_all();
    let files = mailbox.all_same();
    assert!(!files.contains_key("fig/b.png"));
    assert!(!mailbox.path(0, "fig").exists());
}

#[test]
fn files_in_older_encodings_travel_as_they_are() {
    let old = b"\\usepackage[latin1]{inputenc}\r\ncaf\xe9\n";
    let mut mailbox = Mailbox::new(3, &[("main.tex", old), ("plain.tex", b"plain\n")]);
    mailbox.sync_all();
    let read = |mailbox: &Mailbox, name| {
        let of = |who| fs::read(mailbox.path(who, name)).unwrap();
        assert!((1..3).all(|who| of(who) == of(0)), "{name}");
        of(0)
    };
    assert_eq!(read(&mailbox, "main.tex"), old);

    // Saved again in the same encoding, and another gets its first such letter.
    fs::write(mailbox.path(1, "main.tex"), [old, &b"\xfc\n"[..]].concat()).unwrap();
    fs::write(mailbox.path(2, "plain.tex"), b"plain \xe9\n").unwrap();
    mailbox.sync_all();
    assert_eq!(read(&mailbox, "main.tex"), [old, &b"\xfc\n"[..]].concat());
    assert_eq!(read(&mailbox, "plain.tex"), b"plain \xe9\n");

    // Once converted, it is a text like any other, also after a restart.
    mailbox.write(1, "main.tex", "one\ncaf\u{e9}\ntwo\n");
    mailbox.sync_all();
    mailbox.restart(0);
    mailbox.write(0, "main.tex", "zero\none\ncaf\u{e9}\ntwo\n");
    mailbox.write(2, "main.tex", "one\ncaf\u{e9}\ntwo\nthree\n");
    mailbox.sync_all();
    let files = mailbox.all_same();
    assert_eq!(files["main.tex"], "zero\none\ncaf\u{e9}\ntwo\nthree\n");
    assert_eq!(files.len(), 2, "{files:?}");
}

#[test]
fn converting_goes_before_what_someone_else_saves_meanwhile() {
    let mut mailbox = Mailbox::new(2, &[("main.tex", b"caf\xe9\n")]);
    mailbox.sync_all();
    mailbox.write(0, "main.tex", "caf\u{e9}\n");
    fs::write(mailbox.path(1, "main.tex"), b"caf\xe9 au lait\n").unwrap();
    // To the trash, as this one is not overwritten.
    mailbox.vaults[1].discard = |place| fs::rename(place, place.with_extension("trash"));
    mailbox.sync(0);
    mailbox.sync(1);
    let trash = mailbox.path(1, "main.trash");
    assert_eq!(fs::read(&trash).unwrap(), b"caf\xe9 au lait\n");
    fs::remove_file(trash).unwrap();
    mailbox.sync_all();
    assert_eq!(mailbox.all_same(), map(&[("main.tex", "caf\u{e9}\n")]));
}

#[test]
fn work_in_the_way_is_kept() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"shared")]);
    mailbox.sync_all();
    // Bob changes a file that Ada renames, and has one where she adds one.
    fs::rename(mailbox.path(0, "a.tex"), mailbox.path(0, "b.tex")).unwrap();
    mailbox.write(0, "c.tex", "ada's c");
    mailbox.sync(0);
    mailbox.write(1, "a.tex", "shared, changed");
    mailbox.write(1, "c.tex", "bob's c");
    mailbox.sync_all();
    let files = mailbox.all_same();
    assert_eq!(files["b.tex"], "shared, changed");
    let cs: BTreeSet<_> = files.values().filter(|it| it.ends_with("'s c")).collect();
    assert_eq!(cs.len(), 2);
}

#[test]
fn strangers_learn_nothing() {
    let mut mailbox = Mailbox::new(1, &[("a.tex", b"secret")]);
    mailbox.sync(0);
    let folder = tempfile::tempdir().unwrap();
    let state = folder.path().join("state");
    let project = mailbox.vaults[0].project();
    let mut stranger = Vault::join(
        project,
        &folder.path().join("files"),
        &state,
        Key::new().unwrap(),
    )
    .unwrap();
    let store = FolderStore::new(mailbox.store.path());
    let synced = stranger.sync(&store).unwrap();
    assert!(synced.changed.is_empty());
    assert!(!folder.path().join("files/a.tex").exists());
}

#[test]
fn random_changes_end_the_same() {
    const NAMES: [&str; 4] = ["a.tex", "b.tex", "A.tex", "x.png"];
    for seed in 1..=60u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) as usize % below
        };
        let mut mailbox = Mailbox::new(3, &[]);
        for step in 0..30 {
            let who = random(3);
            let (name, other) = (NAMES[random(4)], NAMES[random(4)]);
            let (file, target) = (mailbox.path(who, name), mailbox.path(who, other));
            match random(6) {
                0..=2 => {
                    let old = fs::read_to_string(&file).unwrap_or_default();
                    let start = if name.ends_with("png") { "\0" } else { "" };
                    fs::write(file, format!("{start}{step}{old}")).unwrap();
                }
                3 if file.exists() && !target.exists() => fs::rename(file, target).unwrap(),
                4 if file.exists() => fs::remove_file(file).unwrap(),
                _ => drop(mailbox.sync(who)),
            }
        }
        mailbox.sync_all();
        mailbox.all_same();
    }
}

#[test]
fn a_new_key_shuts_out_who_does_not_get_it() {
    let mut mailbox = Mailbox::new(3, &[("a.tex", b"one"), ("x.png", b"\0x")]);
    mailbox.sync_all();
    let new = Key::new().unwrap();
    mailbox.vaults[0].rotate(new.clone()).unwrap();
    mailbox.vaults[1].add_key(new.clone()).unwrap();
    mailbox.write(0, "a.tex", "one two");
    mailbox.sync_all();
    assert_eq!(mailbox.files(1)["a.tex"], "one two");
    assert_eq!(mailbox.files(2)["a.tex"], "one");

    // Someone new with only the new key gets everything.
    let folder = tempfile::tempdir().unwrap();
    let project = mailbox.vaults[0].project();
    let state = folder.path().join("state");
    let mut late = Vault::join(project, &folder.path().join("files"), &state, new).unwrap();
    late.sync(&FolderStore::new(mailbox.store.path())).unwrap();
    let read = |name| fs::read(folder.path().join("files").join(name)).unwrap();
    assert_eq!(read("a.tex"), b"one two");
    assert_eq!(read("x.png"), b"\0x");
}

#[test]
fn comments_travel_too() {
    use crate::comments::{Comment, Comments, Note, State};

    let mut mailbox = Mailbox::new(2, &[("main.typ", b"Hello world")]);
    mailbox.sync_all();
    let roots: Vec<_> = mailbox
        .folders
        .iter()
        .map(|it| it.path().to_path_buf())
        .collect();
    let root = |who: usize| roots[who].clone();
    let note = Note::new("Ada", "Which world?").unwrap();
    let comment = Comment::new("main.typ".into(), 6, "world", note);
    let id = comment.id;
    let mut ours = Comments::default();
    ours.merge(vec![comment]);
    ours.save(&root(0)).unwrap();

    assert!(mailbox.sync(0).sent);
    let synced = mailbox.sync(1);
    assert_eq!(synced.comments.len(), 1);
    let theirs = Comments::load(&root(1)).unwrap();
    assert_eq!(theirs.get(id).unwrap().notes[0].text, "Which world?");
    // What came in does not go back out.
    assert!(!mailbox.sync(1).sent);

    // An answer, and a place that moved there, which is theirs alone.
    let mut theirs = theirs;
    let comment = theirs.get_mut(id).unwrap();
    comment.notes.push(Note::new("Bo", "This one").unwrap());
    comment.start = 0;
    theirs.save(&root(1)).unwrap();
    mailbox.sync_all();
    let ours = Comments::load(&root(0)).unwrap();
    assert_eq!(ours.get(id).unwrap().notes.len(), 2);
    assert_eq!(ours.get(id).unwrap().start, 6);

    // Resolving reaches the others, and then everyone is quiet.
    let mut ours = ours;
    ours.get_mut(id).unwrap().set_state(State::Resolved);
    ours.save(&root(0)).unwrap();
    mailbox.sync_all();
    let theirs = Comments::load(&root(1)).unwrap();
    assert_eq!(theirs.get(id).unwrap().state, State::Resolved);
    assert!(!mailbox.sync(0).sent && !mailbox.sync(1).sent);
    // Only the sealed changes carry them, not a file of the project.
    let shared = fs::read_dir(mailbox.store.path()).unwrap();
    let names: Vec<_> = shared.map(|it| it.unwrap().file_name()).collect();
    assert!(
        names.iter().all(|it| it == "changes" || it == "files"),
        "{names:?}"
    );
}

/// Two people with the project open, whose sync program has not passed the
/// changes on yet: only the notes in `here` have arrived.
#[test]
fn those_who_have_it_open_pass_changes_straight_on() {
    use std::{thread, time::Duration};

    use nearby::{NearbyEvent, NearbyEvents, nearby};

    use crate::Reach;

    let wait = |events: &mut NearbyEvents, what: &dyn Fn(&NearbyEvent) -> bool| {
        for _ in 0..3000 {
            match events.try_recv() {
                Ok(event) if what(&event) => return event,
                Ok(NearbyEvent::Ended(reason)) => panic!("{reason}"),
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
        panic!("nothing came");
    };
    let key = Key::new().unwrap();
    let (states, folders) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let place = |name: &str| folders.path().join(name);
    fs::create_dir_all(place("ada")).unwrap();
    fs::write(place("ada/main.typ"), "Hello").unwrap();
    let mut ada = Vault::create(&place("ada"), &states.path().join("ada"), key.clone()).unwrap();
    let mut bo = Vault::join(ada.project(), &place("bo"), &states.path().join("bo"), key).unwrap();
    bo.discard = |path| fs::remove_file(path);
    // Each has their own copy of the shared folder.
    let (at_ada, at_bo) = (place("shared-ada"), place("shared-bo"));
    ada.sync(&FolderStore::new(&at_ada)).unwrap();
    for change in fs::read_dir(at_ada.join("changes")).unwrap() {
        let change = change.unwrap();
        fs::create_dir_all(at_bo.join("changes")).unwrap();
        fs::copy(
            change.path(),
            at_bo.join("changes").join(change.file_name()),
        )
        .unwrap();
    }
    for name in ["files"] {
        let from = at_ada.join(name);
        if from.is_dir() {
            fs::create_dir_all(at_bo.join(name)).unwrap();
            for file in fs::read_dir(from).unwrap() {
                let file = file.unwrap();
                fs::copy(file.path(), at_bo.join(name).join(file.file_name())).unwrap();
            }
        }
    }
    bo.sync(&FolderStore::new(&at_bo)).unwrap();
    assert_eq!(fs::read_to_string(place("bo/main.typ")).unwrap(), "Hello");

    let (ada_near, mut ada_events) = nearby(
        &at_ada,
        ada.keys().clone(),
        ada.writer(),
        Reach::LocalNetwork,
    );
    let (bo_near, mut bo_events) =
        nearby(&at_bo, bo.keys().clone(), bo.writer(), Reach::LocalNetwork);
    // The sync program brings the notes.
    let note = |at: &Path, writer: u64| at.join("here").join(format!("{writer:016x}"));
    for _ in 0..500 {
        if note(&at_ada, ada.writer()).exists() && note(&at_bo, bo.writer()).exists() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    fs::create_dir_all(at_ada.join("here")).unwrap();
    fs::create_dir_all(at_bo.join("here")).unwrap();
    fs::copy(note(&at_ada, ada.writer()), note(&at_bo, ada.writer())).unwrap();
    fs::copy(note(&at_bo, bo.writer()), note(&at_ada, bo.writer())).unwrap();
    let met = |event: &NearbyEvent| matches!(event, NearbyEvent::People(1));
    wait(&mut ada_events, &met);
    wait(&mut bo_events, &met);

    // Ada saves, and her change reaches Bo without the folder.
    fs::write(place("ada/main.typ"), "Hello Bo").unwrap();
    let synced = ada.sync(&FolderStore::new(&at_ada)).unwrap();
    let (name, sealed) = synced.sent_change.unwrap();
    ada_near.pass(name, sealed);
    let arrived = wait(&mut bo_events, &|it| {
        matches!(it, NearbyEvent::Arrived { .. })
    });
    let NearbyEvent::Arrived { name, sealed } = arrived else {
        unreachable!()
    };
    bo.sync_with(
        &FolderStore::new(&at_bo),
        vec![(name.clone(), sealed.clone())],
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(place("bo/main.typ")).unwrap(),
        "Hello Bo"
    );
    // When the folder brings it later, nothing happens twice.
    fs::copy(
        at_ada.join("changes").join(&name),
        at_bo.join("changes").join(&name),
    )
    .unwrap();
    bo.sync(&FolderStore::new(&at_bo)).unwrap();
    assert_eq!(
        fs::read_to_string(place("bo/main.typ")).unwrap(),
        "Hello Bo"
    );

    // Someone with another key learns nothing from the note.
    let stranger = Keyring::new(Key::new().unwrap());
    let sealed = fs::read(note(&at_bo, ada.writer())).unwrap();
    assert!(stranger.open(&sealed).is_err());

    // Leaving takes the note away.
    drop(bo_near);
    wait(&mut ada_events, &|it| matches!(it, NearbyEvent::People(0)));
    for _ in 0..300 {
        if !note(&at_bo, bo.writer()).exists() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!note(&at_bo, bo.writer()).exists());
    drop(ada_near);
}

/// Someone with the key sends a file into a folder that is a link here.
#[cfg(unix)]
#[test]
fn links_lead_nowhere() {
    let mut mailbox = Mailbox::new(2, &[("main.typ", b"a")]);
    mailbox.sync_all();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), mailbox.path(1, "out")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("x.typ"), mailbox.path(1, "x.typ")).unwrap();
    mailbox.write(0, "out/evil.typ", "evil");
    mailbox.write(0, "x.typ", "evil");
    mailbox.sync_all();
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    // The rest still arrives.
    mailbox.write(0, "main.typ", "b");
    mailbox.sync_all();
    assert_eq!(
        fs::read_to_string(mailbox.path(1, "main.typ")).unwrap(),
        "b"
    );
}

#[test]
fn hidden_files_go_along_with_a_folder() {
    let mut mailbox = Mailbox::new(3, &[("parts/in/a.typ", b"a"), ("parts/b.png", b"\0b")]);
    mailbox.sync_all();
    for who in 0..3 {
        mailbox.write(who, "parts/.gitignore", &format!("{who}"));
        mailbox.write(who, "parts/in/.notes", &format!("{who}"));
    }
    let rename = |mailbox: &Mailbox, who: usize, from: &str, to: &str| {
        fs::rename(mailbox.path(who, from), mailbox.path(who, to)).unwrap();
    };
    rename(&mailbox, 0, "parts", "chapters");
    mailbox.sync(0);
    // The last one was away for both.
    mailbox.sync(1);
    rename(&mailbox, 1, "chapters/in", "chapters/out");
    mailbox.sync_all();
    for who in 0..3 {
        let expected = [
            ("chapters/.gitignore", who.to_string()),
            ("chapters/b.png", "\0b".into()),
            ("chapters/out/.notes", who.to_string()),
            ("chapters/out/a.typ", "a".into()),
        ];
        let expected = expected.map(|(name, it)| (name.to_string(), it));
        assert_eq!(mailbox.files(who), expected.into());
        assert!(!mailbox.path(who, "parts").exists());
    }

    // Two at once: the hidden files are where the others are.
    rename(&mailbox, 0, "chapters", "one");
    rename(&mailbox, 1, "chapters", "two");
    mailbox.sync_all();
    for who in 0..3 {
        let files = mailbox.files(who);
        let folders: BTreeSet<_> = files.keys().map(|it| it.split('/').next()).collect();
        assert_eq!((files.len(), folders.len()), (4, 1), "{files:?}");
    }
}

#[test]
fn hidden_files_stay_when_single_files_move_or_something_is_in_the_way() {
    let mut mailbox = Mailbox::new(2, &[("a/x.typ", b"x"), ("b/y.typ", b"y")]);
    mailbox.sync_all();
    mailbox.write(1, "a/.mine", "a");
    mailbox.write(1, "b/.mine", "b");
    mailbox.write(1, "c/.mine", "c");
    // The folder is still there, so it was not renamed.
    fs::rename(mailbox.path(0, "a/x.typ"), mailbox.path(0, "b/x.typ")).unwrap();
    mailbox.sync_all();
    assert_eq!(mailbox.files(1)["a/.mine"], "a");
    fs::rename(mailbox.path(0, "b"), mailbox.path(0, "c")).unwrap();
    mailbox.sync_all();
    let files = mailbox.files(1);
    assert_eq!((&*files["b/.mine"], &*files["c/.mine"]), ("b", "c"));
    assert_eq!((&*files["c/x.typ"], &*files["c/y.typ"]), ("x", "y"));
}

/// Puts a change in the mailbox as another Ream would write it.
fn leave_change(mailbox: &Mailbox, name: &str, plain: &[u8]) {
    let sealed = mailbox.vaults[0].keys().newest().seal(plain).unwrap();
    FolderStore::new(mailbox.store.path())
        .add_change(name, &sealed)
        .unwrap();
}

/// Takes a new change of the first person out of the mailbox: its name, what
/// was sealed, and what a Ream from before 0.11 would have sealed.
fn change_of_first(mailbox: &mut Mailbox, content: &str) -> (String, Vec<u8>, Vec<u8>) {
    mailbox.write(0, "main.typ", content);
    let (name, sealed) = mailbox.sync(0).sent_change.unwrap();
    let plain = mailbox.vaults[0].keys().open(&sealed).unwrap();
    fs::remove_file(mailbox.store.path().join("changes").join(&name)).unwrap();
    // This is also how those read it.
    let change = postcard::from_bytes::<Change>(&plain).unwrap();
    assert!(!change.texts.is_empty());
    (name, plain, postcard::to_stdvec(&change).unwrap())
}

#[test]
fn changes_of_a_newer_ream_wait_until_this_one_is_new_enough() {
    let mut mailbox = Mailbox::new(2, &[("main.typ", b"one")]);
    mailbox.sync_all();
    let (name, _, unsigned) = change_of_first(&mut mailbox, "one two");
    // One that looks readable but says that it is not, and two that are not.
    let others = ["00000000000000aa-00000001", "00000000000000aa-00000002"];
    let ahead = writer::sign_as(unsigned.clone(), u8::MAX, "99.1.2");
    leave_change(&mailbox, &name, &ahead);
    let nonsense = |format, ream| writer::sign_as(vec![0xff; 40], format, ream);
    leave_change(&mailbox, others[0], &nonsense(u8::MAX, "98.0.0"));
    leave_change(&mailbox, others[1], &nonsense(1, "99.0.0"));

    // What we save still goes out, and it is said each time.
    mailbox.write(1, "bo.typ", "from Bo");
    let synced = mailbox.sync(1);
    assert!(synced.sent);
    assert_eq!(synced.needs.as_deref(), Some("99.1.2"));
    assert_eq!(mailbox.sync(1).needs.as_deref(), Some("99.1.2"));
    assert_eq!(mailbox.files(1)["main.typ"], "one");
    assert!(crate::version::cannot_read("99.1.2").contains("Install Ream 99.1.2"));

    // After an update, Ream looks at them again, and can read them.
    let mut updated = Vault::open(&mailbox.states.path().join("1")).unwrap();
    updated.discard = |path| fs::remove_file(path);
    mailbox.vaults[1] = updated;
    leave_change(&mailbox, &name, &unsigned);
    for name in others {
        let change = postcard::to_stdvec(&Change::default()).unwrap();
        leave_change(&mailbox, name, &change);
    }
    assert_eq!(mailbox.sync(1).needs, None);
    assert_eq!(mailbox.files(1)["main.typ"], "one two");
}

#[test]
fn older_and_newer_versions_share_a_folder() {
    let mut mailbox = Mailbox::new(2, &[("main.typ", b"one")]);
    mailbox.sync_all();
    // Ours is that of an older one, and something behind it.
    let (name, signed, unsigned) = change_of_first(&mut mailbox, "one two");
    assert!(signed.len() > unsigned.len() && signed.starts_with(&unsigned));
    // Theirs do not say which version they are from.
    leave_change(&mailbox, &name, &unsigned);
    assert_eq!(mailbox.sync(1).needs, None);
    assert_eq!(mailbox.files(1)["main.typ"], "one two");
    // A newer Ream that writes changes in the same way is no problem.
    let (name, _, unsigned) = change_of_first(&mut mailbox, "one two three");
    leave_change(&mailbox, &name, &writer::sign_as(unsigned, 1, "99.0.0"));
    assert_eq!(mailbox.sync(1).needs, None);
    assert_eq!(mailbox.files(1)["main.typ"], "one two three");
}

#[test]
fn the_mark_of_a_version_is_read_with_care() {
    let ream = |plain: &[u8]| Writer::of(plain).and_then(Writer::newer);
    let of = |version: &str| writer::sign_as(b"change".to_vec(), 1, version);
    assert_eq!(ream(&of("99.0.0")).as_deref(), Some("99.0.0"));
    assert_eq!(ream(&of("0.8.1")), None);
    assert!(Writer::of(&of("Visit example.org")).is_none());
    assert!(Writer::of(b"change").is_none());
    // A length of more than there is.
    let mut mark = writer::sign_as(Vec::new(), 1, "");
    mark[0] = 200;
    assert!(Writer::of(&mark).is_none());
}
