//! Vim's way of editing. Nothing here knows the editor: keys, the text and the
//! selection go in, edits and a new selection come out.

use std::{collections::BTreeMap, ops::Range, rc::Rc, time::Instant};

use ream_project::TextEdit;
use regex::{Captures, Regex};

use crate::text_commands::{Selection, line_at};

mod block;
mod insert;
mod keys;
mod macros;
mod mapping;
mod marks;
mod patterns;
mod places;
mod rc;

pub use places::on_a_letter;
pub use rc::{Mistake, Vimrc};

use block::rows_from;
use insert::{Inserting, Replacing};
use keys::{Action, Operator, Place, Target, What, parse};
use macros::{Limits, MOST_TEXT, Origin, Queue, letter_of};
use marks::{BEFORE_JUMP, LAST_CHANGE, Marks, SELECTION};
use patterns::{Deadline, TooLong};
use places::{Motion, after, before, char_at, first_letter, indent_of, object, search};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Escape,
    Enter,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
    VisualBlock,
    Replace,
}

impl Mode {
    fn is_visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine | Self::VisualBlock)
    }
}

/// What only the editor or the window can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    /// So many lines down on the screen, or up.
    Rows(isize),
    Center,
    Save,
    Close,
    SaveAndClose,
}

/// What kind of text a register holds, which says how it is pasted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Letters,
    /// Whole lines, which go between lines.
    Lines,
    /// A part of each line, which goes next to each other.
    Block,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Register {
    pub text: String,
    pub shape: Shape,
}

/// What was deleted or copied. `"` is the usual one, `+` the clipboard.
pub type Registers = BTreeMap<char, Register>;

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Each in terms of the text after the ones before.
    pub edits: Vec<TextEdit>,
    /// In the text after all edits. The first one has the caret.
    pub selections: Vec<Selection>,
    pub commands: Vec<Command>,
    /// The edits belong to what was typed before.
    pub goes_on: bool,
}

/// What the keys work on.
pub struct Around<'a> {
    pub text: &'a str,
    /// The first one has the caret.
    pub selections: Vec<Selection>,
    /// Lines on the screen.
    pub page: usize,
    pub read_only: bool,
    pub now: Instant,
}

#[derive(Default)]
pub struct Vim {
    vimrc: Rc<Vimrc>,
    /// Keys that can stand for others once more follow.
    pending: Vec<Key>,
    /// How many times in a row keys stood for others.
    in_a_row: usize,
    /// The last keys in insert mode, and when they came.
    recent: Vec<Key>,
    recent_at: Option<Instant>,
    is_in_macro: bool,
    mode: Mode,
    /// Keys of a command that is not complete.
    typed: Vec<char>,
    /// After `:`, `/` or `?`, with that sign.
    line: Option<String>,
    /// Where the selection starts and where the caret is, both on a letter.
    visual: (usize, usize),
    /// The selection we left behind. Another one comes from the mouse.
    shown: Vec<Selection>,
    /// The column that going up and down tries to keep.
    goal: Option<usize>,
    find: Option<Motion>,
    search: Option<(Regex, bool)>,
    /// The last change, and what was typed in it.
    last: Option<(Action, String)>,
    inserting: Option<Inserting>,
    replacing: Replacing,
    marks: Marks,
    /// The register that a macro goes to, and its keys so far.
    recording: Option<(char, String)>,
    last_macro: Option<char>,
    queue: Queue,
    limits: Option<Limits>,
    message: String,
}

/// A command at work.
struct Run<'a> {
    text: String,
    edits: Vec<TextEdit>,
    caret: usize,
    commands: Vec<Command>,
    registers: &'a mut Registers,
    page: usize,
    /// The command could not do its work, which also ends a macro.
    has_failed: bool,
}

impl Shape {
    fn of(is_lines: bool) -> Self {
        if is_lines { Self::Lines } else { Self::Letters }
    }
}

impl Run<'_> {
    fn replace(&mut self, range: Range<usize>, new: &str) {
        // Without what stays the same, marks and the carets of others are
        // where they were.
        let edit = TextEdit::new(range.clone(), new).trimmed(&self.text[range]);
        if !edit.is_empty() {
            self.text.replace_range(edit.range.clone(), &edit.new_text);
            self.edits.push(edit);
        }
    }

    /// The same text many times, unless that would be too much.
    fn repeated(&mut self, text: &str, times: usize) -> Option<String> {
        if text.len().saturating_mul(times) > MOST_TEXT {
            self.has_failed = true;
            return None;
        }
        Some(text.repeat(times))
    }

    fn keep(&mut self, register: char, text: String, shape: Shape) {
        // This one is for throwing away.
        if register != '_' {
            let kept = self.store(register, text, shape);
            self.registers.insert('"', kept);
        }
    }

    /// Without the usual register.
    fn store(&mut self, register: char, text: String, shape: Shape) -> Register {
        let mut kept = Register { text, shape };
        // A capital adds to what is there.
        let name = register.to_ascii_lowercase();
        if register != name
            && let Some(old) = self.registers.get(&name).filter(|it| !it.text.is_empty())
        {
            let needs_break = shape != Shape::Letters || old.shape != Shape::Letters;
            let line_break = if needs_break && !old.text.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            kept.text = format!("{}{line_break}{}", old.text, kept.text);
            if old.shape == Shape::Lines && !kept.text.ends_with('\n') {
                kept.text.push('\n');
            }
            if old.shape != Shape::Letters {
                kept.shape = old.shape;
            }
        }
        self.registers.insert(name, kept.clone());
        kept
    }

    /// Whole lines, with the line break that belongs to them.
    fn delete_lines(&mut self, mut range: Range<usize>) {
        if range.end < self.text.len() {
            range.end += 1;
        } else if range.start > 0 {
            range.start -= 1;
        }
        self.replace(range.clone(), "");
        let line = line_at(&self.text, range.start.min(self.text.len()));
        self.caret = first_letter(&self.text, line.start);
    }
}

