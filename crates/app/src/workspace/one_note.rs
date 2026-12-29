//! Builds only the open note of a long LaTeX document, where the user wants
//! that. Whatever leaves the preview, such as an exported PDF, is still the
//! whole document.

use std::{path::PathBuf, sync::Arc};

use anyhow::{Context as _, Result};
use gpui_kit::{AppContext as _, Context, Entity, Task, Window};

use super::Workspace;
use crate::{preview::Preview, settings::Settings};

impl Workspace {
    pub(super) fn builds_one_note(&self, cx: &gpui_kit::App) -> bool {
        let chosen = &cx.global::<Settings>().one_note;
        self.folder.as_ref().is_some_and(|it| chosen.contains(it))
    }

    /// Only the user chooses this, for a project folder on this computer.
    pub(super) fn toggle_one_note(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        Settings::update(cx, |settings| {
            if !settings.one_note.remove(&folder) {
                settings.one_note.insert(folder);
            }
        });
        self.follow_note(cx);
        cx.notify();
    }

    /// What `preview` has to build now, if not the whole.
    pub(super) fn note_for(
        &self,
        preview: &Entity<Preview>,
        cx: &gpui_kit::App,
    ) -> Option<PathBuf> {
        let shown = preview.read(cx);
        if !shown.is_latex() || !self.builds_one_note(cx) {
            return None;
        }
        let document = self.active_document();
        let Some(document) =
            document.filter(|it| self.preview_of(it, cx).as_ref() == Some(preview))
        else {
            // Another document is in front: this one stays as it is.
            return shown.note().map(PathBuf::from);
        };
        let path = document.read(cx).path()?;
        (path != shown.main()).then(|| path.to_path_buf())
    }

    /// Builds again if another note is in front now, or none.
    pub(super) fn follow_note(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.active_preview(cx) else {
            return;
        };
        let note = self.note_for(&preview, cx);
        if preview.read(cx).note() != note.as_deref() {
            self.rebuild(&preview, cx);
        }
    }

    /// Builds the whole document, which the preview then shows until the next
    /// build. The PDF is that of this build.
    pub(super) fn build_whole(
        &self,
        preview: &Entity<Preview>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Arc<Vec<u8>>>> {
        let pdf = preview.update(cx, |it, _| it.next_whole());
        self.rebuild(preview, cx);
        cx.background_spawn(async move {
            let pdf = pdf.await.ok().flatten();
            pdf.with_context(|| tr!("the whole document could not be built"))
        })
    }

    /// Goes on with the PDF of the whole document, once it is built.
    pub(super) fn with_whole(
        &mut self,
        preview: &Entity<Preview>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Arc<Vec<u8>>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let pdf = self.build_whole(preview, cx);
        self.status = tr!("Building the whole document…").into();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let pdf = pdf.await;
            this.update_in(cx, |this, window, cx| {
                match pdf {
                    Ok(pdf) => {
                        this.status = "".into();
                        then(this, pdf, window, cx);
                    }
                    Err(error) => {
                        this.status = tr!(
                            "Cannot go on: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
