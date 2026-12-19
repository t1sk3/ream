//! What an AI agent may do with the project's files.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{App, AppContext as _, Context, Entity, Focusable as _, Task, Window};
use image::{ExtendedColorType, ImageEncoder as _, codecs::png::PngEncoder};
use rustex_agents::tools::{Answer, Look, Sight};
use rustex_project::TextFile;

use super::Workspace;
use crate::{chat::Chat, chats::Chats, document::Document, preview::Preview};

impl Workspace {
    pub fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            .chats
            .get_or_insert_with(|| cx.new(|cx| Chats::new(folder, this, window, cx)))
            .clone();
        self.chat_is_shown = true;
        chat.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Brings a hidden conversation back because it needs an answer. If the
    /// user is busy with another one, its tab has a mark.
    pub fn show_chat(&mut self, chat: &Entity<Chat>, cx: &mut Context<Self>) {
        if !self.chat_is_shown {
            self.chat_is_shown = true;
            if let Some(chats) = &self.chats {
                chats.update(cx, |chats, cx| chats.select(chat, cx));
            }
        }
        cx.notify();
    }

    pub fn active_path(&self, cx: &App) -> Option<PathBuf> {
        Some(self.active_document()?.read(cx).path()?.to_path_buf())
    }

    #[cfg(test)]
    pub fn use_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        self.folder = Some(folder.to_path_buf());
        cx.notify();
    }

    #[cfg(test)]
    pub fn chats(&self) -> Option<Entity<Chats>> {
        self.chats.clone()
    }

    #[cfg(test)]
    pub fn shows_chat(&self) -> bool {
        self.chat_is_shown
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
        if self.is_viewer(cx) {
            return Err(io::Error::other("you can only view this project"));
        }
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

    /// Answers an agent that wants to see the document in the window.
    pub fn look_for_agent(
        &mut self,
        look: Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Answer> {
        let document = self.active_document().cloned();
        let preview = self.active_preview(cx);
        let Some((document, preview)) = document.zip(preview) else {
            let problem = "No Typst or LaTeX document is open in Rustex";
            return Task::ready(Err(problem.to_string()));
        };
        match look {
            Look::Check => {
                let finished = preview.update(cx, |preview, _| preview.next_build());
                self.look_for_outside_changes(window, cx);
                // Text from the disk only arrives in the documents after this.
                cx.defer_in(window, move |this, _, cx| {
                    this.refresh_preview_of(&document, true, cx);
                });
                cx.spawn(async move |_, cx| {
                    finished
                        .await
                        .map_err(|_| "The document was closed".to_string())?;
                    let report = preview.read_with(cx, |preview, _| describe(preview));
                    Ok(Sight::Text(report))
                })
            }
            Look::Page(page) => {
                let Some(document) = preview.read(cx).document() else {
                    return Task::ready(Err("The document has not been built yet".to_string()));
                };
                cx.background_spawn(async move {
                    let image = document
                        .render(page.wrapping_sub(1), 1.5)
                        .ok_or("There is no such page")?;
                    let mut png = Vec::new();
                    PngEncoder::new(&mut png)
                        .write_image(
                            &image.rgba,
                            image.width,
                            image.height,
                            ExtendedColorType::Rgba8,
                        )
                        .map_err(|error| error.to_string())?;
                    Ok(Sight::Png(png))
                })
            }
        }
    }

    pub fn agent_changed_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_outside_changes(window, cx);
        if let Some(document) = self.active_document().cloned() {
            self.refresh_preview_of(&document, true, cx);
        }
    }
}

/// The result of a build in words.
fn describe(preview: &Preview) -> String {
    let mut lines = Vec::new();
    for problem in &preview.problems {
        let kind = if problem.is_error { "error" } else { "warning" };
        let place = problem.place.as_ref().map_or(String::new(), |place| {
            format!("{}:{}: ", preview.path_of(place).display(), place.line)
        });
        let hints: String = problem.hints.iter().map(|it| format!(" ({it})")).collect();
        lines.push(format!("{kind}: {place}{}{hints}", problem.message));
    }
    let has_errors = preview.problems.iter().any(|it| it.is_error);
    let pages = preview.page_count();
    lines.push(if preview.pdf.is_none() {
        // Says why, for example that LaTeX is not installed.
        format!("There are no pages. {}", preview.status)
    } else if has_errors {
        format!("What can be viewed ({pages} pages) is from before the errors.")
    } else {
        format!("The document was built. Number of pages: {pages}.")
    });
    lines.join("\n")
}