impl Vim {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Whether the next key may need the clipboard.
    pub fn uses_clipboard(&self) -> bool {
        let mut pairs = self.typed.windows(2);
        // A macro can do anything.
        self.typed.contains(&'@')
            || self.vimrc.uses_registers()
            || pairs.any(|it| it[0] == '"' && matches!(it[1], '+' | '*'))
    }

    /// Whether what happens now is undone as a whole, however long it takes.
    pub fn is_in_one_step(&self) -> bool {
        let has_rows = self
            .inserting
            .as_ref()
            .is_some_and(|it| !it.rows.is_empty());
        self.mode == Mode::Replace || has_rows || self.is_busy()
    }

    /// Whether there are keys left, which wait for the commands of the last
    /// [`Outcome`]. Then [`Self::resume`] goes on.
    pub fn is_busy(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The letter the caret is on, to draw a block there.
    pub fn block(&self, text: &str, selections: &[Selection]) -> Option<Range<usize>> {
        let selection = selections.first()?;
        let at = match self.mode {
            Mode::Insert => return None,
            Mode::Replace => selection.0.end.min(text.len()),
            _ if self.mode.is_visual() && *selections == self.shown => self.visual.1,
            _ if selection.0.is_empty() || selection.1 => selection.0.start,
            _ => before(text, selection.0.end).unwrap_or(0),
        };
        let at = if self.mode == Mode::Replace {
            at
        } else {
            on_a_letter(text, at)
        };
        let is_letter = char_at(text, at).is_some_and(|it| it != '\n');
        Some(at..if is_letter { after(text, at) } else { at })
    }

    /// For the bar below the text.
    pub fn status(&self) -> String {
        if let Some(line) = &self.line {
            return line.clone();
        }
        let mode = match self.mode {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
            Mode::Visual => "VISUAL",
            Mode::VisualLine => "VISUAL LINE",
            Mode::VisualBlock => "VISUAL BLOCK",
            Mode::Replace => "REPLACE",
        };
        let recording = self.recording.as_ref();
        let recording = recording.map_or(String::new(), |it| format!("@{} ", it.0));
        let pending = self.pending.iter().filter_map(|it| letter_of(*it));
        let typed = self.typed.iter().copied().chain(pending);
        let typed: String = typed.filter(|it| !it.is_control()).collect();
        let more = if typed.is_empty() {
            &self.message
        } else {
            &typed
        };
        format!("{mode} {recording}{more}").trim_end().to_string()
    }

    /// `None` if the key is not for us.
    pub fn press(
        &mut self,
        key: Key,
        around: Around,
        registers: &mut Registers,
    ) -> Option<Outcome> {
        let is_escape = matches!(key, Key::Escape | Key::Ctrl('['));
        if self.mode == Mode::Insert {
            let mapped = self.press_in_insert(key, &around, registers);
            if mapped.is_some() {
                return mapped;
            }
            if !is_escape {
                self.note_move(key, around.text);
                return None;
            }
        }
        self.recent.clear();
        self.queue.clear();
        self.limits = Some(Limits::new(around.text.len()));
        let was_recording = self.recording.is_some();
        let mut run = self.start(&around, registers);
        self.is_in_macro = false;
        self.in_a_row = 0;
        if !self.take(key, true, around.read_only, &mut run) {
            return None;
        }
        // Not the key that starts or ends it.
        if was_recording && let Some((_, keys)) = &mut self.recording {
            keys.extend(letter_of(key));
        }
        Some(self.work(around.read_only, run))
    }

    /// Goes on with a macro, after its command was carried out.
    pub fn resume(&mut self, around: Around, registers: &mut Registers) -> Outcome {
        let run = self.start(&around, registers);
        self.work(around.read_only, run)
    }

    /// What Escape and `i` do, without moving the caret, and whatever the
    /// vimrc makes of these keys. A macro gets them too, because it also gets
    /// what is typed next.
    pub fn start_typing(&mut self, around: Around, registers: &mut Registers) -> Outcome {
        self.recent.clear();
        self.pending.clear();
        self.queue.clear();
        let mut run = self.start(&around, registers);
        let caret = run.caret;
        for key in [Key::Escape, Key::Char('i')] {
            self.step(key, around.read_only, &mut run);
            run.caret = caret;
            if let Some((_, keys)) = &mut self.recording {
                keys.extend(letter_of(key));
            }
        }
        self.work(around.read_only, run)
    }

    fn start<'r>(&mut self, around: &Around, registers: &'r mut Registers) -> Run<'r> {
        self.sync(around.text, &around.selections);
        let (range, is_reversed) = around.selections.first().cloned().unwrap_or_default();
        let caret = if self.mode.is_visual() {
            self.visual.1
        } else if is_reversed {
            range.start
        } else {
            range.end
        };
        Run {
            text: around.text.to_string(),
            edits: Vec::new(),
            caret,
            commands: Vec::new(),
            registers,
            page: around.page.max(2),
            has_failed: false,
        }
    }

    /// Plays the keys that are left, as far as that goes without the editor.
    fn work(&mut self, read_only: bool, mut run: Run) -> Outcome {
        let mut is_playing = false;
        while run.commands.is_empty() && !run.has_failed {
            let Some((key, origin)) = self.queue.next() else {
                break;
            };
            is_playing = true;
            let limits = self.limits.as_mut();
            if !limits.is_some_and(|it| it.allow(run.text.len())) {
                self.message = tr!("The macro was stopped: it goes on for too long").into();
                run.has_failed = true;
                break;
            }
            self.is_in_macro = origin == Origin::Macro || self.queue.has_macro();
            let again = origin != Origin::Vimrc { again: false };
            self.take(key, again, read_only, &mut run);
        }
        if run.has_failed && is_playing {
            self.queue.clear();
            self.pending.clear();
            // It may have stopped in the middle of a command.
            self.typed.clear();
            self.line = None;
        }
        if self.queue.is_empty() {
            self.hand_over();
        }
        // Keys that only wait did not look at where the caret is.
        self.settle(&mut run);
        Outcome {
            edits: run.edits,
            selections: self.shown.clone(),
            commands: run.commands,
            goes_on: false,
        }
    }

    /// One key, of the user or of a macro. Returns whether it is for us.
    fn step(&mut self, key: Key, read_only: bool, run: &mut Run) -> bool {
        let is_escape = matches!(key, Key::Escape | Key::Ctrl('['));
        if self.mode.is_visual() {
            let (anchor, caret) = self.visual;
            self.marks.set(SELECTION[0], anchor.min(caret));
            self.marks.set(SELECTION[1], anchor.max(caret));
        }
        let before = run.edits.len();
        let untouched = read_only.then(|| (run.text.clone(), run.caret));
        if self.mode == Mode::Insert {
            if is_escape {
                self.leave_insert(run);
            } else {
                self.type_key(key, run);
            }
        } else if self.line.is_some() {
            self.type_line(key, run);
        } else if self.mode == Mode::Replace {
            if !self.type_over(key, run) {
                return false;
            }
        } else if is_escape {
            self.typed.clear();
            self.message.clear();
            self.mode = Mode::Normal;
        } else {
            let key = match key {
                Key::Char(it) => it,
                Key::Ctrl(it @ ('d' | 'u' | 'f' | 'b' | 'r' | 'v')) => control(it),
                Key::Ctrl(_) | Key::Escape => return false,
                Key::Enter => '\r',
                Key::Backspace | Key::Left => 'h',
                Key::Right => 'l',
                Key::Up => 'k',
                Key::Down => 'j',
                Key::Delete => 'x',
                Key::Home => '0',
                Key::End => '$',
            };
            self.message.clear();
            self.command_key(key, run);
        }
        if let Some((text, caret)) = untouched
            && (run.edits.len() > before || self.is_typing())
        {
            self.mode = Mode::Normal;
            self.inserting = None;
            self.message = tr!("You can only view this file").into();
            run.edits.truncate(before);
            (run.text, run.caret) = (text, caret);
            run.has_failed = true;
        }
        for edit in &run.edits[before..] {
            self.marks.follow(edit);
            self.marks.set(LAST_CHANGE, edit.range.start);
        }
        self.settle(run);
        true
    }

    fn is_typing(&self) -> bool {
        matches!(self.mode, Mode::Insert | Mode::Replace)
    }

    fn command_key(&mut self, key: char, run: &mut Run) {
        if key == 'q' && self.typed.is_empty() && self.recording.is_some() {
            if !self.is_in_macro
                && let Some((register, keys)) = self.recording.take()
            {
                let name = register.to_ascii_lowercase();
                run.store(register, keys, Shape::Letters);
                self.last_macro = Some(name);
            }
            return;
        }
        self.typed.push(key);
        match parse(&self.typed, self.mode) {
            Ok(action) => {
                self.typed.clear();
                self.run(action, run);
            }
            Err(keys::Stop::More | keys::Stop::Command | keys::Stop::Motion) => {}
            Err(keys::Stop::Bad) => {
                self.typed.clear();
                run.has_failed = true;
            }
        }
    }

    /// Puts the caret where the mode allows it.
    fn settle(&mut self, run: &mut Run) {
        let text = &run.text;
        let caret = run.caret.min(text.len());
        self.shown = match self.mode {
            Mode::Insert | Mode::Replace => vec![(caret..caret, false)],
            Mode::Normal => {
                let caret = on_a_letter(text, caret);
                run.caret = caret;
                vec![(caret..caret, false)]
            }
            _ => {
                run.caret = on_a_letter(text, caret);
                self.visual.1 = run.caret;
                self.visual.0 = on_a_letter(text, self.visual.0);
                if self.mode == Mode::VisualBlock {
                    self.block_selections(text)
                } else {
                    let is_reversed = self.visual.1 < self.visual.0;
                    vec![(self.selected(text), is_reversed)]
                }
            }
        };
    }

    /// The mouse, a search or another person may have moved things.
    fn sync(&mut self, text: &str, selections: &[Selection]) {
        if *selections == self.shown {
            let end = text.len();
            self.visual = (self.visual.0.min(end), self.visual.1.min(end));
            return;
        }
        self.goal = None;
        if self.mode == Mode::Insert {
            return;
        }
        if self.mode == Mode::Replace {
            // Backspace only brings back what was typed here.
            self.replacing.letters.clear();
            return;
        }
        let Some((range, is_reversed)) = selections.first() else {
            return;
        };
        if range.is_empty() {
            self.mode = Mode::Normal;
            return;
        }
        if matches!(self.mode, Mode::Normal | Mode::VisualBlock) {
            self.mode = Mode::Visual;
        }
        let last = before(text, range.end).unwrap_or(0);
        self.visual = if *is_reversed {
            (last, range.start)
        } else {
            (range.start, last)
        };
    }

    fn selected(&self, text: &str) -> Range<usize> {
        let (anchor, caret) = self.visual;
        let (start, end) = (anchor.min(caret), anchor.max(caret));
        if self.mode == Mode::VisualLine {
            line_at(text, start).start..line_at(text, end).end
        } else {
            start..after(text, end)
        }
    }

    fn run(&mut self, action: Action, run: &mut Run) {
        let was_block = self.mode == Mode::VisualBlock;
        self.carry_out(action, run);
        // The end of a block is not a column to keep.
        if was_block && self.mode != Mode::VisualBlock {
            self.goal = None;
        }
    }

    fn carry_out(&mut self, action: Action, run: &mut Run) {
        let is_visual = self.mode.is_visual();
        let is_remembered = matches!(
            action.what,
            What::Operate(..) | What::InsertAtBlock { .. } | What::ToLineEnds(_)
        );
        if !is_visual && action.what.is_change() || is_remembered {
            self.remember(&action, run);
        }
        let Action {
            register,
            count,
            what,
        } = action;
        let times = count.unwrap_or(1);
        let keeps_goal = matches!(
            what,
            What::Move(Motion::Up | Motion::Down | Motion::LineEnd | Motion::Scroll { .. })
        ) || self.mode == Mode::VisualBlock && !matches!(what, What::Move(_));
        if !keeps_goal {
            self.goal = None;
        }
        match what {
            What::Move(motion) => match self.go(motion, count, run) {
                Some(to) => {
                    if motion.is_jump() {
                        self.marks.set(BEFORE_JUMP, run.caret);
                    }
                    run.caret = to;
                }
                None => run.has_failed = true,
            },
            What::Rows(down) => {
                let times = times as isize;
                run.commands
                    .push(Command::Rows(if down { times } else { -times }));
            }
            What::Center => run.commands.push(Command::Center),
            What::Operate(operator, Target::Block(size)) => {
                let rows = rows_from(&run.text, run.caret, size);
                self.operate_on_block(operator, &rows, register, run);
            }
            What::Operate(operator, Target::Selection) if self.mode == Mode::VisualBlock => {
                let rows = self.block_rows(&run.text);
                self.mode = Mode::Normal;
                self.operate_on_block(operator, &rows, register, run);
            }
            What::ToLineEnds(operator) => {
                self.goal = Some(usize::MAX);
                let rows = self.block_rows(&run.text);
                self.mode = Mode::Normal;
                self.operate_on_block(operator, &rows, register, run);
            }
            What::Operate(operator, target) => {
                let covered = self.covered(operator, &target, count, run);
                if is_visual {
                    self.mode = Mode::Normal;
                }
                match covered {
                    Some((range, shape)) => self.operate(operator, range, shape, register, run),
                    None => run.has_failed = true,
                }
            }
            What::Object(kind, around) => {
                let Some((range, is_lines)) = object(&run.text, run.caret, kind, around) else {
                    run.has_failed = true;
                    return;
                };
                if is_lines {
                    self.mode = Mode::VisualLine;
                }
                self.visual.0 = range.start;
                run.caret = before(&run.text, range.end.max(range.start + 1))
                    .unwrap_or(0)
                    .max(range.start);
            }
            What::Insert(place) => self.insert(place, times, run),
            What::InsertAtBlock { behind, size } => {
                let rows = match size {
                    Some(size) => rows_from(&run.text, run.caret, size),
                    None => self.block_rows(&run.text),
                };
                self.mode = Mode::Normal;
                self.insert_at_block(&rows, behind, run);
            }
            What::Overwrite => self.start_replace(times),
            What::Put { before } => self.put(before, times, register, run),
            What::Replace(new) => self.replace(new, times, run),
            What::FlipCase => {
                let line = line_at(&run.text, run.caret);
                let start = run.caret;
                let end = (0..times).fold(start, |it, _| after(&run.text, it).min(line.end));
                let new = flip(&run.text[start..end]);
                run.caret = start + new.len();
                run.replace(start..end, &new);
            }
            What::Join => {
                let mut breaks = times.max(2) - 1;
                if is_visual {
                    let lines = run.text[self.selected(&run.text)].matches('\n').count();
                    breaks = lines.max(1);
                    run.caret = self.visual.0.min(self.visual.1);
                    self.mode = Mode::Normal;
                }
                for _ in 0..breaks {
                    join(run);
                }
            }
            What::Undo => run
                .commands
                .extend(std::iter::repeat_n(Command::Undo, times)),
            What::Redo => run
                .commands
                .extend(std::iter::repeat_n(Command::Redo, times)),
            What::Repeat => self.repeat(count, run),
            What::Visual(mode) if self.mode == mode => self.mode = Mode::Normal,
            What::Visual(mode) => {
                if !is_visual {
                    self.visual = (on_a_letter(&run.text, run.caret), run.caret);
                }
                self.mode = mode;
            }
            What::Swap => {
                run.caret = self.visual.0;
                self.visual.0 = self.visual.1;
            }
            What::SwapColumns => self.swap_columns(run),
            What::Mark(name) => self.marks.set(name, run.caret),
            What::Record(register) => {
                // A macro does not make another one.
                if !self.is_in_macro {
                    self.recording = Some((register, String::new()));
                } else {
                    run.has_failed = true;
                }
            }
            What::Play(register) => self.play(register, times, run),
            What::Prompt(sign) => {
                let range = if is_visual && sign == ':' {
                    "'<,'>"
                } else {
                    ""
                };
                self.line = Some(format!("{sign}{range}"));
            }
        }
    }

    fn play(&mut self, register: Option<char>, times: usize, run: &mut Run) {
        let register = register.map(|it| it.to_ascii_lowercase());
        let kept = register.or(self.last_macro);
        let kept = kept.and_then(|it| Some((it, run.registers.get(&it)?)));
        let Some((name, kept)) = kept.filter(|it| !it.1.text.is_empty()) else {
            self.message = tr!("There is no macro in this register").into();
            run.has_failed = true;
            return;
        };
        self.last_macro = Some(name);
        if !self
            .queue
            .play(macros::keys_of(&kept.text), times, Origin::Macro)
        {
            self.message = tr!("The macro was stopped: it goes on for too long").into();
            run.has_failed = true;
        }
    }

    /// For `.`
    fn remember(&mut self, action: &Action, run: &Run) {
        let mut action = action.clone();
        let is_block = self.mode == Mode::VisualBlock;
        match &mut action.what {
            What::Operate(Operator::Copy, _) => return,
            // Later there is no selection, but as much text.
            What::Operate(_, target @ Target::Selection) => {
                let selected = &run.text[self.selected(&run.text)];
                *target = if is_block {
                    Target::Block(self.block_size(&run.text))
                } else if self.mode == Mode::VisualLine {
                    action.count = Some(selected.matches('\n').count() + 1);
                    Target::Lines
                } else {
                    action.count = Some(selected.chars().count());
                    Target::Letters
                };
            }
            What::InsertAtBlock { size, .. } if is_block => {
                *size = Some(self.block_size(&run.text));
            }
            What::ToLineEnds(operator) => {
                let mut size = self.block_size(&run.text);
                size.columns = None;
                action.what = What::Operate(*operator, Target::Block(size));
            }
            _ => {}
        }
        self.last = Some((action, String::new()));
    }

    fn repeat(&mut self, count: Option<usize>, run: &mut Run) {
        let Some((mut action, typed)) = self.last.clone() else {
            return;
        };
        action.count = count.or(action.count);
        let times = match action.what {
            What::Insert(_) | What::Overwrite => action.count.take().unwrap_or(1),
            _ => 1,
        };
        self.run(action.clone(), run);
        if matches!(self.mode, Mode::Insert | Mode::Replace) {
            let Some(new) = run.repeated(&typed, times) else {
                self.mode = Mode::Normal;
                self.inserting = None;
                return;
            };
            if self.mode == Mode::Replace {
                self.write_all_over(&new, run);
                self.type_over(Key::Escape, run);
            } else {
                let edit = TextEdit::new(run.caret..run.caret, new);
                if let Some(it) = &mut self.inserting {
                    it.follow_own(&edit, &run.text);
                }
                run.replace(edit.range, &edit.new_text);
                run.caret += edit.new_text.len();
                self.leave_insert(run);
            }
        }
        if count.is_some() {
            action.count = count;
        } else if times > 1 {
            action.count = Some(times);
        }
        self.last = Some((action, typed));
    }

    fn line_beside(&mut self, run: &Run, down: bool) -> Option<usize> {
        let motion = if down { Motion::Down } else { Motion::Up };
        self.go(motion, None, run)
    }

    fn go(&mut self, motion: Motion, count: Option<usize>, run: &Run) -> Option<usize> {
        let (text, caret) = (&run.text, run.caret);
        let times = count.unwrap_or(1);
        match motion {
            Motion::Up | Motion::Down | Motion::Scroll { .. } => {
                let (lines, down) = match motion {
                    Motion::Scroll { half, down } => {
                        let lines = if half { run.page / 2 } else { run.page - 1 };
                        (lines * times, down)
                    }
                    _ => (times, motion == Motion::Down),
                };
                let line = line_at(text, caret);
                let goal = self.goal;
                let column = goal.unwrap_or_else(|| text[line.start..caret].chars().count());
                self.goal = Some(column);
                let to = places::lines_away(text, line.start, lines, down)?;
                let line = line_at(text, to);
                let letters = text[line.clone()].char_indices().map(|it| it.0);
                let letters = letters.take(column.saturating_add(1));
                Some(line.start + letters.last().unwrap_or(0))
            }
            Motion::Find { .. } => {
                self.find = Some(motion);
                places::go(motion, count, text, caret)
            }
            Motion::FindAgain { reverse } => {
                let Some(Motion::Find { what, till, back }) = self.find else {
                    return None;
                };
                let back = back != reverse;
                let find = Motion::Find { what, till, back };
                let found = places::go(find, count, text, caret);
                if found != Some(caret) || !till {
                    return found;
                }
                // Already right before it: go on to the next one.
                places::go(find, Some(times + 1), text, caret)
            }
            Motion::SearchAgain { reverse } => {
                let (what, back) = self.search.clone()?;
                self.search_for(&what, text, caret, back != reverse, times)
            }
            Motion::SearchWord { back } => {
                let word = places::word_near(text, caret)?;
                let what = regex::escape(&text[word.clone()]);
                let what = patterns::compile(&format!(r"\b{what}\b"), false)?;
                self.search = Some((what.clone(), back));
                self.search_for(&what, text, word.start, back, times)
            }
            Motion::Mark { name, line } => {
                let Some(at) = self.marks.get(name) else {
                    self.message = tr!("The mark {name} is not set", name = name);
                    return None;
                };
                let at = on_a_letter(text, at);
                Some(if line { first_letter(text, at) } else { at })
            }
            Motion::LineEnd => {
                self.goal = Some(usize::MAX);
                places::go(motion, count, text, caret)
            }
            _ => places::go(motion, count, text, caret),
        }
    }

    /// The text that an operator works on, and whether that is whole lines.
    fn covered(
        &mut self,
        operator: Operator,
        target: &Target,
        count: Option<usize>,
        run: &Run,
    ) -> Option<(Range<usize>, Shape)> {
        let (text, caret) = (&run.text, run.caret);
        let times = count.unwrap_or(1);
        let motion = match target {
            Target::Selection => {
                let is_lines = self.mode == Mode::VisualLine;
                return Some((self.selected(text), Shape::of(is_lines)));
            }
            Target::Letters => {
                let end = (0..times).fold(caret, |it, _| after(text, it));
                return Some((caret..end, Shape::Letters));
            }
            Target::Lines => {
                let last = places::lines_away(text, caret, times - 1, true).unwrap_or(caret);
                return Some((
                    line_at(text, caret).start..line_at(text, last).end,
                    Shape::Lines,
                ));
            }
            Target::Object(kind, around) => {
                let (range, is_lines) = object(text, caret, *kind, *around)?;
                return Some((range, Shape::of(is_lines)));
            }
            // Those are not one range.
            Target::Block(_) => return None,
            Target::Motion(motion) => *motion,
        };
        let line = line_at(text, caret);
        if let Motion::Word { big } = motion {
            let is_on_word = char_at(text, caret).is_some_and(|it| !it.is_whitespace());
            if operator == Operator::Change && is_on_word {
                // Without the space behind the word.
                let mut last = places::run_end(text, caret, big);
                for _ in 1..times {
                    last = places::go(Motion::WordEnd { big }, None, text, last)?;
                }
                return Some((caret..after(text, last), Shape::Letters));
            }
            let mut end = self.go(motion, count, run)?;
            // The last word of a line does not take the line break along.
            loop {
                let last = line_at(text, end);
                let is_indent = text[last.start..end].trim().is_empty();
                if last.start <= line.start || !is_indent {
                    break;
                }
                end = last.start - 1;
            }
            return Some((caret..end, Shape::Letters));
        }
        let to = self.go(motion, count, run)?;
        let (start, mut end) = (caret.min(to), caret.max(to));
        if motion.is_for_lines() {
            return Some((
                line_at(text, start).start..line_at(text, end).end,
                Shape::Lines,
            ));
        }
        if motion == Motion::LineEnd {
            return Some((start..line_at(text, end).end, Shape::Letters));
        }
        if motion.is_inclusive() {
            end = after(text, end).min(line_at(text, end).end.max(end));
            return Some((start..end, Shape::Letters));
        }
        // To the start of a line means to the end of the one before it.
        if end > line_at(text, start).end && line_at(text, end).start == end {
            end -= 1;
            if text[line_at(text, start).start..start].trim().is_empty() {
                return Some((
                    line_at(text, start).start..line_at(text, end).end,
                    Shape::Lines,
                ));
            }
        }
        Some((start..end, Shape::Letters))
    }

    fn operate(
        &mut self,
        operator: Operator,
        range: Range<usize>,
        shape: Shape,
        register: char,
        run: &mut Run,
    ) {
        let is_lines = shape == Shape::Lines;
        let covered = run.text[range.clone()].to_string();
        let kept = if is_lines {
            format!("{covered}\n")
        } else {
            covered.clone()
        };
        match operator {
            Operator::Copy => {
                run.keep(register, kept, shape);
                if !is_lines || line_at(&run.text, run.caret).start != range.start {
                    run.caret = range.start;
                }
            }
            Operator::Delete => {
                run.keep(register, kept, shape);
                if is_lines {
                    run.delete_lines(range);
                } else {
                    run.caret = range.start;
                    run.replace(range, "");
                }
            }
            Operator::Change => {
                run.keep(register, kept, shape);
                let indent = if is_lines { indent_of(&covered) } else { 0 };
                run.caret = range.start + indent;
                run.replace(range.start + indent..range.end, "");
                self.start_insert(run, 1);
            }
            Operator::Indent | Operator::Outdent => {
                let width = self.vimrc.options.shift_width;
                let lines = line_at(&run.text, range.start).start..range.end;
                let mut starts = vec![lines.start];
                let breaks = run.text[lines.clone()].match_indices('\n');
                starts.extend(breaks.map(|it| lines.start + it.0 + 1));
                for start in starts.into_iter().rev() {
                    let line = &run.text[line_at(&run.text, start)];
                    if line.trim().is_empty() {
                        continue;
                    }
                    if operator == Operator::Indent {
                        run.replace(start..start, &" ".repeat(width));
                        continue;
                    }
                    let spaces = line.bytes().take(width);
                    let spaces = spaces.take_while(|it| *it == b' ').count();
                    let less = spaces.max(usize::from(line.starts_with('\t')));
                    run.replace(start..start + less, "");
                }
                run.caret = first_letter(&run.text, lines.start);
            }
            Operator::Upper | Operator::Lower | Operator::Flip => {
                let new = match operator {
                    Operator::Upper => covered.to_uppercase(),
                    Operator::Lower => covered.to_lowercase(),
                    _ => flip(&covered),
                };
                run.caret = range.start;
                run.replace(range, &new);
            }
        }
    }

    fn insert(&mut self, place: Place, count: usize, run: &mut Run) {
        let line = line_at(&run.text, run.caret);
        let indent = run.text[line.start..][..indent_of(&run.text[line.clone()])].to_string();
        match place {
            Place::Here => {}
            Place::Behind => run.caret = after(&run.text, run.caret).min(line.end),
            Place::LineStart => run.caret = line.start + indent.len(),
            Place::LineEnd => run.caret = line.end,
            Place::Below => {
                run.replace(line.end..line.end, &format!("\n{indent}"));
                run.caret = line.end + 1 + indent.len();
            }
            Place::Above => {
                run.replace(line.start..line.start, &format!("{indent}\n"));
                run.caret = line.start + indent.len();
            }
        }
        let is_new_line = matches!(place, Place::Below | Place::Above);
        self.start_insert(run, if is_new_line { 1 } else { count });
    }

    fn put(&mut self, is_before: bool, times: usize, register: char, run: &mut Run) {
        let kept = run.registers.get(&register).cloned().unwrap_or_default();
        if kept.text.is_empty() {
            self.message = tr!("Nothing to paste").into();
            run.has_failed = true;
            return;
        }
        if self.mode == Mode::VisualBlock {
            let old = self.block_rows(&run.text);
            let old: Vec<_> = old.iter().map(|it| &run.text[it.range.clone()]).collect();
            let old = old.join("\n");
            if run
                .repeated(&kept.text, times * (old.matches('\n').count() + 1))
                .is_none()
            {
                return;
            }
            self.put_over_block(&kept, times, run);
            if !is_before {
                run.keep('"', old, Shape::Block);
            }
            return;
        }
        let Some(text) = run.repeated(&kept.text, times) else {
            return;
        };
        let is_lines = kept.shape == Shape::Lines;
        if kept.shape == Shape::Block && !self.mode.is_visual() {
            self.put_block(&kept.text, !is_before, times, run);
            return;
        }
        if self.mode.is_visual() {
            let range = self.selected(&run.text);
            let replaces_lines = self.mode == Mode::VisualLine;
            let old = run.text[range.clone()].to_string();
            self.mode = Mode::Normal;
            if !is_before {
                let end = if replaces_lines { "\n" } else { "" };
                run.keep('"', old + end, Shape::of(replaces_lines));
            }
            let new = match (replaces_lines, is_lines) {
                (true, _) => text.strip_suffix('\n').unwrap_or(&text).to_string(),
                (false, true) => format!("\n{text}"),
                (false, false) => text,
            };
            run.caret = range.start;
            run.replace(range, &new);
            return;
        }
        let line = line_at(&run.text, run.caret);
        if is_lines {
            let at = if is_before { line.start } else { line.end };
            if is_before {
                run.replace(at..at, &text);
            } else {
                let lines = text.strip_suffix('\n').unwrap_or(&text);
                run.replace(at..at, &format!("\n{lines}"));
            }
            run.caret = first_letter(&run.text, at + usize::from(!is_before));
            return;
        }
        let at = if is_before {
            run.caret
        } else {
            after(&run.text, run.caret).min(line.end)
        };
        run.replace(at..at, &text);
        run.caret = if text.contains('\n') {
            at
        } else {
            before(&run.text, at + text.len()).unwrap_or(0)
        };
    }

    fn replace(&mut self, new: char, times: usize, run: &mut Run) {
        let new = if new == '\r' { '\n' } else { new };
        if self.mode == Mode::VisualBlock {
            self.replace_in_block(new, run);
            return;
        }
        if self.mode.is_visual() {
            let range = self.selected(&run.text);
            let covered = run.text[range.clone()].chars();
            let replaced = covered.map(|it| if it == '\n' { it } else { new });
            let replaced: String = replaced.collect();
            self.mode = Mode::Normal;
            run.caret = range.start;
            run.replace(range, &replaced);
            return;
        }
        let line = line_at(&run.text, run.caret);
        let rest = &run.text[run.caret..line.end];
        let Some((last, letter)) = rest.char_indices().nth(times - 1) else {
            run.has_failed = true;
            return;
        };
        let range = run.caret..run.caret + last + letter.len_utf8();
        let (text, last) = if new == '\n' {
            ("\n".to_string(), range.start + 1)
        } else {
            let last = range.start + new.len_utf8() * (times - 1);
            (new.to_string().repeat(times), last)
        };
        run.replace(range, &text);
        run.caret = last;
    }

    fn type_line(&mut self, key: Key, run: &mut Run) {
        let line = self.line.get_or_insert_default();
        match key {
            Key::Char(it) => line.push(it),
            Key::Backspace => {
                line.pop();
                if line.is_empty() {
                    self.line = None;
                }
            }
            Key::Escape | Key::Ctrl(_) => self.line = None,
            Key::Enter => {
                let line = self.line.take().unwrap_or_default();
                let (sign, rest) = line.split_at(1);
                if sign == ":" {
                    self.command(rest, run);
                    self.mode = Mode::Normal;
                } else {
                    self.start_search(rest, sign == "?", run);
                }
            }
            _ => {}
        }
    }

    /// Text is a pattern. If nothing matches it, the text itself is meant, such
    /// as the command `\section`, where a pattern has other plans with `\s`.
    fn start_search(&mut self, what: &str, back: bool, run: &mut Run) {
        self.marks.set(BEFORE_JUMP, run.caret);
        if what.is_empty() {
            self.search = self.search.take().map(|it| (it.0, back));
            let search = self.search.clone();
            let found = search.and_then(|it| self.search_for(&it.0, &run.text, run.caret, back, 1));
            self.show_found(found, what, run);
            return;
        }
        let options = &self.vimrc.options;
        let ignores =
            |has_capitals: bool| options.ignore_case && !(options.smart_case && has_capitals);
        let any_case = ignores(patterns::has_capitals(what));
        let pattern = patterns::compile(what, any_case);
        let is_valid = pattern.is_some();
        let plain = patterns::plain(what, ignores(what.chars().any(char::is_uppercase)));
        let mut found = None;
        for pattern in [pattern, plain].into_iter().flatten() {
            found = self.search_for(&pattern, &run.text, run.caret, back, 1);
            if found.is_some() {
                self.search = Some((pattern, back));
                break;
            }
        }
        if found.is_none() && !is_valid {
            self.message = tr!("This is not a valid pattern").into();
            run.has_failed = true;
            return;
        }
        self.show_found(found, what, run);
    }

    fn show_found(&mut self, found: Option<usize>, what: &str, run: &mut Run) {
        match found {
            Some(at) => {
                self.message.clear();
                run.caret = at;
            }
            None => {
                // Unless there already is a better reason.
                if self.message.is_empty() {
                    self.message = tr!("Not found: {what}", what = what);
                }
                run.has_failed = true;
            }
        }
    }

    fn search_for(
        &mut self,
        what: &Regex,
        text: &str,
        at: usize,
        back: bool,
        times: usize,
    ) -> Option<usize> {
        let wraps = self.vimrc.options.wrap_scan;
        search(text, what, at, back, times, wraps).unwrap_or_else(|TooLong| {
            self.message = tr!("This pattern takes too long here").into();
            None
        })
    }

    fn command(&mut self, line: &str, run: &mut Run) {
        self.message.clear();
        let line = line.trim();
        let (lines, name) = self.lines_of(line, run);
        if name.is_empty() {
            if let Some((_, last)) = lines {
                run.caret = first_letter(&run.text, last);
            }
            return;
        }
        match name {
            "w" | "write" | "up" | "update" => run.commands.push(Command::Save),
            "q" | "quit" | "q!" | "close" | "bd" => run.commands.push(Command::Close),
            "wq" | "x" | "xit" => run.commands.push(Command::SaveAndClose),
            "u" | "undo" => run.commands.push(Command::Undo),
            "red" | "redo" => run.commands.push(Command::Redo),
            "noh" | "nohlsearch" => {}
            "d" | "delete" | "y" | "yank" => {
                let here = line_at(&run.text, run.caret).start;
                let (first, last) = lines.unwrap_or((here, here));
                let range = first..line_at(&run.text, last).end;
                let operator = if name.starts_with('d') {
                    Operator::Delete
                } else {
                    Operator::Copy
                };
                self.operate(operator, range, Shape::Lines, '"', run);
            }
            _ => match substitution(name, self.search.as_ref().map(|it| &it.0)) {
                Some(Ok(it)) => {
                    self.search = Some((it.what.clone(), false));
                    let here = line_at(&run.text, run.caret).start;
                    let (first, last) = lines.unwrap_or((here, here));
                    self.message = match it.run(first, last, run) {
                        Err(TooLong) => {
                            run.has_failed = true;
                            tr!("This pattern takes too long here").to_string()
                        }
                        Ok(0) => {
                            run.has_failed = true;
                            tr!("Not found").to_string()
                        }
                        Ok(count) => trn!(count, "{n} change", "{n} changes"),
                    };
                }
                Some(Err(problem)) => {
                    run.has_failed = true;
                    self.message = problem;
                }
                None => {
                    run.has_failed = true;
                    self.message = tr!("Not a command here: {name}", name = name);
                }
            },
        }
    }

    /// The starts of the first and the last line before a command.
    fn lines_of<'l>(&self, line: &'l str, run: &Run) -> (Option<(usize, usize)>, &'l str) {
        let text = &run.text;
        let last_line = line_at(text, text.len()).start;
        if let Some(rest) = line.strip_prefix('%') {
            return (Some((0, last_line)), rest);
        }
        let address = |it: &'l str| -> (Option<usize>, &'l str) {
            if let Some(rest) = it.strip_prefix('$') {
                return (Some(last_line), rest);
            }
            if let Some(rest) = it.strip_prefix('.') {
                return (Some(line_at(text, run.caret).start), rest);
            }
            if let Some(rest) = it.strip_prefix('\'') {
                let name = rest.chars().next();
                let at = name.and_then(|it| self.marks.get(it));
                let start = at.map(|it| line_at(text, it.min(text.len())).start);
                return (start, name.map_or(rest, |it| &rest[it.len_utf8()..]));
            }
            let digits = it.bytes().take_while(u8::is_ascii_digit).count();
            let Ok(number) = it[..digits].parse::<usize>() else {
                return (None, it);
            };
            let start = places::lines_away(text, 0, number.max(1) - 1, true);
            (Some(start.unwrap_or(0)), &it[digits..])
        };
        let (Some(first), rest) = address(line) else {
            return (None, line);
        };
        let second = rest.strip_prefix(',').map(address);
        match second {
            Some((Some(last), rest)) => (Some((first.min(last), first.max(last))), rest),
            _ => (Some((first, first)), rest),
        }
    }
}

