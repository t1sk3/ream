//! The table creator: a grid to type in, with header rows, alignment and
//! width per column, merged and coloured cells, lines, a caption, a label
//! and notes, and a live preview of the code it writes. The table goes into a file of its own under `created/tables`,
//! and the line that includes it goes where the caret is.

use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, RenderImage, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    assets::IconName,
    base::input::{Enter, IndentInline, MoveDown, MoveUp, OutdentInline},
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div, img,
    prelude::FluentBuilder as _,
    px,
};
use ream_creators::{
    Creator as _, Language,
    diagram::Diagram,
    imports,
    plot::Plot,
    table::{Align, Fill, FromSheet, Lines, Place, Span, Table},
};
use ream_project::{TextFile, encoding::read_text};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, group, toolbar},
    rename::ProjectText,
};
use crate::{languages::language_of, preview::to_image};

/// The width of a cell in the grid.
const CELL: f32 = 140.0;
/// Of the numbers before the rows.
const GUTTER: f32 = 44.0;

/// Larger tables are better kept in a data file.
const MAX_ROWS: usize = 100;
const MAX_COLUMNS: usize = 20;
/// Typing pauses this long before the preview follows.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);
/// The folder for created tables, in the folder of the main file.
pub(super) const FOLDER: &str = "created/tables";
/// Where data from outside the project is copied to, in the project.
pub(super) const DATA: &str = "data";
/// The colours that cells can have, light enough for black text.
const FILLS: [(&str, u32); 5] = [
    (tr_mark!("Yellow"), 0xfff2b3),
    (tr_mark!("Green"), 0xd4f0d4),
    (tr_mark!("Blue"), 0xd6e6ff),
    (tr_mark!("Red"), 0xffd6d6),
    (tr_mark!("Grey"), 0xe8e8e8),
];

/// Saving would replace changes made by hand to the code.
#[derive(Debug)]
pub(super) struct ChangedByHand;

impl std::fmt::Display for ChangedByHand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(tr!(
            "Someone changed this file by hand. Click again to replace those changes."
        ))
    }
}

impl std::error::Error for ChangedByHand {}

pub(super) struct TableCreator {
    /// Saving was asked once already, and the changes by hand may go.
    overwrites_changes: bool,
    cells: Vec<Vec<Entity<InputState>>>,
    header_rows: usize,
    align: Vec<Align>,
    /// Per column, in centimetres, as typed.
    widths: Vec<Entity<InputState>>,
    spans: Vec<Span>,
    fills: Vec<Fill>,
    lines: Lines,
    long: bool,
    /// Every option, and the code beside the preview.
    advanced: bool,
    /// The CSV file that the cells come from and follow.
    linked: Option<PathBuf>,
    /// What separates the cells of the linked file.
    delimiter: String,
    /// The imported file, if it is not UTF-8, which Typst needs.
    not_utf8: Option<PathBuf>,
    /// The spreadsheet that the cells come from, through a CSV file. Then
    /// [`Self::linked`] is the spreadsheet.
    sheet: Option<SheetChoice>,
    /// The code as it will be written, in the document's language.
    code: SharedString,
    /// The cell with the caret, which merging and colours are for.
    current: Option<(usize, usize)>,
    notes: Entity<InputState>,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    preview: Option<Arc<RenderImage>>,
    /// What the document's language cannot show.
    lost: Vec<String>,
    pub(super) problem: Option<SharedString>,
    language: Language,
    compiler: Option<Compiler>,
    previewing: Option<Task<()>>,
    subscriptions: Vec<Subscription>,
}

