//! Tabs with files that are not text, behind those with documents.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AppContext as _, Context, Entity, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tab::Tab,
    },
};

use super::Workspace;
use crate::{
    languages::language_of,
    viewer::{Viewer, code_for, relative},
};

#[derive(Default)]
pub(super) struct Viewers {
    all: Vec<Entity<Viewer>>,
    /// Covers the active document.
    shown: Option<usize>,
}

impl Workspace {
    pub(super) fn shown_viewer(&self) -> Option<&Entity<Viewer>> {
        self.viewers.all.get(self.viewers.shown?)
    }

    pub(super) fn open_viewer(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_untouched_welcome(cx);
        let all = &self.viewers.all;
        let index = all.iter().position(|it| it.read(cx).path() == path);
        let index = index.unwrap_or_else(|| {
            let viewer = cx.new(|cx| Viewer::new(path, cx));
            self.viewers.all.push(viewer);
            self.viewers.all.len() - 1
        });
        self.show_viewer(index, window, cx);
    }

    fn show_viewer(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.viewers.shown = Some(index);
        self.status = "".into();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn hide_viewer(&mut self) {
        self.viewers.shown = None;
    }

    /// Like [`Self::activate`] after something changed, but stays at a viewer.
    pub(super) fn reactivate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.viewers.shown;
        self.activate(index, window, cx);
        if let Some(index) = shown.filter(|it| *it < self.viewers.all.len()) {
            self.show_viewer(index, window, cx);
        }
    }

    /// The tab that is shown, with those of documents first.
    pub(super) fn active_tab(&self) -> usize {
        match self.viewers.shown {
            Some(index) => self.documents.len() + index,
            None => self.active,
        }
    }

    pub(super) fn tab_count(&self) -> usize {
        self.documents.len() + self.viewers.all.len()
    }

    pub(super) fn activate_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        match tab.checked_sub(self.documents.len()) {
            Some(index) => self.show_viewer(index, window, cx),
            None => self.activate(tab, window, cx),
        }
    }

    pub(super) fn close_viewer(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.viewers.all.len() {
            return;
        }
        let viewer = self.viewers.all.remove(index);
        viewer.update(cx, Viewer::close);
        match self.viewers.shown {
            Some(shown) if shown > index => self.viewers.shown = Some(shown - 1),
            Some(shown) if shown == index => {
                // The one next to it, or else the last document.
                match self.viewers.all.len().checked_sub(1) {
                    Some(last) => self.show_viewer(index.min(last), window, cx),
                    None => self.activate(self.active, window, cx),
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Returns whether there was one to close.
    pub(super) fn close_shown_viewer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let shown = self.viewers.shown;
        if let Some(index) = shown {
            self.close_viewer(index, window, cx);
        }
        shown.is_some()
    }

    pub(super) fn reload_viewers(&self, cx: &mut Context<Self>) {
        for viewer in &self.viewers.all {
            viewer.update(cx, Viewer::reload);
        }
    }

    pub(super) fn rename_viewed(
        &mut self,
        moved: impl Fn(&Path) -> Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        for viewer in &self.viewers.all {
            if let Some(new) = moved(viewer.read(cx).path()) {
                viewer.update(cx, |it, cx| it.moved_to(new, cx));
            }
        }
    }

    pub(super) fn close_deleted_viewers(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for index in (0..self.viewers.all.len()).rev() {
            if self.viewers.all[index].read(cx).path().starts_with(path) {
                self.close_viewer(index, window, cx);
            }
        }
    }

    pub(super) fn render_viewer_tabs(&self, cx: &mut Context<Self>) -> Vec<Tab> {
        let viewers = self.viewers.all.iter().enumerate();
        viewers
            .map(|(index, viewer)| {
                let title = viewer.read(cx).title();
                Tab::new().label(title.clone()).suffix(
                    Button::new(("close-viewer", index))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::X))
                        .accessibility_label(format!("Close {title}"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_viewer(index, window, cx);
                        })),
                )
            })
            .collect()
    }

    /// Offers to put the picture into the document behind it.
    pub(super) fn render_insert(&self, cx: &mut Context<Self>) -> Option<Button> {
        let viewer = self.shown_viewer()?.read(cx);
        let document = self.documents.get(self.active)?.document.read(cx);
        let language = language_of(document.path()?);
        if self.is_viewer(cx)
            || !viewer.kind().is_picture()
            || !matches!(language, "latex" | "typst")
        {
            return None;
        }
        let button = Button::new("insert-picture").xsmall();
        Some(if viewer.kind().fits_into(language) {
            button
                .primary()
                .label(format!("Insert into {}", document.title()))
                .on_click(cx.listener(|this, _, window, cx| this.insert_picture(window, cx)))
        } else {
            button
                .label("LaTeX cannot use this format")
                .tooltip("It reads PNG, JPEG and PDF")
                .ghost()
        })
    }

    pub(super) fn insert_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(viewer) = self.shown_viewer() else {
            return;
        };
        let (picture, kind) = (viewer.read(cx).path().to_path_buf(), viewer.read(cx).kind());
        let Some(document) = self
            .documents
            .get(self.active)
            .map(|it| it.document.clone())
        else {
            return;
        };
        let state = document.read(cx);
        let Some(path) = state.path() else { return };
        let language = language_of(path);
        // LaTeX looks from the main file, Typst from the one with the code.
        let main = self.main_file_of(state, cx).filter(|_| language == "latex");
        let from = main.unwrap_or_else(|| path.to_path_buf());
        let from = from.parent().unwrap_or(Path::new("/"));
        let Some(mut code) = code_for(kind, &relative(&picture, from), language) else {
            return;
        };
        let editor = state.editor.clone();
        let text = state.text(cx);
        let (anchor, head) = editor.read(cx).selection(cx);
        let (before, after) = (&text[..anchor.min(head)], &text[anchor.max(head)..]);
        let starts_line = before.is_empty() || before.ends_with('\n');
        if starts_line && !after.is_empty() && !after.starts_with('\n') {
            // A heading, for example, has to begin its line.
            code.push('\n');
        }
        self.activate(self.active, window, cx);
        editor.update(cx, |editor, cx| editor.insert(&code, window, cx));
    }
}
