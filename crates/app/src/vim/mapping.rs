//! Keys that stand for others, from the vimrc.

use std::{rc::Rc, time::Duration};

use ream_project::TextEdit;

use super::{
    Around, Key, Mode, Outcome, Registers, Run, Vim, keys,
    macros::{Limits, Origin, letter_of},
    rc::{Found, Map, Situation, Vimrc},
};

/// Without any key that does something. More only happens when they stand for
/// each other.
const MOST_IN_A_ROW: usize = 1000;
/// Keys that are remembered in insert mode.
const RECENT: usize = 50;

impl Vim {
    pub fn configure(&mut self, vimrc: &Rc<Vimrc>) {
        if !Rc::ptr_eq(&self.vimrc, vimrc) {
            self.vimrc = vimrc.clone();
            self.pending.clear();
        }
    }

    /// How long to wait for more keys, if the ones so far can stand for others.
    pub fn waits(&self) -> Option<Duration> {
        (!self.pending.is_empty()).then_some(self.vimrc.options.timeout)
    }

    fn situation(&self) -> Option<Situation> {
        if self.line.is_some() || matches!(self.mode, Mode::Insert | Mode::Replace) {
            return None;
        }
        match keys::parse(&self.typed, self.mode) {
            Err(keys::Stop::Command) if self.mode == Mode::Normal => Some(Situation::Normal),
            Err(keys::Stop::Command) => Some(Situation::Visual),
            Err(keys::Stop::Motion) => Some(Situation::Motion),
            _ => None,
        }
    }

    /// One key, which may stand for others if `again`. Returns whether it is
    /// for us.
    pub(super) fn take(&mut self, key: Key, again: bool, read_only: bool, run: &mut Run) -> bool {
        let situation = self
            .situation()
            .filter(|_| again && !self.vimrc.maps.is_empty());
        let Some(situation) = situation else {
            if self.pending.is_empty() {
                self.in_a_row = 0;
                return self.step(key, read_only, run);
            }
            self.play_keys([key].into(), false);
            self.give_up_waiting(run);
            return true;
        };
        self.pending.push(key);
        let vimrc = self.vimrc.clone();
        match vimrc.find(&self.pending, situation) {
            Found::Longer => {}
            Found::Map(map) => {
                self.pending.clear();
                self.expand(map, run);
            }
            Found::Nothing if self.pending.len() == 1 => {
                self.pending.clear();
                self.in_a_row = 0;
                return self.step(key, read_only, run);
            }
            Found::Nothing => self.give_up_waiting(run),
        }
        true
    }

    fn play_keys(&mut self, keys: Rc<[Key]>, again: bool) -> bool {
        self.queue.play(keys, 1, Origin::Vimrc { again })
    }

    /// The keys so far do what they can without more.
    fn give_up_waiting(&mut self, run: &mut Run) {
        let pending = std::mem::take(&mut self.pending);
        let vimrc = self.vimrc.clone();
        let situation = self.situation();
        let map = situation.and_then(|it| vimrc.find_start(&pending, it));
        let used = map.map_or(1, |it| it.from.len()).min(pending.len());
        self.play_keys(pending[used..].into(), true);
        match map {
            Some(map) => self.expand(map, run),
            None => {
                self.play_keys(pending[..used].into(), false);
            }
        }
    }

    fn expand(&mut self, map: &Map, run: &mut Run) {
        self.in_a_row += 1;
        let is_fine = if self.in_a_row > MOST_IN_A_ROW {
            false
        } else if map.again && map.to.starts_with(&map.from) {
            // As in Vim, so that keys can do what they always do, and more.
            let rest = map.to[map.from.len()..].into();
            self.play_keys(rest, true) && self.play_keys(map.from.clone(), false)
        } else {
            self.play_keys(map.to.clone(), map.again)
        };
        if !is_fine {
            self.queue.clear();
            self.message = tr!("A mapping in your vimrc stands for itself").into();
            run.has_failed = true;
        }
    }

    /// After the time of [`Self::waits`].
    pub fn time_is_up(&mut self, around: Around, registers: &mut Registers) -> Outcome {
        self.limits = Some(Limits::new(around.text.len()));
        let mut run = self.start(&around, registers);
        if !self.pending.is_empty() {
            self.give_up_waiting(&mut run);
        }
        self.work(around.read_only, run)
    }

    /// In insert mode, letters go into the text at once. When they turn out to
    /// stand for others, they are taken out again.
    pub(super) fn press_in_insert(
        &mut self,
        key: Key,
        around: &Around,
        registers: &mut Registers,
    ) -> Option<Outcome> {
        if self.vimrc.maps.is_empty() {
            return None;
        }
        let last = self.recent_at.replace(around.now);
        if last.is_none_or(|it| around.now.duration_since(it) > self.vimrc.options.timeout) {
            self.recent.clear();
        }
        self.recent.push(key);
        let extra = self.recent.len().saturating_sub(RECENT);
        self.recent.drain(..extra);

        let vimrc = self.vimrc.clone();
        let map = vimrc.find_end(&self.recent, Situation::Insert)?;
        let (_, before) = map.from.split_last()?;
        let before: Option<String> = before
            .iter()
            .map(|it| match it {
                Key::Char(it) => Some(*it),
                _ => None,
            })
            .collect();
        let before = before?;
        let [(range, _)] = &around.selections[..] else {
            return None;
        };
        // Completion or the mouse may have changed it.
        if !range.is_empty() || !around.text[..range.end].ends_with(&before) {
            return None;
        }
        self.recent.clear();
        self.queue.clear();
        self.limits = Some(Limits::new(around.text.len()));
        let mut run = self.start(around, registers);
        let start = run.caret - before.len();
        let edit = TextEdit::new(start..run.caret, "");
        if let Some(it) = &mut self.inserting {
            it.follow_own(&edit, &run.text);
        }
        run.replace(edit.range.clone(), "");
        run.caret = start;
        self.marks.follow(&edit);
        self.settle(&mut run);
        // A macro gets what the keys stand for.
        self.record_typed(&run.text);
        if let Some((_, keys)) = &mut self.recording {
            keys.extend(map.to.iter().filter_map(|it| letter_of(*it)));
        }
        self.in_a_row = 0;
        self.play_keys(map.to.clone(), map.again);
        if self.queue.is_empty() {
            self.hand_over();
        }
        // The rest comes after this, so that undoing does not bring back the
        // letters that were taken out.
        Some(Outcome {
            edits: run.edits,
            selections: self.shown.clone(),
            commands: Vec::new(),
            goes_on: true,
        })
    }
}