impl TableCreator {
    pub(super) fn new(
        table: &Table,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let caption = text_input(
            &table.caption,
            tr!("Such as “Results of the survey”"),
            window,
            cx,
        );
        let label = text_input(&table.label, tr!("Such as tab:results"), window, cx);
        let notes = text_input(
            &table.notes,
            tr!("Such as where the numbers come from"),
            window,
            cx,
        );
        let subscriptions = [&caption, &label, &notes]
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                })
            })
            .into();
        let mut creator = Self {
            overwrites_changes: false,
            cells: Vec::new(),
            header_rows: table.header_rows,
            align: table.align.clone(),
            widths: Vec::new(),
            spans: table.spans.clone(),
            fills: table.fills.clone(),
            lines: table.lines,
            long: table.long,
            advanced: is_advanced(table),
            linked: (!table.source.is_empty()).then(|| PathBuf::from(&table.source)),
            delimiter: table.delimiter.clone(),
            not_utf8: None,
            sheet: None,
            code: SharedString::default(),
            current: None,
            notes,
            caption,
            label,
            preview: None,
            lost: Vec::new(),
            problem: None,
            language,
            compiler: None,
            previewing: None,
            subscriptions,
        };
        if let Some(from) = &table.sheet {
            let workbook = PathBuf::from(&from.workbook);
            creator.sheet = Some(SheetChoice::new(
                &workbook,
                from,
                (!table.source.is_empty()).then(|| PathBuf::from(&table.source)),
                window,
                cx,
            ));
            creator.linked = Some(workbook);
        }
        // A linked table starts from what its file holds now.
        let fresh = match &creator.sheet {
            Some(sheet) => sheet.read(cx).ok(),
            None => creator
                .linked
                .as_ref()
                .and_then(|it| read_cells(it).ok())
                .map(|(rows, delimiter)| {
                    creator.delimiter = delimiter;
                    rows
                }),
        };
        let fresh = fresh.filter(|it| !it.is_empty());
        creator.not_utf8 = (creator.linked.clone())
            .filter(|_| creator.sheet.is_none())
            .filter(|it| fs::read(it).is_ok_and(|bytes| !crate::table::decode(&bytes).1));
        let rows = fresh.as_ref().unwrap_or(&table.rows);
        let columns = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(1)
            .clamp(1, MAX_COLUMNS);
        for row in rows.iter().take(MAX_ROWS) {
            let row = (0..columns).map(|column| row.get(column).map_or("", String::as_str));
            let row: Vec<_> = row.collect();
            creator.push_row(&row, window, cx);
        }
        for column in 0..columns {
            let width = table
                .width_of(column)
                .map_or(String::new(), |it| it.to_string());
            let input = creator.width_input(&width, window, cx);
            creator.widths.push(input);
        }
        creator.refresh(cx);
        creator
    }

    pub(super) fn table(&self, cx: &App) -> Table {
        let rows = self.cells.iter().map(|row| {
            let cells = row.iter().map(|it| it.read(cx).value().to_string());
            cells.collect()
        });
        let rows = without_empty_ends(rows.collect());
        let columns = rows.first().map_or(1, Vec::len);
        let mut align = self.align.clone();
        align.truncate(columns);
        // Only what is not on the left needs saying.
        while align.last() == Some(&Align::Left) {
            align.pop();
        }
        let height = rows.len();
        let mut widths: Vec<_> = self.widths[..columns.min(self.widths.len())]
            .iter()
            .map(|it| centimetres(&it.read(cx).value()))
            .collect();
        while widths.last() == Some(&None) {
            widths.pop();
        }
        let inside = |row: usize, column: usize| row < height && column < columns;
        Table {
            rows,
            header_rows: self.header_rows.min(self.cells.len()),
            align,
            caption: self.caption.read(cx).value().trim().to_owned(),
            label: self.label.read(cx).value().trim().to_owned(),
            spans: (self.spans.iter())
                .filter(|it| inside(it.row, it.column))
                .copied()
                .collect(),
            fills: (self.fills.iter())
                .filter(|it| inside(it.row, it.column))
                .cloned()
                .collect(),
            lines: self.lines,
            widths,
            notes: self.notes.read(cx).value().trim().to_owned(),
            long: self.long,
            // Absolute here; saving makes it relative to the table's file.
            // For a spreadsheet, saving writes the CSV file and sets it.
            source: match &self.sheet {
                Some(sheet) => (sheet.csv.as_ref())
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned()),
                None => (self.linked.as_ref())
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned()),
            },
            delimiter: match &self.sheet {
                Some(sheet) if sheet.decimal_comma => ";".into(),
                Some(_) => String::new(),
                None if self.linked.is_some() => self.delimiter.clone(),
                None => String::new(),
            },
            sheet: self.sheet.as_ref().map(|it| it.model(cx)),
        }
    }

    /// Where merged cells are, as the table will have them.
    /// The cell with the caret and the size, for tests.
    #[cfg(test)]
    pub(super) fn caret_and_size(&self) -> (Option<(usize, usize)>, (usize, usize)) {
        (self.current, (self.cells.len(), self.columns()))
    }

    #[cfg(test)]
    pub(super) fn put_caret(
        &mut self,
        row: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go_to(row, column, window, cx);
    }

    fn layout(&self) -> Vec<Vec<Place>> {
        let mut table = Table::new(self.cells.len(), self.columns());
        table.header_rows = self.header_rows;
        table.spans = self.spans.clone();
        table.layout()
    }

    /// The cell that the current one is part of.
    fn current_cell(&self) -> Option<(usize, usize)> {
        let (row, column) = self.current?;
        match *self.layout().get(row)?.get(column)? {
            Place::Cell { .. } => Some((row, column)),
            Place::Covered { row, column } => Some((row, column)),
        }
    }

    /// Makes the current cell one row or column larger.
    fn merge(&mut self, rows: usize, columns: usize, cx: &mut Context<Self>) {
        let Some((row, column)) = self.current_cell() else {
            return;
        };
        let Place::Cell {
            rows: high,
            columns: wide,
        } = self.layout()[row][column]
        else {
            return;
        };
        let (high, wide) = (high + rows, wide + columns);
        // Merged cells that the larger one covers come apart.
        self.spans.retain(|it| {
            let is_inside =
                (row..row + high).contains(&it.row) && (column..column + wide).contains(&it.column);
            !is_inside
        });
        self.spans.push(Span {
            row,
            column,
            rows: high,
            columns: wide,
        });
        self.refresh(cx);
    }

    fn split(&mut self, cx: &mut Context<Self>) {
        if let Some((row, column)) = self.current_cell() {
            self.spans.retain(|it| (it.row, it.column) != (row, column));
            self.refresh(cx);
        }
    }

    fn colour(&mut self, color: Option<u32>, cx: &mut Context<Self>) {
        let Some((row, column)) = self.current_cell() else {
            return;
        };
        self.fills.retain(|it| (it.row, it.column) != (row, column));
        if let Some(color) = color {
            let color = format!("#{color:06x}");
            self.fills.push(Fill { row, column, color });
        }
        self.refresh(cx);
    }

    fn width_input(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = text_input(text, tr!("Width, cm"), window, cx);
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refresh(cx);
            }
        });
        self.subscriptions.push(subscription);
        input
    }

    fn columns(&self) -> usize {
        self.cells.first().map_or(0, Vec::len)
    }

    fn push_row(&mut self, texts: &[&str], window: &mut Window, cx: &mut Context<Self>) {
        let row: Vec<_> = texts
            .iter()
            .map(|text| self.cell(text, window, cx))
            .collect();
        self.cells.push(row);
    }

    fn cell(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text.to_owned()));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.typed(input, window, cx),
                InputEvent::Focus => {
                    this.current = this.cells.iter().enumerate().find_map(|(row, cells)| {
                        let column = cells.iter().position(|it| it == input)?;
                        Some((row, column))
                    });
                    cx.notify();
                }
                _ => {}
            },
        );
        self.subscriptions.push(subscription);
        input
    }

    /// Text with tabs or lines in it, as a spreadsheet copies its cells, is
    /// spread over the cells from this one on.
    fn typed(&mut self, input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        let value = input.read(cx).value().to_string();
        if value.contains(['\t', '\n']) {
            let place = self.cells.iter().enumerate().find_map(|(row, cells)| {
                let column = cells.iter().position(|it| it == input)?;
                Some((row, column))
            });
            if let Some((row, column)) = place {
                let rows: Vec<Vec<String>> = value
                    .trim_end_matches(['\n', '\r'])
                    .split('\n')
                    .map(|line| {
                        line.trim_end_matches('\r')
                            .split('\t')
                            .map(str::to_owned)
                            .collect()
                    })
                    .collect();
                self.fill(row, column, &rows, window, cx);
            }
        }
        self.refresh(cx);
    }

    /// Puts `rows` into the grid from `row` and `column` on, growing it.
    fn fill(
        &mut self,
        row: usize,
        column: usize,
        rows: &[Vec<String>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let height = (row + rows.len()).min(MAX_ROWS);
        let width = rows.iter().map(|it| column + it.len()).max().unwrap_or(0);
        self.resize(
            height.max(self.cells.len()),
            width.clamp(self.columns(), MAX_COLUMNS),
            window,
            cx,
        );
        let cut = rows.len() > height - row || width > MAX_COLUMNS;
        for (offset, texts) in rows.iter().take(height - row).enumerate() {
            for (index, text) in texts
                .iter()
                .enumerate()
                .take(MAX_COLUMNS.saturating_sub(column))
            {
                let input = self.cells[row + offset][column + index].clone();
                input.update(cx, |it, cx| {
                    it.set_value(text.trim().to_owned(), window, cx)
                });
            }
        }
        self.problem = cut.then(|| {
            tr!(
                "Only {rows} rows and {columns} columns fit; larger tables are better kept in a data file",
                rows = MAX_ROWS,
                columns = MAX_COLUMNS
            )
            .into()
        });
    }

    fn resize(&mut self, rows: usize, columns: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (rows, columns) = (rows.clamp(1, MAX_ROWS), columns.clamp(1, MAX_COLUMNS));
        self.cells.truncate(rows);
        for index in 0..self.cells.len() {
            self.cells[index].truncate(columns);
            while self.cells[index].len() < columns {
                let cell = self.cell("", window, cx);
                self.cells[index].push(cell);
            }
        }
        while self.cells.len() < rows {
            self.push_row(&vec![""; columns], window, cx);
        }
        self.align.resize(columns, Align::Left);
        self.widths.truncate(columns);
        while self.widths.len() < columns {
            let input = self.width_input("", window, cx);
            self.widths.push(input);
        }
        self.refresh(cx);
    }

    /// The row and column of the caret, or else the last ones.
    fn caret(&self) -> (usize, usize) {
        let last = (
            self.cells.len().saturating_sub(1),
            self.columns().saturating_sub(1),
        );
        self.current.unwrap_or(last)
    }

    /// Puts the caret into a cell.
    fn go_to(&mut self, row: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.cells.get(row).and_then(|it| it.get(column)) {
            input.update(cx, |it, cx| it.focus(window, cx));
            self.current = Some((row, column));
            cx.notify();
        }
    }

    /// Enter goes down, or up with Shift, as in a spreadsheet. Below the
    /// last row, a new one comes.
    fn go_down(&mut self, rows: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((row, column)) = self.current else {
            return;
        };
        let Some(next) = row.checked_add_signed(rows) else {
            return;
        };
        if next == self.cells.len() && next < MAX_ROWS && self.linked.is_none() {
            self.insert_row(next, window, cx);
        }
        self.go_to(next, column, window, cx);
    }

    /// Tab goes right, then on to the next row; Shift+Tab goes back.
    fn go_across(&mut self, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((row, column)) = self.current else {
            return;
        };
        let columns = self.columns();
        let (row, column) = match (is_back, column) {
            (true, 0) if row == 0 => return,
            (true, 0) => (row - 1, columns - 1),
            (true, _) => (row, column - 1),
            (false, _) if column + 1 < columns => (row, column + 1),
            (false, _) => {
                if row + 1 == self.cells.len() {
                    if row + 1 >= MAX_ROWS || self.linked.is_some() {
                        return;
                    }
                    self.insert_row(row + 1, window, cx);
                }
                (row + 1, 0)
            }
        };
        self.go_to(row, column, window, cx);
    }

    /// A new, empty row at `at`.
    fn insert_row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.cells.len() >= MAX_ROWS {
            return;
        }
        let at = at.min(self.cells.len());
        let row: Vec<_> = (0..self.columns())
            .map(|_| self.cell("", window, cx))
            .collect();
        self.cells.insert(at, row);
        shift_spans(&mut self.spans, at, true, true);
        shift_fills(&mut self.fills, at, true, true);
        if at < self.header_rows {
            self.header_rows += 1;
        }
        self.refresh(cx);
    }

    fn remove_row(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.cells.len() <= 1 || at >= self.cells.len() {
            return;
        }
        self.cells.remove(at);
        shift_spans(&mut self.spans, at, true, false);
        shift_fills(&mut self.fills, at, true, false);
        if at < self.header_rows {
            self.header_rows -= 1;
        }
        self.current = self
            .current
            .map(|(row, column)| (row.min(self.cells.len() - 1), column));
        self.refresh(cx);
    }

    fn insert_column(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.columns() >= MAX_COLUMNS {
            return;
        }
        let at = at.min(self.columns());
        for index in 0..self.cells.len() {
            let cell = self.cell("", window, cx);
            self.cells[index].insert(at, cell);
        }
        let width = self.width_input("", window, cx);
        self.widths.insert(at.min(self.widths.len()), width);
        self.align.resize(self.columns() - 1, Align::Left);
        self.align.insert(at, Align::Left);
        shift_spans(&mut self.spans, at, false, true);
        shift_fills(&mut self.fills, at, false, true);
        self.refresh(cx);
    }

    fn remove_column(&mut self, at: usize, cx: &mut Context<Self>) {
        let columns = self.columns();
        if columns <= 1 || at >= columns {
            return;
        }
        for row in &mut self.cells {
            row.remove(at);
        }
        if at < self.widths.len() {
            self.widths.remove(at);
        }
        if at < self.align.len() {
            self.align.remove(at);
        }
        shift_spans(&mut self.spans, at, false, false);
        shift_fills(&mut self.fills, at, false, false);
        self.current = self
            .current
            .map(|(row, column)| (row, column.min(columns - 2)));
        self.refresh(cx);
    }

    fn cycle_align(&mut self, column: usize, cx: &mut Context<Self>) {
        self.align
            .resize(self.columns().max(column + 1), Align::Left);
        self.align[column] = match self.align[column] {
            Align::Left => Align::Center,
            Align::Center => Align::Right,
            Align::Right if self.advanced => Align::Decimal,
            Align::Right => Align::Left,
            Align::Decimal => Align::Left,
        };
        self.refresh(cx);
    }

    fn set_header_rows(&mut self, rows: usize, cx: &mut Context<Self>) {
        self.header_rows = rows.min(self.cells.len());
        self.refresh(cx);
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = answer.await else {
                return;
            };
            let Some(file) = files.into_iter().next() else {
                return;
            };
            if crate::workbook::is_workbook(&file) {
                this.update_in(cx, |this, window, cx| {
                    this.import_workbook(file, window, cx)
                })
                .ok();
                return;
            }
            let read = fs::read(&file)
                .map_err(anyhow::Error::from)
                .and_then(|it| crate::table::Table::read(&it));
            this.update_in(cx, |this, window, cx| match read {
                Ok(table) => {
                    let rows = table.cells();
                    this.not_utf8 = (!table.is_utf8()).then(|| file.clone());
                    this.sheet = None;
                    this.linked = None;
                    this.delimiter = delimiter_name(table.delimiter());
                    this.resize(1, 1, window, cx);
                    this.cells[0][0].update(cx, |it, cx| it.set_value("", window, cx));
                    this.fill(0, 0, &rows, window, cx);
                    // The table follows its file, until unlinked.
                    if this.problem.is_none() {
                        this.linked = Some(file.clone());
                    }
                    cx.notify();
                }
                Err(error) => {
                    this.problem = Some(
                        tr!(
                            "Nothing imported: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into(),
                    );
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Which sheet, which cells, and the decimal sign, for a table from a
    /// spreadsheet; and what is not taken over.
    fn sheet_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let sheet = self.sheet.as_ref()?;
        let mut sheets = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_1()
            .child(tr!("Sheet"));
        for (index, name) in sheet.sheets.iter().enumerate() {
            let chosen = *name == sheet.sheet;
            let name = name.clone();
            sheets = sheets.child(
                Button::new(("sheet", index))
                    .small()
                    .outline()
                    .label(name.clone())
                    .selected(chosen)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(sheet) = &mut this.sheet {
                            sheet.sheet = name.clone();
                        }
                        this.read_sheet(window, cx);
                    })),
            );
        }
        let decimal = button(
            "decimal-sign",
            if sheet.decimal_comma {
                tr!("Decimal comma")
            } else {
                tr!("Decimal point")
            },
            true,
            cx,
            |this, window, cx| {
                if let Some(sheet) = &mut this.sheet {
                    sheet.decimal_comma = !sheet.decimal_comma;
                }
                this.read_sheet(window, cx);
            },
        )
        .tooltip(tr!(
            "How numbers are written in the table. With a comma, the CSV file that Ream writes separates its cells with semicolons."
        ));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_sm()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(sheets)
                        .child(tr!("Cells"))
                        .child(
                            div().w(px(140.)).child(
                                Input::new(&sheet.cells)
                                    .aria_label(tr!("Cells"))
                                    .small(),
                            ),
                        )
                        .child(decimal),
                )
                .child(div().text_color(cx.theme().muted_foreground).child(tr!(
                    "Values only: a formula shows the value that was saved last. Number formats, merged cells and colours are not taken over. Ream writes the cells to a CSV file in the project and never changes the spreadsheet."
                ))),
        )
    }

    fn convert_to_utf8(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.not_utf8.take() else {
            return;
        };
        if let Err(error) = crate::table::convert_to_utf8(&file) {
            self.problem = Some(
                tr!(
                    "Not converted: {error}",
                    error = crate::problem::explain(&error)
                )
                .into(),
            );
            self.not_utf8 = Some(file);
        }
        cx.notify();
    }

    /// Links the table to the first sheet of a spreadsheet.
    fn import_workbook(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let sheets = match crate::workbook::sheets(&file) {
            Ok(sheets) if !sheets.is_empty() => sheets,
            Ok(_) => {
                self.problem = Some(tr!("Nothing imported: it has no sheets").into());
                return cx.notify();
            }
            Err(error) => {
                self.problem = Some(
                    tr!(
                        "Nothing imported: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                );
                return cx.notify();
            }
        };
        let from = FromSheet {
            workbook: file.to_string_lossy().into_owned(),
            sheet: sheets[0].clone(),
            range: String::new(),
            // As numbers are written in the language of Ream.
            decimal_comma: ream_i18n::decimal(0.5, 1).contains(','),
        };
        let mut sheet = SheetChoice::new(&file, &from, None, window, cx);
        sheet.sheets = sheets;
        self.not_utf8 = None;
        self.linked = Some(file);
        self.sheet = Some(sheet);
        self.read_sheet(window, cx);
    }

    /// Fills the grid from the chosen cells of the spreadsheet.
    fn read_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        match sheet.read(cx) {
            Ok(rows) => {
                self.problem = None;
                self.resize(1, 1, window, cx);
                self.cells[0][0].update(cx, |it, cx| it.set_value("", window, cx));
                self.fill(0, 0, &rows, window, cx);
            }
            Err(error) => {
                self.problem = Some(
                    tr!(
                        "Cannot read the spreadsheet: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                );
            }
        }
        self.refresh(cx);
    }

    /// Follows the table with the preview, once typing pauses.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.previewing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            this.update(cx, |this, cx| {
                this.show_preview(cx);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The preview is always made from the Typst code, which is quick; the
    /// LaTeX code says the same with the same lines.
    fn show_preview(&mut self, cx: &mut Context<Self>) {
        let mut table = self.table(cx);
        if let Some(linked) = &self.linked {
            // As it will read, but the preview cannot reach the file.
            let linked = match &self.sheet {
                Some(sheet) => sheet.csv_name(),
                None => linked.clone(),
            };
            table.source = linked
                .file_name()
                .map_or(String::new(), |it| it.to_string_lossy().into_owned());
        }
        let written = table.write(self.language);
        self.lost = written.lost;
        self.code = written.text.into();
        table.source.clear();
        let code = table.write(Language::Typst).text;
        let main = env::temp_dir().join("ream-table-preview.typ");
        if self.compiler.is_none() {
            self.compiler = Compiler::new(&env::temp_dir(), &main).ok();
        }
        let Some(compiler) = &mut self.compiler else {
            return;
        };
        let page = "#set page(width: auto, height: auto, margin: 8pt)\n";
        let output = compiler.compile(&[(main, format!("{page}{code}"))]);
        let image = output
            .pdf
            .and_then(|pdf| render_pages(pdf, 2.0).ok())
            .and_then(|pages| pages.into_iter().next());
        if let Some(image) = image {
            self.preview = Some(to_image(image));
        }
    }
}

/// A spreadsheet could not be read, perhaps because it is being saved.
#[derive(Debug)]
struct WorkbookBusy(anyhow::Error, PathBuf);

impl std::fmt::Display for WorkbookBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.0)
    }
}

