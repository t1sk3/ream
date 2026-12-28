//! Nothing is lost when the store fails, or when Ream stops, wherever that is.

use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

use super::{
    state::save_as_before_011,
    tests::{Mailbox, map},
    *,
};
use crate::comments::Note;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fault {
    /// Nothing is done.
    Refuses,
    /// It is done, but the answer does not come.
    AnswerLost,
    /// Ream stops before it asks.
    StopsBefore,
    /// Ream stops when it is done.
    StopsAfter,
}

const FAULTS: [Fault; 4] = [
    Fault::Refuses,
    Fault::AnswerLost,
    Fault::StopsBefore,
    Fault::StopsAfter,
];

/// A folder that behaves like a server: no change is replaced. Something goes
/// wrong with one of the questions.
struct Failing {
    folder: FolderStore,
    fault: Fault,
    left: Cell<usize>,
}

impl Failing {
    fn new(mailbox: &Mailbox, fault: Fault, at: usize) -> Self {
        Self {
            folder: FolderStore::new(mailbox.store.path()),
            fault,
            left: Cell::new(at),
        }
    }

    fn has_failed(&self) -> bool {
        self.left.get() == usize::MAX
    }

    fn ask<T>(&self, work: impl FnOnce(&FolderStore) -> Result<T>) -> Result<T> {
        let is_now = self.left.get() == 0;
        if !self.has_failed() {
            self.left.set(self.left.get().wrapping_sub(1));
        }
        if !is_now {
            return work(&self.folder);
        }
        match self.fault {
            Fault::Refuses => {}
            Fault::StopsBefore => resume_unwind(Box::new("stop")),
            Fault::AnswerLost => drop(work(&self.folder)?),
            Fault::StopsAfter => {
                work(&self.folder)?;
                resume_unwind(Box::new("stop"))
            }
        }
        bail!("no answer")
    }
}

impl Store for Failing {
    fn changes(&self) -> Result<Vec<String>> {
        self.ask(FolderStore::changes)
    }

    fn read_change(&self, name: &str) -> Result<Vec<u8>> {
        self.ask(|it| it.read_change(name))
    }

    fn add_change(&self, name: &str, sealed: &[u8]) -> Result<()> {
        self.ask(|it| {
            if it.changes()?.iter().any(|it| it == name) {
                bail!("this change is here already");
            }
            it.add_change(name, sealed)
        })
    }

    fn read_blob(&self, name: &str) -> Result<Option<Vec<u8>>> {
        self.ask(|it| it.read_blob(name))
    }

    fn has_blob(&self, name: &str) -> Result<bool> {
        self.ask(|it| it.has_blob(name))
    }

    fn add_blob(&self, name: &str, sealed: &[u8]) -> Result<()> {
        self.ask(|it| it.add_blob(name, sealed))
    }
}

/// Whatever happens: after a stop, Ream starts again.
fn sync_or_stop(mailbox: &mut Mailbox, who: usize, store: &dyn Store) {
    let result = catch_unwind(AssertUnwindSafe(|| mailbox.sync_with(who, store)));
    if result.is_err() {
        mailbox.restart(who);
    }
}

fn comment_on(mailbox: &Mailbox, who: usize, text: &str) -> u64 {
    let root = mailbox.folders[who].path();
    let comment = Comment::new("a.tex".into(), 0, "one", Note::new("Ada", text).unwrap());
    let id = comment.id;
    let mut comments = Comments::load(root).unwrap();
    comments.merge(vec![comment]);
    comments.save(root).unwrap();
    id
}

fn notes(mailbox: &Mailbox, who: usize) -> BTreeSet<String> {
    let comments = Comments::load(mailbox.folders[who].path()).unwrap();
    let notes = comments.all().iter().flat_map(|it| it.notes.clone());
    notes.map(|it| it.text).collect()
}

/// Takes the comments out, which are compared by themselves.
fn files(mailbox: &Mailbox, who: usize) -> BTreeMap<String, String> {
    let mut files = mailbox.files(who);
    files.remove(".ream/comments.json");
    files
}

