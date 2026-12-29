//! Files that go into the document, from their viewer or dragged in.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, ExternalPaths, Image, ImageFormat, Window,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};
use ream_project::manage;
use tempfile::TempDir;

use super::Workspace;
use crate::{
    document::Document,
    insert::{Target, conversion},
    languages::language_of,
    viewer::Kind,
};

impl Workspace {
    /// Offers to put what is shown into the document behind it.
    pub(super) fn render_insert(&self, cx: &mut Context<Self>) -> Option<Button> {
        let viewer = self.shown_viewer()?.read(cx);
        let document = &self.tabs.documents.get(self.tabs.active)?.document;
        let language = self.target_for(document, cx).ok()?.language;
        if self.is_viewer(cx) {
            return None;
        }
        let button = Button::new("insert-picture").xsmall();
        if let Err(reason) = viewer.fits_into(language)? {
            return Some(button.label(reason).ghost());
        }
        let title = document.read(cx).title();
        let label = match conversion(viewer.kind(), language) {
            Some(_) if viewer.kind() == Kind::Video => {
                tr!("Insert a still picture into {title}", title = title)
            }
            Some(ending) => {
                let ending = ending.to_uppercase();
                tr!(
                    "Convert to {ending} and insert into {title}",
                    ending = ending,
                    title = title
                )
            }
            None => tr!("Insert into {title}", title = title),
        };
        let insert = cx.listener(|this, _, window, cx| this.insert_shown(window, cx));
        Some(button.primary().label(label).on_click(insert))
    }

    pub(super) fn insert_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .shown_viewer()
            .map(|it| it.read(cx).path().to_path_buf())
        else {
            return;
        };
        let Some(document) = self
            .tabs
            .documents
            .get(self.tabs.active)
            .map(|it| it.document.clone())
        else {
            return;
        };
        self.insert_files(&document, vec![path], window, cx);
    }

    fn target_for(&self, document: &Entity<Document>, cx: &App) -> Result<Target, &'static str> {
        let document = document.read(cx);
        let path = document.path();
        let path = path.ok_or(tr!(
            "Save the document first, so that it can find the files"
        ))?;
        let language = language_of(path);
        if !matches!(language, "latex" | "typst") {
            return Err(tr!("Files can only go into LaTeX and Typst documents"));
        }
        // LaTeX looks from the main file, Typst from the one with the code.
        let main = self.main_file_of(document, cx);
        let main = main.filter(|_| language == "latex");
        let from = main.as_deref().unwrap_or(path).parent();
        let from = from.unwrap_or(Path::new("/")).to_path_buf();
        let project = self.folder.clone().filter(|it| path.starts_with(it));
        let text = document.text(cx);
        Ok(Target {
            language,
            project: project.unwrap_or_else(|| from.clone()),
            from,
            has_links: text.contains("{hyperref}") || text.contains("{beamer}"),
        })
    }

    /// Puts a picture without a file at the caret, such as a screenshot.
    pub(super) fn insert_picture(
        &mut self,
        document: &Entity<Document>,
        image: &Image,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ending = match image.format() {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Svg => "svg",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tiff => "tiff",
            _ => "png",
        };
        let file = tempfile::tempdir().and_then(|folder| {
            let file = folder.path().join(format!("picture.{ending}"));
            fs::write(&file, image.bytes())?;
            Ok((folder, file))
        });
        match file {
            Ok((folder, file)) => {
                // The project gets a copy, as of any file from outside.
                self.insert_from(document, vec![file], Some(folder), window, cx);
            }
            Err(error) => {
                self.status = tr!(
                    "Cannot paste the picture: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
                cx.notify();
            }
        }
    }

    /// Puts files at the caret, after copying or converting them if needed.
    pub(super) fn insert_files(
        &mut self,
        document: &Entity<Document>,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_from(document, files, None, window, cx);
    }

    /// `temporary` holds pasted files and is removed afterwards.
    fn insert_from(
        &mut self,
        document: &Entity<Document>,
        files: Vec<PathBuf>,
        temporary: Option<TempDir>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match self.target_for(document, cx) {
            _ if self.is_viewer(cx) => Err(tr!("You can only view this project")),
            target => target,
        };
        let target = match target {
            Ok(target) => target,
            Err(problem) => {
                self.status = problem.into();
                return cx.notify();
            }
        };
        self.status = tr!("Preparing the file…").into();
        cx.notify();
        let work = cx.background_spawn(async move {
            let (mut codes, mut problems, mut others) = (Vec::new(), Vec::new(), 0);
            for file in files {
                let code = if temporary.is_some() {
                    target.prepare_pasted(&file)
                } else {
                    target.prepare(&file)
                };
                match code {
                    Ok(Some(code)) => codes.push(code),
                    Ok(None) => others += 1,
                    Err(error) => problems.push(format!("{error:#}")),
                }
            }
            drop(temporary);
            (codes.join("\n"), problems.join("; "), others)
        });
        let document = document.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let (code, problems, others) = work.await;
            this.update_in(cx, |this, window, cx| {
                this.status = if !problems.is_empty() {
                    tr!("Not inserted: {problems}", problems = problems).into()
                } else if others > 0 {
                    tr!("The file is in the project, but there is no code for such files").into()
                } else {
                    "".into()
                };
                if let Some(document) = document.upgrade()
                    && !code.is_empty()
                {
                    this.insert_code(&document, code, window, cx);
                }
                this.scan_folder(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn insert_code(
        &mut self,
        document: &Entity<Document>,
        mut code: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut open = self.tabs.documents.iter();
        let Some(index) = open.position(|it| it.document == *document) else {
            return;
        };
        let editor = document.read(cx).editor.clone();
        let text = document.read(cx).text(cx);
        let (anchor, head) = editor.read(cx).selection(cx);
        let (before, after) = (&text[..anchor.min(head)], &text[anchor.max(head)..]);
        let starts_line = before.is_empty() || before.ends_with('\n');
        if starts_line && !after.is_empty() && !after.starts_with('\n') {
            // A heading, for example, has to begin its line.
            code.push('\n');
        }
        let status = self.status.clone();
        self.activate(index, window, cx);
        self.status = status;
        editor.update(cx, |editor, cx| editor.insert(&code, window, cx));
        if code.contains("\\includegraphics") {
            self.add_package("graphicx", window, cx);
        }
    }

    /// Copies files from outside into a folder of the project.
    pub(super) fn copy_files(
        &mut self,
        files: &ExternalPaths,
        folder: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.is_viewer(cx) {
            self.status = tr!("You can only view this project").into();
            return cx.notify();
        }
        let files = files.paths().to_vec();
        let copying = cx.background_spawn(async move {
            let results = files.iter().map(|it| manage::copy_into(&folder, it));
            results.filter_map(Result::err).next()
        });
        self.status = tr!("Copying…").into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let problem = copying.await;
            this.update(cx, |this, cx| {
                this.status = match problem {
                    Some(error) => tr!(
                        "Cannot copy it: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                    None => tr!("Copied into the project").into(),
                };
                this.scan_folder(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Files that were dropped beside the text.
    pub(super) fn open_dropped(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in files.paths() {
            if path.is_dir() {
                self.change_folder(path.clone(), window, cx, |_, _, _| {});
            } else {
                self.open_path(path, window, cx);
            }
        }
    }
}