impl std::error::Error for WorkbookBusy {}

enum Followed {
    NotLinked,
    Written,
    ChangedByHand,
}

/// Writes `file` again if its table is linked to one of `changed`.
fn follow_linked(file: &TextFile, text: &str, changed: &[PathBuf]) -> Result<Followed> {
    let Ok(opened) = ream_creators::open(text) else {
        return Ok(Followed::NotLinked);
    };
    let Ok(mut table) = opened.model::<Table>() else {
        return Ok(Followed::NotLinked);
    };
    if table.source.is_empty() {
        return Ok(Followed::NotLinked);
    }
    let folder = file.path().parent().unwrap_or(Path::new(""));
    let source = folder.join(&table.source);
    let source = source.canonicalize().unwrap_or(source);
    let mut is_changed = changed.contains(&source);
    if let Some(from) = &table.sheet {
        let workbook = folder.join(&from.workbook);
        let workbook = workbook.canonicalize().unwrap_or(workbook);
        if changed.contains(&workbook) {
            // Typst reads the CSV file, also when the table's own file was
            // changed by hand.
            let rows =
                read_sheet(from, &workbook).map_err(|error| WorkbookBusy(error, workbook))?;
            let text = crate::workbook::to_csv(&rows, from.decimal_comma)?;
            if fs::read_to_string(&source).ok().as_deref() != Some(text.as_str()) {
                fs::write(&source, text)?;
            }
            is_changed = true;
        }
    }
    if !is_changed {
        return Ok(Followed::NotLinked);
    }
    if opened.is_changed_by_hand {
        return Ok(Followed::ChangedByHand);
    }
    let (rows, delimiter) = read_cells(&source)?;
    if rows == table.rows && delimiter == table.delimiter {
        return Ok(Followed::NotLinked);
    }
    table.rows = rows;
    table.delimiter = delimiter;
    let written = ream_creators::write(&table, opened.language, "../packages.typ")?;
    file.save(&written.text)?;
    Ok(Followed::Written)
}