/// Both change all kinds of things, with one fault. Returns whether it came
/// to that.
fn work_with_a_fault(fault: Fault, at: usize) -> bool {
    let what = format!("{fault:?} at {at}");
    let mut mailbox = Mailbox::new(
        2,
        &[
            ("a.tex", b"one\ntwo\nthree\n"),
            ("gone.tex", b"gone"),
            ("moved.tex", b"moved\n"),
            ("x.png", b"\0x"),
        ],
    );
    for vault in &mailbox.vaults {
        vault.save().unwrap();
    }
    let store = Failing::new(&mailbox, fault, at);
    sync_or_stop(&mut mailbox, 0, &store);
    if store.has_failed() {
        // Those who come later do not know what was wrong.
        mailbox.sync_all();
    } else {
        sync_or_stop(&mut mailbox, 1, &store);
        sync_or_stop(&mut mailbox, 1, &store);
    }

    mailbox.write(0, "a.tex", "zero\none\ntwo\nthree\n");
    fs::remove_file(mailbox.path(0, "gone.tex")).unwrap();
    fs::rename(mailbox.path(0, "moved.tex"), mailbox.path(0, "new.tex")).unwrap();
    mailbox.write(0, "x.png", "\0new x");
    mailbox.write(0, "y.png", "\0y");
    mailbox.write(0, "b.tex", "b\n");
    comment_on(&mailbox, 0, "from Ada");
    sync_or_stop(&mut mailbox, 0, &store);
    mailbox.write(1, "a.tex", "one\ntwo\nthree\nfour\n");
    comment_on(&mailbox, 1, "from Bo");
    sync_or_stop(&mut mailbox, 1, &store);
    sync_or_stop(&mut mailbox, 0, &store);
    // More edits, without looking whether the others arrived.
    let text = fs::read_to_string(mailbox.path(0, "b.tex")).unwrap();
    mailbox.write(0, "b.tex", &format!("{text}c\n"));
    mailbox.write(0, "c.tex", "c\n");
    sync_or_stop(&mut mailbox, 0, &store);
    sync_or_stop(&mut mailbox, 1, &store);

    mailbox.sync_all();
    let expected = map(&[
        ("a.tex", "zero\none\ntwo\nthree\nfour\n"),
        ("b.tex", "b\nc\n"),
        ("c.tex", "c\n"),
        ("new.tex", "moved\n"),
        ("x.png", "\0new x"),
        ("y.png", "\0y"),
    ]);
    for who in 0..2 {
        assert_eq!(files(&mailbox, who), expected, "copy {who}, {what}");
        let both = ["from Ada", "from Bo"].map(String::from);
        assert_eq!(notes(&mailbox, who), both.into(), "copy {who}, {what}");
    }
    for who in 0..2 {
        assert!(!mailbox.sync(who).sent, "copy {who} is quiet, {what}");
    }
    store.has_failed()
}

#[test]
fn a_fault_at_any_step_loses_nothing() {
    for fault in FAULTS {
        let steps = (0..).take_while(|at| work_with_a_fault(fault, *at)).count();
        assert!(steps > 20, "{steps}");
    }
}

/// The first way in which changes were lost.
#[test]
fn a_change_that_did_not_go_out_is_tried_again() {
    for restarts in [false, true] {
        let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
        mailbox.sync_all();
        mailbox.write(0, "a.tex", "one\ntwo\n");
        mailbox.write(0, "x.png", "\0x");
        // Contents go first: whether they are there, themselves, the change.
        for at in 0..3 {
            let store = Failing::new(&mailbox, Fault::Refuses, at);
            assert!(mailbox.sync_with(0, &store).is_err());
            if restarts {
                mailbox.restart(0);
            }
        }
        mailbox.write(0, "b.tex", "b\n");
        assert!(mailbox.sync(0).sent);
        mailbox.sync(1);
        let files = mailbox.all_same();
        assert_eq!(files["a.tex"], "one\ntwo\n");
        assert_eq!(files["b.tex"], "b\n");
        assert_eq!(files["x.png"], "\0x");
    }
}

