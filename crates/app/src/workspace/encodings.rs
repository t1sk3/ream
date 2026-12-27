//! LaTeX files that are not in UTF-8: which encoding they are in, and
//! converting them when the user asks for it.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, PromptButton, PromptLevel, Window,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};
use ream_project::{
    Entry, OldEncoding, TextFile,
    encoding::{ask_for_utf8, is_latex},
    scan,
};

use super::Workspace;
use crate::document::Document;

/// More names than this do not help in a question.
const MAX_NAMES: usize = 12;

/// A file that converting changes.
struct ToConvert {
    path: PathBuf,
    found: Found,
    /// The text with `\usepackage[utf8]{inputenc}`, if it asked for something
    /// else.
    new: Option<String>,
    is_old: bool,
}

enum Found {
    Open(Entity<Document>),
    Closed(TextFile, String),
}

impl Workspace {
    /// Opens a text, which may be in an older encoding if it is for LaTeX.
    pub(super) fn open_text(&self, path: &Path, cx: &App) -> io::Result<(TextFile, String)> {
        let usual = self.usual_encoding(path, cx);
        let (mut file, text) = TextFile::open_any(path, usual)?;
        if self.is_shared(cx) {
            // The others get such a text as UTF-8.
            file.prefer_utf8();
        }
        Ok((file, text))
    }

    /// A file that is to be made at `path`, in the encoding that the others of
    /// its document have.
    pub(super) fn new_text(&self, path: PathBuf, cx: &App) -> TextFile {
        let usual = self.usual_encoding(&path, cx);
        let usual = usual.filter(|_| !self.is_shared(cx));
        TextFile::missing(path).in_encoding(usual)
    }

    /// The older encoding that LaTeX expects of a part or a bibliography at
    /// `path`, as its main file has it.
    fn usual_encoding(&self, path: &Path, cx: &App) -> Option<OldEncoding> {
        let folder = self.folder.as_deref()?;
        if !is_latex(path) || !path.starts_with(folder) {
            return None;
        }
        let text = fs::read(path).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        if text.contains("\\documentclass") {
            // It speaks for itself.
            return None;
        }
        let main = self.main_file_for(path, &text, cx);
        let main = main.filter(|it| it != path).or_else(|| {
            let active = self.tabs.documents.get(self.tabs.active)?;
            self.main_file_of(active.document.read(cx), cx)
        });
        let main = main.filter(|it| it != path && it.starts_with(folder))?;
        self.encoding_of(&main, cx)
    }

    /// The older encoding of a LaTeX file that is open or on disk, for what
    /// Ream writes for it. In a shared project that is always UTF-8, unless
    /// the file really is in an older one.
    pub(super) fn encoding_of(&self, path: &Path, cx: &App) -> Option<OldEncoding> {
        let documents = self.tabs.documents.iter();
        let open = documents
            .map(|it| it.document.read(cx))
            .find(|it| it.path() == Some(path));
        if let Some(open) = open {
            return open.encoding();
        }
        let (mut file, _) = TextFile::open_any(path, None).ok()?;
        if self.is_shared(cx) {
            file.prefer_utf8();
        }
        file.encoding()
    }

    /// Those of the open documents that have one, for LaTeX.
    pub(super) fn encodings(&self, cx: &App) -> HashMap<PathBuf, OldEncoding> {
        let documents = self.tabs.documents.iter();
        documents
            .map(|it| it.document.read(cx))
            .filter_map(|it| Some((it.place(), it.encoding()?)))
            .collect()
    }

    /// Before the project is shared: whatever is UTF-8 on disk goes to the
    /// others as text, and has to stay UTF-8 here.
    pub(super) fn prefer_utf8(&self, cx: &mut Context<Self>) {
        for open in &self.tabs.documents {
            if open.document.read(cx).encoding().is_some() {
                open.document.update(cx, |document, cx| {
                    document.prefer_utf8();
                    cx.notify();
                });
            }
        }
    }

    /// Says that the document that was just opened is not in UTF-8.
    pub(super) fn tell_encoding(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        if let Some(encoding) = document.encoding() {
            self.status = tr!(
                "{file} is not in UTF-8. Ream reads and saves it as {encoding}.",
                file = document.title(),
                encoding = encoding.name()
            )
            .into();
            cx.notify();
        }
    }

    /// The encoding of the document, and a way out of it.
    pub(super) fn render_encoding(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let encoding = self.active_document()?.read(cx).encoding()?;
        Some(
            Button::new("encoding")
                .xsmall()
                .ghost()
                .label(tr!(
                    "{encoding}: convert to UTF-8…",
                    encoding = encoding.name()
                ))
                .on_click(cx.listener(|this, _, window, cx| this.ask_to_convert(window, cx))),
        )
    }