/// Which sheet and cells of a spreadsheet a table shows, as chosen.
struct SheetChoice {
    workbook: PathBuf,
    sheets: Vec<String>,
    sheet: String,
    /// Such as `A1:D20`.
    cells: Entity<InputState>,
    decimal_comma: bool,
    /// The CSV file that it was written to before, if it was.
    csv: Option<PathBuf>,
    _changes: Subscription,
}

impl SheetChoice {
    fn new(
        workbook: &Path,
        from: &FromSheet,
        csv: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<TableCreator>,
    ) -> Self {
        let cells = text_input(&from.range, tr!("All, or such as A1:D20"), window, cx);
        let changes = cx.subscribe_in(&cells, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::Change = event {
                this.read_sheet(window, cx);
            }
        });
        let sheets = crate::workbook::sheets(workbook).unwrap_or_else(|_| vec![from.sheet.clone()]);
        Self {
            workbook: workbook.to_path_buf(),
            sheets,
            sheet: from.sheet.clone(),
            cells,
            decimal_comma: from.decimal_comma,
            csv,
            _changes: changes,
        }
    }

    fn model(&self, cx: &App) -> FromSheet {
        FromSheet {
            workbook: self.workbook.to_string_lossy().into_owned(),
            sheet: self.sheet.clone(),
            range: self.cells.read(cx).value().trim().to_owned(),
            decimal_comma: self.decimal_comma,
        }
    }

    fn read(&self, cx: &App) -> Result<Vec<Vec<String>>> {
        read_sheet(&self.model(cx), &self.workbook)
    }

    /// The CSV file it is written to, or will be.
    fn csv_name(&self) -> PathBuf {
        self.csv
            .clone()
            .unwrap_or_else(|| PathBuf::from(csv_name(&self.workbook, &self.sheet)))
    }
}

/// The cells of `from`, whose spreadsheet is at `workbook`.
pub(super) fn read_sheet(from: &FromSheet, workbook: &Path) -> Result<Vec<Vec<String>>> {
    let cells = crate::workbook::Cells::parse(&from.range)?;
    crate::workbook::read(workbook, &from.sheet, cells, from.decimal_comma)
}

/// `survey-Results.csv` for the sheet `Results` of `survey.xlsx`.
pub(super) fn csv_name(workbook: &Path, sheet: &str) -> String {
    let stem = workbook
        .file_stem()
        .map_or("sheet".into(), |it| it.to_string_lossy());
    let sheet: String = sheet
        .chars()
        .map(|it| {
            if it.is_alphanumeric() || "-_".contains(it) {
                it
            } else {
                '-'
            }
        })
        .collect();
    format!("{stem}-{sheet}.csv")
}

/// The cells of a CSV or TSV file, and what separates them.
fn read_cells(file: &Path) -> Result<(Vec<Vec<String>>, String)> {
    let table = crate::table::Table::read(&fs::read(file)?)?;
    Ok((table.cells(), delimiter_name(table.delimiter())))
}

/// As the model keeps it: empty for the usual comma.
fn delimiter_name(delimiter: char) -> String {
    match delimiter {
        ',' => String::new(),
        other => other.to_string(),
    }
}

/// The table with its source relative to the folder of `file`, where it
/// is written.
pub(super) fn linked_from(table: &Table, file: &Path) -> Table {
    let mut table = table.clone();
    if !table.source.is_empty() {
        let source = PathBuf::from(&table.source);
        let source = source.canonicalize().unwrap_or(source);
        let folder = file.parent().unwrap_or(Path::new(""));
        let folder = folder.canonicalize().unwrap_or(folder.to_path_buf());
        table.source = relative(&folder, &source);
    }
    if let Some(from) = &mut table.sheet
        && Path::new(&from.workbook).is_absolute()
    {
        let workbook = PathBuf::from(&from.workbook);
        let workbook = workbook.canonicalize().unwrap_or(workbook);
        let folder = file.parent().unwrap_or(Path::new(""));
        let folder = folder.canonicalize().unwrap_or(folder.to_path_buf());
        from.workbook = relative(&folder, &workbook);
    }
    table
}

/// Whether the table needs more than the simple options.
fn is_advanced(table: &Table) -> bool {
    !table.spans.is_empty()
        || !table.fills.is_empty()
        || table.lines != Lines::default()
        || table.widths.iter().any(Option::is_some)
        || !table.notes.is_empty()
        || table.long
        || table.align.contains(&Align::Decimal)
}

/// A width as typed, with a point or a comma.
fn centimetres(text: &str) -> Option<f32> {
    let width: f32 = text.trim().replace(',', ".").parse().ok()?;
    (width.is_finite() && width > 0.0).then_some(width.min(100.0))
}

fn text_input(
    text: &str,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<TableCreator>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(text.to_owned())
    })
}