/// The second way in which changes were lost: the same number twice.
#[test]
fn an_old_copy_of_the_state_uses_no_name_twice() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    mailbox.sync_all();
    let state = mailbox.states.path().join("0");
    let backup = fs::read(&state).unwrap();
    mailbox.write(0, "a.tex", "one\ntwo\n");
    let first = mailbox.sync(0).sent_change.unwrap().0;
    mailbox.sync(1);
    // The state and the files come from the backup, and work goes on there.
    fs::write(&state, backup).unwrap();
    mailbox.write(0, "a.tex", "zero\none\n");
    mailbox.restart(0);
    let second = mailbox.sync(0).sent_change.unwrap().0;
    assert_ne!(first, second);
    // As many, so that only what is in them tells them apart.
    assert_eq!(first[..25], second[..25]);
    assert!(is_plain(&second));
    mailbox.sync_all();
    assert_eq!(mailbox.all_same()["a.tex"], "zero\none\ntwo\n");
}

#[test]
fn a_change_that_is_there_already_counts_as_sent() {
    let mut mailbox = Mailbox::new(1, &[("a.tex", b"one\n")]);
    // Its last step here adds the change.
    let store = Failing::new(&mailbox, Fault::StopsAfter, 0);
    sync_or_stop_after_saving(&mut mailbox, &store);
    let changes = || FolderStore::new(mailbox.store.path()).changes().unwrap();
    assert_eq!(changes().len(), 1);
    let store = Failing::new(&mailbox, Fault::Refuses, usize::MAX - 1);
    let state = mailbox.states.path().join("0");
    let mut again = Vault::open(&state).unwrap();
    assert!(again.sync(&store).unwrap().sent);
    assert!(!again.sync(&store).unwrap().sent);
    assert_eq!(changes().len(), 1);
}

fn sync_or_stop_after_saving(mailbox: &mut Mailbox, store: &dyn Store) {
    mailbox.vaults[0].save().unwrap();
    sync_or_stop(mailbox, 0, store);
}

/// A damaged file under our name must not keep the change from going out.
#[test]
fn a_damaged_change_is_sent_under_another_name() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    let store = Failing::new(&mailbox, Fault::StopsAfter, 0);
    sync_or_stop_after_saving(&mut mailbox, &store);
    let name = &store.folder.changes().unwrap()[0];
    store.folder.add_change(name, b"half").unwrap();
    let store = Failing::new(&mailbox, Fault::Refuses, usize::MAX - 1);
    assert!(mailbox.sync_with(0, &store).is_err());
    assert!(mailbox.sync_with(0, &store).unwrap().sent);
    mailbox.sync(1);
    assert_eq!(files(&mailbox, 1), map(&[("a.tex", "one\n")]));
}

/// Sync programs bring files in any order, and sometimes in parts.
#[test]
fn changes_that_come_too_early_wait_also_over_a_restart() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    mailbox.sync_all();
    mailbox.write(0, "a.tex", "one\ntwo\n");
    mailbox.write(0, "b.tex", "b\n");
    let early = mailbox.sync(0).sent_change.unwrap().0;
    mailbox.write(0, "a.tex", "one\ntwo\nthree\n");
    mailbox.write(0, "b.tex", "b\nc\n");
    let late = mailbox.sync(0).sent_change.unwrap().0;
    let place = |name: &str| mailbox.store.path().join("changes").join(name);
    let (early, late) = (place(&early), place(&late));
    let content = fs::read(&early).unwrap();
    fs::remove_file(&early).unwrap();
    mailbox.sync(1);
    mailbox.restart(1);
    mailbox.sync(1);
    mailbox.restart(1);
    assert_eq!(files(&mailbox, 1), map(&[("a.tex", "one\n")]));
    // First half of it, then the rest.
    fs::write(&early, &content[..40]).unwrap();
    mailbox.sync(1);
    fs::write(&early, &content).unwrap();
    for _ in 0..DAMAGED_PAUSE {
        mailbox.sync(1);
    }
    assert_eq!(mailbox.all_same()["a.tex"], "one\ntwo\nthree\n");
    assert_eq!(mailbox.all_same()["b.tex"], "b\nc\n");
    assert!(late.exists());
}