const INDENT: &str = "  ";

/// A letter for a key with Ctrl, the same as in a terminal.
const fn control(key: char) -> char {
    (key as u8 - b'a' + 1) as char
}

fn flip(text: &str) -> String {
    let mut new = String::with_capacity(text.len());
    for letter in text.chars() {
        if letter.is_uppercase() {
            new.extend(letter.to_lowercase());
        } else {
            new.extend(letter.to_uppercase());
        }
    }
    new
}

fn join(run: &mut Run) {
    let end = line_at(&run.text, run.caret).end;
    if end == run.text.len() {
        return;
    }
    let next = line_at(&run.text, end + 1);
    let line = &run.text[next.clone()];
    let indent = indent_of(line);
    let needs_space = !run.text[..end].ends_with([' ', '\t', '\n'])
        && end > 0
        && line.len() > indent
        && !line[indent..].starts_with(')');
    run.replace(end..next.start + indent, if needs_space { " " } else { "" });
    run.caret = end;
}

struct Substitution {
    what: Regex,
    new: String,
    everywhere: bool,
}

/// From `s/what/new/flags`. `None` if it is another command.
fn substitution(command: &str, last: Option<&Regex>) -> Option<Result<Substitution, String>> {
    let rest = command.strip_prefix('s')?;
    let sign = rest.chars().next().filter(char::is_ascii_punctuation)?;
    let mut parts = vec![String::new()];
    let mut letters = rest[1..].chars().peekable();
    while let Some(letter) = letters.next() {
        let is_last = parts.len() == 3;
        let part = parts.last_mut()?;
        match letter {
            '\\' if letters.peek() == Some(&sign) => part.extend(letters.next()),
            '\\' => {
                part.push(letter);
                part.extend(letters.next());
            }
            _ if letter == sign && !is_last => parts.push(String::new()),
            _ => part.push(letter),
        }
    }
    let mut parts = parts.into_iter();
    let what = parts.next()?;
    let new = parts.next().unwrap_or_default();
    let flags = parts.next().unwrap_or_default();
    let what = match last {
        Some(last) if what.is_empty() => Some(last.clone()),
        _ => patterns::compile(&what, flags.contains('i')),
    };
    Some(match what {
        Some(what) => Ok(Substitution {
            what,
            new,
            everywhere: flags.contains('g'),
        }),
        None => Err(tr!("This is not a valid pattern").into()),
    })
}

