//! Vim's way of editing. Nothing here knows the editor: keys, the text and the
//! selection go in, edits and a new selection come out.

use std::{collections::BTreeMap, ops::Range};

use regex::{Captures, Regex, RegexBuilder};
use rustex_project::TextEdit;

use crate::text_commands::{Selection, line_at};

mod keys;
mod places;

pub use places::on_a_letter;

use keys::{Action, Operator, Place, Target, What, parse};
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
}

impl Mode {
    fn is_visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine)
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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Register {
    pub text: String,
    /// Whole lines, which go between lines.
    pub is_lines: bool,
}

/// What was deleted or copied. `"` is the usual one, `+` the clipboard.
pub type Registers = BTreeMap<char, Register>;

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Each in terms of the text after the ones before.
    pub edits: Vec<TextEdit>,
    /// In the text after all edits.
    pub selection: Selection,
    pub commands: Vec<Command>,
}

/// What the keys work on.
pub struct Around<'a> {
    pub text: &'a str,
    pub selection: Selection,
    /// Lines on the screen.
    pub page: usize,
    pub read_only: bool,
}

struct Inserting {
    before: String,
    at: usize,
    count: usize,
}

#[derive(Default)]
pub struct Vim {
    mode: Mode,
    /// Keys of a command that is not complete.
    typed: Vec<char>,
    /// After `:`, `/` or `?`, with that sign.
    line: Option<String>,
    /// Where the selection starts and where the caret is, both on a letter.
    visual: (usize, usize),
    /// The selection we left behind. Another one comes from the mouse.
    shown: Selection,
    /// The column that going up and down tries to keep.
    goal: Option<usize>,
    find: Option<Motion>,
    search: Option<(Regex, bool)>,
    /// The last change, and what was typed in it.
    last: Option<(Action, String)>,
    inserting: Option<Inserting>,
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
}

