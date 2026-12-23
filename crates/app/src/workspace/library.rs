//! Dialogs to find packages and fonts for Typst documents.

use std::{fs, path::PathBuf};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_toolchain::{Tool, Version};
use ream_typeset::{
    Downloaded,
    catalog::{Catalog, Package, with_import},
    fonts::{self, Origin, families, is_font},
};

use super::{Workspace, new_project::universe};
use crate::languages::language_of;

/// More would be slow to draw, and nobody reads that far.
const SHOWN: usize = 60;

impl Workspace {
    pub(super) fn open_packages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typst = self.versions.get(Tool::Typst).cloned();
        let workspace = cx.entity();
        let list = cx.new(|cx| PackageList::new(workspace, typst, window, cx));
        let input = list.read(cx).input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(tr!("Typst packages"))
                .w(px(620.))
                .child(list.clone())
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn open_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = cx.entity();
        let folder = self.folder.clone();
        let list = cx.new(|cx| FontList::new(workspace, folder, window, cx));
        let input = list.read(cx).input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog.title(tr!("Fonts")).w(px(620.)).child(list.clone())
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Changes the active document if it is in Typst. Says whether that was
    /// necessary.
    fn change_typst(
        &mut self,
        change: impl FnOnce(&str) -> Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        if self.is_viewer(cx) {
            bail!("you can only view this project");
        }
        let document = self.active_document().context("open a document first")?;
        let document = document.read(cx);
        if language_of(&document.place()) != "typst" {
            bail!("open a Typst document first");
        }
        let Some(new) = change(&document.text(cx)) else {
            return Ok(false);
        };
        let editor = document.editor.clone();
        editor.update(cx, |editor, cx| editor.replace_text(&new, window, cx));
        Ok(true)
    }

    pub(super) fn use_package(
        &mut self,
        package: &Package,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        self.change_typst(|text| with_import(text, package), window, cx)
    }

    pub(super) fn use_font(
        &mut self,
        family: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        self.change_typst(|text| fonts::with_font(text, family), window, cx)
    }

    /// Copies fonts into the project. Says how many.
    fn add_fonts(&mut self, files: &[PathBuf], cx: &mut Context<Self>) -> Result<usize> {
        if self.is_viewer(cx) {
            bail!("you can only view this project");
        }
        let folder = self.folder.as_ref().context("open a folder first")?;
        let folder = folder.join(fonts::FOLDER);
        fs::create_dir_all(&folder)?;
        let mut count = 0;
        for file in files.iter().filter(|it| is_font(it)) {
            let name = file.file_name().context("a file without a name")?;
            let target = folder.join(name);
            // Copying a file onto itself would empty it.
            if !target.exists() {
                fs::copy(file, target)?;
                count += 1;
            }
        }
        self.scan_folder(cx);
        self.refresh_live_previews(cx);
        Ok(count)
    }
}

fn input(
    hint: &'static str,
    window: &mut Window,
    cx: &mut Context<impl Render>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(hint))
}

struct PackageList {
    workspace: Entity<Workspace>,
    input: Entity<InputState>,
    catalog: Option<Catalog>,
    /// What matches the input, and whether it is on this computer.
    found: Vec<(Package, bool)>,
    count: usize,
    state: SharedString,
    /// Those on this computer, while they are shown instead.
    downloaded: Option<Vec<Downloaded>>,
    _subscription: Subscription,
}

