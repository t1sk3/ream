//! Giving a label or source another name everywhere in the project.

use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    AppContext as _, Context, Entity, ParentElement as _, SharedString, Styled as _, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        input::{Input, InputState},
    },
    div, px,
};
use rustex_language::names::{self, Name, NameKind};
use rustex_project::TextFile;

use super::Workspace;
use crate::document::Document;

/// A file that has the name.
enum Found {
    Open(Entity<Document>),
    Closed(TextFile),
}

impl Workspace {
    pub(super) fn ask_for_new_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.builtin(cx).and_then(|(builtin, text)| {
            let document = self.active_document()?.read(cx);
            let caret = document.editor.read(cx).caret(cx).0;
            names::name_at(&builtin, &text, caret)
        });
        let Some(name) = found.filter(|_| !self.is_viewer(cx)) else {
            self.status = "Put the caret on a label, reference or citation to rename it".into();
            return cx.notify();
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.name.clone()));
        let problem = cx.new(|_| SharedString::default());
        let workspace = cx.entity();
        let title = match name.kind {
            NameKind::Label => "Rename label",
            NameKind::Source => "Rename source",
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
                    "Changes every place in the project that uses it.".into()
                };
                let color = if says_problem {
                    cx.theme().danger
                } else {
                    muted
                };
                dialog
                    .title(title)
                    .w(px(420.))
                    .child(Input::new(&input))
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

    /// Changes open documents in their editors, so that it can be undone
    /// there, and the other files on disk.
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
            bail!("You can only view this project");
        }
        let mut found = Vec::new();
        let mut texts: Vec<(PathBuf, &'static str, String)> = Vec::new();
        for open in &self.documents {
            let document = open.document.read(cx);
            let file = document.place();
            let language = crate::languages::language_of(&file);
            texts.push((file, language, document.text(cx)));
            found.push(Found::Open(open.document.clone()));
        }
        let folder = self.folder.as_deref();
        for (path, language) in folder.map(names::files).unwrap_or_default() {
            if texts.iter().any(|it| it.0 == path) {
                continue;
            }
            // Text in another encoding has no names that we could change.
            let Ok((file, text)) = TextFile::open(&path) else {
                continue;
            };
            texts.push((path, language, text));
            found.push(Found::Closed(file));
        }
        if let Some(problem) = names::problem_with(name, new, &texts) {
            bail!("{problem}");
        }
        let (mut places, mut files) = (0, 0);
        let mut to_save = Vec::new();
        let mut result = Ok(());
        for (found, (path, language, mut text)) in found.into_iter().zip(texts) {
            let found_places = names::places(name, &text, language);
            if found_places.is_empty() {
                continue;
            }
            // From the back, so that the places of the others stay right.
            for place in found_places.iter().rev() {
                text.replace_range(place.clone(), new);
            }
            match found {
                Found::Open(document) => {
                    if !document.read(cx).is_dirty() && document.read(cx).path().is_some() {
                        to_save.push(document.clone());
                    }
                    let editor = document.read(cx).editor.clone();
                    editor.update(cx, |editor, cx| editor.change_lines(&text, window, cx));
                }
                Found::Closed(file) => {
                    let saved = file.save(&text);
                    if let Err(error) = saved.with_context(|| path.display().to_string()) {
                        result = Err(error);
                        continue;
                    }
                }
            }
            places += found_places.len();
            files += 1;
        }
        // LaTeX reads the files, which have to fit together.
        for document in to_save {
            self.save(document, window, cx).detach();
        }
        self.scan_folder(cx);
        let count = |count, one, more| format!("{count} {}", if count == 1 { one } else { more });
        self.status = format!(
            "Renamed {} to {new}: {} in {}",
            name.name,
            count(places, "place", "places"),
            count(files, "file", "files")
        )
        .into();
        cx.notify();
        result.context("Not changed everywhere")
    }
}
