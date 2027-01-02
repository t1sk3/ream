use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result, anyhow};
use loro::{
    ExportMode, LoroDoc, LoroText, Subscription, TextDelta, UndoManager, VersionVector,
    cursor::{Cursor, PosType, Side},
    event::Diff,
};
use ream_project::TextEdit;

const CONTENT: &str = "content";

/// Changes that follow this fast are undone together, in milliseconds.
const MERGE_INTERVAL: i64 = 600;

/// A text document that merges concurrent edits from several peers.
///
/// It also owns undo. The editor's own history would undo whatever came last,
/// including a collaborator's typing; this one only reverts local edits.
pub struct SharedText {
    doc: LoroDoc,
    text: LoroText,
    undo: UndoManager,
    /// Whether the next change is a step of its own for undoing.
    starts_step: bool,
    /// All changes are one step now.
    is_grouping: bool,
    deltas: Arc<Mutex<Vec<Vec<TextDelta>>>>,
    _subscription: Subscription,
}

impl SharedText {
    /// Starts a new document. Only one peer may do this for a given document;
    /// the others must use [`Self::from_snapshot`], or the text is duplicated.
    pub fn new(text: &str) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.get_text(CONTENT).insert_utf8(0, text)?;
        doc.commit();
        Self::attach(doc)
    }

    /// Joins an existing document from another peer's [`Self::snapshot`].
    pub fn from_snapshot(snapshot: &[u8]) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.import(snapshot).context("reading the document")?;
        Self::attach(doc)
    }

    fn attach(doc: LoroDoc) -> Result<Self> {
        let text = doc.get_text(CONTENT);
        let mut undo = UndoManager::new(&doc);
        undo.set_merge_interval(MERGE_INTERVAL);
        undo.set_max_undo_steps(1000);
        let deltas = Arc::new(Mutex::new(Vec::new()));
        let sink = deltas.clone();
        let subscription = doc.subscribe_root(Arc::new(move |event| {
            for change in event.events {
                if let Diff::Text(delta) = change.diff {
                    sink.lock().expect("delta lock").push(delta);
                }
            }
        }));
        Ok(Self {
            doc,
            text,
            undo,
            starts_step: false,
            is_grouping: false,
            deltas,
            _subscription: subscription,
        })
    }

    pub fn text(&self) -> String {
        self.text.to_string()
    }

    /// Undoing the next change leaves the ones before it alone, however fast it
    /// follows them.
    pub fn start_undo_step(&mut self) {
        self.starts_step = true;
    }

    /// All changes from now on are undone together, until
    /// [`Self::end_undo_group`]. If others change the text in between, it
    /// becomes two steps.
    pub fn start_undo_group(&mut self) {
        if !self.is_grouping {
            self.is_grouping = self.undo.group_start().is_ok();
        }
    }

    pub fn end_undo_group(&mut self) {
        if std::mem::take(&mut self.is_grouping) {
            self.undo.group_end();
        }
    }

    /// Records edits the local user already made in the editor.
    pub fn apply_local(&mut self, edits: &[TextEdit]) -> Result<()> {
        for TextEdit { range, new_text } in edits {
            if range.start > range.end {
                return Err(anyhow!("reversed edit range {range:?}"));
            }
            if !range.is_empty() {
                self.text.delete_utf8(range.start, range.len())?;
            }
            if !new_text.is_empty() {
                self.text.insert_utf8(range.start, new_text)?;
            }
        }
        if self.starts_step {
            self.undo.set_merge_interval(0);
        }
        self.doc.commit();
        if std::mem::take(&mut self.starts_step) {
            self.undo.set_merge_interval(MERGE_INTERVAL);
        }
        self.deltas.lock().expect("delta lock").clear();
        Ok(())
    }

    /// Records that the text became `new` outside of an editor. Returns whether
    /// that is a change.
    pub fn replace(&mut self, new: &str) -> Result<bool> {
        let old = self.text();
        let edit = TextEdit::new(0..old.len(), new).trimmed(&old);
        if edit.is_empty() {
            return Ok(false);
        }
        self.apply_local(&[edit])?;
        Ok(true)
    }

    /// Like [`Self::replace`], when whoever made `new` may have had the older
    /// `version` before them, and not what came since. Returns the version
    /// that `new` is.
    pub fn replace_since(&mut self, version: &VersionVector, new: &str) -> Result<VersionVector> {
        let edit_from = |old: &str| TextEdit::new(0..old.len(), new).trimmed(old);
        let edit = edit_from(&self.text());
        if edit.is_empty() || *version == self.version() {
            self.replace(new)?;
            return Ok(self.version());
        }
        let frontiers = self.doc.vv_to_frontiers(version);
        let mut old = Self::attach(self.doc.fork_at(&frontiers)?)?;
        // They may have had the newest after all: then it is a smaller step
        // from there, which takes nothing away.
        let from_old = edit_from(&old.text());
        let is_from_newest = edit.range.is_empty()
            && edit.new_text.len() < from_old.range.len() + from_old.new_text.len();
        if is_from_newest {
            self.replace(new)?;
            return Ok(self.version());
        }
        old.replace(new)?;
        self.import(&old.updates_since(version)?)?;
        Ok(old.version())
    }

    /// Merges a peer's update and returns the edits the editor must mirror.
    pub fn import(&mut self, update: &[u8]) -> Result<Vec<TextEdit>> {
        let edits = self.capture(|this| {
            this.doc.import(update).context("merging an update")?;
            Ok(())
        });
        // That ended the group.
        if self.is_grouping {
            self.end_undo_group();
            self.start_undo_group();
        }
        edits
    }

    /// Whether there is a local change to undo. It may turn out to change
    /// nothing, if others took its text away.
    pub fn can_undo(&self) -> bool {
        self.undo.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.undo.can_redo()
    }

    /// Reverts the last local change and returns the edits to mirror.
    pub fn undo(&mut self) -> Result<Vec<TextEdit>> {
        self.end_undo_group();
        self.capture(|this| {
            this.undo.undo()?;
            Ok(())
        })
    }

    pub fn redo(&mut self) -> Result<Vec<TextEdit>> {
        self.end_undo_group();
        self.capture(|this| {
            this.undo.redo()?;
            Ok(())
        })
    }

    fn capture(&mut self, change: impl FnOnce(&mut Self) -> Result<()>) -> Result<Vec<TextEdit>> {
        let mut before = self.text();
        self.deltas.lock().expect("delta lock").clear();
        change(self)?;
        self.doc.commit();
        let deltas = std::mem::take(&mut *self.deltas.lock().expect("delta lock"));
        let mut edits = Vec::new();
        for delta in deltas {
            let batch = delta_to_edits(&before, &delta)?;
            ream_project::apply_edits(&mut before, &batch)?;
            edits.extend(batch);
        }
        Ok(edits)
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.doc.export(ExportMode::Snapshot)?)
    }

    /// A position that stays with the text around it when others edit.
    pub fn anchor(&self, offset: usize) -> Option<Vec<u8>> {
        let at = self
            .text
            .convert_pos(offset, PosType::Bytes, PosType::Unicode)?;
        Some(self.text.get_cursor(at, Side::Middle)?.encode())
    }

    /// Where an [`Self::anchor`] is now, in bytes. `None` if it comes from an
    /// edit that has not arrived yet.
    pub fn offset_of(&self, anchor: &[u8]) -> Option<usize> {
        let cursor = Cursor::decode(anchor).ok()?;
        let at = self.doc.get_cursor_pos(&cursor).ok()?.current.pos;
        self.text.convert_pos(at, PosType::Unicode, PosType::Bytes)
    }

    /// What the holder of `other` lacks, or `None` if that is nothing.
    pub fn news_for(&self, other: &VersionVector) -> Result<Option<Vec<u8>>> {
        if other.includes_vv(&self.version()) {
            return Ok(None);
        }
        self.updates_since(other).map(Some)
    }

    pub fn version(&self) -> VersionVector {
        self.doc.oplog_vv()
    }

    /// Everything the holder of `version` has not seen yet.
    pub fn updates_since(&self, version: &VersionVector) -> Result<Vec<u8>> {
        Ok(self.doc.export(ExportMode::updates(version))?)
    }
}

