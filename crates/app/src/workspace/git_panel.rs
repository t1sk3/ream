//! Keeps versions of the project with Git.

use std::{collections::BTreeSet, path::PathBuf};

use crate::access::Reachable as _;
use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputState, Textarea, TextareaState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_toolchain::git::{Change, Commit, Git, Kind, Status};

use super::Workspace;
use crate::{
    chat::changes::{Line, render_changes},
    document::Document,
};

pub(super) struct GitPanel {
    workspace: WeakEntity<Workspace>,
    folder: PathBuf,
    /// `None` until Git has answered.
    state: Option<State>,
    message: Entity<TextareaState>,
    address: Entity<InputState>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    /// Git does not know yet who the user is.
    asks_for_user: bool,
    /// Files that the next commit leaves out.
    left_out: BTreeSet<String>,
    /// What Git is doing for the user.
    busy: Option<&'static str>,
    /// How that ended, and whether it failed.
    result: Option<(SharedString, bool)>,
    /// The newest commits, while they are shown.
    history: Option<Vec<Commit>>,
    /// The branches, while they are shown.
    branches: Option<Vec<String>>,
    branch_name: Entity<InputState>,
    looking: Task<()>,
    _subscriptions: [Subscription; 2],
}

enum State {
    /// It cannot be used, for this reason.
    Broken(SharedString),
    /// There are no versions of this folder.
    Nothing,
    Ready(Status),
}