/// What the user writes while our copy is ahead of the disk is not taken for
/// taking away what others wrote.
#[test]
fn edits_between_two_tries_keep_what_others_wrote() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\ntwo\nthree\n"), ("gone.tex", b"g")]);
    mailbox.sync_all();
    mailbox.write(0, "a.tex", "one\ntwo\nthree\nfour\n");
    fs::remove_file(mailbox.path(0, "gone.tex")).unwrap();
    mailbox.sync(0);
    mailbox.write(0, "b.tex", "b\n");
    mailbox.sync(0);
    // The names of the changes, the first one, and then nothing more.
    let store = Failing::new(&mailbox, Fault::Refuses, 2);
    assert!(mailbox.sync_with(1, &store).is_err());
    mailbox.write(1, "a.tex", "one\n2\nthree\n");
    mailbox.sync_all();
    let expected = [("a.tex", "one\n2\nthree\nfour\n"), ("b.tex", "b\n")];
    assert_eq!(mailbox.all_same(), map(&expected));
}

/// A picture that was moved and changed, whose content is not here yet.
#[test]
fn a_moved_file_waits_for_its_content() {
    let mut mailbox = Mailbox::new(2, &[("x.png", b"\0x")]);
    mailbox.sync_all();
    fs::rename(mailbox.path(0, "x.png"), mailbox.path(0, "y.png")).unwrap();
    mailbox.sync(0);
    mailbox.write(0, "y.png", "\0new");
    mailbox.sync(0);
    let contents = mailbox.store.path().join("files");
    let away = mailbox.store.path().join("away");
    fs::rename(&contents, &away).unwrap();
    assert_eq!(mailbox.sync(1).missing, 1);
    assert_eq!(mailbox.sync(1).missing, 1);
    assert_eq!(files(&mailbox, 1), map(&[("y.png", "\0x")]));
    fs::remove_dir_all(&contents).ok();
    fs::rename(&away, &contents).unwrap();
    mailbox.sync_all();
    assert_eq!(mailbox.all_same(), map(&[("y.png", "\0new")]));
}

/// The one who joined misses what was sent once, and all that builds on it.
fn copies_that_differ() -> Mailbox {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    mailbox.sync_all();
    mailbox.write(0, "a.tex", "one\ntwo\n");
    mailbox.write(0, "x.png", "\0x");
    mailbox.write(0, "b.tex", "b\n");
    comment_on(&mailbox, 0, "lost");
    let lost = mailbox.sync(0).sent_change.unwrap().0;
    fs::remove_file(mailbox.store.path().join("changes").join(lost)).unwrap();
    fs::remove_dir_all(mailbox.store.path().join("files")).unwrap();
    mailbox.write(0, "a.tex", "one\ntwo\nthree\n");
    mailbox.write(0, "c.tex", "c\n");
    mailbox.sync(0);
    mailbox.write(1, "a.tex", "zero\none\n");
    mailbox.sync_all();
    assert_eq!(files(&mailbox, 1), map(&[("a.tex", "zero\none\n")]));
    mailbox
}

fn is_whole_again(mailbox: &Mailbox) {
    let expected = map(&[
        ("a.tex", "zero\none\ntwo\nthree\n"),
        ("b.tex", "b\n"),
        ("c.tex", "c\n"),
        ("x.png", "\0x"),
    ]);
    for who in 0..2 {
        assert_eq!(files(mailbox, who), expected, "copy {who}");
        assert_eq!(notes(mailbox, who), ["lost".to_string()].into());
    }
}

#[test]
fn copies_from_before_011_repair_themselves() {
    // Whoever has what the other misses needs the new version.
    for updated in [&[0][..], &[0, 1], &[1, 0]] {
        let mut mailbox = copies_that_differ();
        for who in updated {
            save_as_before_011(&mailbox.states.path().join(format!("{who}")));
            mailbox.restart(*who);
        }
        mailbox.sync_all();
        is_whole_again(&mailbox);
        // Only once.
        for who in 0..2 {
            mailbox.restart(who);
            assert!(!mailbox.sync(who).sent);
        }
    }
}

#[test]
fn a_change_that_was_skipped_is_read_after_the_update() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    mailbox.sync_all();
    mailbox.write(0, "a.tex", "one\ntwo\n");
    let name = mailbox.sync(0).sent_change.unwrap().0;
    // As if it had replaced another one of this name.
    mailbox.vaults[1].seen.insert(name);
    mailbox.sync(1);
    assert_eq!(mailbox.files(1)["a.tex"], "one\n");
    save_as_before_011(&mailbox.states.path().join("1"));
    mailbox.restart(1);
    mailbox.sync(1);
    assert_eq!(mailbox.all_same()["a.tex"], "one\ntwo\n");
}