impl Run<'_> {
    fn replace(&mut self, range: Range<usize>, new: &str) {
        self.text.replace_range(range.clone(), new);
        let edit = TextEdit::new(range, new);
        if !edit.is_empty() {
            self.edits.push(edit);
        }
    }

    fn keep(&mut self, register: char, text: String, is_lines: bool) {
        // This one is for throwing away.
        if register == '_' {
            return;
        }
        let kept = Register { text, is_lines };
        self.registers.insert('"', kept.clone());
        self.registers.insert(register, kept);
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
        pairs.any(|it| it[0] == '"' && matches!(it[1], '+' | '*'))
    }

    /// The letter the caret is on, to draw a block there.
    pub fn block(&self, text: &str, selection: &Selection) -> Option<Range<usize>> {
        if self.mode == Mode::Insert {
            return None;
        }
        let at = if self.mode.is_visual() && *selection == self.shown {
            self.visual.1
        } else if selection.0.is_empty() || selection.1 {
            selection.0.start
        } else {
            before(text, selection.0.end).unwrap_or(0)
        };
        let at = on_a_letter(text, at);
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
        };
        let typed: String = self.typed.iter().collect();
        let more = if typed.is_empty() {
            &self.message
        } else {
            &typed
        };
        format!("{mode} {more}").trim_end().to_string()
    }

    /// `None` if the key is not for us.
    pub fn press(
        &mut self,
        key: Key,
        around: Around,
        registers: &mut Registers,
    ) -> Option<Outcome> {
        let Around {
            text,
            selection,
            page,
            read_only,
        } = around;
        let is_escape = matches!(key, Key::Escape | Key::Ctrl('['));
        if self.mode == Mode::Insert && !is_escape {
            return None;
        }
        self.sync(text, &selection);
        let caret = match self.mode {
            Mode::Visual | Mode::VisualLine => self.visual.1,
            _ if selection.1 => selection.0.start,
            _ => selection.0.end,
        };
        let mut run = Run {
            text: text.to_string(),
            edits: Vec::new(),
            caret,
            commands: Vec::new(),
            registers,
            page: page.max(2),
        };
        if self.mode == Mode::Insert {
            self.leave_insert(&mut run);
        } else if self.line.is_some() {
            self.type_line(key, &mut run);
        } else if is_escape {
            self.typed.clear();
            self.message.clear();
            self.mode = Mode::Normal;
        } else {
            let key = match key {
                Key::Char(it) => it,
                Key::Ctrl(it @ ('d' | 'u' | 'f' | 'b' | 'r')) => control(it),
                Key::Ctrl(_) | Key::Escape => return None,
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
            self.typed.push(key);
            match parse(&self.typed, self.mode.is_visual()) {
                Ok(action) => {
                    self.typed.clear();
                    self.run(action, &mut run);
                }
                Err(keys::Stop::More) => {}
                Err(keys::Stop::Bad) => self.typed.clear(),
            }
        }
        if read_only && (!run.edits.is_empty() || self.mode == Mode::Insert) {
            self.mode = Mode::Normal;
            self.inserting = None;
            self.message = "You can only view this file".into();
            run.edits.clear();
            run.caret = caret;
            run.text = text.to_string();
        }
        Some(self.finish(run))
    }

    fn finish(&mut self, run: Run) -> Outcome {
        let text = &run.text;
        let caret = run.caret.min(text.len());
        self.shown = match self.mode {
            Mode::Insert => (caret..caret, false),
            Mode::Normal => {
                let caret = on_a_letter(text, caret);
                (caret..caret, false)
            }
            Mode::Visual | Mode::VisualLine => {
                self.visual.1 = on_a_letter(text, caret);
                let is_reversed = self.visual.1 < self.visual.0;
                (self.selected(text), is_reversed)
            }
        };
        Outcome {
            edits: run.edits,
            selection: self.shown.clone(),
            commands: run.commands,
        }
    }

    /// The mouse, a search or another person may have moved things.
    fn sync(&mut self, text: &str, selection: &Selection) {
        if *selection == self.shown {
            let end = text.len();
            self.visual = (self.visual.0.min(end), self.visual.1.min(end));
            return;
        }
        self.goal = None;
        let (range, is_reversed) = selection;
        if self.mode == Mode::Insert {
            return;
        }
        if range.is_empty() {
            self.mode = Mode::Normal;
            return;
        }
        if self.mode == Mode::Normal {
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

    fn start_insert(&mut self, run: &Run, count: usize) {
        self.mode = Mode::Insert;
        self.inserting = Some(Inserting {
            before: run.text.clone(),
            at: run.caret,
            count,
        });
    }

    fn leave_insert(&mut self, run: &mut Run) {
        self.mode = Mode::Normal;
        if let Some(it) = self.inserting.take() {
            let (start, end) = it.before.split_at(it.at);
            // Someone else may have changed something, or the user went
            // elsewhere with the arrow keys.
            let typed = run.text.strip_prefix(start);
            let typed = typed.and_then(|it| it.strip_suffix(end));
            let typed = typed.unwrap_or_default().to_string();
            if it.count > 1 && run.caret == it.at + typed.len() {
                let more = typed.repeat(it.count - 1);
                run.replace(run.caret..run.caret, &more);
                run.caret += more.len();
            }
            if let Some(last) = &mut self.last {
                last.1 = typed;
            }
        }
        if run.caret > line_at(&run.text, run.caret).start {
            run.caret = before(&run.text, run.caret).unwrap_or(0);
        }
    }

    fn run(&mut self, action: Action, run: &mut Run) {
        let is_visual = self.mode.is_visual();
        if !is_visual && action.what.is_change() || matches!(action.what, What::Operate(..)) {
            self.remember(&action, run);
        }
        let Action {
            register,
            count,
            what,
        } = action;
        let times = count.unwrap_or(1);
        let is_up_or_down = matches!(
            what,
            What::Move(Motion::Up | Motion::Down | Motion::LineEnd | Motion::Scroll { .. })
        );
        if !is_up_or_down {
            self.goal = None;
        }
        match what {
            What::Move(motion) => {
                if let Some(to) = self.go(motion, count, run) {
                    run.caret = to;
                }
            }
            What::Rows(down) => {
                let times = times as isize;
                run.commands
                    .push(Command::Rows(if down { times } else { -times }));
            }
            What::Center => run.commands.push(Command::Center),
            What::Operate(operator, target) => {
                let covered = self.covered(operator, &target, count, run);
                if is_visual {
                    self.mode = Mode::Normal;
                }
                if let Some((range, is_lines)) = covered {
                    self.operate(operator, range, is_lines, register, run);
                }
            }
            What::Object(kind, around) => {
                if let Some((range, is_lines)) = object(&run.text, run.caret, kind, around) {
                    if is_lines {
                        self.mode = Mode::VisualLine;
                    }
                    self.visual.0 = range.start;
                    run.caret = before(&run.text, range.end.max(range.start + 1))
                        .unwrap_or(0)
                        .max(range.start);
                }
            }
            What::Insert(place) => self.insert(place, times, run),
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

    /// For `.`
    fn remember(&mut self, action: &Action, run: &Run) {
        let mut action = action.clone();
        if let What::Operate(operator, target) = &mut action.what {
            if *operator == Operator::Copy {
                return;
            }
            // Later there is no selection, but as much text.
            if *target == Target::Selection {
                let selected = &run.text[self.selected(&run.text)];
                *target = if self.mode == Mode::VisualLine {
                    action.count = Some(selected.matches('\n').count() + 1);
                    Target::Lines
                } else {
                    action.count = Some(selected.chars().count());
                    Target::Letters
                };
            }
        }
        self.last = Some((action, String::new()));
    }

    fn repeat(&mut self, count: Option<usize>, run: &mut Run) {
        let Some((mut action, typed)) = self.last.clone() else {
            return;
        };
        action.count = count.or(action.count);
        let times = match action.what {
            What::Insert(_) => action.count.take().unwrap_or(1),
            _ => 1,
        };
        self.run(action.clone(), run);
        if self.mode == Mode::Insert {
            self.inserting = None;
            let new = typed.repeat(times);
            run.replace(run.caret..run.caret, &new);
            run.caret += new.len();
            self.leave_insert(run);
        }
        if count.is_some() {
            action.count = count;
        } else if times > 1 {
            action.count = Some(times);
        }
        self.last = Some((action, typed));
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
                let mut at = caret;
                for _ in 0..times {
                    at = search(text, &what, at, back != reverse)?;
                }
                Some(at)
            }
            Motion::SearchWord { back } => {
                let word = places::word_near(text, caret)?;
                let what = Regex::new(&format!(r"\b{}\b", regex::escape(&text[word.clone()])));
                let what = what.ok()?;
                self.search = Some((what.clone(), back));
                let mut at = word.start;
                for _ in 0..times {
                    at = search(text, &what, at, back)?;
                }
                Some(at)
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
    ) -> Option<(Range<usize>, bool)> {
        let (text, caret) = (&run.text, run.caret);
        let times = count.unwrap_or(1);
        let motion = match target {
            Target::Selection => {
                return Some((self.selected(text), self.mode == Mode::VisualLine));
            }
            Target::Letters => {
                let end = (0..times).fold(caret, |it, _| after(text, it));
                return Some((caret..end, false));
            }
            Target::Lines => {
                let last = places::lines_away(text, caret, times - 1, true).unwrap_or(caret);
                return Some((line_at(text, caret).start..line_at(text, last).end, true));
            }
            Target::Object(kind, around) => return object(text, caret, *kind, *around),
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
                return Some((caret..after(text, last), false));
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
            return Some((caret..end, false));
        }
        let to = self.go(motion, count, run)?;
        let (start, mut end) = (caret.min(to), caret.max(to));
        if motion.is_for_lines() {
            return Some((line_at(text, start).start..line_at(text, end).end, true));
        }
        if motion == Motion::LineEnd {
            return Some((start..line_at(text, end).end, false));
        }
        if motion.is_inclusive() {
            end = after(text, end).min(line_at(text, end).end.max(end));
            return Some((start..end, false));
        }
        // To the start of a line means to the end of the one before it.
        if end > line_at(text, start).end && line_at(text, end).start == end {
            end -= 1;
            if text[line_at(text, start).start..start].trim().is_empty() {
                return Some((line_at(text, start).start..line_at(text, end).end, true));
            }
        }
        Some((start..end, false))
    }

    fn operate(
        &mut self,
        operator: Operator,
        range: Range<usize>,
        is_lines: bool,
        register: char,
        run: &mut Run,
    ) {
        let covered = run.text[range.clone()].to_string();
        let kept = if is_lines {
            format!("{covered}\n")
        } else {
            covered.clone()
        };
        match operator {
            Operator::Copy => {
                run.keep(register, kept, is_lines);
                if !is_lines || line_at(&run.text, run.caret).start != range.start {
                    run.caret = range.start;
                }
            }
            Operator::Delete => {
                run.keep(register, kept, is_lines);
                if is_lines {
                    run.delete_lines(range);
                } else {
                    run.caret = range.start;
                    run.replace(range, "");
                }
            }
            Operator::Change => {
                run.keep(register, kept, is_lines);
                let indent = if is_lines { indent_of(&covered) } else { 0 };
                run.caret = range.start + indent;
                run.replace(range.start + indent..range.end, "");
                self.start_insert(run, 1);
            }
            Operator::Indent | Operator::Outdent => {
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
                        run.replace(start..start, INDENT);
                        continue;
                    }
                    let spaces = line.bytes().take(INDENT.len());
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
            self.message = "Nothing to paste".into();
            return;
        }
        let Register { text, is_lines } = kept;
        let text = text.repeat(times);
        if self.mode.is_visual() {
            let range = self.selected(&run.text);
            let replaces_lines = self.mode == Mode::VisualLine;
            let old = run.text[range.clone()].to_string();
            self.mode = Mode::Normal;
            if !is_before {
                let end = if replaces_lines { "\n" } else { "" };
                run.keep('"', old + end, replaces_lines);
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

    fn start_search(&mut self, what: &str, back: bool, run: &mut Run) {
        // Commands have backslashes, so these are not patterns. Only capitals
        // make a difference between small letters and capitals.
        let pattern = RegexBuilder::new(&regex::escape(what))
            .case_insensitive(!what.chars().any(char::is_uppercase))
            .build();
        match pattern {
            Ok(it) if !what.is_empty() => self.search = Some((it, back)),
            _ => self.search = self.search.take().map(|it| (it.0, back)),
        }
        let found = self.search.as_ref();
        let found = found.and_then(|it| search(&run.text, &it.0, run.caret, back));
        match found {
            Some(at) => run.caret = at,
            None => self.message = format!("Not found: {what}"),
        }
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
                self.operate(operator, range, true, '"', run);
            }
            _ => match substitution(name) {
                Some(Ok(it)) => {
                    let here = line_at(&run.text, run.caret).start;
                    let (first, last) = lines.unwrap_or((here, here));
                    self.message = match it.run(first, last, run) {
                        0 => "Not found".to_string(),
                        1 => "1 change".to_string(),
                        count => format!("{count} changes"),
                    };
                }
                Some(Err(problem)) => self.message = problem,
                None => self.message = format!("Not a command here: {name}"),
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
        if let Some(rest) = line.strip_prefix("'<,'>") {
            let range = self.selected(text);
            let start = |at| line_at(text, at).start;
            let last = start(before(text, range.end).unwrap_or(0).max(range.start));
            return (Some((start(range.start), last)), rest);
        }
        let address = |it: &'l str| -> (Option<usize>, &'l str) {
            if let Some(rest) = it.strip_prefix('$') {
                return (Some(last_line), rest);
            }
            if let Some(rest) = it.strip_prefix('.') {
                return (Some(line_at(text, run.caret).start), rest);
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
fn substitution(command: &str) -> Option<Result<Substitution, String>> {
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
    let what = RegexBuilder::new(&what)
        .case_insensitive(flags.contains('i'))
        .build();
    Some(match what {
        Ok(what) => Ok(Substitution {
            what,
            new,
            everywhere: flags.contains('g'),
        }),
        Err(_) => Err("This is not a valid pattern".into()),
    })
}

impl Substitution {
    fn run(&self, first: usize, last: usize, run: &mut Run) -> usize {
        let mut count = 0;
        let mut at = last;
        loop {
            let line = line_at(&run.text, at);
            let limit = if self.everywhere { 0 } else { 1 };
            let old = run.text[line.clone()].to_string();
            let new = self.what.replacen(&old, limit, |found: &Captures| {
                count += 1;
                self.expand(found)
            });
            if *new != old {
                if count > 0 && run.edits.is_empty() {
                    run.caret = line.start;
                }
                run.replace(line.clone(), &new);
            }
            if line.start <= first {
                return count;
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