impl Render for TableCreator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (warning, danger) = (theme.warning, theme.danger);
        let buttons = self.render_buttons(cx);
        let cell_buttons = self.render_cell_buttons(cx);

        let field = |name: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(80.)).text_sm().child(name))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).aria_label(name).small()),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(buttons)
            .when(self.advanced, |it| it.child(cell_buttons))
            .child(self.render_grid(cx))
            .child(field(tr!("Caption"), &self.caption))
            .child(field(tr!("Label"), &self.label))
            .when(self.advanced, |it| {
                it.child(field(tr!("Notes"), &self.notes))
            })
            .child(self.render_output(cx))
            .children(
                self.lost
                    .iter()
                    .map(|it| div().text_sm().text_color(warning).child(it.clone())),
            )
            .child(
                bottom(
                    "table-help",
                    vec![
                        tr!("Paste cells from a spreadsheet into a cell to fill the table from there.").into(),
                        tr!(
                            "Enter and the arrow keys go down and up, Tab goes right; past the last row, a new one comes. {insert} inserts.",
                            insert = super::diagram_creator::shortcut("enter")
                        )
                        .into(),
                    ],
                )
                .child(icon_button("advanced", IconName::SlidersHorizontal, tr!("More options"), true, cx, |this, _, cx| {
                    this.advanced = !this.advanced;
                    cx.notify();
                })
                .selected(self.advanced)),
            )
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
            .children(self.sheet_panel(cx))
            .children(self.not_utf8.as_ref().map(|file| {
                let name = file
                    .file_name()
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                div().flex().items_center().flex_wrap()
                    .gap_2()
                    .text_sm()
                    .child(tr!(
                        "{file} is not UTF-8, so Ream read it as Windows-1252. Typst can only read UTF-8.",
                        file = name
                    ))
                    .child(button("utf8", tr!("Convert to UTF-8"), true, cx, |this, _, cx| {
                        this.convert_to_utf8(cx)
                    })
                    .tooltip(tr!("Writes the file again as UTF-8, with the same letters. Excel can save it so too, as “CSV UTF-8”.")))
            }))
    }
}

/// Merged cells follow when a row or column comes in at `at`, or goes
/// from there: across rows if `is_row`, otherwise across columns.
fn shift_spans(spans: &mut Vec<Span>, at: usize, is_row: bool, grows: bool) {
    spans.retain_mut(|span| {
        let (start, length) = if is_row {
            (&mut span.row, &mut span.rows)
        } else {
            (&mut span.column, &mut span.columns)
        };
        if grows {
            if *start >= at {
                *start += 1;
            } else if *start + *length > at {
                *length += 1;
            }
        } else if *start > at {
            *start -= 1;
        } else if *start + *length > at {
            *length -= 1;
        }
        span.rows * span.columns > 1
    });
}

fn shift_fills(fills: &mut Vec<Fill>, at: usize, is_row: bool, grows: bool) {
    fills.retain_mut(|fill| {
        let place = if is_row {
            &mut fill.row
        } else {
            &mut fill.column
        };
        if *place > at || (grows && *place == at) {
            if grows {
                *place += 1;
            } else {
                *place -= 1;
            }
        } else if *place == at {
            return false;
        }
        true
    });
}

/// What a row of the grid is, before it.
fn gutter(text: &'static str, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .w(px(GUTTER))
        .flex_none()
        .text_xs()
        .text_color(color)
        .text_right()
        .pr_1()
        .child(text)
}

fn icon_button(
    id: &'static str,
    icon: IconName,
    label: impl Into<SharedString>,
    is_enabled: bool,
    cx: &mut Context<TableCreator>,
    action: impl Fn(&mut TableCreator, &mut Window, &mut Context<TableCreator>) + 'static,
) -> Button {
    button(id, label, is_enabled, cx, action).icon(icon)
}

fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    is_enabled: bool,
    cx: &mut Context<TableCreator>,
    action: impl Fn(&mut TableCreator, &mut Window, &mut Context<TableCreator>) + 'static,
) -> Button {
    Button::new(id)
        .small()
        .outline()
        .label(label)
        .disabled(!is_enabled)
        .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
}

impl Workspace {
    pub(super) fn ask_for_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status = tr!("Tables can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        self.open_table_creator(&Table::new(3, 3), language, None, window, cx);
    }

    /// Opens what the line at the caret includes in its creator.
    /// Opens a created file again in its creator.
    pub(super) fn edit_created(
        &mut self,
        file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = read_text(&file)
            .map_err(anyhow::Error::from)
            .and_then(|text| ream_creators::open(&text));
        let opened =
            opened.and_then(|opened| self.open_in_creator(&opened, Some(file.clone()), window, cx));
        match opened {
            Ok(()) => {}
            Err(error) => {
                self.status = tr!(
                    "Cannot open {path}: {error}",
                    path = file
                        .file_name()
                        .map_or(String::new(), |it| it.to_string_lossy().into_owned()),
                    error = crate::problem::explain(&error)
                )
                .into();
                cx.notify();
            }
        }
    }

    /// Opens what a creator made in that creator. With a `file` it is saved
    /// back there; without, it goes where the selection is, as a new one.
    pub(super) fn open_in_creator(
        &mut self,
        opened: &ream_creators::Opened,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let language = opened.language;
        if opened.kind == <Plot as ream_creators::Creator>::KIND {
            let mut plot = opened.model::<Plot>()?;
            if let Some(file) = &file {
                plot = super::plot_creator::with_full_paths(plot, file);
            }
            self.open_plot_creator(&plot, language, file, window, cx);
            return Ok(());
        }
        if opened.kind == <ream_creators::figure::Figure as ream_creators::Creator>::KIND {
            let mut figure = opened.model::<ream_creators::figure::Figure>()?;
            if let Some(file) = &file {
                figure = super::figure_creator::with_full_paths(figure, file);
            }
            self.open_figure_creator(&figure, language, file, window, cx);
            return Ok(());
        }
        if opened.kind == <ream_creators::slides::Deck as ream_creators::Creator>::KIND {
            let mut deck = opened.model::<ream_creators::slides::Deck>()?;
            if let Some(file) = &file {
                deck = super::slide_creator::with_full_paths(deck, file);
            }
            self.open_slide_creator(&deck, file, window, cx);
            return Ok(());
        }
        if opened.kind == <ream_creators::page::PageDesign as ream_creators::Creator>::KIND {
            let design = opened.model::<ream_creators::page::PageDesign>()?;
            self.open_page_creator(&design, language, file, window, cx);
            return Ok(());
        }
        if opened.kind == <ream_creators::listing::Listing as ream_creators::Creator>::KIND {
            let listing = opened.model::<ream_creators::listing::Listing>()?;
            self.open_listing_creator(&listing, language, file, window, cx);
            return Ok(());
        }
        if opened.kind == <Diagram as ream_creators::Creator>::KIND {
            let diagram = opened.model::<Diagram>()?;
            self.open_diagram_creator(&diagram, language, file, window, cx);
            return Ok(());
        }
        let mut table = opened.model::<Table>()?;
        if let Some(file) = &file {
            let folder = file.parent().unwrap_or(Path::new(""));
            if !table.source.is_empty() {
                table.source = folder.join(&table.source).to_string_lossy().into_owned();
            }
            if let Some(from) = &mut table.sheet {
                from.workbook = folder.join(&from.workbook).to_string_lossy().into_owned();
            }
        }
        self.open_table_creator(&table, language, file, window, cx);
        Ok(())
    }

