use rustex_collab::SharedText;
use rustex_project::{TextEdit, apply_edits};

/// A peer with a stand-in editor that only sees the edits it is told about.
struct Peer {
    doc: SharedText,
    editor: String,
}

impl Peer {
    fn join(snapshot: &[u8]) -> Self {
        let doc = SharedText::from_snapshot(snapshot).unwrap();
        let editor = doc.text();
        Self { doc, editor }
    }

    fn edit(&mut self, edit: TextEdit) {
        apply_edits(&mut self.editor, std::slice::from_ref(&edit)).unwrap();
        self.doc.apply_local(&[edit]).unwrap();
        self.check();
    }

    fn pull(&mut self, from: &Peer) {
        let update = from.doc.updates_since(&self.doc.version()).unwrap();
        let edits = self.doc.import(&update).unwrap();
        self.mirror(&edits);
    }

    fn mirror(&mut self, edits: &[TextEdit]) {
        apply_edits(&mut self.editor, edits).unwrap();
        self.check();
    }

    fn check(&self) {
        assert_eq!(self.editor, self.doc.text());
    }
}

/// Small deterministic generator, so a failing seed can be replayed.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

fn boundary(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[test]
fn peers_converge_after_random_edits_and_lost_syncs() {
    for seed in 1..=60 {
        let mut random = Random(seed * 7919);
        let host = SharedText::new("\\section{Één}\n= Typst 𝕏 🎉\n").unwrap();
        let snapshot = host.snapshot().unwrap();
        let mut peers: Vec<Peer> = (0..3).map(|_| Peer::join(&snapshot)).collect();
        for _ in 0..120 {
            let who = random.below(3);
            match random.below(10) {
                0..=5 => {
                    let text = &peers[who].editor;
                    let start = boundary(text, random.below(text.len() + 1));
                    let end = boundary(text, (start + random.below(6)).min(text.len()));
                    let insert = ["a", "é", "🎉", "\n", "\\frac{1}{2}", ""][random.below(6)];
                    peers[who].edit(TextEdit::new(start..end.max(start), insert));
                }
                6 => {
                    let edits = peers[who].doc.undo().unwrap();
                    peers[who].mirror(&edits);
                }
                7 => {
                    let edits = peers[who].doc.redo().unwrap();
                    peers[who].mirror(&edits);
                }
                _ => pull(&mut peers, who, (who + 1 + random.below(2)) % 3),
            }
        }
        for _ in 0..2 {
            for (to, from) in [(0, 1), (0, 2), (1, 0), (2, 0)] {
                pull(&mut peers, to, from);
            }
        }
        assert_eq!(peers[0].editor, peers[1].editor, "seed {seed}");
        assert_eq!(peers[0].editor, peers[2].editor, "seed {seed}");
    }
}

fn pull(peers: &mut [Peer], to: usize, from: usize) {
    let update = peers[from]
        .doc
        .updates_since(&peers[to].doc.version())
        .unwrap();
    let edits = peers[to].doc.import(&update).unwrap();
    peers[to].mirror(&edits);
}

#[test]
fn undo_leaves_a_collaborators_text_alone() {
    let mut alice = Peer {
        doc: SharedText::new("base").unwrap(),
        editor: "base".into(),
    };
    let mut bob = Peer::join(&alice.doc.snapshot().unwrap());
    alice.edit(TextEdit::new(0..0, "alice "));
    bob.edit(TextEdit::new(4..4, " bob"));
    alice.pull(&bob);
    assert_eq!(alice.editor, "alice base bob");

    let edits = alice.doc.undo().unwrap();
    alice.mirror(&edits);
    assert_eq!(alice.editor, "base bob");
    let edits = alice.doc.redo().unwrap();
    alice.mirror(&edits);
    assert_eq!(alice.editor, "alice base bob");
}

#[test]
fn damaged_updates_are_rejected() {
    let mut doc = SharedText::new("safe").unwrap();
    assert!(doc.import(b"not an update").is_err());
    assert_eq!(doc.text(), "safe");
}

#[test]
fn anchors_stay_with_their_text() {
    let mut ours = SharedText::new("é one two").unwrap();
    let mut theirs = SharedText::from_snapshot(&ours.snapshot().unwrap()).unwrap();
    let anchor = ours.anchor(7).unwrap();
    let before = theirs.version();
    theirs
        .apply_local(&[TextEdit::new(0..0, "ü before ")])
        .unwrap();
    ours.import(&theirs.news_for(&before).unwrap().unwrap())
        .unwrap();
    assert_eq!(theirs.offset_of(&anchor), Some(7 + "ü before ".len()));
    assert_eq!(ours.offset_of(&anchor), theirs.offset_of(&anchor));
    assert_eq!(ours.news_for(&theirs.version()).unwrap(), None);
    let end = ours.anchor(ours.text().len()).unwrap();
    assert_eq!(ours.offset_of(&end), Some(ours.text().len()));
    assert_eq!(ours.offset_of(b"nonsense"), None);
    assert_eq!(SharedText::new("").unwrap().anchor(0).map(|_| ()), Some(()));
}

#[test]
fn two_versions_of_a_text_become_one() {
    let merged = rustex_collab::merge_texts("one two", "zero one two", "one two three");
    assert_eq!(merged.unwrap(), "zero one two three");
}