/// The version that someone has with this update. An update that comes before
/// those which it builds on waits in memory, and is in no snapshot.
pub(crate) fn end_of(update: &[u8]) -> Result<VersionVector> {
    Ok(LoroDoc::decode_import_blob_meta(update, false)?.partial_end_vv)
}

/// Combines two versions that were made from the same text.
pub fn merge_texts(base: &str, ours: &str, theirs: &str) -> Result<String> {
    let mut first = SharedText::new(base)?;
    let mut second = SharedText::from_snapshot(&first.snapshot()?)?;
    first.replace(ours)?;
    second.replace(theirs)?;
    first.import(&second.snapshot()?)?;
    Ok(first.text())
}

/// Loro counts characters; the editor and [`TextEdit`] count bytes.
fn delta_to_edits(before: &str, delta: &[TextDelta]) -> Result<Vec<TextEdit>> {
    let take = |rest: &str, chars: usize| -> Result<usize> {
        match rest.char_indices().nth(chars) {
            Some((bytes, _)) => Ok(bytes),
            None if rest.chars().count() == chars => Ok(rest.len()),
            None => Err(anyhow!("a change reaches past the end of the text")),
        }
    };
    let mut rest = before;
    let mut at = 0;
    let mut edits: Vec<TextEdit> = Vec::new();
    for step in delta {
        match step {
            TextDelta::Retain { retain, .. } => {
                let bytes = take(rest, *retain)?;
                rest = &rest[bytes..];
                at += bytes;
            }
            TextDelta::Delete { delete } => {
                let bytes = take(rest, *delete)?;
                rest = &rest[bytes..];
                edits.push(TextEdit::new(at..at + bytes, ""));
            }
            TextDelta::Insert { insert, .. } => {
                edits.push(TextEdit::new(at..at, insert.clone()));
                at += insert.len();
            }
        }
    }
    Ok(edits)
}
