//! Starts a project from a template.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gpui_kit::{AppContext as _, Context, Window};
use ream_toolchain::Tool;
use ream_typeset::{catalog::Catalog, template};

use super::{
    Workspace,
    picker::{Choice, Pick},
};
use crate::{
    settings::Settings,
    spelling,
    templates::{self, TEMPLATES, Template},
};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Start {
    Own(&'static Template),
    /// From Typst Universe, with its name and full description there.
    Universe {
        name: String,
        spec: String,
    },
}

impl Start {
    fn name(&self) -> &str {
        match self {
            Self::Own(template) => template.name,
            Self::Universe { name, .. } => name,
        }
    }

    /// Returns the main file. Slow.
    fn create(&self, folder: &Path, author: &str, english: &str) -> Result<PathBuf> {
        match self {
            Self::Own(template) => template.create(folder, author, english),
            Self::Universe { spec, .. } => {
                // Nothing is left behind if there is no connection.
                let template = template::Template::get(spec)?;
                templates::prepare(folder)?;
                template.copy_to(folder)
            }
        }
    }
}

/// The list of Typst Universe. Slow.
pub(super) fn universe(typst: Option<&ream_toolchain::Version>) -> Result<Catalog> {
    let folder = dirs::cache_dir().context("there is no place for the list")?;
    let file = folder.join("ream").join("typst-packages.json");
    Catalog::load(&file, typst)
}

impl Workspace {
    pub(super) fn pick_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.open_picker(tr!("New project from a template"), "", window, cx);
        let own = TEMPLATES.iter().map(|it| {
            let pick = Pick::Template(Start::Own(it));
            let text = |english| ream_i18n::text(english).to_owned();
            Choice::new(text(it.title), text(it.about), pick)
        });
        let own = own.collect();
        list.update(cx, |list, cx| list.fill(own, cx));
        let typst = self.versions.get(Tool::Typst).cloned();
        let loading = cx.background_spawn(async move {
            let catalog = universe(typst.as_ref())?;
            let found = catalog.search("").into_iter().filter(|it| it.is_template());
            let choices = found.map(|it| {
                let (name, spec) = (it.name.clone(), it.spec());
                let detail = tr!(
                    "Typst Universe · {description}",
                    description = it.description
                );
                let pick = Pick::Template(Start::Universe {
                    name: name.clone(),
                    spec,
                });
                Choice::new(name, detail, pick)
            });
            anyhow::Ok(choices.collect::<Vec<_>>())
        });
        list.update(cx, |_, cx| {
            cx.spawn(async move |list, cx| {
                // Our own ones are enough without a connection.
                if let Ok(choices) = loading.await {
                    list.update(cx, |list, cx| list.add(choices, cx)).ok();
                }
            })
            .detach();
        });
    }

    /// Asks where the project should go.
    pub(super) fn place_project(
        &mut self,
        start: Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let beside = self.folder.as_deref().and_then(Path::parent);
        let place = beside.map(Path::to_path_buf);
        let place = place.or_else(dirs::document_dir).or_else(dirs::home_dir);
        let answer = cx.prompt_for_new_path(&place.unwrap_or_default(), Some(start.name()));
        cx.spawn_in(window, async move |this, cx| {
            let folder = match answer.await {
                Ok(Ok(Some(folder))) => folder,
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.status = tr!(
                            "Cannot show the file dialog: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into();
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                _ => return,
            };
            this.update_in(cx, |this, window, cx| {
                this.create_project(start, folder, window, cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn create_project(
        &mut self,
        start: Start,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.status = tr!("Creating {folder}…", folder = folder.display()).into();
        cx.notify();
        let author = cx.global::<Settings>().name.clone();
        let english = spelling::usual_language(cx).map_or("en", |it| it.code);
        // The main file of a notebook brings in its notes, one by one.
        let has_notes = matches!(&start, Start::Own(it) if it.name == "notebook");
        let target = folder.clone();
        let work = cx.background_spawn(async move { start.create(&target, &author, english) });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |this, window, cx| {
                let main = match result {
                    Ok(main) => main,
                    Err(error) => {
                        this.status = tr!(
                            "No new project: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into();
                        return cx.notify();
                    }
                };
                let created = tr!("Created {folder}", folder = folder.display());
                this.change_folder(folder, window, cx, move |this, window, cx| {
                    if has_notes
                        && main.extension().is_some_and(|it| it == "tex")
                        && !this.builds_one_note(cx)
                    {
                        this.toggle_one_note(cx);
                    }
                    this.open_path(&main, window, cx);
                    // Chapters in Typst do not say where they belong.
                    if main.extension().is_some_and(|it| it == "typ") {
                        let main = main.canonicalize().unwrap_or(main);
                        this.choose_main_file(Some(main), window, cx);
                    }
                    this.status = created.into();
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
    }
}