impl Workspace {
    pub(super) fn toggle_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.git.take().is_none() {
            let Some(folder) = self.folder.clone() else {
                self.status = tr!("Open a folder first to keep versions of it").into();
                return cx.notify();
            };
            let workspace = cx.entity();
            self.git = Some(cx.new(|cx| GitPanel::new(&workspace, folder, window, cx)));
            self.refresh_git(cx);
        } else if let Some(document) = self.active_document() {
            window.focus(&document.read(cx).editor.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Looks at the files again. Only does something while the panel is open,
    /// because nobody asked for Git before.
    pub(super) fn refresh_git(&self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.git {
            panel.update(cx, |panel, cx| panel.look(cx));
        }
    }

    fn unsaved_in_project(&self, cx: &App) -> Vec<Entity<Document>> {
        let Some(folder) = &self.folder else {
            return Vec::new();
        };
        let documents = self.tabs.documents.iter().map(|it| &it.document);
        let unsaved = documents.filter(|it| {
            let document = it.read(cx);
            document.is_dirty() && document.path().is_some_and(|it| it.starts_with(folder))
        });
        unsaved.cloned().collect()
    }

    /// Git only knows what is on disk. Returns whether everything is.
    fn save_project(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let unsaved = self.unsaved_in_project(cx);
        let saving: Vec<_> = unsaved
            .into_iter()
            .map(|it| self.save(it, window, cx))
            .collect();
        cx.background_spawn(async move {
            let mut is_saved = true;
            for saving in saving {
                is_saved &= saving.await;
            }
            is_saved
        })
    }
}

impl GitPanel {
    fn new(
        workspace: &Entity<Workspace>,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input =
            |hint: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let address = input("git@github.com:you/thesis.git");
        let (name, email) = (input(tr!("Your name")), input(tr!("Your email address")));
        let branch_name = input(tr!("Name of a new branch"));
        let message = cx.new(|cx| {
            let state = TextareaState::new(window, cx).auto_grow(2, 8);
            state.placeholder(tr!("What did you change?"))
        });
        Self {
            _subscriptions: [
                cx.observe(&message, |_, _, cx| cx.notify()),
                cx.observe(workspace, |_, _, cx| cx.notify()),
            ],
            workspace: workspace.downgrade(),
            folder,
            state: None,
            message,
            address,
            name,
            email,
            asks_for_user: false,
            left_out: BTreeSet::new(),
            busy: None,
            result: None,
            history: None,
            branches: None,
            branch_name,
            looking: Task::ready(()),
        }
    }

    /// The newest commits and the branches, for those that are shown.
    fn look_further(&mut self, cx: &mut Context<Self>) {
        let (wants_history, wants_branches) = (self.history.is_some(), self.branches.is_some());
        if !wants_history && !wants_branches {
            return;
        }
        let folder = self.folder.clone();
        let work = cx.background_spawn(async move {
            let git = Git::new(&folder)?;
            let history = if wants_history {
                Some(git.history(MAX_HISTORY)?)
            } else {
                None
            };
            let branches = if wants_branches {
                Some(git.branches()?)
            } else {
                None
            };
            anyhow::Ok((history, branches))
        });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok((history, branches)) => {
                        if this.history.is_some() {
                            this.history = history;
                        }
                        if this.branches.is_some() {
                            this.branches = branches;
                        }
                    }
                    Err(error) => this.result = Some((format!("{error:#}").into(), true)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle_history(&mut self, cx: &mut Context<Self>) {
        self.history = match self.history.take() {
            Some(_) => None,
            None => Some(Vec::new()),
        };
        self.look_further(cx);
        cx.notify();
    }

    fn toggle_branches(&mut self, cx: &mut Context<Self>) {
        self.branches = match self.branches.take() {
            Some(_) => None,
            None => Some(Vec::new()),
        };
        self.look_further(cx);
        cx.notify();
    }

    fn undo(&mut self, commit: Commit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.status().cloned() else {
            return;
        };
        let work = move |git: &Git| git.undo(&commit, &status);
        self.act(tr!("Undoing…"), tr!("Undone"), work, window, cx);
    }

    fn switch(&mut self, branch: String, window: &mut Window, cx: &mut Context<Self>) {
        let work = move |git: &Git| git.switch(&branch);
        self.act(tr!("Switching…"), tr!("Switched"), work, window, cx);
    }

    fn new_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.branch_name.read(cx).value().to_string();
        let work = move |git: &Git| git.new_branch(&name);
        self.act(tr!("Switching…"), tr!("Switched"), work, window, cx);
        self.branch_name
            .update(cx, |it, cx| it.set_value("", window, cx));
    }

    /// The changes to commit: those that Git sees, and those of documents
    /// that are not saved yet, which committing saves first. Also says which
    /// are not saved.
    fn changes(&self, status: &Status, cx: &App) -> (Vec<Change>, BTreeSet<String>) {
        let mut changes = status.changes.clone();
        let workspace = self.workspace.upgrade();
        let unsaved = workspace
            .map(|it| it.read(cx).unsaved_in_project(cx))
            .unwrap_or_default();
        let unsaved = unsaved.iter().filter_map(|it| {
            let path = it
                .read(cx)
                .path()?
                .strip_prefix(&self.folder)
                .ok()?
                .to_path_buf();
            let parts: Option<Vec<_>> = path
                .components()
                .map(|it| it.as_os_str().to_str())
                .collect();
            Some(parts?.join("/"))
        });
        let unsaved: BTreeSet<String> = unsaved.collect();
        for path in &unsaved {
            if !changes.iter().any(|it| it.path == *path) {
                changes.push(Change {
                    path: path.clone(),
                    from: None,
                    kind: Kind::Changed,
                });
            }
        }
        (changes, unsaved)
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let work = cx.background_spawn(async move { Git::new(&folder)?.status() });
        self.looking = cx.spawn(async move |this, cx| {
            let state = match work.await {
                Ok(Some(status)) => State::Ready(status),
                Ok(None) => State::Nothing,
                Err(error) => State::Broken(format!("{error:#}").into()),
            };
            this.update(cx, |this, cx| {
                this.state = Some(state);
                cx.notify();
            })
            .ok();
        });
    }

    fn status(&self) -> Option<&Status> {
        match &self.state {
            Some(State::Ready(status)) => Some(status),
            _ => None,
        }
    }

    /// Lets Git do something, after saving the open documents. `done` is what
    /// to say afterwards.
    fn act(
        &mut self,
        busy: &'static str,
        done: &'static str,
        work: impl FnOnce(&Git) -> Result<()> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(busy);
        self.result = None;
        cx.notify();
        let (workspace, folder) = (self.workspace.clone(), self.folder.clone());
        cx.spawn_in(window, async move |this, cx| {
            let saving = workspace.update_in(cx, |it, window, cx| it.save_project(window, cx));
            let is_saved = match saving {
                Ok(saving) => saving.await,
                Err(_) => return,
            };
            let result = if is_saved {
                let work = async move { work(&Git::new(&folder)?) };
                cx.background_spawn(work).await
            } else {
                Err(anyhow::anyhow!(tr!("Not all documents could be saved")))
            };
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                let is_done = result.is_ok();
                this.result = Some(match result {
                    Ok(()) => (done.into(), false),
                    Err(error) => (format!("{error:#}").into(), true),
                });
                if is_done && busy == committing() {
                    this.message
                        .update(cx, |it, cx| it.set_value("", window, cx));
                }
                this.asks_for_user &= !is_done;
                this.look_further(cx);
                cx.notify();
            })
            .ok();
            // Pulling changes files. This also looks at the versions again.
            workspace
                .update_in(cx, |it, window, cx| it.look_for_outside_changes(window, cx))
                .ok();
        })
        .detach();
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.status() else { return };
        let is_merging = status.is_merging;
        let (changes, _) = self.changes(status, cx);
        let chosen = changes.iter();
        // Both sides belong together.
        let chosen = chosen.filter(|it| is_merging || !self.left_out.contains(&it.path));
        let chosen: Vec<_> = chosen.cloned().collect();
        let message = self.message.read(cx).value().to_string();
        let user = self.asks_for_user.then(|| {
            let [name, email] = [&self.name, &self.email].map(|it| it.read(cx).value());
            (name.to_string(), email.to_string())
        });
        let folder = self.folder.clone();
        let knows_user =
            cx.background_spawn(async move { Git::new(&folder).is_ok_and(|it| it.knows_user()) });
        cx.spawn_in(window, async move |this, cx| {
            let knows_user = knows_user.await || user.is_some();
            this.update_in(cx, |this, window, cx| {
                if !knows_user {
                    this.asks_for_user = true;
                    return cx.notify();
                }
                let work = move |git: &Git| {
                    if let Some((name, email)) = user {
                        git.set_user(&name, &email)?;
                    }
                    git.commit(&chosen, &message, is_merging)
                };
                this.act(committing(), tr!("Committed"), work, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.status().cloned() else {
            return;
        };
        let address = self.address.read(cx).value().to_string();
        let work = move |git: &Git| {
            if status.remotes.is_empty() {
                return git.publish(&address);
            }
            git.push(&status)
        };
        self.act(tr!("Pushing…"), tr!("Pushed"), work, window, cx);
    }

    fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(
            tr!("Pulling…"),
            tr!("Everything from there is here now"),
            Git::pull,
            window,
            cx,
        );
    }

    /// Shows what changed in a file.
    fn show(&self, change: &Change, window: &mut Window, cx: &mut Context<Self>) {
        let has_commits = self.status().is_some_and(|it| it.has_commits);
        let (folder, wanted) = (self.folder.clone(), change.clone());
        let work =
            cx.background_spawn(async move { Git::new(&folder)?.diff(&wanted, has_commits) });
        let path = change.path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let patch = work.await;
            this.update_in(cx, |this, window, cx| match patch {
                Ok(patch) => {
                    let lines = lines(&patch);
                    let workspace = this.workspace.clone();
                    let file = this.folder.join(&path);
                    window.open_dialog(cx, move |dialog, _, cx| {
                        let (workspace, file) = (workspace.clone(), file.clone());
                        let can_open = file.is_file();
                        let shown = if lines.is_empty() {
                            div()
                                .text_sm()
                                .child(tr!("There is no text to compare in this file."))
                                .into_any_element()
                        } else {
                            let height = px(460.);
                            render_changes(("patch", 0), &lines, height, cx).into_any_element()
                        };
                        dialog
                            .title(SharedString::from(path.clone()))
                            .w(px(760.))
                            .child(shown)
                            .when(can_open, |dialog| {
                                dialog.child(
                                    div().pt_3().flex().justify_end().child(
                                        Button::new("open-changed")
                                            .small()
                                            .label(tr!("Open"))
                                            .on_click(move |_, window, cx| {
                                                window.close_dialog(cx);
                                                workspace
                                                    .update(cx, |it, cx| {
                                                        it.open_path(&file, window, cx)
                                                    })
                                                    .ok();
                                            }),
                                    ),
                                )
                            })
                    });
                }
                Err(error) => {
                    this.result = Some((format!("{error:#}").into(), true));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn render_change(
        &self,
        index: usize,
        change: &Change,
        is_merging: bool,
        is_unsaved: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (label, color) = match change.kind {
            Kind::New => ("new", theme.success),
            Kind::Changed => ("changed", theme.info),
            Kind::Deleted => ("deleted", theme.danger),
            Kind::Renamed => ("renamed", theme.info),
            Kind::Conflict => ("conflict", theme.warning),
        };
        let label = if is_unsaved {
            format!("{label} · {}", tr!("not saved"))
        } else {
            label.to_string()
        };
        let path = change.path.clone();
        let is_chosen = is_merging || !self.left_out.contains(&path);
        let (folder, name) = match path.rsplit_once('/') {
            Some((folder, name)) => (folder.to_string(), name.to_string()),
            None => (String::new(), path.clone()),
        };
        let shown = change.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(
                Checkbox::new(("chosen", index))
                    .checked(is_chosen)
                    .disabled(is_merging)
                    .accessibility_label(tr!("Include {path}", path = path))
                    .on_change(cx.listener(move |this, is_chosen: &bool, _, cx| {
                        if *is_chosen {
                            this.left_out.remove(&path);
                        } else {
                            this.left_out.insert(path.clone());
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id(("change", index))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .reachable(Role::Button, format!("{name}, {label}"), cx)
                    .hover(|row| row.bg(theme.muted))
                    .on_press(cx.listener(move |this, _, window, cx| {
                        this.show(&shown, window, cx);
                    }))
                    .child(div().flex_none().max_w(px(170.)).truncate().child(name))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(folder),
                    )
                    .child(div().flex_none().text_xs().text_color(color).child(label)),
            )
    }

    fn render_ready(&self, status: &Status, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_busy = self.busy.is_some();
        let (all_changes, unsaved) = self.changes(status, cx);
        let has_unsaved = !unsaved.is_empty();
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_sm().text_color(muted).child(text);
        let is_merging = status.is_merging;
        let chosen = all_changes.iter();
        let chosen = chosen.filter(|it| is_merging || !self.left_out.contains(&it.path));
        let chosen = chosen.count();
        let has_message = !self.message.read(cx).value().trim().is_empty();
        let changes = all_changes.iter().take(MAX_SHOWN).enumerate();
        let changes: Vec<_> = changes
            .map(|(index, it)| {
                let is_unsaved = unsaved.contains(&it.path);
                self.render_change(index, it, is_merging, is_unsaved, cx)
            })
            .collect();
        let hidden = all_changes.len().saturating_sub(MAX_SHOWN);
        let history = self
            .history
            .as_ref()
            .map(|it| self.render_history(it, status, cx));
        let branches = self
            .branches
            .as_ref()
            .map(|it| self.render_branches(it, status, cx));
        let commit = trn!(chosen, "Commit {n} file", "Commit {n} files");
        let commits = |count: usize| trn!(count, "{n} commit", "{n} commits");
        let place = match (&status.upstream, status.ahead, status.behind) {
            (None, ..) => tr!("Not pushed anywhere yet.").into(),
            (Some(name), 0, 0) => tr!("Same as {name} when last compared.", name = name),
            (Some(name), ahead, 0) => format!("{} not in {name} yet.", commits(ahead)),
            (Some(name), 0, behind) => format!("{name} has {} more.", commits(behind)),
            (Some(name), ahead, behind) => format!(
                "{} not in {name} yet, which has {} more.",
                commits(ahead),
                commits(behind)
            ),
        };
        let needs_address = status.has_commits && status.remotes.is_empty();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(is_merging, |panel| {
                panel.child(note(
                    tr!("Changes from elsewhere are being put together with yours. Look through the \
                     files with a conflict, and commit when they are right.")
                        .into(),
                ))
            })
            .when(has_unsaved, |panel| {
                panel.child(note(
                    tr!("Committing saves the documents that are not saved yet.").into(),
                ))
            })
            .when(all_changes.is_empty(), |panel| {
                panel.child(note(tr!("Nothing changed since the last commit.").into()))
            })
            .child(div().flex().flex_col().gap_1().children(changes))
            .when(hidden > 0, |panel| {
                panel.child(note(trn!(hidden, "And {n} more file.", "And {n} more files.")))
            })
            .when(!all_changes.is_empty() || is_merging, |panel| {
                panel
                    .child(Textarea::new(&self.message))
                    .when(self.asks_for_user, |panel| {
                        panel
                            .child(note(
                                tr!("Git puts your name and email address into every commit, where \
                                 others can read them. It asks this once, for all projects.")
                                    .into(),
                            ))
                            .child(Input::new(&self.name).small())
                            .child(Input::new(&self.email).small())
                    })
                    .child(
                        Button::new("commit")
                            .small()
                            .primary()
                            .label(commit)
                            .disabled(is_busy || !has_message || chosen == 0)
                            .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                    )
            })
            .child(div().h(px(1.)).bg(cx.theme().border))
            .when(status.has_commits, |panel| panel.child(note(place)))
            .when(needs_address, |panel| {
                panel
                    .child(note(
                        tr!("To keep a copy online, make an empty repository there, for example on \
                         GitHub, and paste its address.")
                            .into(),
                    ))
                    .child(
                        Input::new(&self.address)
                            .aria_label(tr!("Address of the repository"))
                            .small(),
                    )
            })
            .when(status.has_commits, |panel| {
                panel.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("push")
                                .small()
                                .label(tr!("Push"))
                                .disabled(is_busy || status.branch.is_none())
                                .on_click(cx.listener(|this, _, window, cx| this.push(window, cx))),
                        )
                        .when(status.upstream.is_some(), |row| {
                            row.child(
                                Button::new("pull")
                                    .small()
                                    .label(tr!("Pull"))
                                    .disabled(is_busy || is_merging)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.pull(window, cx)),
                                    ),
                            )
                        }),
                )
            })
            .when(status.has_commits, |panel| {
                panel.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("history")
                                .small()
                                .ghost()
                                .selected(self.history.is_some())
                                .label(tr!("History"))
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_history(cx))),
                        )
                        .child(
                            Button::new("branches")
                                .small()
                                .ghost()
                                .selected(self.branches.is_some())
                                .label(match &status.branch {
                                    Some(branch) => tr!("Branch: {name}", name = branch),
                                    None => tr!("Branches").to_string(),
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_branches(cx))),
                        ),
                )
            })
            .children(branches)
            .children(history)
    }

    fn render_history(
        &self,
        history: &[Commit],
        status: &Status,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let is_busy = self.busy.is_some();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |it| it.as_secs() as i64);
        let rows = history.iter().enumerate().map(|(index, commit)| {
            // Only the newest one can go without a trace, if it was not pushed.
            let goes = index == 0 && Git::can_uncommit(status);
            let chosen = commit.clone();
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(commit.summary.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!("{} · {}", commit.author, ago(now, commit.time))),
                        ),
                )
                .child(
                    Button::new(("undo-commit", index))
                        .xsmall()
                        .ghost()
                        .label(if goes { tr!("Uncommit") } else { tr!("Revert") })
                        .tooltip(if goes {
                            tr!("Take this commit away. Its changes stay in the files")
                        } else {
                            tr!("Make a new commit that takes this one back")
                        })
                        .disabled(is_busy || status.is_merging)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.undo(chosen.clone(), window, cx);
                        })),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(history.is_empty(), |list| {
                list.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(tr!("Looking…")),
                )
            })
            .children(rows)
    }