    /// The window of the table creator. A table from `file` is saved back
    /// there; a new one goes to a file of its own, included at the caret.
    pub(super) fn open_table_creator(
        &mut self,
        table: &Table,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TableCreator> {
        let creator = cx.new(|cx| TableCreator::new(table, language, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let table = creator.read(cx).table(cx);
                let saved = match &file {
                    None => workspace.update(cx, |it, cx| it.save_table(&table, window, cx)),
                    Some(file) => {
                        let is_sure = creator.read(cx).overwrites_changes;
                        workspace.update(cx, |it, cx| {
                            it.save_table_again(&table, file, is_sure, window, cx)
                        })
                    }
                };
                match saved {
                    Ok(()) => true,
                    Err(error) => {
                        creator.update(cx, |it, cx| {
                            it.overwrites_changes |= error.is::<ChangedByHand>();
                            it.problem = Some(crate::problem::explain(&error).into());
                            cx.notify();
                        });
                        false
                    }
                }
            })
        };
        let opened = creator.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let (save, on_enter) = (save.clone(), save.clone());
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            let finish = save.clone();
            dialog
                .title(tr!("Table"))
                .w(px(760.))
                .child(super::created::finishing(
                    creator.clone(),
                    move |window, cx| finish(window, cx),
                ))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-table")
                                .flex_1()
                                .primary()
                                .label(label)
                                .on_click(move |_, window, cx| {
                                    if save(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
                .on_ok(move |_, window, cx| on_enter(window, cx))
        });
        opened
    }

    /// Writes the created tables that are linked to one of the `changed`
    /// files again, with the cells that it holds now. Tables changed by
    /// hand are left as they are, and the status says so.
    pub(super) fn follow_linked_tables(&mut self, changed: &[PathBuf], cx: &mut Context<Self>) {
        self.follow_linked_tables_again(changed, 0, cx);
    }

    /// As [`Self::follow_linked_tables`]; a spreadsheet that cannot be read,
    /// as while Excel saves or locks it, is tried again a few times.
    fn follow_linked_tables_again(
        &mut self,
        changed: &[PathBuf],
        attempt: u32,
        cx: &mut Context<Self>,
    ) {
        let is_data = |it: &&PathBuf| {
            crate::workbook::is_workbook(it)
                || it.extension().is_some_and(|it| {
                    matches!(
                        it.to_string_lossy().to_ascii_lowercase().as_str(),
                        "csv" | "tsv"
                    )
                })
        };
        let changed: Vec<_> = changed
            .iter()
            .filter(is_data)
            .map(|it| it.canonicalize().unwrap_or(it.clone()))
            .collect();
        let Some(folder) = self.folder.clone().filter(|_| !changed.is_empty()) else {
            return;
        };
        let mut busy = Vec::new();
        for file in super::unneeded::created_files(&folder) {
            let Ok((text_file, text)) = self.open_text(&file, cx) else {
                continue;
            };
            match follow_linked(&text_file, &text, &changed) {
                Ok(Followed::Written | Followed::NotLinked) => {}
                Ok(Followed::ChangedByHand) => {
                    self.status = tr!(
                        "{file} was changed by hand, so it does not follow its data: open it with “Edit table…” to update it",
                        file = file.file_name().map_or(String::new(), |it| it.to_string_lossy().into_owned())
                    )
                    .into();
                    cx.notify();
                }
                Err(error) => {
                    if let Some(WorkbookBusy(_, workbook)) = error.downcast_ref()
                        && attempt < 5
                    {
                        busy.push(workbook.clone());
                        continue;
                    }
                    self.status = crate::problem::explain(&error).into();
                    cx.notify();
                }
            }
        }
        if !busy.is_empty() {
            busy.dedup();
            self.follow_later = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                this.update(cx, |this, cx| {
                    this.follow_linked_tables_again(&busy, attempt + 1, cx)
                })
                .ok();
            }));
        }
    }

    /// Writes a created table back to its file, unless someone changed the
    /// code there by hand and `is_sure` is not set.
    pub(super) fn save_table_again(
        &mut self,
        table: &Table,
        file: &Path,
        is_sure: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let mut table = table.clone();
        self.write_sheet_csv(&mut table)?;
        self.bring_in(std::iter::once(&mut table.source), DATA)?;
        let table = linked_from(&table, file);
        self.save_created_again(&table, file, is_sure, window, cx)
    }

    /// For a table from a spreadsheet: writes its cells to the CSV file
    /// that the table reads, a new one in `data` of the project if it has
    /// none yet, and points the table at it. Paths are absolute here.
    fn write_sheet_csv(&mut self, table: &mut Table) -> Result<()> {
        let Some(from) = &table.sheet else {
            return Ok(());
        };
        let workbook = PathBuf::from(&from.workbook);
        let rows = read_sheet(from, &workbook)?;
        let csv = if table.source.is_empty() {
            let folder = match &self.folder {
                Some(project) => project.join(DATA),
                None => workbook.parent().unwrap_or(Path::new("")).to_path_buf(),
            };
            fs::create_dir_all(&folder)?;
            let name = csv_name(&workbook, &from.sheet);
            let (stem, _) = name.rsplit_once('.').unwrap_or((&name, ""));
            free_name(&folder, stem, "csv")
        } else {
            PathBuf::from(&table.source)
        };
        let text = crate::workbook::to_csv(&rows, from.decimal_comma)?;
        if fs::read_to_string(&csv).ok().as_deref() != Some(text.as_str()) {
            fs::write(&csv, text)?;
        }
        table.source = csv.to_string_lossy().into_owned();
        table.delimiter = if from.decimal_comma {
            ";".into()
        } else {
            String::new()
        };
        table.rows = rows;
        Ok(())
    }

    /// Writes the table to a file of its own, includes it where the caret
    /// is, and offers the packages that it needs.
    pub(super) fn save_table(
        &mut self,
        table: &Table,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let name = name_of(table);
        let mut table = table.clone();
        self.write_sheet_csv(&mut table)?;
        self.bring_in(std::iter::once(&mut table.source), DATA)?;
        self.save_created(FOLDER, &name, &table, linked_from, window, cx)
            .map(|_| ())
    }

    /// Adds what the main file lacks of `needs` to its preamble, and says so.
    /// Undo takes it back, as any other change.
    pub(super) fn offer_packages(
        &mut self,
        main: &Path,
        needs: &[ream_creators::Need],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Once the document has the include line, which takes a moment.
        let (main, needs) = (main.to_path_buf(), needs.to_vec());
        let workspace = cx.entity();
        window.defer(cx, move |window, cx| {
            workspace.update(cx, |it, cx| it.add_packages(&main, &needs, window, cx));
        });
    }

    fn add_packages(
        &mut self,
        main: &Path,
        needs: &[ream_creators::Need],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((file, plan)) = self.packages_plan(main, needs, cx) else {
            return;
        };
        if !plan.clashes.is_empty() {
            self.status = plan.clashes.join("; ").into();
            cx.notify();
        }
        if plan.is_empty() {
            return;
        }
        let new = imports::latex::apply(&file.text, &plan);
        if let Err(error) = self.change_text(&file, &new, window, cx) {
            self.status = tr!(
                "Not changed: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
            return cx.notify();
        }
        if plan.clashes.is_empty() {
            let name = main
                .file_name()
                .map_or(String::new(), |it| it.to_string_lossy().into_owned());
            self.status = tr!("Added the packages it needs to {file}", file = name).into();
        }
        // LaTeX builds again with the packages, once the document has them.
        let workspace = cx.entity();
        window.defer(cx, move |_, cx| {
            workspace.update(cx, |it, cx| it.refresh_previews(true, |_| true, cx));
        });
        cx.notify();
    }
}

/// Rows and columns that are empty at the end are left over from the grid.
fn without_empty_ends(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let is_empty = |text: &String| text.trim().is_empty();
    while rows.len() > 1 && rows.last().is_some_and(|row| row.iter().all(is_empty)) {
        rows.pop();
    }
    let used = rows
        .iter()
        .map(|row| {
            row.iter()
                .rposition(|it| !is_empty(it))
                .map_or(0, |it| it + 1)
        })
        .max()
        .unwrap_or(0)
        .max(1);
    for row in &mut rows {
        row.truncate(used);
    }
    rows
}

impl Workspace {
    /// The main file as it is now, and what it lacks of `needs`.
    fn packages_plan(
        &self,
        main: &Path,
        needs: &[ream_creators::Need],
        cx: &App,
    ) -> Option<(ProjectText, imports::latex::Plan)> {
        let texts = self.project_texts(cx);
        let main_text = texts.iter().find(|it| it.path == main)?;
        let folder = main.parent().unwrap_or(main).to_path_buf();
        let read = |name: &str| {
            let path = folder.join(name);
            texts
                .iter()
                .find(|it| it.path == path)
                .map(|it| it.text.clone())
                .or_else(|| read_text(&path).ok())
        };
        let plan = imports::latex::plan(&main_text.text, needs, &read);
        Some((main_text.clone(), plan))
    }
}

