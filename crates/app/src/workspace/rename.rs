//! Giving a label or source another name everywhere in the project.

use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement as _, SharedString, Styled as _, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        input::{Input, InputState},
    },
    div, px,
};
use ream_language::names::{self, Name, NameKind};
use ream_project::TextFile;

use super::Workspace;
use crate::{document::Document, languages::language_of};

#[derive(Clone)]
pub(super) enum Found {
    Open(Entity<Document>),
    Closed(TextFile),
}

/// A document or bibliography of the project, as it is now.
#[derive(Clone)]
pub(super) struct ProjectText {
    pub found: Found,
    pub path: PathBuf,
    pub language: &'static str,
    pub text: String,
}

impl Workspace {
    pub(super) fn ask_for_new_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.builtin(cx).and_then(|(builtin, text)| {
            let document = self.active_document()?.read(cx);
            let caret = document.editor.read(cx).caret(cx).0;
            names::name_at(&builtin, &text, caret)
        });
        let Some(name) = found.filter(|_| !self.is_viewer(cx)) else {
            self.status =
                tr!("Put the caret on a label, reference or citation to rename it").into();
            return cx.notify();
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.name.clone()));
        let problem = cx.new(|_| SharedString::default());
        let workspace = cx.entity();
        let title = match name.kind {
            NameKind::Label => tr!("Rename label"),
            NameKind::Source => tr!("Rename source"),
        };
        window.open_dialog(cx, {
            let input = input.clone();
            move |dialog, _, cx| {
                let (workspace, input, problem) =
                    (workspace.clone(), input.clone(), problem.clone());
                let name = name.clone();
                let muted = cx.theme().muted_foreground;
                let said = problem.read(cx).clone();
                let says_problem = !said.is_empty();
                let note = if says_problem {
                    said
                } else {
                    tr!("Changes every place in the project that uses it.").into()
                };
                let color = if says_problem {
                    cx.theme().danger
                } else {
                    muted
                };
                dialog
                    .title(title)
                    .w(px(420.))
                    .child(Input::new(&input).aria_label(title))
                    .child(div().mt_2().text_sm().text_color(color).child(note))
                    .on_ok(move |_, window, cx| {
                        let new = input.read(cx).value().trim().to_string();
                        let result =
                            workspace.update(cx, |it, cx| it.rename(&name, &new, window, cx));
                        let Err(error) = result else { return true };
                        problem.update(cx, |problem, cx| {
                            *problem = format!("{error:#}").into();
                            cx.notify();
                        });
                        window.refresh();
                        false
                    })
            }
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    pub(super) fn rename(
        &mut self,
        name: &Name,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if name.name == new {
            return Ok(());
        }
        if self.is_viewer(cx) {
            bail!(tr!("You can only view this project"));
        }
        let texts = self.project_texts(cx);
        let all = texts.iter().map(|it| (it.language, it.text.as_str()));
        let all: Vec<_> = all.collect();
        if let Some(problem) = names::problem_with(name, new, &all) {
            bail!("{problem}");
        }
        let own = names::own_commands(&all);
        let (mut places, mut files) = (0, 0);
        let mut result = Ok(());
        for file in texts {
            let found_places = names::places(name, new, &file.text, file.language, &own);
            if found_places.is_empty() {
                continue;
            }
            let mut text = file.text.clone();
            // From the back, so that the places of the others stay right.
            for (place, write) in found_places.iter().rev() {
                text.replace_range(place.clone(), write);
            }
            if let Err(error) = self.change_text(&file, &text, window, cx) {
                result = Err(error);
                continue;
            }
            places += found_places.len();
            files += 1;
        }
        self.scan_folder(cx);
        self.status = tr!(
            "Renamed {name} to {new}: {places} in {files}",
            name = name.name,
            new = new,
            places = trn!(places, "{n} place", "{n} places"),
            files = trn!(files, "{n} file", "{n} files")
        )
        .into();
        cx.notify();
        result.context(tr!("Not changed everywhere"))
    }

    /// All documents and bibliographies of the project, and the active one.
    pub(super) fn project_texts(&self, cx: &App) -> Vec<ProjectText> {
        let mut texts = Vec::new();
        for (index, open) in self.tabs.documents.iter().enumerate() {
            let document = open.document.read(cx);
            let path = document.place();
            let folder = self.folder.as_ref();
            if index == self.tabs.active || folder.is_some_and(|it| path.starts_with(it)) {
                texts.push(ProjectText {
                    found: Found::Open(open.document.clone()),
                    language: language_of(&path),
                    path,
                    text: document.text(cx),
                });
            }
        }
        let folder = self.folder.as_deref();
        for (path, language) in folder.map(names::files).unwrap_or_default() {
            if texts.iter().any(|it| it.path == path) {
                continue;
            }
            // Text in another encoding is left alone.
            if let Ok((file, text)) = TextFile::open(&path) {
                texts.push(ProjectText {
                    found: Found::Closed(file),
                    path,
                    language,
                    text,
                });
            }
        }
        texts
    }

    /// Changes an open document in its editor, so that it can be undone there,
    /// and another file on disk.
    pub(super) fn change_text(
        &mut self,
        file: &ProjectText,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        match &file.found {
            Found::Open(document) => {
                let was_saved = !document.read(cx).is_dirty() && document.read(cx).path().is_some();
                let editor = document.read(cx).editor.clone();
                editor.update(cx, |it, cx| it.change_lines(new, window, cx));
                if was_saved {
                    // LaTeX reads the files, which have to fit together.
                    self.save(document.clone(), window, cx).detach();
                }
                Ok(())
            }
            Found::Closed(closed) => {
                let saved = closed.save(new);
                saved.with_context(|| file.path.display().to_string())
            }
        }
    }
}
