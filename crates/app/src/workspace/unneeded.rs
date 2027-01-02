//! When created files are deleted, the lines that Ream added to a
//! preamble for them may no longer be needed. Ream offers to take out
//! those that no other created file needs, and nothing else.

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    App, Context, ParentElement as _, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
    },
    div, px,
};
use ream_creators::{Language, Need, imports};
use ream_project::encoding::read_text;

use super::Workspace;
use crate::chat::changes::{compare, render_changes};

impl Workspace {
    /// After created files are gone, offers to take out what Ream added to
    /// a LaTeX file of the project for them, if nothing needs it any more.
    pub(super) fn offer_unneeded_anywhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let marked = self.project_texts(cx).into_iter().find(|it| {
            it.language == "latex"
                && it.text.contains(imports::latex::MARK)
                && self.without_unneeded(&it.path, cx).is_some()
        });
        if let Some(main) = marked {
            self.offer_unneeded(main.path, window, cx);
        }
    }

    /// What the preamble of `main` would be without the lines that Ream
    /// added and no created file of the project needs any more.
    pub(super) fn without_unneeded(
        &self,
        main: &Path,
        cx: &App,
    ) -> Option<(super::rename::ProjectText, String)> {
        let folder = self.folder.as_ref()?;
        let needs: Vec<Need> = created_files(folder)
            .iter()
            .filter_map(|it| read_text(it).ok())
            .filter_map(|it| ream_creators::open(&it).ok())
            .flat_map(|it| it.needs)
            .collect();
        let main_text = self
            .project_texts(cx)
            .into_iter()
            .find(|it| it.path == main)?;
        let new = imports::latex::unneeded(&main_text.text, &needs);
        (new != main_text.text).then_some((main_text, new))
    }

    /// Shows what would go from `main`, and takes it out if the user agrees.
    pub(super) fn offer_unneeded(
        &mut self,
        main: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((old, new)) = self.without_unneeded(&main, cx) else {
            return;
        };
        let lines = compare(&old.text, &new);
        let name = main
            .file_name()
            .map_or(String::new(), |it| it.to_string_lossy().into_owned());
        let workspace = cx.entity();
        let remove = Rc::new(move |window: &mut Window, cx: &mut App| {
            workspace.update(cx, |it, cx| {
                // Looked at again: the text may have changed since.
                let Some((file, new)) = it.without_unneeded(&main, cx) else {
                    return;
                };
                if let Err(error) = it.change_text(&file, &new, window, cx) {
                    it.status = tr!(
                        "Not changed: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                }
                let workspace = cx.entity();
                window.defer(cx, move |_, cx| {
                    workspace.update(cx, |it, cx| it.refresh_previews(true, |_| true, cx));
                });
                cx.notify();
            });
        });
        window.open_dialog(cx, move |dialog, _, cx| {
            let (remove, on_enter) = (remove.clone(), remove.clone());
            dialog
                .title(tr!("Packages no longer needed"))
                .w(px(560.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_sm().child(tr!(
                            "Ream added these lines to {file} for created files, and none of them needs them any more. Ream removes them so:",
                            file = name.clone()
                        )))
                        .child(render_changes(("unneeded", 0), &lines, px(240.), cx)),
                )
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Keep them"))))
                        .child(
                            Button::new("remove-packages")
                                .primary()
                                .label(tr!("Remove them"))
                                .on_click(move |_, window, cx| {
                                    remove(window, cx);
                                    window.close_dialog(cx);
                                }),
                        ),
                )
                .on_ok(move |_, window, cx| {
                    on_enter(window, cx);
                    true
                })
        });
    }
}

/// The files of creators at or under `path`: in any folder `created`, a
/// few levels deep.
pub(super) fn created_files(path: &Path) -> Vec<PathBuf> {
    fn visit(folder: &Path, is_created: bool, depth: usize, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let is_created = is_created || name == ream_creators::FOLDER;
            if path.is_dir() {
                if depth > 0 {
                    visit(&path, is_created, depth - 1, found);
                }
            } else if is_created && Language::of(&path).is_some() {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    let is_created = path
        .components()
        .any(|it| it.as_os_str() == ream_creators::FOLDER);
    if path.is_file() {
        if is_created && Language::of(path).is_some() {
            found.push(path.to_path_buf());
        }
    } else {
        visit(path, is_created, 6, &mut found);
    }
    found
}