pub(super) fn creator_language(path: &Path) -> Option<Language> {
    match language_of(path) {
        "latex" => Some(Language::Latex),
        "typst" => Some(Language::Typst),
        _ => None,
    }
}

/// A file name from the label or the caption, such as `results`.
pub(super) fn name_of(table: &Table) -> String {
    name_from(&table.label, &table.caption, "table")
}

/// A file name from a label, else a caption, else `fallback`.
pub(super) fn name_from(label: &str, caption: &str, fallback: &str) -> String {
    let label = label.rsplit(':').next().unwrap_or_default();
    let source = if label.is_empty() { caption } else { label };
    let mut name = String::new();
    for char in source.chars().flat_map(char::to_lowercase) {
        if char.is_ascii_alphanumeric() {
            name.push(char);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
        if name.len() >= 30 {
            break;
        }
    }
    let name = name.trim_end_matches('-');
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name.to_owned()
    }
}

/// `folder/name.ending`, or with a number if that is taken.
pub(super) fn free_name(folder: &Path, name: &str, ending: &str) -> PathBuf {
    let mut path = folder.join(format!("{name}.{ending}"));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{name}-{number}.{ending}"));
        number += 1;
    }
    path
}

/// `to` as seen from `from`, with forward slashes, as both languages want.
pub(super) fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = from[common..]
        .iter()
        .filter(|it| matches!(it, Component::Normal(_)));
    let parts = up.map(|_| "..".to_owned()).chain(
        to[common..]
            .iter()
            .map(|it| it.as_os_str().to_string_lossy().into_owned()),
    );
    parts.collect::<Vec<_>>().join("/")
}

/// The parts of the window.
impl TableCreator {
    /// What changes the whole table: rows, columns, the header, importing,
    /// and with more options its lines and pages.
    fn render_buttons(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let border = theme.border;
        let (rows, columns) = (self.cells.len(), self.columns());
        toolbar()
            .child(
                group(border)
                    .child(
                icon_button(
                    "add-row",
                    IconName::BetweenHorizontalStart,
                    tr!("Add row"),
                    rows < MAX_ROWS,
                    cx,
                    |this, window, cx| {
                        let (row, column) = this.caret();
                        this.insert_row(row + 1, window, cx);
                        this.go_to(row + 1, column, window, cx);
                    },
                )
                .tooltip(tr!("Below the cell with the caret")),
            )
                    .child(
                icon_button("remove-row", IconName::Minus, tr!("Remove row"), rows > 1, cx, |this, _, cx| {
                    this.remove_row(this.caret().0, cx)
                })
                .tooltip(tr!("The row with the caret")),
            ),
            )
            .child(
                group(border)
                    .child(
                icon_button(
                    "add-column",
                    IconName::BetweenVerticalStart,
                    tr!("Add column"),
                    columns < MAX_COLUMNS,
                    cx,
                    |this, window, cx| {
                        let (row, column) = this.caret();
                        this.insert_column(column + 1, window, cx);
                        this.go_to(row, column + 1, window, cx);
                    },
                )
                .tooltip(tr!("Right of the cell with the caret")),
            )
                    .child(
                icon_button("remove-column", IconName::Minus, tr!("Remove column"), columns > 1, cx, |this, _, cx| {
                    this.remove_column(this.caret().1, cx)
                })
                .tooltip(tr!("The column with the caret")),
            ),
            )
            .child(group(border).child(icon_button(
                "header",
                IconName::Heading,
                trn!(self.header_rows, "{n} header row", "{n} header rows"),
                true,
                cx,
                move |this, _, cx| {
                    let next = (this.header_rows + 1) % 3;
                    this.set_header_rows(next, cx)
                },
            )))
            .child(
                group(border)
                    .child(icon_button(
                "import",
                IconName::FileUp,
                tr!("Import CSV or spreadsheet…"),
                true,
                cx,
                |this, window, cx| this.import(window, cx),
            ))
                    .when_some(self.linked.as_ref(), |it, linked| {
                let name = linked
                    .file_name()
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                it.child(
                    icon_button("unlink", IconName::Unlink, tr!("Linked to {file}", file = name), true, cx, |this, _, cx| {
                        this.linked = None;
                        this.sheet = None;
                        this.refresh(cx);
                    })
                    .selected(true)
                    .tooltip(tr!(
                        "The cells come from this file and follow it when it changes. Click to type them here instead."
                    )),
                )
            }),
            )
            .when(self.advanced, |it| it.child(group(border).child(icon_button(
                    "lines",
                    IconName::Grid3x3,
                    match self.lines {
                        Lines::Booktabs => tr!("Lines above and below"),
                        Lines::Grid => tr!("Lines around every cell"),
                        Lines::None => tr!("No lines"),
                    },
                    true,
                    cx,
                    |this, _, cx| {
                        this.lines = match this.lines {
                            Lines::Booktabs => Lines::Grid,
                            Lines::Grid => Lines::None,
                            Lines::None => Lines::Booktabs,
                        };
                        this.refresh(cx);
                    },
                ))
                .child(
                    icon_button(
                        "long",
                        IconName::Rows3,
                        tr!("Over several pages"),
                        true,
                        cx,
                        |this, _, cx| {
                            this.long = !this.long;
                            this.refresh(cx);
                        },
                    )
                    .selected(self.long),
                )))
    }