    fn render_branches(
        &self,
        branches: &[String],
        status: &Status,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_busy = self.busy.is_some();
        let muted = cx.theme().muted_foreground;
        let rows = branches.iter().enumerate().map(|(index, branch)| {
            let is_here = status.branch.as_ref() == Some(branch);
            let chosen = branch.clone();
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .child(div().flex_1().min_w_0().truncate().child(branch.clone()))
                .child(if is_here {
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr!("in use"))
                        .into_any_element()
                } else {
                    Button::new(("switch", index))
                        .xsmall()
                        .label(tr!("Switch"))
                        .disabled(is_busy || status.is_merging)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.switch(chosen.clone(), window, cx);
                        }))
                        .into_any_element()
                })
        });
        div().flex().flex_col().gap_2().children(rows).child(
            div()
                .flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.branch_name).small()),
                )
                .child(
                    Button::new("new-branch")
                        .small()
                        .label(tr!("Start"))
                        .tooltip(tr!("Start a branch from here, and switch to it"))
                        .disabled(is_busy || status.is_merging)
                        .on_click(cx.listener(|this, _, window, cx| this.new_branch(window, cx))),
                ),
        )
    }
}

fn committing() -> &'static str {
    tr!("Committing…")
}

/// More would be slow to draw.
const MAX_SHOWN: usize = 300;
const MAX_HISTORY: usize = 100;

