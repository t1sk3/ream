//! Comments on places in the text, and the panel that shows them.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use crate::access::Reachable as _;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, WeakEntity, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, Textarea, TextareaState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_collab::{
    Peer, Role,
    comments::{Comment, Comments, Note, State, now},
};

use super::{Workspace, comment_popup::CommentPopup};
use crate::{document::Document, settings::Settings};

/// The comments of the open folder.
#[derive(Default)]
pub(super) struct ProjectComments {
    pub all: Comments,
    /// Why they cannot be read. Nothing is written then.
    problem: Option<SharedString>,
    pub panel: Option<Entity<CommentPanel>>,
    pub popup: CommentPopup,
}

/// What the user is writing.
enum Target {
    /// A new comment on this text, which was here.
    Text {
        file: String,
        start: usize,
        quote: String,
    },
    Answer(u64),
}

pub(super) struct CommentPanel {
    workspace: WeakEntity<Workspace>,
    input: Entity<TextareaState>,
    target: Option<Target>,
    shows_resolved: bool,
    _subscriptions: [Subscription; 2],
}

impl Workspace {
    /// Reads them again. Another program may have changed them.
    pub(super) fn load_comments(&mut self, cx: &mut Context<Self>) {
        let Some(root) = &self.folder else { return };
        match Comments::load(root) {
            Ok(all) => {
                self.comments.all = all;
                self.comments.problem = None;
            }
            Err(error) => {
                self.comments.problem = Some(
                    tr!(
                        "Cannot read the comments: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                );
            }
        }
        self.mark_all_comments(cx);
    }

    fn mark_all_comments(&self, cx: &mut Context<Self>) {
        for open in &self.tabs.documents {
            self.mark_comments(&open.document, cx);
        }
        // The panel listens.
        cx.notify();
    }

    /// How comments name a file of the project.
    fn comment_file(&self, path: &Path) -> Option<String> {
        let path = path.strip_prefix(self.folder.as_ref()?).ok()?;
        let parts: Option<Vec<_>> = path.iter().map(|it| it.to_str()).collect();
        Some(parts?.join("/"))
    }

    fn comments_on<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a Comment> {
        let all = self.comments.all.all().iter();
        all.filter(move |it| it.file == file && it.state != State::Removed)
    }

    /// Shows the open comments in the text of a document.
    pub(super) fn mark_comments(&self, document: &Entity<Document>, cx: &mut Context<Self>) {
        let document = document.read(cx);
        let file = document.path().and_then(|it| self.comment_file(it));
        let editor = document.editor.clone();
        let Some(file) = file else { return };
        let known = editor.read(cx).comments().to_vec();
        let mut text = None;
        let marks: Vec<_> = self
            .comments_on(&file)
            .filter(|it| it.state == State::Open)
            .filter_map(|comment| {
                // The editor knows better where its text went.
                let known = known.iter().find(|it| it.0 == comment.id);
                let known = known.map(|it| it.1.clone());
                if let Some(range) = known.clone().filter(|it| !it.is_empty()) {
                    return Some((comment.id, range));
                }
                // Text that is gone may come back, so its mark stays.
                let text = text.get_or_insert_with(|| editor.read(cx).text());
                Some((comment.id, comment.find_in(text).or(known)?))
            })
            .collect();
        if marks != known {
            editor.update(cx, |editor, cx| editor.set_comments(marks, cx));
        }
    }

    /// Remembers where the commented text is, once that is also on disk.
    pub(super) fn keep_comment_places(
        &mut self,
        document: &Entity<Document>,
        cx: &mut Context<Self>,
    ) {
        let state = document.read(cx);
        let marks = state.editor.read(cx).comments();
        if marks.is_empty() || state.is_dirty() {
            return;
        }
        let marks = marks.to_vec();
        let text = state.text(cx);
        let mut is_changed = false;
        for (id, range) in &marks {
            if let Some(comment) = self.comments.all.get_mut(*id) {
                is_changed |= comment.follow(range, &text);
            }
        }
        if is_changed {
            self.save_comments();
        }
        if marks.iter().any(|it| it.1.is_empty()) {
            // Undoing may have brought the text back.
            self.mark_comments(document, cx);
        }
    }

    fn save_comments(&mut self) {
        if let (Some(root), None) = (&self.folder, &self.comments.problem)
            && let Err(error) = self.comments.all.save(root)
        {
            self.status = tr!(
                "Cannot save the comments: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
        }
    }

    /// Adds what the user or someone else wrote, and tells the others.
    pub(super) fn take_comments(&mut self, news: Vec<Comment>, cx: &mut Context<Self>) {
        let changed = self.comments.all.merge(news);
        if changed.is_empty() {
            return;
        }
        self.save_comments();
        self.mark_all_comments(cx);
        self.send_comments(changed, None, cx);
    }

    fn send_comments(&self, comments: Vec<Comment>, to: Option<Peer>, cx: &mut Context<Self>) {
        let Some(open) = &self.sharing.session else {
            return;
        };
        // Another folder may be open.
        if open.session.read(cx).root() == self.folder.as_deref() && !comments.is_empty() {
            open.session
                .update(cx, |it, _| it.send_comments(comments, to));
        }
    }

    /// Tells one person or everyone about all comments.
    pub(super) fn send_all_comments(&self, to: Option<Peer>, cx: &mut Context<Self>) {
        self.send_comments(self.comments.all.all().to_vec(), to, cx);
    }

    pub(super) fn receive_comments(
        &mut self,
        from: Peer,
        comments: Vec<Comment>,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &self.sharing.session else {
            return;
        };
        let session = open.session.read(cx);
        if session.root() != self.folder.as_deref() {
            return;
        }
        let mut comments = comments;
        if session.is_host() {
            let Some(person) = session.people().iter().find(|it| it.id == from) else {
                return;
            };
            if person.role == Role::Viewer {
                let all = &self.comments.all;
                comments = all.only_new_notes(comments, &person.name);
            }
        }
        let is_host = session.is_host();
        let changed = self.comments.all.merge(comments);
        if changed.is_empty() {
            return;
        }
        self.save_comments();
        self.mark_all_comments(cx);
        if is_host {
            self.send_comments(changed, None, cx);
        }
    }

    pub(super) fn rename_comments(&mut self, old: &Path, new: &Path) {
        let names = (self.comment_file(old), self.comment_file(new));
        if let (Some(old), Some(new)) = names
            && self.comments.all.moved(&old, &new)
        {
            self.save_comments();
        }
    }

    pub(super) fn toggle_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comments.panel.take().is_none() {
            let workspace = cx.entity();
            let panel = cx.new(|cx| CommentPanel::new(&workspace, window, cx));
            self.comments.panel = Some(panel);
        } else if let Some(document) = self.active_document() {
            window.focus(&document.read(cx).editor.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Starts a comment on the selected text, or else on the line.
    pub(super) fn start_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let file = document.path().and_then(|it| self.comment_file(it));
        let Some(file) = file else {
            self.status = tr!("Only files in an open folder can have comments").into();
            return cx.notify();
        };
        let text = document.text(cx);
        let (anchor, head) = document.editor.read(cx).selection(cx);
        let range = trim(&text, anchor.min(head)..anchor.max(head));
        let range = if range.is_empty() {
            line_at(&text, head)
        } else {
            range
        };
        if range.is_empty() {
            self.status = tr!("Select the text to comment on").into();
            return cx.notify();
        }
        if self.comments.panel.is_none() {
            self.toggle_comments(window, cx);
        }
        if let Some(panel) = &self.comments.panel {
            let target = Target::Text {
                file,
                start: range.start,
                quote: text[range].to_string(),
            };
            panel.update(cx, |panel, cx| panel.write(target, window, cx));
        }
    }

    /// Lets the user write an answer in the panel.
    pub(super) fn answer_comment(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.comments.panel.is_none() {
            self.toggle_comments(window, cx);
        }
        if let Some(panel) = &self.comments.panel {
            panel.update(cx, |panel, cx| {
                panel.write(Target::Answer(id), window, cx);
            });
        }
    }

    pub(super) fn change_comment(&mut self, id: u64, state: State, cx: &mut Context<Self>) {
        if let Some(mut comment) = self.comments.all.get(id).cloned() {
            comment.set_state(state);
            self.take_comments(vec![comment], cx);
        }
    }

    fn submit_comment(
        &mut self,
        target: &Target,
        text: &str,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        if let Some(problem) = &self.comments.problem {
            anyhow::bail!("{problem}");
        }
        let note = Note::new(&author(cx), text)?;
        let comment = match target {
            Target::Text { file, start, quote } => Comment::new(file.clone(), *start, quote, note),
            Target::Answer(id) => {
                let comment = self.comments.all.get(*id);
                let comment = comment.filter(|it| it.state != State::Removed);
                let comment =
                    comment.ok_or_else(|| anyhow::anyhow!(tr!("The comment was deleted")))?;
                Comment {
                    notes: vec![note],
                    ..comment.clone()
                }
            }
        };
        self.take_comments(vec![comment], cx);
        Ok(())
    }

    fn show_comment(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((file, folder)) = self
            .comments
            .all
            .get(id)
            .map(|it| it.file.clone())
            .zip(self.folder.clone())
        else {
            return;
        };
        if !self.open_as_text(&folder.join(file), window, cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let editor = document.read(cx).editor.clone();
        let comment = self.comments.all.get(id);
        editor.update(cx, |editor, cx| {
            let known = editor.comments().iter().find(|it| it.0 == id);
            let range = known.map(|it| it.1.clone());
            let range = range.or_else(|| comment?.find_in(&editor.text()));
            if let Some(range) = range {
                editor.go_to_offset(range.start, window, cx);
            }
        });
    }
}

/// The name that others see, or else the one of the computer's account.
fn author(cx: &App) -> String {
    let name = cx.global::<Settings>().name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let account = std::env::var("USER").or_else(|_| std::env::var("USERNAME"));
    account.unwrap_or_else(|_| tr!("Someone").into())
}

/// Without the space around it.
fn trim(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + part.len() - part.trim_start().len();
    start..start + part.trim().len()
}

fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |it| it + 1);
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |it| offset + it);
    trim(text, start..end)
}

/// How long ago, roughly.
fn age(time: u64) -> String {
    let minutes = now().saturating_sub(time) / 60_000;
    let (count, unit) = match minutes {
        0 => return tr!("just now").into(),
        1..60 => return format!("{minutes} min ago"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// What people wrote, with who and when.
pub(super) fn render_notes(comment: &Comment, muted: Hsla) -> Vec<Div> {
    let notes = comment.notes.iter().map(|note| {
        div()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .text_xs()
                    .text_color(muted)
                    .child(div().min_w_0().truncate().child(note.author.clone()))
                    .child(div().flex_none().child(age(note.time))),
            )
            .child(div().child(note.text.clone()))
    });
    notes.collect()
}

impl CommentPanel {
    fn new(workspace: &Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .submit_on_enter(true)
                .placeholder(tr!("Write a comment"))
        });
        let subscriptions = [
            cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    this.submit(window, cx);
                }
            }),
            cx.observe(workspace, |_, _, cx| cx.notify()),
        ];
        Self {
            workspace: workspace.downgrade(),
            input,
            target: None,
            shows_resolved: false,
            _subscriptions: subscriptions,
        }
    }

    fn write(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.target = Some(target);
        window.focus(&self.input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let Some(target) = &self.target else { return };
        if text.trim().is_empty() {
            return;
        }
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        // What was written stays in the field if it cannot be added.
        let is_done = workspace.update(cx, |it, cx| match it.submit_comment(target, &text, cx) {
            Ok(()) => true,
            Err(error) => {
                it.status = tr!(
                    "Not added: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
                false
            }
        });
        if is_done {
            self.stop(window, cx);
        }
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.target = None;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn render_input(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Textarea::new(&self.input))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-comment")
                            .xsmall()
                            .ghost()
                            .label(tr!("Cancel"))
                            .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx))),
                    )
                    .child(
                        Button::new("add-comment")
                            .xsmall()
                            .primary()
                            .label(tr!("Add"))
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }

    fn render_comment(
        &self,
        comment: &Comment,
        is_lost: bool,
        is_viewer: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = comment.id;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let notes = render_notes(comment, muted);
        let act = |id: &'static str, label: &'static str| {
            Button::new((id, comment.id)).xsmall().ghost().label(label)
        };
        let set = |state: State| {
            cx.listener(move |this: &mut Self, _: &gpui_kit::ClickEvent, _, cx| {
                cx.stop_propagation();
                this.workspace
                    .update(cx, |it, cx| it.change_comment(id, state, cx))
                    .ok();
            })
        };
        let is_open = comment.state == State::Open;
        let buttons = div()
            .flex()
            .gap_1()
            .child(act("answer", tr!("Answer")).on_click(cx.listener(
                move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.write(Target::Answer(id), window, cx);
                },
            )))
            .when(!is_viewer, |row| {
                row.child(if is_open {
                    act("resolve", tr!("Resolve")).on_click(set(State::Resolved))
                } else {
                    act("reopen", tr!("Open again")).on_click(set(State::Open))
                })
                .child(act("delete", tr!("Delete")).on_click(set(State::Removed)))
            });
        let is_target = matches!(self.target, Some(Target::Answer(it)) if it == id);
        let quote = comment.quote.lines().next().unwrap_or_default().to_string();
        div()
            .id(("comment", id))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .when(!is_open, |card| card.opacity(0.6))
            .hover(|card| card.bg(theme.muted))
            .reachable(
                gpui_kit::Role::Button,
                tr!("Comment on “{quote}”", quote = quote),
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.workspace
                    .update(cx, |it, cx| it.show_comment(id, window, cx))
                    .ok();
            }))
            .child(
                div()
                    .truncate()
                    .pl_2()
                    .border_l_2()
                    .border_color(super::comment_color())
                    .text_color(muted)
                    .child(quote),
            )
            .when(is_lost, |card| {
                card.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr!("This text is no longer in the file.")),
                )
            })
            .children(notes)
            .child(if is_target {
                self.render_input(cx).into_any_element()
            } else {
                buttons.into_any_element()
            })
    }
}