    /// What changes the cell with the caret: merging and colours.
    fn render_cell_buttons(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let (rows, columns) = (self.cells.len(), self.columns());
        let layout = self.layout();
        let current = self.current_cell();
        let has_cell = current.is_some();
        let (can_merge_right, can_merge_down, is_merged) = match current {
            Some((row, column)) => match layout[row][column] {
                Place::Cell {
                    rows: high,
                    columns: wide,
                } => {
                    let header = self.header_rows.min(rows);
                    let end = if row < header { header } else { rows };
                    (column + wide < columns, row + high < end, high * wide > 1)
                }
                Place::Covered { .. } => (false, false, false),
            },
            None => (false, false, false),
        };
        let swatches = FILLS.iter().map(|&(name, color)| {
            Button::new(("fill", color as usize))
                .small()
                .outline()
                .disabled(!has_cell)
                .tooltip(ream_i18n::translation(name).unwrap_or(name))
                .child(div().size(px(12.)).rounded_sm().bg(gpui_kit::rgb(color)))
                .on_click(cx.listener(move |this, _, _, cx| this.colour(Some(color), cx)))
        });
        let swatches: Vec<_> = swatches.collect();
        toolbar()
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr!("Cell with the caret:")),
            )
            .child(
                group(border)
                    .child(icon_button(
                        "merge-right",
                        IconName::TableCellsMerge,
                        tr!("Merge right"),
                        can_merge_right,
                        cx,
                        |this, _, cx| this.merge(0, 1, cx),
                    ))
                    .child(icon_button(
                        "merge-down",
                        IconName::TableCellsMerge,
                        tr!("Merge down"),
                        can_merge_down,
                        cx,
                        |this, _, cx| this.merge(1, 0, cx),
                    ))
                    .child(icon_button(
                        "split",
                        IconName::TableCellsSplit,
                        tr!("Split"),
                        is_merged,
                        cx,
                        |this, _, cx| this.split(cx),
                    )),
            )
            .child(group(border).children(swatches).child(icon_button(
                "no-fill",
                IconName::Eraser,
                tr!("No colour"),
                has_cell,
                cx,
                |this, _, cx| this.colour(None, cx),
            )))
    }

    /// The cells to type in, with the alignment and width of each column,
    /// moving like a spreadsheet.
    fn render_grid(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let header_background = theme.muted;
        let columns = self.columns();
        let aligns = (0..columns).map(|column| {
            let (icon, label) = match self.align.get(column).copied().unwrap_or_default() {
                Align::Left => (IconName::TextAlignStart, tr!("Left")),
                Align::Center => (IconName::TextAlignCenter, tr!("Centred")),
                Align::Right => (IconName::TextAlignEnd, tr!("Right")),
                Align::Decimal => (IconName::DecimalsArrowRight, tr!("At the point")),
            };
            Button::new(("align", column))
                .w(px(CELL))
                .small()
                .ghost()
                .icon(icon)
                .label(label)
                .tooltip(tr!(
                    "Alignment of this column. Click to change it. “At the point” lines numbers up at their decimal point."
                ))
                .on_click(cx.listener(move |this, _, _, cx| this.cycle_align(column, cx)))
        });
        let aligns: Vec<_> = aligns.collect();
        let widths: Vec<_> = (self.widths.iter().enumerate())
            .map(|(column, input)| {
                let label = tr!("Width of column {column}", column = column + 1);
                div()
                    .w(px(CELL))
                    .child(Input::new(input).aria_label(label).small())
            })
            .collect();
        let layout = self.layout();
        let accent = theme.primary;
        let (field, field_border) = (theme.background, theme.input);
        let caret = self.current;
        let is_linked = self.linked.is_some();
        let fill_of = |row: usize, column: usize| {
            let fill = self
                .fills
                .iter()
                .rev()
                .find(|it| (it.row, it.column) == (row, column))?;
            u32::from_str_radix(fill.color.trim_start_matches('#'), 16).ok()
        };
        let grid = self.cells.iter().enumerate().map(|(index, row)| {
            let is_header = index < self.header_rows;
            let layout = &layout;
            let cells = row.iter().enumerate().map(move |(column, input)| {
                let place = layout[index][column];
                let is_covered = matches!(place, Place::Covered { .. });
                let is_merged =
                    matches!(place, Place::Cell { rows, columns } if rows * columns > 1);
                div()
                    .w(px(CELL))
                    .rounded_md()
                    // A field to type in, also on a dark theme.
                    .bg(field)
                    .border_1()
                    .border_color(field_border)
                    .hover(|it| it.border_color(accent))
                    .when(caret == Some((index, column)), |it| it.border_color(accent))
                    .when_some(fill_of(index, column), |it, color| {
                        it.bg(gpui_kit::rgb(color)).text_color(gpui_kit::black())
                    })
                    .when(is_merged, |it| it.border_2().border_color(accent))
                    .when(is_covered, |it| it.opacity(0.4))
                    .child(
                        Input::new(input)
                            .aria_label(tr!(
                                "Row {row}, column {column}",
                                row = index + 1,
                                column = column + 1
                            ))
                            .appearance(false)
                            .disabled(is_covered || is_linked),
                    )
            });
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(is_header, |it| {
                    it.bg(header_background).font_weight(FontWeight::SEMIBOLD)
                })
                .child(
                    div()
                        .w(px(GUTTER))
                        .text_xs()
                        .text_color(muted)
                        .text_right()
                        .pr_1()
                        .child((index + 1).to_string()),
                )
                .children(cells.collect::<Vec<_>>())
        });
        div()
            .id("table-grid")
            // The keys of a spreadsheet, before the fields take them.
            .capture_action(cx.listener(|this, action: &Enter, window, cx| {
                if !action.secondary {
                    cx.stop_propagation();
                    this.go_down(if action.shift { -1 } else { 1 }, window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                cx.stop_propagation();
                this.go_down(1, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                cx.stop_propagation();
                this.go_down(-1, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                cx.stop_propagation();
                this.go_across(false, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &OutdentInline, window, cx| {
                cx.stop_propagation();
                this.go_across(true, window, cx);
            }))
            .max_h(px(360.))
            .overflow_scroll()
            .child(
                div()
                    // In the middle, and from the left when wider.
                    .mx_auto()
                    .w(px(GUTTER + (CELL + 4.0) * columns as f32))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(gutter(tr!("Align"), muted))
                            .children(aligns),
                    )
                    .when(self.advanced, |it| {
                        it.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(gutter(tr!("Width"), muted))
                                .children(widths),
                        )
                    })
                    .children(grid.collect::<Vec<_>>()),
            )
    }

    /// The compiled table, and its code with more options.
    fn render_output(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, mono) = (theme.border, theme.mono_font_family.clone());
        div()
            .flex()
            .gap_2()
            .child(
                div()
                    .id("table-preview")
                    .flex_1()
                    .max_h(px(240.))
                    .overflow_scroll()
                    .flex()
                    .justify_center()
                    .p_2()
                    .bg(gpui_kit::white())
                    .rounded_md()
                    .children(self.preview.clone().map(|it| img(it).max_w_full())),
            )
            .when(self.advanced, |it| {
                it.child(
                    div()
                        .id("table-code")
                        .flex_1()
                        .max_h(px(240.))
                        .overflow_scroll()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .font_family(mono)
                        .text_xs()
                        .whitespace_nowrap()
                        .children(
                            self.code
                                .lines()
                                .map(|line| div().child(SharedString::from(line.to_owned()))),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_and_coloured_cells_follow_new_and_removed_rows() {
        let span = |row, column, rows, columns| Span {
            row,
            column,
            rows,
            columns,
        };
        let fill = |row, column| Fill {
            row,
            column,
            color: "#fff".into(),
        };
        // Rows 1 and 2 merged, and one below them.
        let mut spans = vec![span(1, 0, 2, 1), span(4, 0, 1, 2)];
        shift_spans(&mut spans, 2, true, true);
        assert_eq!(spans, [span(1, 0, 3, 1), span(5, 0, 1, 2)]);
        shift_spans(&mut spans, 0, true, true);
        assert_eq!(spans, [span(2, 0, 3, 1), span(6, 0, 1, 2)]);
        shift_spans(&mut spans, 2, true, false);
        assert_eq!(spans, [span(2, 0, 2, 1), span(5, 0, 1, 2)]);
        shift_spans(&mut spans, 2, true, false);
        // One row is no merge any more.
        assert_eq!(spans, [span(4, 0, 1, 2)]);
        shift_spans(&mut spans, 1, false, false);
        assert_eq!(spans, []);

        let mut fills = vec![fill(0, 0), fill(1, 2), fill(3, 1)];
        shift_fills(&mut fills, 1, true, true);
        assert_eq!(fills, [fill(0, 0), fill(2, 2), fill(4, 1)]);
        shift_fills(&mut fills, 2, true, false);
        assert_eq!(fills, [fill(0, 0), fill(3, 1)]);
        shift_fills(&mut fills, 0, false, false);
        assert_eq!(fills, [fill(3, 0)]);
    }

    #[test]
    fn tables_with_more_open_with_more_options() {
        let mut table = Table::new(2, 2);
        assert!(!is_advanced(&table));
        table.align = vec![Align::Right];
        assert!(!is_advanced(&table));
        table.align = vec![Align::Decimal];
        assert!(is_advanced(&table));
        table = Table::new(2, 2);
        table.widths = vec![None, Some(2.0)];
        assert!(is_advanced(&table));
    }

    #[test]
    fn names_come_from_the_label_or_the_caption() {
        let mut table = Table::new(1, 1);
        assert_eq!(name_of(&table), "table");
        table.caption = "Results of the Survey, 2026".into();
        assert_eq!(name_of(&table), "results-of-the-survey-2026");
        table.label = "tab:main_results".into();
        assert_eq!(name_of(&table), "main-results");
    }

    #[test]
    fn empty_ends_are_left_out() {
        let rows = |it: &[&[&str]]| -> Vec<Vec<String>> {
            it.iter()
                .map(|row| row.iter().map(|it| it.to_string()).collect())
                .collect()
        };
        assert_eq!(
            without_empty_ends(rows(&[&["a", "", ""], &["", "b", " "], &["", "", ""]])),
            rows(&[&["a", ""], &["", "b"]])
        );
        assert_eq!(
            without_empty_ends(rows(&[&["", ""], &["", ""]])),
            rows(&[&[""]])
        );
    }

    #[test]
    fn paths_are_relative_with_forward_slashes() {
        let root = Path::new("/project");
        assert_eq!(
            relative(root, &root.join("created/tables/a.tex")),
            "created/tables/a.tex"
        );
        assert_eq!(
            relative(&root.join("chapters"), &root.join("created/tables/a.typ")),
            "../created/tables/a.typ"
        );
    }
}