/// How long ago `time` was, both in seconds since 1970.
pub(super) fn ago(now: i64, time: i64) -> String {
    let seconds = (now - time).max(0) as u64;
    match seconds {
        0..60 => tr!("just now").to_string(),
        60..3600 => trn!(seconds / 60, "{n} minute ago", "{n} minutes ago"),
        3600..86_400 => trn!(seconds / 3600, "{n} hour ago", "{n} hours ago"),
        86_400..2_592_000 => trn!(seconds / 86_400, "{n} day ago", "{n} days ago"),
        _ => {
            // The date, from days since 1970.
            let days = time.div_euclid(86_400);
            let (year, month, day) = civil(days);
            format!("{year}-{month:02}-{day:02}")
        }
    }
}

/// Year, month and day of a number of days since 1970-01-01.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Reads a patch.
fn lines(patch: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for line in patch.lines() {
        let Some(sign) = line.chars().next() else {
            lines.push(Line::Same(String::new()));
            continue;
        };
        let text = || line[sign.len_utf8()..].to_string();
        lines.push(match sign {
            '+' => Line::Added(text()),
            '-' => Line::Removed(text()),
            // Where the next part starts.
            '@' if lines.is_empty() => continue,
            '@' => Line::Gap,
            // "\ No newline at end of file"
            '\\' => continue,
            _ => Line::Same(text()),
        });
    }
    lines
}

