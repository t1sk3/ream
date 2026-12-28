//! Versions of the project that Ream keeps, without Git.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity,
    Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_project::{
    encoding,
    history::{Difference, History, Version, describe_time, now},
};

use super::Workspace;
use crate::chat::changes::{Line, compare, render_changes};

/// An automatic version when a project is opened, at most once a day.
const DAILY: u64 = 24 * 60 * 60 * 1000;

impl Workspace {
    pub(super) fn open_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            self.status = tr!("Open a folder to keep versions of it").into();
            return cx.notify();
        }
        self.save_all(cx);
        let workspace = cx.entity().downgrade();
        let folder = self.folder.clone().unwrap_or_default();
        let panel = cx.new(|cx| HistoryPanel::new(workspace, folder, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(tr!("History"))
                .w(px(680.))
                .child(panel.clone())
        });
    }

    /// What versions see is what is on disk.
    fn save_all(&mut self, cx: &mut Context<Self>) {
        for open in &self.tabs.documents {
            open.document.update(cx, |document, cx| {
                if document.is_dirty()
                    && document.path().is_some()
                    && !document.conflicts_with_disk(cx)
                {
                    document.save(cx).ok();
                }
            });
        }
    }

    /// Keeps a version of a project that was changed since the last one, if
    /// that is a day ago.
    pub(super) fn keep_daily_version(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        cx.background_spawn(async move {
            let history = History::new(&folder);
            let last = history
                .versions()
                .ok()
                .and_then(|it| it.first().map(|it| it.time));
            // Only for projects that have a history: any folder can be opened.
            if last.is_some_and(|it| now().saturating_sub(it) > DAILY) {
                history.keep(tr!("Automatic"), true).ok();
            }
        })
        .detach();
    }

    pub(super) fn export_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            self.status = tr!("Open a folder to export it").into();
            return cx.notify();
        };
        self.save_all(cx);
        let parent = folder
            .parent()
            .map_or_else(PathBuf::new, |it| it.to_path_buf());
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let answer = cx.prompt_for_new_path(&parent, Some(&format!("{name}.zip")));
        cx.spawn_in(window, async move |this, cx| {
            let status = match answer.await {
                Ok(Ok(Some(path))) => {
                    let shown = path.display().to_string();
                    let work = async move { History::new(&folder).export(&path) };
                    match cx.background_spawn(work).await {
                        Ok(()) => tr!("The backup is in {shown}", shown = shown),
                        Err(error) => tr!(
                            "Could not export: {error}",
                            error = crate::problem::explain(&error)
                        ),
                    }
                }
                Ok(Err(error)) => tr!(
                    "Cannot show the file dialog: {error}",
                    error = crate::problem::explain(&error)
                ),
                _ => return,
            };
            this.update(cx, |this, cx| {
                this.status = status.into();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

struct Comparison {
    version: Version,
    differences: Vec<(String, Difference)>,
    /// The file whose changes are shown.
    shown: Option<(String, Rc<[Line]>)>,
}

pub(super) struct HistoryPanel {
    workspace: WeakEntity<Workspace>,
    history: History,
    folder: PathBuf,
    pub(super) versions: Vec<Version>,
    pub(super) name: Entity<InputState>,
    comparison: Option<Comparison>,
    /// Going back needs a second click.
    sure: Option<String>,
    problem: SharedString,
    _subscription: Option<Subscription>,
}

impl HistoryPanel {
    pub(super) fn new(
        workspace: WeakEntity<Workspace>,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let history = History::new(&folder);
        let mut this = Self {
            workspace,
            history,
            folder,
            versions: Vec::new(),
            name: cx.new(|cx| {
                InputState::new(window, cx).placeholder(tr!("Such as “Sent to my supervisor”"))
            }),
            comparison: None,
            sure: None,
            problem: SharedString::default(),
            _subscription: None,
        };
        this.reload();
        this
    }

    fn reload(&mut self) {
        match self.history.versions() {
            Ok(versions) => self.versions = versions,
            Err(error) => {
                self.problem = tr!(
                    "Cannot read the history: {error}",
                    error = crate::problem::explain(&error)
                )
                .into()
            }
        }
    }

    pub(super) fn keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        let name = if name.is_empty() {
            tr!("Version").to_string()
        } else {
            name
        };
        match self.history.keep(&name, false) {
            Ok(_) => {
                self.name.update(cx, |it, cx| it.set_value("", window, cx));
                self.problem = SharedString::default();
            }
            Err(error) => {
                self.problem =
                    tr!("Not kept: {error}", error = crate::problem::explain(&error)).into()
            }
        }
        self.reload();
        cx.notify();
    }

    pub(super) fn compare(&mut self, version: Version, cx: &mut Context<Self>) {
        let differences = self.history.compare(&version);
        self.comparison = Some(Comparison {
            version,
            differences,
            shown: None,
        });
        cx.notify();
    }

    fn show(&mut self, name: String, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let Some(comparison) = &mut self.comparison else {
            return;
        };
        if comparison.shown.as_ref().is_some_and(|it| it.0 == name) {
            comparison.shown = None;
            return cx.notify();
        }
        let old = self
            .history
            .content(&comparison.version, &name)
            .unwrap_or_default();
        let new = std::fs::read(folder.join(&name)).unwrap_or_default();
        let text = |bytes| encoding::decode(Path::new(&name), bytes, None);
        let (Ok((old, _)), Ok((new, _))) = (text(old), text(new)) else {
            self.problem = tr!("Only the changes of text files can be shown").into();
            return cx.notify();
        };
        comparison.shown = Some((name, compare(&old, &new)));
        cx.notify();
    }

    /// Lets the open documents and the file list know.
    fn after_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |it, cx| it.look_for_outside_changes(window, cx));
        }
        self.reload();
        if let Some(comparison) = &mut self.comparison {
            comparison.differences = self.history.compare(&comparison.version);
            comparison.shown = None;
        }
        cx.notify();
    }

    pub(super) fn restore_file(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(comparison) = &self.comparison else {
            return;
        };
        let result = if comparison.version.files.contains_key(&name) {
            self.history
                .restore_file(&comparison.version, &name)
                .map(drop)
        } else {
            // It was not there then.
            ream_project::manage::move_to_trash(&self.folder.clone().join(&name))
        };
        if let Err(error) = result {
            self.problem = tr!(
                "Not restored: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
        }
        self.after_change(window, cx);
    }

    pub(super) fn go_back(
        &mut self,
        version: Version,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sure.as_ref() != Some(&version.id) {
            self.sure = Some(version.id);
            return cx.notify();
        }
        self.sure = None;
        match self.history.restore(&version) {
            Ok(_) => {
                if let Some(workspace) = self.workspace.upgrade() {
                    workspace.update(cx, |it, _| {
                        it.status = tr!("The project is as in “{name}” again. How it was is kept in the history.", name = version.name)
                        .into();
                    });
                }
                window.close_dialog(cx);
            }
            Err(error) => {
                self.problem = tr!(
                    "Not restored: {error}",
                    error = crate::problem::explain(&error)
                )
                .into()
            }
        }
        self.after_change(window, cx);
    }

    fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        if let Err(error) = self.history.remove(&id) {
            self.problem = tr!(
                "Not removed: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
        }
        if self
            .comparison
            .as_ref()
            .is_some_and(|it| it.version.id == id)
        {
            self.comparison = None;
        }
        self.reload();
        cx.notify();
    }

    fn render_comparison(
        &self,
        comparison: &Comparison,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let title = tr!("Changed since “{name}”", name = comparison.version.name);
        let rows: Vec<_> = comparison
            .differences
            .iter()
            .enumerate()
            .map(|(index, (name, difference))| {
                let what = match difference {
                    Difference::Added => "new",
                    Difference::Removed => "deleted",
                    Difference::Changed => "changed",
                };
                let restore = match difference {
                    Difference::Added => tr!("Remove"),
                    _ => tr!("Restore"),
                };
                let (show_name, restore_name) = (name.clone(), name.clone());
                let shown = comparison.shown.as_ref().filter(|it| it.0 == *name);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                            .child(div().text_sm().text_color(muted).child(what))
                            .when(*difference == Difference::Changed, |row| {
                                row.child(
                                    Button::new(("show", index))
                                        .small()
                                        .ghost()
                                        .label(if shown.is_some() {
                                            tr!("Hide")
                                        } else {
                                            tr!("Show")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.show(show_name.clone(), cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new(("restore-file", index))
                                    .small()
                                    .label(restore)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.restore_file(restore_name.clone(), window, cx);
                                    })),
                            ),
                    )
                    .children(shown.map(|(_, lines)| {
                        render_changes(("history-changes", index), lines, px(240.), cx)
                    }))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(title))
                    .child(
                        Button::new("close-comparison")
                            .small()
                            .ghost()
                            .label(tr!("Close"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.comparison = None;
                                cx.notify();
                            })),
                    ),
            )
            .when(rows.is_empty(), |it| {
                it.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(tr!("Nothing has changed since.")),
                )
            })
            .children(rows)
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let time = now();
        let rows: Vec<_> = self
            .versions
            .iter()
            .take(60)
            .enumerate()
            .map(|(index, version)| {
                let name = if version.name.is_empty() {
                    tr!("Version")
                } else {
                    &version.name
                };
                let when = describe_time(version.time, time);
                let (to_compare, to_restore, id) =
                    (version.clone(), version.clone(), version.id.clone());
                let is_sure = self.sure.as_ref() == Some(&version.id);
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().child(name.to_string()))
                    .child(div().text_sm().text_color(muted).child(when))
                    .child(
                        Button::new(("compare", index))
                            .small()
                            .label(tr!("Compare"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.compare(to_compare.clone(), cx);
                            })),
                    )
                    .child(
                        Button::new(("go-back", index))
                            .small()
                            .when(is_sure, |it| it.danger())
                            .label(if is_sure {
                                tr!("Go back: sure?")
                            } else {
                                tr!("Go back…")
                            })
                            .tooltip(tr!(
                                "Makes the whole project as it was. How it is now is kept first."
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.go_back(to_restore.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new(("remove-version", index))
                            .small()
                            .ghost()
                            .label(tr!("Remove"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.remove(id.clone(), cx)),
                            ),
                    )
            })
            .collect();
        let comparison = self
            .comparison
            .as_ref()
            .map(|it| self.render_comparison(it, cx).into_any_element());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().text_color(muted).child(tr!(
                "Keep a version before big changes, to compare with it or go back to it later. \
                 Ream also keeps one by itself when you open a project that has changed for a \
                 day. Versions are kept in the project, in .ream/history."
            )))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.name).aria_label(tr!("Name of the version"))),
                    )
                    .child(
                        Button::new("keep-version")
                            .primary()
                            .label(tr!("Keep this version"))
                            .on_click(cx.listener(|this, _, window, cx| this.keep(window, cx))),
                    ),
            )
            .when(self.versions.is_empty(), |it| {
                it.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(tr!("No versions yet.")),
                )
            })
            .child(
                div()
                    .id("versions")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .children(comparison)
            .when(!self.problem.is_empty(), |it| {
                it.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(self.problem.clone()),
                )
            })
    }
}
