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
    AnyElement, App, Context, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, Window, base::input::Enter, component::WindowExt as _, div,
};
use ream_creators::{Creator, Language, imports};

use super::{
    Workspace,
    table_creator::{ChangedByHand, creator_language, free_name, relative},
};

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

/// A row of groups.
pub(super) fn toolbar() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}

impl Workspace {
    /// Writes what `make` gives for the new file into `folder` (such as
    /// `created/tables`) beside the main file, named after `name`, and
    /// includes it where the caret is.
    pub(super) fn save_created<T: Creator>(
        &mut self,
        folder: &str,
        name: &str,
        make: impl FnOnce(&Path) -> T,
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
        let Some(path) = document.path().map(Path::to_path_buf) else {
            bail!(tr!(
                "Save the document first, so that what you made has a place"
            ));
        };
        let here = path.parent().context("no folder")?.to_path_buf();
        let main = self
            .main_file_of(document, cx)
            .unwrap_or_else(|| path.clone());
        let main_folder = main.parent().map_or(here.clone(), Path::to_path_buf);
        let folder = main_folder.join(folder);
        let file = free_name(&folder, name, language.ending());

        let model = make(&file);
        let written = ream_creators::write(&model, language, &packages_path())?;
        fs::create_dir_all(&folder)?;
        fs::write(&file, &written.text)?;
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
        let workspace = cx.entity();
        window.defer(cx, move |window, cx| {
            workspace.update(cx, |it, cx| {
                it.insert_block(|_| line, window, cx);
                if language == Language::Latex {
                    it.offer_packages(&main, &written.code.needs, window, cx);
                }
                it.scan_folder(cx);
            })
        });
        Ok(file)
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
        let old = fs::read_to_string(file)?;
        if !is_sure && ream_creators::open(&old).is_ok_and(|it| it.is_changed_by_hand) {
            return Err(ChangedByHand.into());
        }
        let written = ream_creators::write(model, language, &packages_path())?;
        fs::write(file, &written.text)?;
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
        let in_project: Vec<_> = self
            .project_texts(cx)
            .iter()
            .filter(|it| it.language == "typst" && it.path != file)
            .flat_map(|it| imports::typst::versions_in(&it.text))
            .collect();
        let text = imports::typst::update(existing.as_deref(), needs, &in_project);
        if existing.as_deref() != Some(text.as_str()) {
            fs::create_dir_all(file.parent().context("no folder")?)?;
            fs::write(&file, text)?;
        }
        Ok(())
    }
}

/// Where the shared Typst file is, seen from a created file.
fn packages_path() -> String {
    format!("../{}", imports::typst::FILE)
}