impl Render for GitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let note = |text: SharedString| div().text_sm().text_color(muted).child(text);
        let title = match self.status().map(|it| &it.branch) {
            Some(Some(branch)) => tr!("Git · {branch}", branch = branch),
            Some(None) => tr!("Git · no branch").into(),
            None => tr!("Git").into(),
        };
        let content = match &self.state {
            None => note(tr!("Looking for changes…").into()).into_any_element(),
            Some(State::Broken(problem)) => note(problem.clone()).into_any_element(),
            Some(State::Nothing) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(note(
                    tr!("Git remembers every version of your project that you commit, and can keep a \
                     copy online. This folder does not use it yet.")
                        .into(),
                ))
                .child(
                    Button::new("init")
                        .small()
                        .primary()
                        .label(tr!("Start using Git here"))
                        .disabled(self.busy.is_some())
                        .on_click(cx.listener(|this, _, window, cx| {
                            let done = tr!("Now make the first commit");
                            this.act(tr!("Starting…"), done, Git::init, window, cx);
                        })),
                )
                .into_any_element(),
            Some(State::Ready(status)) => {
                let status = status.clone();
                self.render_ready(&status, cx).into_any_element()
            }
        };
        let (danger, busy) = (cx.theme().danger, self.busy);
        let result = self.result.clone().map(|(text, is_problem)| {
            let color = if is_problem { danger } else { muted };
            div().text_sm().text_color(color).child(text)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .truncate()
                    .child(note(title.into())),
            )
            .child(
                div()
                    .id("git")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(content)
                    .children(busy.map(|it| note(it.into())))
                    .children(result),
            )
    }
}

