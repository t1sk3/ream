//! What an AI agent may do with the project's files.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{App, AppContext as _, Context, Entity, Focusable as _, Window};
use rustex_project::TextFile;

use super::Workspace;
use crate::{chat::Chat, document::Document};

impl Workspace {
    pub(super) fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat_is_shown {
            self.chat_is_shown = false;
            self.activate(self.active, window, cx);
            return;
        }
        let Some(folder) = self.folder.clone() else {
            self.status = "Open a folder first. An agent works on a whole project.".into();
            return cx.notify();
        };
        let this = cx.weak_entity();
        let chat = self
            .chat
            .get_or_insert_with(|| cx.new(|cx| Chat::new(folder, this, window, cx)))
            .clone();
        self.chat_is_shown = true;
        chat.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Brings a hidden chat back because it needs an answer.
    pub fn show_chat(&mut self, cx: &mut Context<Self>) {
        self.chat_is_shown = true;
        cx.notify();
    }

    pub fn active_path(&self, cx: &App) -> Option<PathBuf> {
        Some(self.active_document()?.read(cx).path()?.to_path_buf())
    }

    #[cfg(test)]
    pub fn active_editor(&self, cx: &App) -> Option<Entity<crate::shared_editor::SharedEditor>> {
        Some(self.active_document()?.read(cx).editor.clone())
    }

    #[cfg(test)]
    pub fn active_is_dirty(&self, cx: &App) -> bool {
        self.active_document()
            .is_some_and(|document| document.read(cx).is_dirty())
    }

    fn document_at(&self, path: &Path, cx: &App) -> Option<Entity<Document>> {
        self.documents
            .iter()
            .map(|it| &it.document)
            .find(|it| it.read(cx).path() == Some(path))
            .cloned()
    }

    /// The text as the user sees it, with changes that are not saved yet.
    pub fn text_for_agent(&self, path: &Path, cx: &App) -> io::Result<String> {
        if let Some(document) = self.document_at(path, cx) {
            return Ok(document.read(cx).text(cx));
        }
        // Reading a pipe or a device could take forever.
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::other("this is not a file"));
        }
        Ok(TextFile::open(path)?.1)
    }

    /// Replaces `old`, which the user has seen, by `new`. Fails if the file has
    /// changed since. In an open document, the change can be undone.
    pub fn write_for_agent(
        &mut self,
        path: &Path,
        old: Option<&str>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        let outdated = || io::Error::other("the file has changed in the meantime");
        if let Some(document) = self.document_at(path, cx) {
            document.update(cx, |document, cx| {
                if Some(document.text(cx).as_str()) != old || document.conflicts_with_disk(cx) {
                    return Err(outdated());
                }
                document.write(new, window, cx)
            })?;
        } else if let Some(old) = old {
            let (file, text) = TextFile::open(path)?;
            if text != old {
                return Err(outdated());
            }
            file.save(new)?;
        } else {
            if path.exists() {
                return Err(outdated());
            }
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            TextFile::missing(path.to_path_buf()).save(new)?;
        }
        self.agent_changed_files(window, cx);
        Ok(())
    }

    pub fn agent_changed_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_outside_changes(window, cx);
        if let Some(document) = self.active_document().cloned() {
            self.refresh_preview_of(&document, true, window, cx);
        }
    }
}
