//! Comments on places in the files of a project. They are kept in a file in
//! the project, so that they can be read without a session.

use std::{
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::is_safe_path;

const MAX_QUOTE: usize = 1000;
const MAX_NOTE: usize = 4000;
const MAX_NAME: usize = 60;
const MAX_NOTES: usize = 500;
const MAX_COMMENTS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub author: String,
    /// Milliseconds since 1970.
    pub time: u64,
    pub text: String,
}

/// Later ones win if two people decide at the same moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Open,
    Resolved,
    /// Remembered, so that it does not come back from someone else's copy.
    Removed,
}

/// A comment and the answers to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: u64,
    /// Relative to the project, with `/` between the parts.
    pub file: String,
    /// Where the text was last seen, in bytes.
    pub start: usize,
    /// The start of the text that the comment is about.
    pub quote: String,
    /// The oldest first.
    pub notes: Vec<Note>,
    pub state: State,
    /// When the state changed, in milliseconds since 1970.
    pub changed: u64,
}

impl Comment {
    pub fn new(file: String, start: usize, text: &str, note: Note) -> Self {
        Self {
            id: note.id,
            file,
            start,
            quote: shorten(text, MAX_QUOTE),
            changed: note.time,
            notes: vec![note],
            state: State::Open,
        }
    }

    pub fn set_state(&mut self, state: State) {
        self.state = state;
        // Also right if the clock of whoever was last is ahead.
        self.changed = now().max(self.changed + 1);
        if state == State::Removed {
            self.quote.clear();
            self.notes.clear();
        }
    }

    /// Where its text is now: the closest place that still reads the same.
    pub fn find_in(&self, text: &str) -> Option<Range<usize>> {
        if self.quote.is_empty() {
            return None;
        }
        let places = text.match_indices(&self.quote).map(|it| it.0);
        let start = places.min_by_key(|it| it.abs_diff(self.start))?;
        Some(start..start + self.quote.len())
    }

    /// Follows its text. Returns whether anything is different.
    pub fn follow(&mut self, range: &Range<usize>, text: &str) -> bool {
        // Deleted text may come back.
        let Some(quote) = text.get(range.clone()).filter(|it| !it.is_empty()) else {
            return false;
        };
        let quote = shorten(quote, MAX_QUOTE);
        let is_new = self.start != range.start || self.quote != quote;
        (self.start, self.quote) = (range.start, quote);
        is_new
    }

    /// Others may send anything.
    fn tidied(mut self) -> Option<Self> {
        self.quote = shorten(&self.quote, MAX_QUOTE);
        self.notes.truncate(MAX_NOTES);
        for note in &mut self.notes {
            note.text = shorten(&note.text, MAX_NOTE);
            note.author = shorten(&note.author, MAX_NAME);
        }
        let is_whole = self.state == State::Removed || !self.notes.is_empty();
        (is_whole && is_safe_path(&self.file)).then_some(self)
    }
}

impl Note {
    pub fn new(author: &str, text: &str) -> Result<Self> {
        let mut id = [0; 8];
        getrandom::fill(&mut id).context("no random numbers")?;
        Ok(Self {
            id: u64::from_ne_bytes(id),
            author: shorten(author, MAX_NAME),
            time: now(),
            text: shorten(text.trim(), MAX_NOTE),
        })
    }
}

/// All comments of one project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comments(Vec<Comment>);

impl Comments {
    fn path(root: &Path) -> PathBuf {
        root.join(".rustex").join("comments.json")
    }

    pub fn load(root: &Path) -> Result<Self> {
        let path = Self::path(root);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| path.display().to_string()),
        };
        let all: Vec<Comment> =
            serde_json::from_slice(&text).with_context(|| path.display().to_string())?;
        let mut this = Self::default();
        this.merge(all);
        Ok(this)
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let path = Self::path(root);
        let folder = path.parent().expect("it is in a folder");
        fs::create_dir_all(folder)?;
        // In one step, so that a crash leaves the old or the new ones.
        let new = path.with_extension("json.new");
        fs::write(&new, serde_json::to_vec_pretty(&self.0)?)?;
        fs::rename(new, &path)?;
        Ok(())
    }

    pub fn all(&self) -> &[Comment] {
        &self.0
    }

    pub fn get(&self, id: u64) -> Option<&Comment> {
        self.0.iter().find(|it| it.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Comment> {
        self.0.iter_mut().find(|it| it.id == id)
    }

    /// Takes over what others know, in any order and any number of times.
    /// Returns the comments that changed.
    pub fn merge(&mut self, theirs: Vec<Comment>) -> Vec<Comment> {
        let mut changed = Vec::new();
        for theirs in theirs.into_iter().filter_map(Comment::tidied) {
            let Some(ours) = self.get_mut(theirs.id) else {
                if self.0.len() < MAX_COMMENTS {
                    self.0.push(theirs.clone());
                    changed.push(theirs);
                }
                continue;
            };
            let before = ours.clone();
            if (theirs.changed, theirs.state) > (ours.changed, ours.state) {
                (ours.changed, ours.state) = (theirs.changed, theirs.state);
            }
            if ours.state == State::Removed {
                ours.notes.clear();
                ours.quote.clear();
            } else {
                for note in theirs.notes {
                    let is_known = ours.notes.iter().any(|it| it.id == note.id);
                    if !is_known && ours.notes.len() < MAX_NOTES {
                        ours.notes.push(note);
                    }
                }
                ours.notes.sort_by_key(|it| (it.time, it.id));
            }
            if *ours != before {
                changed.push(ours.clone());
            }
        }
        changed
    }

    /// Leaves only what someone may add who can otherwise only view: notes in
    /// their own name.
    pub fn only_new_notes(&self, theirs: Vec<Comment>, author: &str) -> Vec<Comment> {
        let allowed = theirs.into_iter().filter_map(|mut theirs| {
            let ours = self.get(theirs.id);
            theirs.notes.retain(|note| {
                ours.is_none_or(|ours| ours.notes.iter().all(|it| it.id != note.id))
            });
            for note in &mut theirs.notes {
                note.author = author.to_string();
            }
            if theirs.notes.is_empty() {
                return None;
            }
            Some(match ours {
                Some(ours) => Comment {
                    notes: theirs.notes,
                    ..ours.clone()
                },
                None => Comment {
                    state: State::Open,
                    ..theirs
                },
            })
        });
        allowed.collect()
    }

    /// Follows a renamed file or folder. Returns whether there were comments.
    pub fn moved(&mut self, old: &str, new: &str) -> bool {
        let mut is_changed = false;
        for comment in &mut self.0 {
            let rest = comment.file.strip_prefix(old);
            let rest = rest.filter(|it| it.is_empty() || it.starts_with('/'));
            if let Some(rest) = rest {
                comment.file = format!("{new}{rest}");
                is_changed = true;
            }
        }
        is_changed
    }
}

/// Milliseconds since 1970.
pub fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |it| u64::try_from(it.as_millis()).unwrap_or(u64::MAX))
}