impl PackageList {
    fn new(
        workspace: Entity<Workspace>,
        typst: Option<Version>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = input(
            tr!("Search, for example: diagram, thesis, chart"),
            window,
            cx,
        );
        let subscription = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(cx);
            }
        });
        let catalog = cx.background_spawn(async move { universe(typst.as_ref()) });
        cx.spawn(async move |this, cx| {
            let catalog = catalog.await;
            this.update(cx, |this, cx| {
                match catalog {
                    Ok(mut catalog) => {
                        this.state = catalog.problem.take().unwrap_or_default().into();
                        this.catalog = Some(catalog);
                    }
                    Err(error) => {
                        this.state = tr!(
                            "No list of packages: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into()
                    }
                }
                this.search(cx);
            })
            .ok();
        })
        .detach();
        Self {
            workspace,
            input,
            catalog: None,
            found: Vec::new(),
            count: 0,
            state: tr!("Asking Typst Universe…").into(),
            downloaded: None,
            _subscription: subscription,
        }
    }

    fn toggle_downloaded(&mut self, cx: &mut Context<Self>) {
        if self.downloaded.take().is_none() {
            let work = cx.background_spawn(async { ream_typeset::downloaded() });
            cx.spawn(async move |this, cx| {
                let found = work.await;
                this.update(cx, |this, cx| {
                    this.downloaded = Some(found);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn remove(&mut self, package: &Downloaded, cx: &mut Context<Self>) {
        self.state = match ream_typeset::remove_package(package) {
            Ok(()) => tr!(
                "Removed {name}. Typst downloads it again if a document needs it.",
                name = package.spec
            ),
            Err(error) => tr!("Not possible: {error}", error = error.to_string()),
        }
        .into();
        if let Some(downloaded) = &mut self.downloaded {
            downloaded.retain(|it| it.folder.exists());
        }
        self.search(cx);
    }

    fn render_downloaded(
        &self,
        downloaded: &[Downloaded],
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let muted = cx.theme().muted_foreground;
        let total: u64 = downloaded.iter().map(|it| it.size).sum();
        let mut rows = vec![
            div()
                .text_sm()
                .text_color(muted)
                .child(if downloaded.is_empty() {
                    tr!("No packages are downloaded.").to_string()
                } else {
                    tr!(
                        "{count} take {size} on this computer.",
                        count = trn!(downloaded.len(), "{n} package", "{n} packages"),
                        size = crate::viewer::size_of(total)
                    )
                    .to_string()
                })
                .into_any_element(),
        ];
        for (index, package) in downloaded.iter().enumerate() {
            let chosen = package.clone();
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(package.spec.clone()))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(crate::viewer::size_of(package.size)),
                    )
                    .child(
                        Button::new(("remove", index))
                            .small()
                            .label(tr!("Remove"))
                            .on_click(cx.listener(move |this, _, _, cx| this.remove(&chosen, cx))),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        if let Some(catalog) = &self.catalog {
            let found = catalog.search(&self.input.read(cx).value());
            self.count = found.len();
            let shown = found.into_iter().take(SHOWN);
            self.found = shown.map(|it| (it.clone(), it.is_here())).collect();
        }
        cx.notify();
    }

    fn choose(&mut self, package: &Package, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .workspace
            .update(cx, |it, cx| it.use_package(package, window, cx));
        self.state = match result {
            Ok(true) => format!(
                "{} is now imported at the top of your document",
                package.name
            ),
            Ok(false) => tr!("Your document uses {name} already", name = package.name),
            Err(error) => tr!(
                "Not possible: {error}",
                error = crate::problem::explain(&error)
            ),
        }
        .into();
        cx.notify();
    }
}

impl Render for PackageList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let is_downloaded = self.downloaded.is_some();
        let downloaded = self
            .downloaded
            .clone()
            .map(|it| self.render_downloaded(&it, cx));
        let rows: Vec<_> = self
            .found
            .iter()
            .enumerate()
            .map(|(index, (package, is_here))| {
                let mut details = vec![package.version.to_string()];
                if !package.license.is_empty() {
                    details.push(package.license.clone());
                }
                if package.is_template() {
                    details.push("template".into());
                }
                if *is_here {
                    details.push(tr!("on this computer").into());
                }
                let page = package.page();
                let chosen = package.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(package.name.clone())
                            .child(div().text_sm().child(package.description.clone()))
                            .child(div().text_xs().text_color(muted).child(details.join(" · "))),
                    )
                    .child(
                        Button::new(("page", index))
                            .small()
                            .ghost()
                            .label(tr!("Read more"))
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    )
                    .child(
                        Button::new(("use", index))
                            .small()
                            .label(tr!("Import"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose(&chosen, window, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let more = self.count.saturating_sub(self.found.len());
        let more = more * usize::from(!is_downloaded);
        let rows = downloaded.unwrap_or(rows);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.input)))
                    .child(
                        Button::new("downloaded")
                            .small()
                            .selected(is_downloaded)
                            .label(tr!("On this computer"))
                            .tooltip(tr!("Downloaded packages, and the room they take"))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_downloaded(cx))),
                    ),
            )
            .when(!self.state.is_empty(), |list| {
                list.child(div().text_sm().text_color(muted).child(self.state.clone()))
            })
            .child(
                div()
                    .id("packages")
                    .h(px(440.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .pr_3()
                    .children(rows)
                    .when(more > 0, |list| {
                        let more = format!("{more} more. Search to find them.");
                        list.child(div().text_sm().text_color(muted).child(more))
                    }),
            )
    }
}

struct FontList {
    workspace: Entity<Workspace>,
    folder: Option<PathBuf>,
    input: Entity<InputState>,
    families: Vec<(String, Origin)>,
    state: SharedString,
    _subscription: Subscription,
}

impl FontList {
    fn new(
        workspace: Entity<Workspace>,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = input(tr!("Search"), window, cx);
        let mut this = Self {
            workspace,
            folder,
            _subscription: cx.observe(&input, |_, _, cx| cx.notify()),
            input,
            families: Vec::new(),
            state: "".into(),
        };
        this.look(cx);
        this
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let families = cx.background_spawn(async move { families(folder.as_deref()) });
        cx.spawn(async move |this, cx| {
            let families = families.await;
            this.update(cx, |this, cx| {
                this.families = families;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn choose(&mut self, family: &str, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .workspace
            .update(cx, |it, cx| it.use_font(family, window, cx));
        self.state = match result {
            Ok(true) => tr!("Your document now uses {family}", family = family),
            Ok(false) => tr!("Your document uses {family} already", family = family),
            Err(error) => tr!(
                "Not possible: {error}",
                error = crate::problem::explain(&error)
            ),
        }
        .into();
        cx.notify();
    }

    fn ask_for_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let files = match answer.await {
                Ok(Ok(Some(files))) => Ok(files),
                Ok(Err(error)) => Err(error),
                _ => return,
            };
            this.update(cx, |this, cx| {
                let added = files.and_then(|files| {
                    this.workspace
                        .update(cx, |workspace, cx| workspace.add_fonts(&files, cx))
                });
                this.state = match added {
                    Ok(0) => tr!("No new fonts. They end in .ttf, .otf, .ttc or .otc").into(),
                    Ok(count) => trn!(
                        count,
                        "Added {n} file to the project",
                        "Added {n} files to the project"
                    )
                    .into(),
                    Err(error) => tr!(
                        "Not added: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                };
                this.look(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for FontList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let words = self.input.read(cx).value().to_lowercase();
        let mut found: Vec<_> = self
            .families
            .iter()
            .filter(|(family, _)| family.to_lowercase().contains(words.trim()))
            .collect();
        // Those that work for everyone in the project come first.
        found.sort_by_key(|it| it.1);
        let more = found.len().saturating_sub(SHOWN);
        let rows: Vec<_> = found
            .into_iter()
            .take(SHOWN)
            .enumerate()
            .map(|(index, (family, origin))| {
                let origin = match origin {
                    Origin::Project => tr!("In this project"),
                    Origin::Typst => tr!("Part of Typst, the same on every computer"),
                    Origin::System => tr!("Only on this computer, so others may see another font"),
                };
                let chosen = family.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(family.clone())
                            .child(div().text_xs().text_color(muted).child(origin)),
                    )
                    .child(
                        // Fonts of a project are not known to the system.
                        div()
                            .text_color(muted)
                            .when(!origin.starts_with("In"), |it| {
                                it.font_family(family.clone())
                            })
                            .child("Aa Bb 123"),
                    )
                    .child(
                        Button::new(("use", index))
                            .small()
                            .label(tr!("Use"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose(&chosen, window, cx)
                            })),
                    )
            })
            .collect();
        let hint = tr!(
            "Font files in the project's “{folder}” folder are used without installing them, also by \
             the people you work with.",
            folder = fonts::FOLDER
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Input::new(&self.input))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(muted)
                            .child(hint),
                    )
                    .child(
                        Button::new("add-fonts")
                            .small()
                            .label(tr!("Add font files…"))
                            .disabled(self.folder.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.ask_for_files(window, cx);
                            })),
                    ),
            )
            .when(!self.state.is_empty(), |list| {
                list.child(div().text_sm().child(self.state.clone()))
            })
            .child(
                div()
                    .id("fonts")
                    .h(px(400.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pr_3()
                    .children(rows)
                    .when(more > 0, |list| {
                        let more = format!("{more} more. Search to find them.");
                        list.child(div().text_sm().text_color(muted).child(more))
                    }),
            )
    }
}