#[test]
fn a_new_key_sends_everything_again() {
    let mut mailbox = copies_that_differ();
    let key = Key::new().unwrap();
    mailbox.vaults[0].rotate(key.clone()).unwrap();
    // The other one looks before the new invite comes, and starts again.
    mailbox.sync_all();
    mailbox.restart(1);
    mailbox.sync(1);
    assert_eq!(files(&mailbox, 1), map(&[("a.tex", "zero\none\n")]));
    mailbox.vaults[1].add_key(key).unwrap();
    mailbox.sync_all();
    is_whole_again(&mailbox);
}

/// Someone syncs after the key changed, and only then gets the new invite.
#[test]
fn changes_under_a_new_key_wait_for_it() {
    for restarts in [false, true] {
        let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n"), ("x.png", b"\0x")]);
        mailbox.sync_all();
        let key = Key::new().unwrap();
        mailbox.vaults[0].rotate(key.clone()).unwrap();
        mailbox.write(0, "a.tex", "one\ntwo\n");
        mailbox.write(0, "x.png", "\0new");
        let store = FolderStore::new(mailbox.store.path());
        // A damaged one, first of all, stops nobody.
        store.add_change("0-damaged", &[7; 100]).unwrap();
        mailbox.sync(0);
        mailbox.sync(1);
        assert_eq!(mailbox.files(1)["a.tex"], "one\n");
        if restarts {
            mailbox.restart(1);
        }
        mailbox.vaults[1].add_key(key).unwrap();
        mailbox.sync(1);
        assert_eq!(mailbox.all_same()["a.tex"], "one\ntwo\n");
        assert_eq!(mailbox.all_same()["x.png"], "\0new");
    }
}

/// Before 0.11, those were taken for read, and the key came too late.
#[test]
fn changes_that_were_skipped_for_a_key_come_after_the_update() {
    let mut mailbox = Mailbox::new(2, &[("a.tex", b"one\n")]);
    mailbox.sync_all();
    let key = Key::new().unwrap();
    mailbox.vaults[0].rotate(key.clone()).unwrap();
    mailbox.write(0, "a.tex", "one\ntwo\n");
    let skipped = mailbox.sync(0).sent_change.unwrap().0;
    mailbox.vaults[1].seen.insert(skipped);
    mailbox.vaults[1].add_key(key).unwrap();
    mailbox.sync(1);
    assert_eq!(mailbox.files(1)["a.tex"], "one\n");
    save_as_before_011(&mailbox.states.path().join("1"));
    mailbox.restart(1);
    mailbox.sync(1);
    assert_eq!(mailbox.all_same()["a.tex"], "one\ntwo\n");
}

/// Three people write lines, and every other sync goes wrong somewhere.
#[test]
fn every_line_arrives_once_whatever_goes_wrong() {
    for seed in 1..=60u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) as usize % below
        };
        let mut mailbox = Mailbox::new(3, &[("a.tex", b"first\n")]);
        for vault in &mailbox.vaults {
            vault.save().unwrap();
        }
        let mut lines = vec!["first".to_string()];
        for step in 0..25 {
            let who = random(3);
            if random(2) == 0 {
                let name = ["a.tex", "b.tex"][random(2)];
                let old = fs::read_to_string(mailbox.path(who, name)).unwrap_or_default();
                // No two begin the same, which would leave open what was added.
                let line = format!("{}.", char::from(b'A' + step));
                let new = format!("{line}\n");
                // Each writes in one place, as an edit is one piece.
                let new = match who {
                    0 => format!("{new}{old}"),
                    _ => format!("{old}{new}"),
                };
                mailbox.write(who, name, &new);
                lines.push(line);
            } else {
                let store = Failing::new(&mailbox, FAULTS[random(4)], random(12));
                sync_or_stop(&mut mailbox, who, &store);
            }
        }
        mailbox.sync_all();
        let mut found: Vec<_> = mailbox
            .all_same()
            .values()
            .flat_map(|it| it.lines().map(String::from).collect::<Vec<_>>())
            .collect();
        found.sort();
        lines.sort();
        assert_eq!(found, lines, "seed {seed}");
    }
}
