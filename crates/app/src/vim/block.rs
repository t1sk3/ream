//! Selections of columns, and pasting them.

use std::ops::Range;

use super::{
    Mode, Operator, Register, Run, Shape, Vim, flip,
    places::{after, before},
};
use crate::text_commands::{Selection, line_at};

/// How much a block covers, to do the same elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSize {
    pub lines: usize,
    /// `None` is up to the end of each line.
    pub columns: Option<usize>,
}

/// What a block covers in one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub range: Range<usize>,
    /// How many letters the line lacks to reach the block, or `None` if it
    /// does.
    pub lacks: Option<usize>,
    /// How many letters it lacks to reach the end of the block.
    pub short_of_end: usize,
}

fn column_of(text: &str, at: usize) -> usize {
    text[line_at(text, at).start..at].chars().count()
}

/// The offset of a column, and how many letters are missing.
fn offset_of(text: &str, line: &Range<usize>, column: usize) -> (usize, usize) {
    let mut left = column;
    for (at, _) in text[line.clone()].char_indices() {
        if left == 0 {
            return (line.start + at, 0);
        }
        left -= 1;
    }
    (line.end, left)
}

fn rows(text: &str, first: usize, left: usize, size: BlockSize) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut line = line_at(text, first);
    for _ in 0..size.lines {
        let (start, lacks) = offset_of(text, &line, left);
        let (end, short_of_end) = match size.columns {
            Some(columns) => offset_of(text, &line, left + columns),
            None => (line.end, 0),
        };
        // An empty line still is where a block at its start begins.
        let is_short = lacks > 0 || start == line.end && left > 0;
        rows.push(Row {
            range: start..end,
            lacks: is_short.then_some(lacks),
            short_of_end,
        });
        if line.end == text.len() {
            break;
        }
        line = line_at(text, line.end + 1);
    }
    rows
}

pub fn rows_from(text: &str, at: usize, size: BlockSize) -> Vec<Row> {
    rows(text, at, column_of(text, at), size)
}

impl Vim {
    fn corners(&self, text: &str) -> (usize, usize, BlockSize) {
        let (anchor, caret) = self.visual;
        let columns = [anchor, caret].map(|it| column_of(text, it));
        let left = columns[0].min(columns[1]);
        let right = columns[0].max(columns[1]);
        let (first, last) = (anchor.min(caret), anchor.max(caret));
        let is_to_end = self.goal == Some(usize::MAX);
        let size = BlockSize {
            lines: text[first..last].matches('\n').count() + 1,
            columns: (!is_to_end).then_some(right - left + 1),
        };
        (first, left, size)
    }

    pub(super) fn block_size(&self, text: &str) -> BlockSize {
        self.corners(text).2
    }

    pub(super) fn block_rows(&self, text: &str) -> Vec<Row> {
        let (first, left, size) = self.corners(text);
        rows(text, first, left, size)
    }

    /// The one with the caret comes first.
    pub(super) fn block_selections(&self, text: &str) -> Vec<Selection> {
        let caret = line_at(text, self.visual.1);
        let mut shown = Vec::new();
        for row in self.block_rows(text) {
            let is_active = caret.start <= row.range.start && row.range.start <= caret.end;
            if is_active {
                shown.insert(0, (row.range, false));
            } else if !row.range.is_empty() {
                shown.push((row.range, false));
            }
        }
        shown
    }

    /// The other corner in the same line.
    pub(super) fn swap_columns(&mut self, run: &mut Run) {
        let (anchor, caret) = self.visual;
        let text = &run.text;
        let at = |place: usize, column: usize| {
            let line = line_at(text, place);
            super::on_a_letter(text, offset_of(text, &line, column).0)
        };
        self.visual.0 = at(anchor, column_of(text, caret));
        run.caret = at(caret, column_of(text, anchor));
    }

    pub(super) fn operate_on_block(
        &mut self,
        operator: Operator,
        rows: &[Row],
        register: char,
        run: &mut Run,
    ) {
        let Some(first) = rows.first() else { return };
        let start = first.range.start;
        if matches!(
            operator,
            Operator::Copy | Operator::Delete | Operator::Change
        ) {
            let covered = rows.iter().map(|it| &run.text[it.range.clone()]);
            let covered: Vec<_> = covered.collect();
            run.keep(register, covered.join("\n"), Shape::Block);
        }
        run.caret = start;
        match operator {
            Operator::Copy => {}
            Operator::Delete | Operator::Change => {
                for row in rows.iter().rev() {
                    run.replace(row.range.clone(), "");
                }
                if operator == Operator::Change {
                    let mut removed = 0;
                    let mut places = Vec::new();
                    for row in rows {
                        if row.lacks.is_none() {
                            places.push((row.range.start - removed, 0));
                        }
                        removed += row.range.len();
                    }
                    self.insert_in_rows(places, run);
                }
            }
            Operator::Upper | Operator::Lower | Operator::Flip => {
                for row in rows.iter().rev() {
                    let old = &run.text[row.range.clone()];
                    let new = match operator {
                        Operator::Upper => old.to_uppercase(),
                        Operator::Lower => old.to_lowercase(),
                        _ => flip(old),
                    };
                    run.replace(row.range.clone(), &new);
                }
            }
            // Those work on whole lines.
            Operator::Indent | Operator::Outdent => {
                let last = rows.last().map_or(start, |it| it.range.end);
                let lines = line_at(&run.text, start).start..line_at(&run.text, last).end;
                self.operate(operator, lines, Shape::Lines, register, run);
            }
        }
    }

