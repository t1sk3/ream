//! What an AI agent may do with the project's files.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{App, AppContext as _, Context, Entity, Focusable as _, Task, Window};
use image::{ExtendedColorType, ImageEncoder as _, codecs::png::PngEncoder};
use ream_agents::tools::{Answer, LogKind, Look, MAX_TEXT_PAGES, Request, Sight};

use super::Workspace;
use crate::{chat::Chat, chats::Chats, document::Document, preview::Preview};

impl Workspace {
    pub fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat_is_shown {
            self.chat_is_shown = false;
            self.reactivate(self.tabs.active, window, cx);
            return;
        }
        let Some(folder) = self.folder.clone() else {
            self.status = tr!("Open a folder first. An agent works on a whole project.").into();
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

    /// Where the user is: the saved file of the active tab, and the lines of
    /// the caret or selection.
    pub fn chat_focus(&self, cx: &App) -> Option<ChatFocus> {
        let document = self.active_document()?.read(cx);
        let path = document.path()?.to_path_buf();
        let text = document.text(cx);
        let (anchor, head) = document.editor.read(cx).selection(cx);
        let (start, end) = (
            anchor.min(head).min(text.len()),
            anchor.max(head).min(text.len()),
        );
        let line_of = |offset: usize| text[..offset].matches('\n').count() + 1;
        let selected = text.get(start..end).filter(|it| !it.trim().is_empty());
        // A selection of whole lines ends at the start of the next one.
        let last = if end > start && text[..end].ends_with('\n') {
            end - 1
        } else {
            end
        };
        Some(ChatFocus {
            path,
            lines: (line_of(start), line_of(last)),
            selected: selected.map(|it| it.trim_end_matches('\n').to_string()),
        })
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
        self.tabs
            .documents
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
        Ok(self.open_text(path, cx)?.1)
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
            let (file, text) = self.open_text(path, cx)?;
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
            self.new_text(path.to_path_buf(), cx).save(new)?;
        }
        self.agent_changed_files(window, cx);
        Ok(())
    }

    /// Takes back an edit that an agent made: the file had `before` and got
    /// `made`. Also when the file is not open; a file that the agent made
    /// goes to the trash. Refuses if the file changed since.
    pub fn undo_agent_edit(
        &mut self,
        path: &Path,
        before: Option<&str>,
        made: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        if let Some(before) = before {
            return self.write_for_agent(path, Some(made), before, window, cx);
        }
        if self.is_viewer(cx) {
            return Err(io::Error::other("you can only view this project"));
        }
        let now = match self.document_at(path, cx) {
            Some(document) => document.read(cx).text(cx),
            None => self.open_text(path, cx)?.1,
        };
        if now != made {
            return Err(io::Error::other("the file has changed in the meantime"));
        }
        ream_project::manage::move_to_trash(path)?;
        if let Some(open) = &self.sharing.session {
            open.session.update(cx, |session, _| session.removed(path));
        }
        self.forget_deleted(path, window, cx);
        self.agent_changed_files(window, cx);
        Ok(())
    }

