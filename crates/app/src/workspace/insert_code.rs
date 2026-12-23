//! Puts symbols, tables and equations into the document.

use gpui_kit::{
    AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window,
    component::{ActiveTheme as _, WindowExt as _, live_region::LiveRegion},
    div, px,
};
use ream_language::formulas::{self, Symbol, symbols};

use super::{
    Workspace,
    picker::{Choice, Pick},
};
use crate::{insert::with_package, languages::language_of};

/// Larger tables are better made from a file.
const MAX_ROWS: usize = 10;
const MAX_COLUMNS: usize = 10;

impl Workspace {
    pub(super) fn pick_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let language = language_of(&document.read(cx).place());
        let list = self.open_picker(tr!("Insert symbol or formula"), "", window, cx);
        let choices = symbols().into_iter().map(|symbol| {
            let title = format!("{}   {}", symbol.sign, symbol.name);
            Choice::new(title, symbol.example(language), Pick::Symbol(symbol))
        });
        let choices = choices.collect();
        list.update(cx, |list, cx| list.fill(choices, cx));
    }

    pub(super) fn insert_symbol(
        &mut self,
        symbol: &Symbol,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let language = language_of(&document.place());
        let editor = document.editor.clone();
        let (text, (one, other)) = (document.text(cx), editor.read(cx).selection(cx));
        let code = symbol.insertion(&text, one.min(other), language);
        editor.update(cx, |it, cx| it.insert_form(&code, window, cx));
        if let Some(package) = symbol.package {
            self.add_package(package, window, cx);
        }
    }

    pub(super) fn insert_equation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_block(formulas::equation, window, cx);
    }

    /// Puts code on lines of its own.
    fn insert_block<T: AsRef<str>>(
        &mut self,
        code: impl FnOnce(&str) -> T,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let code = code(language_of(&document.place()));
        let editor = document.editor.clone();
        let text = document.text(cx);
        let (one, other) = editor.read(cx).selection(cx);
        let before = &text[..one.min(other)];
        let after = &text[one.max(other)..];
        let line = &before[before.rfind('\n').map_or(0, |it| it + 1)..];
        let start = if line.trim().is_empty() { "" } else { "\n" };
        let rest = after.split('\n').next().unwrap_or_default();
        let end = if rest.trim().is_empty() { "" } else { "\n" };
        let code = format!("{start}{}{end}", code.as_ref());
        editor.update(cx, |it, cx| it.insert_form(&code, window, cx));
    }

    /// Makes the main file use a LaTeX package, unless the document does so
    /// already.
    pub(super) fn add_package(
        &mut self,
        package: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        if language_of(&document.place()) != "latex" {
            return;
        }
        let main = self.main_file_of(document, cx);
        let texts = self.project_texts(cx);
        let mut main = texts.iter().filter(|it| Some(&it.path) == main.as_ref());
        // It may be in a file with all packages.
        let is_loaded =
            |it: &super::rename::ProjectText| crate::insert::has_package(&it.text, package);
        if let Some(main) = main.next()
            && !texts
                .iter()
                .filter(|it| it.language == "latex")
                .any(is_loaded)
            && let Some(text) = with_package(&main.text, package)
            && let Err(error) = self.change_text(main, &text, window, cx)
        {
            self.status = tr!(
                "Your document needs the package {package}: {error}",
                package = package,
                error = crate::problem::explain(&error)
            )
            .into();
        }
    }

    pub(super) fn ask_for_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let workspace = cx.weak_entity();
        let grid = cx.new(|cx| TableGrid {
            workspace,
            rows: 3,
            columns: 3,
            focus: cx.focus_handle(),
        });
        let focus = grid.read(cx).focus.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let shown = grid.clone();
            dialog
                .title(tr!("Insert table"))
                .w(px(360.))
                .child(grid.clone())
                .on_ok(move |_, window, cx| {
                    shown.update(cx, |it, cx| it.insert(window, cx));
                    true
                })
        });
        focus.focus(window, cx);
    }
}

/// Squares to choose the size of a table with the mouse or the arrow keys.
struct TableGrid {
    workspace: WeakEntity<Workspace>,
    rows: usize,
    columns: usize,
    focus: FocusHandle,
}

impl TableGrid {
    fn insert(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (rows, columns) = (self.rows, self.columns);
        let workspace = self.workspace.clone();
        // Closing the dialog gives the focus back first.
        window.defer(cx, move |window, cx| {
            let table = |language: &str| formulas::table(rows, columns, language);
            workspace
                .update(cx, |it, cx| it.insert_block(table, window, cx))
                .ok();
        });
    }

    fn resize(&mut self, rows: usize, columns: usize, cx: &mut Context<Self>) {
        self.rows = rows.clamp(1, MAX_ROWS);
        self.columns = columns.clamp(1, MAX_COLUMNS);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (rows, columns) = (self.rows, self.columns);
        match event.keystroke.key.as_str() {
            "up" => self.resize(rows - 1, columns, cx),
            "down" => self.resize(rows + 1, columns, cx),
            "left" => self.resize(rows, columns - 1, cx),
            "right" => self.resize(rows, columns + 1, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for TableGrid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, chosen) = (cx.theme().border, cx.theme().primary.opacity(0.5));
        let muted = cx.theme().muted_foreground;
        let rows = (0..MAX_ROWS).map(|row| {
            let cells = (0..MAX_COLUMNS).map(|column| {
                let is_chosen = row < self.rows && column < self.columns;
                let cell = div()
                    .id(row * MAX_COLUMNS + column)
                    .size(px(24.))
                    .m_0p5()
                    .border_1()
                    .border_color(border)
                    .rounded_sm()
                    .cursor_pointer()
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if (this.rows, this.columns) != (row + 1, column + 1) {
                            this.resize(row + 1, column + 1, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.resize(row + 1, column + 1, cx);
                        this.insert(window, cx);
                        window.close_dialog(cx);
                    }));
                if is_chosen { cell.bg(chosen) } else { cell }
            });
            div().flex().children(cells.collect::<Vec<_>>())
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("table-size")
            .role(Role::Group)
            .aria_label(tr!("Size of the table. Change it with the arrow keys."))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().flex_col().children(rows))
            .child(
                LiveRegion::new(
                    "size",
                    format!(
                        "{} rows, {} columns. The first row is the heading.",
                        self.rows, self.columns
                    ),
                )
                .text_sm()
                .text_color(muted),
            )
    }
}