    /// Before or behind a block, in all its lines.
    pub(super) fn insert_at_block(&mut self, rows: &[Row], behind: bool, run: &mut Run) {
        let places = rows.iter().filter_map(|row| {
            if behind {
                // Shorter lines get spaces.
                Some((row.range.end, row.short_of_end))
            } else {
                row.lacks.is_none().then_some((row.range.start, 0))
            }
        });
        self.insert_in_rows(places.collect(), run);
    }

    /// The first one gets the text while it is typed, the others afterwards.
    fn insert_in_rows(&mut self, mut places: Vec<(usize, usize)>, run: &mut Run) {
        if places.is_empty() {
            run.has_failed = true;
            return;
        }
        let (first, spaces) = places.remove(0);
        run.replace(first..first, &" ".repeat(spaces));
        for (place, _) in &mut places {
            *place += spaces;
        }
        run.caret = first + spaces;
        self.start_insert(run, 1);
        if let Some(it) = &mut self.inserting {
            it.rows = places;
        }
    }

    pub(super) fn put_block(&mut self, text: &str, behind: bool, times: usize, run: &mut Run) {
        let line = line_at(&run.text, run.caret);
        let steps = usize::from(behind && !line.is_empty());
        let column = column_of(&run.text, run.caret) + steps;
        // Not `lines`, which leaves out a carriage return that the rows have.
        let rows = text.split('\n');
        let width = rows.map(|it| it.chars().count()).max().unwrap_or(0);
        let mut next = line.start;
        for (index, row) in text.split('\n').enumerate() {
            if index > 0 && next > run.text.len() {
                let end = run.text.len();
                run.replace(end..end, "\n");
            }
            let line = line_at(&run.text, next);
            let (at, lacks) = offset_of(&run.text, &line, column);
            let padding = " ".repeat(width - row.chars().count());
            let mut new = " ".repeat(lacks);
            for time in 1..=times {
                new += row;
                // What comes behind the block stays in line.
                if time < times || at < line.end {
                    new += &padding;
                }
            }
            run.replace(at..at, &new);
            if index == 0 {
                run.caret = at + lacks;
            }
            next = line.end + new.len() + 1;
        }
    }

    /// Something else in the place of a block.
    pub(super) fn put_over_block(&mut self, new: &Register, times: usize, run: &mut Run) {
        let rows = self.block_rows(&run.text);
        self.mode = Mode::Normal;
        for row in rows.iter().rev() {
            run.replace(row.range.clone(), "");
        }
        let Some(first) = rows.first() else { return };
        run.caret = first.range.start;
        match new.shape {
            Shape::Block => self.put_block(&new.text, false, times, run),
            Shape::Letters if !new.text.contains('\n') => {
                // The same in each line.
                let rows = vec![new.text.repeat(times); rows.len()];
                self.put_block(&rows.join("\n"), false, 1, run);
            }
            Shape::Letters => {
                run.replace(run.caret..run.caret, &new.text.repeat(times));
            }
            Shape::Lines => {
                let below = rows.len() - 1;
                let last = super::places::lines_away(&run.text, run.caret, below, true);
                let end = line_at(&run.text, last.unwrap_or(run.caret)).end;
                let lines = new.text.repeat(times);
                let lines = lines.strip_suffix('\n').unwrap_or(&lines);
                run.replace(end..end, &format!("\n{lines}"));
                run.caret = end + 1;
            }
        }
    }

    pub(super) fn replace_in_block(&mut self, new: char, run: &mut Run) {
        let rows = self.block_rows(&run.text);
        self.mode = Mode::Normal;
        for row in rows.iter().rev() {
            let letters = run.text[row.range.clone()].chars().count();
            run.replace(row.range.clone(), &new.to_string().repeat(letters));
        }
        if let Some(first) = rows.first() {
            run.caret = first.range.start;
        }
    }
}

/// The letter before a place in the same line, or the place itself.
pub fn one_back(text: &str, at: usize) -> usize {
    if at > line_at(text, at).start {
        before(text, at).unwrap_or(0)
    } else {
        at
    }
}

/// Keeps `after` next to its counterpart.
pub fn one_on(text: &str, at: usize) -> usize {
    after(text, at).min(line_at(text, at).end)
}