    /// Asks whether to convert the LaTeX files of the project, and does it.
    pub(super) fn ask_to_convert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.active_document().cloned() else {
            return;
        };
        if self.is_viewer(cx) {
            self.status = tr!("You can only view this project").into();
            return cx.notify();
        }
        let files = match self.to_convert(&document, cx) {
            Ok(files) => files,
            Err(error) => return self.report_not_converted(&error, cx),
        };
        let old = files.iter().filter(|it| it.is_old);
        let asking = files.iter().filter(|it| it.new.is_some());
        let mut detail = Vec::new();
        let old = self.names_of(old);
        if !old.is_empty() {
            detail.push(tr!(
                "Ream writes these files again as UTF-8, with the same letters: {files}.",
                files = old
            ));
        }
        let asking = self.names_of(asking);
        if !asking.is_empty() {
            detail.push(tr!(
                "These files name the old encoding, as the option latin1 of inputenc does, and will name utf8 instead: {files}.",
                files = asking
            ));
        }
        let is_unsaved = |it: &ToConvert| match &it.found {
            Found::Open(document) => document.read(cx).is_dirty(),
            Found::Closed(..) => false,
        };
        if files.iter().any(is_unsaved) {
            detail.push(tr!("What is not saved yet is saved too.").to_string());
        }
        let answer = window.prompt(
            PromptLevel::Info,
            tr!("Convert to UTF-8?"),
            Some(&detail.join("\n\n")),
            &[
                PromptButton::new(tr!("Convert")),
                PromptButton::cancel(tr!("Cancel")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                match this.convert(&document, window, cx) {
                    Ok(()) => this.status = tr!("Converted to UTF-8").into(),
                    Err(error) => this.report_not_converted(&error, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn report_not_converted(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        self.status = tr!(
            "Not converted: {error}",
            error = crate::problem::explain(error)
        )
        .into();
        cx.notify();
    }

    fn names_of<'a>(&self, files: impl Iterator<Item = &'a ToConvert>) -> String {
        let folder = self.folder.as_deref().unwrap_or(Path::new(""));
        let mut names: Vec<_> = files
            .map(|it| {
                let name = it.path.strip_prefix(folder).ok();
                let name = name.or(it.path.file_name().map(Path::new));
                name.unwrap_or(&it.path).display().to_string()
            })
            .collect();
        if names.len() > MAX_NAMES {
            let more = names.split_off(MAX_NAMES).len();
            names.push(trn!(more, "and {n} more", "and {n} more"));
        }
        names.join(", ")
    }

    /// What has to change for `document` to be UTF-8. LaTeX reads all files of
    /// a document in one encoding, so all those of the project go together.
    fn to_convert(&self, document: &Entity<Document>, cx: &mut App) -> Result<Vec<ToConvert>> {
        let path = document.read(cx).path().map(Path::to_path_buf);
        let path = path.context(tr!("save your document first"))?;
        let folder = self.folder.as_ref().filter(|it| path.starts_with(it));
        let mut paths = Vec::new();
        if let Some(folder) = folder {
            add_latex(scan(folder), &mut paths);
        }
        // It may be hidden or ignored.
        if !paths.contains(&path) {
            paths.push(path);
        }
        let mut files = Vec::new();
        for path in paths {
            let open = self.tabs.documents.iter().map(|it| it.document.clone());
            let open = open
                .filter(|it| it.read(cx).path() == Some(&path))
                .collect::<Vec<_>>();
            let (found, text, encoding) = match open.into_iter().next() {
                Some(document) => {
                    let name = document.read(cx).title();
                    if document.update(cx, |document, cx| document.conflicts_with_disk(cx)) {
                        bail!(tr!("Another program changed {name}.", name = name));
                    }
                    let shown = document.read(cx);
                    let (text, encoding) = (shown.text(cx), shown.encoding());
                    (Found::Open(document), text, encoding)
                }
                // Not text, or gone.
                None => match self.open_text(&path, cx) {
                    Ok((file, text)) => {
                        let encoding = file.encoding();
                        (Found::Closed(file, text.clone()), text, encoding)
                    }
                    Err(_) => continue,
                },
            };
            let new = match ask_for_utf8(&text) {
                Ok(new) => new,
                Err(name) => bail!(tr!(
                    "{file} is in the encoding {name}, which Ream does not know",
                    file = path.display(),
                    name = name
                )),
            };
            let is_old = encoding.is_some() && !text.is_ascii();
            let is_open = matches!(found, Found::Open(_)) && encoding.is_some();
            if is_old || is_open || new.is_some() {
                files.push(ToConvert {
                    path,
                    found,
                    new,
                    is_old,
                });
            }
        }
        Ok(files)
    }

    fn convert(
        &mut self,
        document: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // Anew, as time has passed since the question.
        let mut files = self.to_convert(document, cx)?;
        // Those that say which encoding it is come last: if a file cannot be
        // written, the others can still be read right, and tried again.
        files.sort_by_key(|it| it.new.is_some());
        let mut result = Ok(());
        let mut done = Vec::new();
        for ToConvert {
            path, found, new, ..
        } in files
        {
            let written = match found {
                Found::Closed(file, text) => {
                    file.in_encoding(None).save(new.as_deref().unwrap_or(&text))
                }
                Found::Open(document) => {
                    if let Some(new) = &new {
                        let editor = document.read(cx).editor.clone();
                        editor.update(cx, |it, cx| it.change_lines(new, window, cx));
                    }
                    document.update(cx, |document, cx| document.convert_to_utf8(cx))
                }
            };
            if let Err(error) = written {
                result = Err(error).with_context(|| path.display().to_string());
                break;
            }
            done.push(path);
        }
        if let Some(open) = &self.sharing.session {
            // They went to the others as whole files until now.
            open.session.update(cx, |session, cx| {
                for path in &done {
                    session.became_text(path);
                }
                session.read_files(cx);
            });
        }
        self.follow_documents(cx);
        self.look_for_outside_changes(window, cx);
        self.refresh_previews(true, |_| true, cx);
        result
    }
}

fn add_latex(entries: Vec<Entry>, paths: &mut Vec<PathBuf>) {
    for entry in entries {
        match entry.children {
            Some(children) => add_latex(children, paths),
            None if is_latex(&entry.path) => paths.push(entry.path),
            None => {}
        }
    }
}