impl Render for CommentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div();
        };
        let workspace = workspace.read(cx);
        let document = workspace.active_document().map(|it| it.read(cx));
        let file = document
            .and_then(Document::path)
            .and_then(|it| workspace.comment_file(it));
        let marks = document.map_or(Vec::new(), |it| it.editor.read(cx).comments().to_vec());
        let is_viewer = workspace.is_viewer(cx);
        let problem = workspace.comments.problem.clone();
        let place = |comment: &Comment| {
            let mark = marks.iter().find(|it| it.0 == comment.id);
            mark.filter(|it| !it.1.is_empty()).map(|it| it.1.start)
        };
        let mut here: Vec<_> = file
            .iter()
            .flat_map(|it| workspace.comments_on(it))
            .cloned()
            .collect();
        let resolved = here.iter().filter(|it| it.state == State::Resolved).count();
        here.retain(|it| self.shows_resolved || it.state == State::Open);
        here.sort_by_key(|it| (place(it).unwrap_or(it.start), it.id));
        // Files that were deleted may come back from the trash.
        let mut others: Vec<(String, PathBuf, usize)> = Vec::new();
        for comment in workspace.comments.all.all() {
            if comment.state != State::Open || Some(&comment.file) == file.as_ref() {
                continue;
            }
            match others.iter_mut().find(|it| it.0 == comment.file) {
                Some(other) => other.2 += 1,
                None => {
                    let folder = workspace.folder.clone().unwrap_or_default();
                    let path = folder.join(&comment.file);
                    if path.is_file() {
                        others.push((comment.file.clone(), path, 1));
                    }
                }
            }
        }
        others.sort();
        let cards: Vec<_> = here
            .iter()
            .map(|it| {
                let is_lost = it.state == State::Open && place(it).is_none();
                self.render_comment(it, is_lost, is_viewer, cx)
            })
            .collect();
        let others: Vec<_> = others
            .into_iter()
            .enumerate()
            .map(|(index, (name, path, count))| {
                Button::new(("commented-file", index))
                    .xsmall()
                    .ghost()
                    .label(format!("{name}: {count}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.workspace
                            .update(cx, |it, cx| it.open_path(&path, window, cx))
                            .ok();
                    }))
            })
            .collect();
        let draft = match &self.target {
            Some(Target::Text { quote, .. }) => Some(quote.lines().next().unwrap_or_default()),
            _ => None,
        };
        let draft = draft.map(|it| it.to_string());
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_sm().text_color(muted).child(text);
        let is_empty = cards.is_empty() && draft.is_none();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(note(tr!("Comments").into())))
                    .child(
                        Button::new("new-comment")
                            .xsmall()
                            .label(tr!("Comment on selection"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let workspace = this.workspace.clone();
                                // It changes this panel, which is in use now.
                                window.defer(cx, move |window, cx| {
                                    workspace
                                        .update(cx, |it, cx| it.start_comment(window, cx))
                                        .ok();
                                });
                            })),
                    ),
            )
            .child(
                div()
                    .id("comments")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(
                        problem.map(|it| div().text_sm().text_color(cx.theme().danger).child(it)),
                    )
                    .children(draft.map(|quote| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .pl_2()
                                    .text_sm()
                                    .border_l_2()
                                    .border_color(super::comment_color())
                                    .text_color(muted)
                                    .child(quote),
                            )
                            .child(self.render_input(cx))
                    }))
                    .children(cards)
                    .when(is_empty, |list| {
                        list.child(note(
                            tr!(
                                "No comments in this file. Select some text to comment on it. \
                             Comments are kept in the project, in .ream/comments.json."
                            )
                            .into(),
                        ))
                    })
                    .when(resolved > 0, |list| {
                        let label = if self.shows_resolved {
                            tr!("Hide resolved").to_string()
                        } else {
                            tr!("Show resolved: {resolved}", resolved = resolved)
                        };
                        list.child(
                            Button::new("resolved")
                                .xsmall()
                                .ghost()
                                .label(label)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shows_resolved = !this.shows_resolved;
                                    cx.notify();
                                })),
                        )
                    })
                    .when(!others.is_empty(), |list| {
                        list.child(note(tr!("In other files").into()).mt(px(8.)))
                            .children(others)
                    }),
            )
    }
}
