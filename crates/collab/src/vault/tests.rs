use std::fs;

use tempfile::TempDir;

use super::*;

/// People who exchange changes through one folder.
struct Mailbox {
    store: TempDir,
    folders: Vec<TempDir>,
    states: TempDir,
    vaults: Vec<Vault>,
}

impl Mailbox {
    fn new(people: usize, files: &[(&str, &[u8])]) -> Self {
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

    fn sync(&mut self, who: usize) -> Synced {
        let store = FolderStore::new(self.store.path());
        let synced = self.vaults[who].sync(&store).unwrap();
        // As the editor does.
        if !synced.comments.is_empty() {
            let root = self.folders[who].path();
            let mut comments = crate::comments::Comments::load(root).unwrap();
            comments.merge(synced.comments.clone());
            comments.save(root).unwrap();
        }
        synced
    }

    /// Until nothing changes any more.
    fn sync_all(&mut self) {
        for _ in 0..3 {
            for who in 0..self.vaults.len() {
                self.sync(who);
            }
        }
    }

    fn path(&self, who: usize, name: &str) -> PathBuf {
        self.folders[who].path().join(name)
    }

    fn write(&self, who: usize, name: &str, content: &str) {
        let place = self.path(who, name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, content).unwrap();
    }

    fn files(&self, who: usize) -> BTreeMap<String, String> {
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

    fn all_same(&self) -> BTreeMap<String, String> {
        let first = self.files(0);
        for who in 1..self.vaults.len() {
            assert_eq!(self.files(who), first, "copy {who}");
        }
        first
    }
}

fn map(files: &[(&str, &str)]) -> BTreeMap<String, String> {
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
