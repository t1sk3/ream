//! Puts symbols, tables and equations into the document.

use gpui_kit::{Context, Window};
use ream_language::formulas::{self, Symbol, symbols};

use super::{
    Workspace,
    picker::{Choice, Pick},
};
use crate::{insert::with_package, languages::language_of};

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
    pub(super) fn insert_block<T: AsRef<str>>(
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
}