    /// Answers an agent that wants to see a document.
    pub fn look_for_agent(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Answer> {
        let Request { file, look } = request;
        let preview = match &file {
            Some(file) => self.preview_for_agent(file, cx),
            None => self.active_preview(cx).ok_or_else(|| {
                "No Typst or LaTeX document is open in Ream. Name a file.".to_string()
            }),
        };
        let preview = match preview {
            Ok(preview) => preview,
            Err(problem) => return Task::ready(Err(problem)),
        };
        match look {
            Look::Check => {
                let finished = preview.update(cx, |preview, _| {
                    // A mistake may be in a note that is not open.
                    if preview.builds_notes() {
                        drop(preview.next_whole());
                    }
                    preview.next_build()
                });
                self.look_for_outside_changes(window, cx);
                // Text from the disk only arrives in the documents after this.
                let built = preview.clone();
                cx.defer_in(window, move |this, _, cx| {
                    this.use_versions(cx);
                    this.rebuild(&built, cx);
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
            Look::Text(from, count) => {
                let Some(document) = preview.read(cx).document() else {
                    return Task::ready(Err("The document has not been built yet".to_string()));
                };
                let only = preview.read(cx).only().map_or(String::new(), |note| {
                    format!(
                        "Only the open note {} is shown, with the numbers it has in the whole \
                         document. Check the document to build the whole. ",
                        note.display()
                    )
                });
                cx.background_spawn(async move {
                    let pages = document.page_sizes().len();
                    let first = from.max(1);
                    if first > pages {
                        return Err(format!("The PDF has {pages} pages"));
                    }
                    let last = first
                        .saturating_add(count.clamp(1, MAX_TEXT_PAGES))
                        .saturating_sub(1)
                        .min(pages);
                    let mut text = format!("{only}The PDF has {pages} pages.");
                    if last < pages {
                        text += &format!(" These are {first} to {last}.");
                    }
                    for page in first..=last {
                        let words = document.text(page - 1).unwrap_or_default();
                        text += &format!("\n\n--- Page {page} ---\n{words}");
                    }
                    Ok(Sight::Text(text))
                })
            }
            Look::PdfFile => {
                let pdf = match preview.read(cx).whole_pdf() {
                    Some(pdf) => Task::ready(Ok(pdf)),
                    None if preview.read(cx).builds_notes() => self.build_whole(&preview, cx),
                    None => {
                        return Task::ready(Err("The document has not been built yet".to_string()));
                    }
                };
                let name = preview.read(cx).main().with_extension("pdf");
                let name = name.file_name().map(|it| it.to_os_string());
                let name = name.unwrap_or_else(|| "document.pdf".into());
                let folder = match self.previews.agent_folder() {
                    Ok(folder) => folder,
                    Err(error) => return Task::ready(Err(error.to_string())),
                };
                let outdated = !preview.read(cx).builds_notes()
                    && preview.read(cx).problems.iter().any(|it| it.is_error);
                cx.background_spawn(async move {
                    let pdf = pdf.await.map_err(|error| error.to_string())?;
                    let file = folder.join(name);
                    fs::write(&file, &*pdf).map_err(|error| error.to_string())?;
                    let mut text = format!(
                        "The PDF is at {}. It is a copy, made now: ask again after a change.",
                        file.display()
                    );
                    if outdated {
                        text += " It is from before the current errors.";
                    }
                    Ok(Sight::Text(text))
                })
            }
            Look::Log(kind, part) => {
                let answer = log_of(preview.read(cx), kind)
                    .map(|lines| Sight::Text(part.of(lines.into_iter())))
                    .ok_or_else(|| {
                        format!("There is no such log. {}", describe_logs(preview.read(cx)))
                    });
                Task::ready(answer)
            }
        }
    }

    /// The preview that shows a file of the project, also if it is not open.
    fn preview_for_agent(
        &mut self,
        file: &Path,
        cx: &mut Context<Self>,
    ) -> Result<Entity<Preview>, String> {
        let folder = self.folder.clone().ok_or("No folder is open in Ream")?;
        let path = folder.join(file).canonicalize();
        let path = path.map_err(|error| format!("{}: {error}", file.display()))?;
        if !path.starts_with(&folder) {
            return Err("The file is not in the project".into());
        }
        let text = self.text_for_agent(&path, cx);
        let text = text.map_err(|error| error.to_string())?;
        let main = self.main_file_for(&path, &text, cx).ok_or(
            "This file cannot be built on its own. Name the Typst or LaTeX file that uses it.",
        )?;
        if let Some(preview) = self.previews.for_agent(&main, cx) {
            return Ok(preview);
        }
        let preview = Preview::new(Some(&folder), &main, &self.versions);
        let preview = preview.map_err(|error| format!("{error:#}"))?;
        let preview = cx.new(|_| preview);
        self.previews.set_for_agent(preview.clone());
        Ok(preview)
    }

    pub fn agent_changed_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_outside_changes(window, cx);
        if let Some(document) = self.active_document().cloned() {
            self.refresh_preview_of(&document, true, cx);
        }
    }
}

/// The lines of a log of the last build.
fn log_of(preview: &Preview, kind: LogKind) -> Option<Vec<&str>> {
    let text = match kind {
        LogKind::Latex => {
            let lines = preview.log.as_ref()?.iter();
            return Some(lines.map(|it| it.as_ref()).collect());
        }
        LogKind::Bibliography => &preview.bibliography,
        LogKind::Console => &preview.console,
    };
    let text = text.as_ref().filter(|it| !it.trim().is_empty())?;
    Some(text.lines().collect())
}

fn describe_logs(preview: &Preview) -> String {
    let logs: Vec<_> = LogKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let count = log_of(preview, kind)?.len();
            Some(format!("{} ({count} lines)", kind.name()))
        })
        .collect();
    if logs.is_empty() {
        "The last build left no logs.".into()
    } else {
        format!("Logs of the last build: {}.", logs.join(", "))
    }
}

/// The result of a build in words.
fn describe(preview: &Preview) -> String {
    let mut lines = vec![format!("Built {}.", preview.main().display())];
    for problem in &preview.problems {
        let kind = if problem.is_error { "error" } else { "warning" };
        let place = problem.place.as_ref().map_or(String::new(), |place| {
            format!("{}:{}: ", preview.path_of(place).display(), place.line)
        });
        let hints: String = problem.hints.iter().map(|it| format!(" ({it})")).collect();
        lines.push(format!("{kind}: {place}{}{hints}", problem.message));
    }
    if preview.log.is_some() || preview.console.is_some() {
        lines.push(describe_logs(preview));
    }
    let has_errors = preview.problems.iter().any(|it| it.is_error);
    let pages = preview.page_count();
    lines.push(if !preview.has_pdf() {
        // Says why, for example that LaTeX is not installed.
        format!("There are no pages. {}", preview.status)
    } else if has_errors {
        format!("What can be viewed ({pages} pages) is from before the errors.")
    } else {
        format!("The document was built. Number of pages: {pages}.")
    });
    lines.join("\n")
}

/// What the chat tells the agent about where the user is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatFocus {
    pub path: PathBuf,
    /// The first and last line of the selection, or the caret twice; from 1.
    pub lines: (usize, usize),
    pub selected: Option<String>,
}
