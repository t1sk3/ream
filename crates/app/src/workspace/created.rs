//! Saving what the creators make: each into a file of its own under
//! `created/`, with the line that includes it at the caret, and what it
//! needs from outside: LaTeX packages offered for the preamble, Typst
//! packages kept in the shared `created/packages.typ`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    Anchor, AnyElement, App, Context, Div, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window,
    assets::IconName,
    base::input::Enter,
    component::{
        Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        popover::Popover,
    },
    div, px,
};
use ream_creators::{Creator, Language, imports};
use ream_project::TextFile;

use super::{
    Workspace,
    table_creator::{ChangedByHand, creator_language, free_name, name_from, relative},
};
use crate::document::Document;

gpui_kit::actions!(creator, [InsertCreated]);

/// Where the keys of every creator work.
pub const KEY_CONTEXT: &str = "Creator";

/// The content of a creator's window, where Ctrl+Enter (Cmd+Enter) inserts
/// or saves, also while typing in one of its fields. `finish` says whether
/// the window can close.
pub(super) fn finishing(
    content: impl IntoElement,
    finish: impl Fn(&mut Window, &mut App) -> bool + Clone + 'static,
) -> AnyElement {
    let on_key = finish.clone();
    div()
        .key_context(KEY_CONTEXT)
        .on_action(move |_: &InsertCreated, window, cx| {
            if on_key(window, cx) {
                window.close_dialog(cx);
            }
        })
        // A field has the key for itself, as the second way to press Enter.
        .capture_action(move |action: &Enter, window, cx| {
            if action.secondary {
                cx.stop_propagation();
                if finish(window, cx) {
                    window.close_dialog(cx);
                }
            }
        })
        .child(content)
        .into_any_element()
}

/// Buttons that belong together, in a frame of their own.
pub(super) fn group(border: Hsla) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .p_1()
        .rounded_md()
        .border_1()
        .border_color(border)
}

/// A button that shows how a creator works, in a box that stays open while
/// it is read. `hints` are its paragraphs.
pub(super) fn help(id: &'static str, hints: Vec<SharedString>) -> Popover {
    Popover::new(id)
        .anchor(Anchor::BottomLeft)
        .trigger(
            Button::new((id, 0usize))
                .small()
                .ghost()
                .icon(IconName::CircleQuestionMark)
                .label(tr!("How it works"))
                .tooltip(tr!("The keys, and what you can click")),
        )
        .content(move |_, _, _| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .max_w(px(420.))
                .text_sm()
                .children(hints.iter().map(|it| div().child(it.clone())))
        })
}

/// The bottom of a creator: its own buttons, and how it works.
pub(super) fn bottom(id: &'static str, hints: Vec<SharedString>) -> Div {
    toolbar().child(help(id, hints))
}

/// A row of groups.
pub(super) fn toolbar() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}