/// At most so many bytes, in whole characters.
fn shorten(text: &str, limit: usize) -> String {
    text[..text.floor_char_boundary(limit)].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(id: u64, text: &str) -> Comment {
        let note = Note {
            id,
            author: "Ada".into(),
            time: id,
            text: "why?".into(),
        };
        Comment::new("parts/a.tex".into(), 4, text, note)
    }

    fn reply(to: &Comment, id: u64) -> Comment {
        let mut note = to.notes[0].clone();
        (note.id, note.time, note.text) = (id, id, format!("answer {id}"));
        Comment {
            notes: vec![note],
            ..to.clone()
        }
    }

    #[test]
    fn copies_agree_in_any_order() {
        let first = comment(1, "text");
        let mut resolved = first.clone();
        resolved.set_state(State::Resolved);
        let news = [
            first.clone(),
            reply(&first, 3),
            reply(&first, 2),
            resolved,
            comment(9, "more"),
        ];
        let (mut ours, mut theirs) = (Comments::default(), Comments::default());
        for new in news.clone() {
            ours.merge(vec![new]);
        }
        theirs.merge(news.iter().rev().cloned().collect());
        for id in [1, 9] {
            assert_eq!(ours.get(id), theirs.get(id));
        }
        let notes: Vec<_> = ours.get(1).unwrap().notes.iter().map(|it| it.id).collect();
        assert_eq!(notes, [1, 2, 3]);
        assert_eq!(ours.get(1).unwrap().state, State::Resolved);
        // Nothing new, so nothing is passed on again.
        assert_eq!(ours.merge(theirs.all().to_vec()), []);

        // What was removed stays so.
        ours.get_mut(1).unwrap().set_state(State::Removed);
        ours.merge(theirs.all().to_vec());
        assert_eq!(ours.get(1).unwrap().state, State::Removed);
        assert!(ours.get(1).unwrap().notes.is_empty());
        theirs.merge(ours.all().to_vec());
        assert_eq!(theirs.get(1), ours.get(1));
    }

    #[test]
    fn places_are_found_again() {
        let mut it = comment(1, "é same");
        assert_eq!(it.find_in("é same, then é same"), Some(0..7));
        it.start = 14;
        assert_eq!(it.find_in("é same, then é same"), Some(14..21));
        assert_eq!(it.find_in("other"), None);
        assert!(it.follow(&(2..5), "a new text"));
        assert_eq!((it.start, it.quote.as_str()), (2, "new"));
        assert!(!it.follow(&(2..5), "a new text"));
        // Keeps what it was about when that is deleted.
        assert!(!it.follow(&(2..2), "a text"));
        assert_eq!(it.quote, "new");
    }

    #[test]
    fn viewers_only_add_notes_of_their_own() {
        let mut all = Comments::default();
        let first = comment(1, "text");
        all.merge(vec![first.clone()]);
        let mut theirs = reply(&first, 2);
        theirs.notes.push(first.notes[0].clone());
        theirs.notes[1].text = "changed".into();
        theirs.set_state(State::Resolved);
        let mut removed = first.clone();
        removed.set_state(State::Removed);
        let allowed = all.only_new_notes(vec![theirs, removed, comment(5, "x")], "Eve");
        all.merge(allowed);
        let first = all.get(1).unwrap();
        assert_eq!(first.state, State::Open);
        let notes: Vec<_> = first.notes.iter().map(|it| it.text.as_str()).collect();
        assert_eq!(notes, ["why?", "answer 2"]);
        assert_eq!(
            (
                first.notes[0].author.as_str(),
                first.notes[1].author.as_str()
            ),
            ("Ada", "Eve")
        );
        assert_eq!(all.get(5).unwrap().notes[0].author, "Eve");
    }

    #[test]
    fn they_are_kept_in_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        assert_eq!(Comments::load(root).unwrap(), Comments::default());
        let mut all = Comments::default();
        let mut outside = comment(2, "x");
        outside.file = "../secret".into();
        all.merge(vec![comment(1, "text"), outside]);
        assert_eq!(all.all().len(), 1);
        assert!(all.moved("parts", "chapters"));
        assert!(!all.moved("chap", "x"));
        assert_eq!(all.get(1).unwrap().file, "chapters/a.tex");
        all.save(root).unwrap();
        assert_eq!(Comments::load(root).unwrap(), all);
        // Damaged, for example by a merge in Git: never overwritten in silence.
        fs::write(Comments::path(root), "<<<<<<<").unwrap();
        assert!(Comments::load(root).is_err());
    }
}