impl Substitution {
    /// Returns how many there were. All of them change, or none.
    fn run(&self, first: usize, last: usize, run: &mut Run) -> Result<usize, TooLong> {
        let untouched = (run.text.clone(), run.edits.len(), run.caret);
        self.try_run(first, last, run).inspect_err(|_| {
            let edits;
            (run.text, edits, run.caret) = untouched;
            run.edits.truncate(edits);
        })
    }

    fn try_run(&self, first: usize, last: usize, run: &mut Run) -> Result<usize, TooLong> {
        let deadline = Deadline::new();
        let mut count = 0;
        let before = run.edits.len();
        let mut at = last;
        loop {
            let line = line_at(&run.text, at);
            let old = run.text[line.clone()].to_string();
            let mut new = String::new();
            let mut done = 0;
            let limit = if self.everywhere { usize::MAX } else { 1 };
            for found in self.what.captures_iter(&old).take(limit) {
                let range = found.get_match().range();
                new += &old[done..range.start];
                new += &self.expand(&found);
                done = range.end;
                count += 1;
                deadline.check()?;
            }
            deadline.check()?;
            new += &old[done..];
            if new != old {
                // On the last line that changed, which those above it move.
                run.caret = if run.edits.len() == before {
                    line.start
                } else {
                    run.caret + new.len() - old.len()
                };
                run.replace(line.clone(), &new);
            }
            if line.start <= first {
                return Ok(count);
            }
            at = line.start - 1;
        }
    }

    /// `&` is what was found, `\1` a group in it.
    fn expand(&self, found: &Captures) -> String {
        let mut new = String::new();
        let mut letters = self.new.chars();
        while let Some(letter) = letters.next() {
            match letter {
                '&' => new += &found[0],
                '\\' => match letters.next() {
                    Some(it @ ('&' | '\\')) => new.push(it),
                    Some('r') if letters.as_str().is_empty() => new.push('\n'),
                    Some(it) if it.is_ascii_digit() => {
                        let group = found.get(it as usize - '0' as usize);
                        new += group.map_or("", |it| it.as_str());
                    }
                    // Such as the command \beta.
                    it => {
                        new.push('\\');
                        new.extend(it);
                    }
                },
                _ => new.push(letter),
            }
        }
        new
    }
}

#[cfg(test)]
mod tests;