#[cfg(test)]
impl GitPanel {
    /// What the panel says, for tests.
    /// The changes, with a star for those that are not saved.
    pub(super) fn describe(&self, cx: &App) -> String {
        match &self.state {
            None => "looking".into(),
            Some(State::Broken(problem)) => problem.to_string(),
            Some(State::Nothing) => "nothing".into(),
            Some(State::Ready(status)) => {
                let (changes, unsaved) = self.changes(status, cx);
                let names = changes.iter().map(|it| {
                    let star = if unsaved.contains(&it.path) { "*" } else { "" };
                    format!("{}{star}", it.path)
                });
                names.collect::<Vec<_>>().join(" ")
            }
        }
    }

    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(tr!("Starting…"), "", Git::init, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when() {
        let now = 1_798_000_000;
        assert_eq!(ago(now, now - 5), "just now");
        assert_eq!(ago(now, now - 120), "2 minutes ago");
        assert_eq!(ago(now, now - 3 * 3600), "3 hours ago");
        assert_eq!(ago(now, now - 86_400), "1 day ago");
        assert_eq!(ago(now, 0), "1970-01-01");
        assert_eq!(ago(now, 951_782_400), "2000-02-29");
        assert_eq!(ago(now, 1_798_000_000 - 40 * 86_400), "2026-11-13");
    }

    #[test]
    fn reads_patches() {
        let patch = "@@ -1,2 +1,2 @@\n same\n-old\n+new\n\\ No newline\n@@ -9 +9 @@ text\n+ü\n";
        let expected = [
            Line::Same("same".into()),
            Line::Removed("old".into()),
            Line::Added("new".into()),
            Line::Gap,
            Line::Added("ü".into()),
        ];
        assert_eq!(lines(patch), expected);
    }
}