impl Workspace {
    /// Puts `model` into the open document: into a file of its own in
    /// `folder` of the main file's folder, named after `name`, with the
    /// line that includes it at the caret. `with_paths` makes the paths in
    /// the model fit the file. A document without a file yet gets the code
    /// itself, which moves to a file when the document is saved.
    pub(super) fn save_created<T: Creator>(
        &mut self,
        folder: &str,
        name: &str,
        model: &T,
        with_paths: impl FnOnce(&T, &Path) -> T,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<PathBuf> {
        let Some(document) = self.active_document() else {
            bail!(tr!("Open a document first"));
        };
        let document = document.read(cx);
        let Some(language) = creator_language(&document.place()) else {
            bail!(tr!("This can only go into LaTeX and Typst documents"));
        };
        let main = self
            .main_file_of(document, cx)
            .unwrap_or_else(|| document.place());
        let (code, file, needs) = if document.path().is_none() {
            let in_project = self.typst_versions(None, cx);
            let written = ream_creators::write_inline(model, language, |needs| {
                imports::typst::update(Some(""), needs, &in_project)
            })?;
            let code = written.text.trim_end().to_owned();
            (code, document.place(), written.code.needs)
        } else {
            let path = document.path().context("no file")?;
            let (file, line, written) =
                self.write_created(path, &main, folder, name, model, with_paths, cx)?;
            (line, file, written.code.needs)
        };
        let workspace = cx.entity();
        window.defer(cx, move |window, cx| {
            workspace.update(cx, |it, cx| {
                it.insert_block(|_| code, window, cx);
                if language == Language::Latex {
                    it.offer_packages(&main, &needs, window, cx);
                }
                it.scan_folder(cx);
            });
        });
        Ok(file)
    }

    /// Writes `model` to a file of its own for the document at `path`, whose
    /// main file is `main`, and gives that file and the line that includes it.
    #[allow(clippy::too_many_arguments)]
    fn write_created<T: Creator>(
        &self,
        path: &Path,
        main: &Path,
        folder: &str,
        name: &str,
        model: &T,
        with_paths: impl FnOnce(&T, &Path) -> T,
        cx: &App,
    ) -> Result<(PathBuf, String, ream_creators::Written)> {
        let language = creator_language(path).context("not a document")?;
        let here = path.parent().context("no folder")?.to_path_buf();
        let main_folder = main.parent().map_or(here.clone(), Path::to_path_buf);
        let folder = main_folder.join(folder);
        let file = free_name(&folder, name, language.ending());

        let model = with_paths(model, &file);
        let written = ream_creators::write(&model, language, &packages_path())?;
        fs::create_dir_all(&folder)?;
        let encoding = self.encoding_of(main, cx);
        let encoding = encoding.filter(|_| language == Language::Latex);
        let text_file = TextFile::missing(file.clone()).in_encoding(encoding);
        text_file.save(&written.text)?;
        if language == Language::Typst {
            self.keep_typst_packages(&main_folder, &written.code.needs, cx)?;
        }

        // LaTeX reads `\input` from the main file's folder, Typst from the file's own.
        let line = match language {
            Language::Latex => {
                let relative = relative(&main_folder, &file.with_extension(""));
                format!("\\input{{{relative}}}")
            }
            Language::Typst => format!("#include \"{}\"", relative(&here, &file)),
        };
        Ok((file, line, written))
    }

    /// Moves what the creators put into `document` while it had no file to
    /// files of their own, for the file at `path` that it is about to get.
    /// Before it gets it: the editor's colours start anew with the file's
    /// language, and an edit at that moment would leave them out.
    pub(super) fn move_out_created(
        &mut self,
        document: &Entity<Document>,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use ream_creators::{
            diagram::Diagram, figure::Figure, listing::Listing, plot::Plot, table::Table,
        };

        let text = document.read(cx).text(cx);
        let mut problems = Vec::new();
        for block in ream_creators::inline_blocks(&text).into_iter().rev() {
            let line = ream_creators::open_inline(&text[block.clone()]).and_then(|opened| {
                let line = if opened.kind == Table::KIND {
                    let table = opened.model::<Table>()?;
                    let name = super::table_creator::name_of(&table);
                    let made = self.write_created(
                        path,
                        path,
                        super::table_creator::FOLDER,
                        &name,
                        &table,
                        super::table_creator::linked_from,
                        cx,
                    );
                    made?.1
                } else if opened.kind == Diagram::KIND {
                    let diagram = opened.model::<Diagram>()?;
                    let name = name_from(&diagram.label, &diagram.caption, "diagram");
                    let made = self.write_created(
                        path,
                        path,
                        super::diagram_creator::FOLDER,
                        &name,
                        &diagram,
                        |it, _| it.clone(),
                        cx,
                    );
                    made?.1
                } else if opened.kind == Figure::KIND {
                    let figure = opened.model::<Figure>()?;
                    let name = name_from(&figure.label, &figure.caption, "figure");
                    let made = self.write_created(
                        path,
                        path,
                        super::figure_creator::FOLDER,
                        &name,
                        &figure,
                        super::figure_creator::with_paths_from,
                        cx,
                    );
                    made?.1
                } else if opened.kind == <ream_creators::slides::Deck as Creator>::KIND {
                    let deck = opened.model::<ream_creators::slides::Deck>()?;
                    let made = self.write_created(
                        path,
                        path,
                        ream_creators::slides::FOLDER,
                        "talk",
                        &deck,
                        super::slide_creator::with_paths_from,
                        cx,
                    );
                    made?.1
                } else if opened.kind == Listing::KIND {
                    let listing = opened.model::<Listing>()?;
                    let name = name_from(&listing.label, &listing.caption, "listing");
                    let made = self.write_created(
                        path,
                        path,
                        super::listing_creator::FOLDER,
                        &name,
                        &listing,
                        |it, _| it.clone(),
                        cx,
                    );
                    made?.1
                } else {
                    let plot = opened.model::<Plot>()?;
                    let name = name_from(&plot.label, &plot.caption, "plot");
                    let made = self.write_created(
                        path,
                        path,
                        super::plot_creator::FOLDER,
                        &name,
                        &plot,
                        super::plot_creator::with_paths_from,
                        cx,
                    );
                    made?.1
                };
                Ok(line)
            });
            match line {
                Ok(line) => {
                    let editor = document.read(cx).editor.clone();
                    // The block ends with its line break, which stays.
                    let end = block.end - usize::from(text[..block.end].ends_with('\n'));
                    editor.update(cx, |it, cx| {
                        it.replace_range(block.start..end, &line, window, cx)
                    });
                }
                Err(error) => problems.push(crate::problem::explain(&error)),
            }
        }
        if !problems.is_empty() {
            self.status = tr!(
                "Kept in the document, not in a file of its own: {problems}",
                problems = problems.join("; ")
            )
            .into();
        }
        self.scan_folder(cx);
        cx.notify();
    }

    /// Writes `model` back to its `file`, unless someone changed the code
    /// there by hand and `is_sure` is not set.
    pub(super) fn save_created_again<T: Creator>(
        &mut self,
        model: &T,
        file: &Path,
        is_sure: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let language = creator_language(file).context("not a document")?;
        let (text_file, old) = self.open_text(file, cx)?;
        if !is_sure && ream_creators::open(&old).is_ok_and(|it| it.is_changed_by_hand) {
            return Err(ChangedByHand.into());
        }
        let written = ream_creators::write(model, language, &packages_path())?;
        text_file.save(&written.text)?;
        match language {
            Language::Latex => {
                if let Some(main) = self.main_file_for(file, &old, cx)
                    && main.as_path() != file
                {
                    let workspace = cx.entity();
                    window.defer(cx, move |window, cx| {
                        workspace.update(cx, |it, cx| {
                            it.offer_packages(&main, &written.code.needs, window, cx)
                        });
                    });
                }
            }
            Language::Typst => {
                // `created/<kind>/file.typ`: the shared file is two up.
                let created = file.parent().and_then(Path::parent);
                if let Some(main_folder) = created.and_then(Path::parent) {
                    self.keep_typst_packages(main_folder, &written.code.needs, cx)?;
                }
            }
        }
        // No include line comes in, which would show it.
        if let Some(copied) = self.copied.take() {
            self.status = copied;
        }
        Ok(())
    }

    /// Adds what `needs` has of Typst packages to `created/packages.typ`
    /// in `main_folder`, at the versions the project already imports.
    fn keep_typst_packages(
        &self,
        main_folder: &Path,
        needs: &[ream_creators::Need],
        cx: &gpui_kit::App,
    ) -> Result<()> {
        if !needs
            .iter()
            .any(|it| matches!(it, ream_creators::Need::Typst { .. }))
        {
            return Ok(());
        }
        let file = main_folder
            .join(ream_creators::FOLDER)
            .join(imports::typst::FILE);
        let existing = fs::read_to_string(&file).ok();
        let in_project = self.typst_versions(Some(&file), cx);
        let text = imports::typst::update(existing.as_deref(), needs, &in_project);
        if existing.as_deref() != Some(text.as_str()) {
            fs::create_dir_all(file.parent().context("no folder")?)?;
            fs::write(&file, text)?;
        }
        Ok(())
    }
}

impl Workspace {
    /// Copies the files at `paths` that lie outside the open project into
    /// its folder `into`, as Typst reads only files inside the project, and
    /// points the paths at the copies. A file used twice is copied once.
    pub(super) fn bring_in<'a>(
        &mut self,
        paths: impl IntoIterator<Item = &'a mut String>,
        into: &str,
    ) -> Result<()> {
        let Some(project) = self.folder.clone() else {
            return Ok(());
        };
        let project = project.canonicalize().unwrap_or(project);
        let mut copied: Vec<(PathBuf, PathBuf)> = Vec::new();
        for path in paths {
            let source = PathBuf::from(path.as_str());
            if !source.is_absolute() || !source.is_file() {
                continue;
            }
            let source = source.canonicalize().unwrap_or(source);
            if source.starts_with(&project) {
                continue;
            }
            let copy = match copied.iter().find(|(from, _)| *from == source) {
                Some((_, copy)) => copy.clone(),
                None => {
                    let folder = project.join(into);
                    fs::create_dir_all(&folder)?;
                    let stem = source
                        .file_stem()
                        .map_or("file".into(), |it| it.to_string_lossy());
                    let ending = source
                        .extension()
                        .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                    let copy = free_name(&folder, &stem, &ending);
                    let copy = if ending.is_empty() {
                        copy.with_extension("")
                    } else {
                        copy
                    };
                    fs::copy(&source, &copy)?;
                    copied.push((source, copy.clone()));
                    copy
                }
            };
            *path = copy.to_string_lossy().into_owned();
        }
        if let Some((_, copy)) = copied.first() {
            let name = |it: &Path| {
                it.file_name()
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned())
            };
            let names: Vec<_> = copied.iter().map(|(_, it)| name(it)).collect();
            // Shown once the include line is in, which clears the status.
            self.copied = Some(
                tr!(
                    "Copied {files} into {folder}, as documents only read files inside the project",
                    files = names.join(", "),
                    folder = relative(&project, copy.parent().unwrap_or(&project))
                )
                .into(),
            );
        }
        Ok(())
    }

    /// The versions of Typst packages that the project imports, but for in
    /// `except`.
    fn typst_versions(&self, except: Option<&Path>, cx: &App) -> Vec<(String, String)> {
        self.project_texts(cx)
            .iter()
            .filter(|it| it.language == "typst" && Some(it.path.as_path()) != except)
            .flat_map(|it| imports::typst::versions_in(&it.text))
            .collect()
    }
}

/// Where the shared Typst file is, seen from a created file.
fn packages_path() -> String {
    format!("../{}", imports::typst::FILE)
}
