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
use crate::viewer::{EditAsText, Viewer};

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
            cx.subscribe_in(
                &viewer,
                window,
                |this, viewer, _: &EditAsText, window, cx| {
                    let path = viewer.read(cx).path().to_path_buf();
                    this.open_as_text(&path, window, cx);
                },
            )
            .detach();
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
            Some(index) => self.tabs.documents.len() + index,
            None => self.tabs.active,
        }
    }

    pub(super) fn tab_count(&self) -> usize {
        self.tabs.documents.len() + self.viewers.all.len()
    }

    pub(super) fn activate_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        match tab.checked_sub(self.tabs.documents.len()) {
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
                    None => self.activate(self.tabs.active, window, cx),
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
                        .accessibility_label(tr!("Close {title}", title = title))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_viewer(index, window, cx);
                        })),
                )
            })
            .collect()
    }
}
