use std::{ops::Range, rc::Rc};

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, AppContext as _, Bounds, ContentMask, Context, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, Subscription, TextAlign, TextRun, Window,
    base::input::{
        Diagnostic, DiagnosticSeverity, InputEditsEvent, Position, RangeDecoration,
        RangeDecorationCollection, RangeDecorationStyle, Redo, RopeExt as _, TextDecoration,
        TextDecorationCollection, Undo, highlight_characters,
    },
    canvas,
    component::{
        ActiveTheme as _, Theme,
        input::{Editor, EditorState},
    },
    div, fill, point, px, size, white,
};
use rustex_collab::SharedText;
use rustex_project::TextEdit;
use rustex_typeset::Problem;

use crate::{language_server::LanguageFeatures, languages::bibtex, workspace::comment_color};

/// The text changed, by whoever.
pub struct Changed;

/// Where a collaborator is in the document, in bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerCaret {
    pub anchor: usize,
    pub head: usize,
    pub color: Hsla,
    pub name: SharedString,
}

/// An editor whose text can be changed by others while the user types.
///
/// The document ([`SharedText`]) is the source of truth for merging and undo;
/// the editor mirrors it. Edits flow in exactly two directions: typed edits
/// are recorded in the document, and merged edits are replayed in the editor.
pub struct SharedEditor {
    state: Entity<EditorState>,
    doc: SharedText,
    /// Replayed edits whose editor events have not come back yet. The editor
    /// sends one event for each.
    replayed: usize,
    /// Updates held back while an input method is composing a character.
    waiting: Vec<Vec<u8>>,
    peers: Vec<PeerCaret>,
    peer_selections: RangeDecorationCollection,
    /// Text with comments, by their number.
    comments: Vec<(u64, Range<usize>)>,
    comment_marks: RangeDecorationCollection,
    /// The user may only look.
    read_only: bool,
    language: &'static str,
    colors: TextDecorationCollection,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Changed> for SharedEditor {}

impl SharedEditor {
    pub fn new(
        doc: SharedText,
        language: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .searchable(true)
                .line_number(true)
                .default_value(doc.text())
        });
        let peer_selections = state.update(cx, |state, cx| {
            state.create_range_decorations_collection(Vec::new(), cx)
        });
        let comment_marks = state.update(cx, |state, cx| {
            state.create_range_decorations_collection(Vec::new(), cx)
        });
        let colors = state.update(cx, |state, cx| {
            state.create_decorations_collection(Vec::new(), cx)
        });
        let subscriptions = [
            cx.subscribe_in(&state, window, Self::on_edits),
            cx.observe_in(&state, window, |this, _, window, cx| {
                if !this.waiting.is_empty() {
                    // The edit that ended a composition may still be queued
                    // behind this notification; merge only after it.
                    cx.defer_in(window, Self::receive_waiting);
                }
                cx.notify();
            }),
            cx.observe_global::<Theme>(Self::color_bibliography),
        ];
        let mut this = Self {
            state,
            doc,
            replayed: 0,
            waiting: Vec::new(),
            peers: Vec::new(),
            peer_selections,
            comments: Vec::new(),
            comment_marks,
            read_only: false,
            language,
            colors,
            _subscriptions: subscriptions,
        };
        this.color_bibliography(cx);
        this
    }

    /// Changes by others still arrive.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        if self.read_only != read_only {
            self.read_only = read_only;
            self.state
                .update(cx, |state, cx| state.set_readonly(read_only, cx));
            cx.notify();
        }
    }

    pub fn text(&self) -> String {
        self.doc.text()
    }

    #[cfg(test)]
    pub fn marks(&self, cx: &App) -> usize {
        let marks = self.state.read(cx).diagnostics();
        marks.map_or(0, |marks| marks.iter().count())
    }

    #[cfg(test)]
    pub fn is_searching(&self, cx: &App) -> bool {
        self.state.read(cx).search_session().open
    }

    /// Colours BibTeX, which has no grammar that the editor could use itself.
    fn color_bibliography(&mut self, cx: &mut Context<Self>) {
        if self.language != "bibtex" {
            return;
        }
        let theme = cx.theme().highlight_theme.clone();
        let decorations = bibtex::highlight(&self.doc.text())
            .into_iter()
            .filter_map(|(range, style)| {
                Some(TextDecoration::new(range, theme.style.syntax.style(style)?))
            })
            .collect();
        self.colors.set(decorations, cx);
    }

    pub fn set_language(&mut self, language: &'static str, cx: &mut Context<Self>) {
        self.language = language;
        self.colors.clear(cx);
        self.color_bibliography(cx);
        self.state
            .update(cx, |state, cx| state.set_highlighter(language, cx));
    }

    /// Completion and help while typing, or neither.
    pub fn set_language_features(
        &mut self,
        features: Option<LanguageFeatures>,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |state, _| {
            let (completion, hover) = features.map(LanguageFeatures::providers).unzip();
            let lsp = state.lsp_mut();
            lsp.completion_provider = completion;
            lsp.set_completion_highlighter(Rc::new(highlight_characters));
            lsp.hover_provider = hover;
        });
    }

    /// Changes the text as if typed, touching only what differs.
    pub fn replace_text(&mut self, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let old = self.doc.text();
        let edit = TextEdit::new(0..old.len(), new).trimmed(&old);
        if !edit.is_empty() {
            self.state.update(cx, |state, cx| {
                let caret = edit.map_offset(state.cursor());
                apply_edit(state, &edit, window, cx);
                state.set_selected_range(caret..caret, cx);
            });
        }
    }

    /// Puts text in the place of the selection, as if typed.
    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let edit = TextEdit::new(self.state.read(cx).selected_range(), text);
        self.state.update(cx, |state, cx| {
            let caret = edit.range.start + text.len();
            apply_edit(state, &edit, window, cx);
            state.set_selected_range(caret..caret, cx);
        });
    }

    /// Puts the caret at the start of a line, counted from 1.
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let position = Position::new(line.saturating_sub(1) as u32, 0);
            state.set_cursor_position(position, window, cx);
            state.focus(window, cx);
        });
    }

    /// Where the caret is, in bytes and as a line counted from 1.
    pub fn caret(&self, cx: &App) -> (usize, usize) {
        let state = self.state.read(cx);
        let line = state.cursor_position().line as usize + 1;
        (state.cursor(), line)
    }

    pub fn go_to_offset(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.show_offset(offset, window, cx);
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Moves the caret and scrolls to it, and leaves the focus where it is.
    pub fn show_offset(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let position = state
                .text()
                .offset_to_position(offset.min(state.text().len()));
            state.set_cursor_position(position, window, cx);
        });
    }

    /// Marks problems in the text. Those without a range mark their line.
    pub fn show_problems(&mut self, problems: &[&Problem], cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let text = state.text().clone();
            let Some(marks) = state.diagnostics_mut() else {
                return;
            };
            marks.reset(&text);
            for problem in problems {
                let Some(place) = &problem.place else {
                    continue;
                };
                let range = place.range.clone().unwrap_or_else(|| {
                    let row = place.line.saturating_sub(1);
                    text.line_start_offset(row)..text.line_end_offset(row)
                });
                let [start, end] =
                    [range.start, range.end].map(|at| text.offset_to_position(at.min(text.len())));
                let severity = if problem.is_error {
                    DiagnosticSeverity::Error
                } else {
                    DiagnosticSeverity::Warning
                };
                marks.push(
                    Diagnostic::new(start..end, problem.message.clone()).with_severity(severity),
                );
            }
            cx.notify();
        });
    }

    /// Merges a collaborator's update. Must run in an update of its own, so
    /// that edits typed before it have reached the document.
    pub fn receive(
        &mut self,
        update: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.state.read(cx).is_composing() {
            self.waiting.push(update);
            return Ok(());
        }
        let edits = self.doc.import(&update)?;
        self.replay(edits, false, window, cx);
        Ok(())
    }

    /// Continues with a copy of a shared document. Text that differs from it
    /// counts as typed here.
    pub fn join(&mut self, doc: SharedText) -> Result<()> {
        let text = self.doc.text();
        self.doc = doc;
        let shared = self.doc.text();
        self.record(TextEdit::new(0..shared.len(), text))
    }

    pub fn document(&self) -> &SharedText {
        &self.doc
    }

    /// The fixed and the moving end of the selection, in bytes.
    pub fn selection(&self, cx: &App) -> (usize, usize) {
        let state = self.state.read(cx);
        let (range, head) = (state.selected_range(), state.cursor());
        let anchor = if head == range.start {
            range.end
        } else {
            range.start
        };
        (anchor, head)
    }

    pub fn set_peers(&mut self, peers: Vec<PeerCaret>, cx: &mut Context<Self>) {
        self.peers = peers;
        self.show_peer_selections(cx);
        cx.notify();
    }

    pub fn comments(&self) -> &[(u64, Range<usize>)] {
        &self.comments
    }

    pub fn set_comments(&mut self, comments: Vec<(u64, Range<usize>)>, cx: &mut Context<Self>) {
        self.comments = comments;
        self.show_comments(cx);
        cx.notify();
    }

    fn show_comments(&self, cx: &mut Context<Self>) {
        let marks = self.comments.iter().filter(|it| !it.1.is_empty());
        let marks = marks.map(|(_, range)| {
            RangeDecoration::new(range.clone())
                .with_style(RangeDecorationStyle::Fill)
                .with_color(comment_color().opacity(0.25))
        });
        self.comment_marks.set(marks.collect(), cx);
    }

    fn receive_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.read(cx).is_composing() {
            return;
        }
        for update in std::mem::take(&mut self.waiting) {
            match self.doc.import(&update) {
                Ok(edits) => self.replay(edits, false, window, cx),
                Err(error) => eprintln!("rustex: ignored an update: {error:#}"),
            }
        }
    }

    fn on_edits(
        &mut self,
        _: &Entity<EditorState>,
        event: &InputEditsEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.replayed > 0 {
            self.replayed -= 1;
            return;
        }
        for (edit, after) in event.edits() {
            let edit = TextEdit::new(
                edit.start_byte..edit.old_end_byte,
                after.slice(edit.start_byte..edit.new_end_byte).to_string(),
            );
            if let Err(error) = self.record(edit) {
                // Only possible if the editor and the document disagree.
                eprintln!("rustex: lost an edit: {error:#}");
                debug_assert!(false, "the editor and the document disagree");
            }
        }
        self.show_peer_selections(cx);
        if !self.comments.is_empty() {
            self.show_comments(cx);
        }
        self.color_bibliography(cx);
        cx.emit(Changed);
        cx.notify();
    }

    fn record(&mut self, mut edit: TextEdit) -> Result<()> {
        // A finished input method composition arrives as a replacement of the
        // whole document.
        if !edit.range.is_empty() && !edit.new_text.is_empty() {
            let text = self.doc.text();
            let replaced = text
                .get(edit.range.clone())
                .context("the edit does not fit the document")?;
            edit = edit.trimmed(replaced);
        }
        if edit.is_empty() {
            return Ok(());
        }
        self.move_peers(&edit);
        self.doc.apply_local(&[edit])
    }

    fn move_peers(&mut self, edit: &TextEdit) {
        for peer in &mut self.peers {
            peer.anchor = edit.map_offset(peer.anchor);
            peer.head = edit.map_offset(peer.head);
        }
        for (_, range) in &mut self.comments {
            // Text typed right before or after it does not belong to it.
            let start = if edit.range.end <= range.start {
                range.start - edit.range.len() + edit.new_text.len()
            } else {
                edit.map_offset(range.start)
            };
            let end = if edit.range.start >= range.end {
                range.end
            } else {
                edit.map_offset(range.end)
            };
            *range = start..end.max(start);
        }
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_history(SharedText::undo, window, cx);
    }

    fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_history(SharedText::redo, window, cx);
    }

    fn step_history(
        &mut self,
        step: fn(&mut SharedText) -> Result<Vec<TextEdit>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only || self.state.read(cx).is_composing() {
            return;
        }
        match step(&mut self.doc) {
            Ok(edits) => self.replay(edits, true, window, cx),
            Err(error) => eprintln!("rustex: undo failed: {error:#}"),
        }
    }

    /// Repeats edits from the document in the editor. Undo moves the caret to
    /// the change; a collaborator's edit must leave caret and scrolling alone.
    fn replay(
        &mut self,
        edits: Vec<TextEdit>,
        follow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() {
            return;
        }
        self.state.update(cx, |state, cx| {
            let mut selections = state.selections();
            let scroll = state.scroll_y_f64();
            for edit in &edits {
                apply_edit(state, edit, window, cx);
            }
            if follow {
                let caret = edits
                    .last()
                    .map_or(0, |edit| edit.range.start + edit.new_text.len());
                state.set_selected_range(caret..caret, cx);
            } else {
                for (range, _) in &mut selections {
                    for edit in &edits {
                        *range = edit.map_offset(range.start)..edit.map_offset(range.end);
                    }
                }
                state.set_selections(selections, cx);
                state.set_scroll_y_f64(scroll, cx);
            }
        });
        debug_assert_eq!(self.state.read(cx).text().to_string(), self.doc.text());
        self.replayed += edits.len();
        for edit in &edits {
            self.move_peers(edit);
        }
        self.show_peer_selections(cx);
        if !self.comments.is_empty() {
            self.show_comments(cx);
        }
        self.color_bibliography(cx);
        cx.emit(Changed);
    }

    fn show_peer_selections(&self, cx: &mut Context<Self>) {
        let selections = self
            .peers
            .iter()
            .filter(|peer| peer.anchor != peer.head)
            .map(|peer| {
                let range = peer.anchor.min(peer.head)..peer.anchor.max(peer.head);
                RangeDecoration::new(range)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(peer.color.opacity(0.25))
            })
            .collect();
        self.peer_selections.set(selections, cx);
    }
}

/// Says whose caret this is, above it or else below.
fn paint_name(
    name: SharedString,
    caret: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let run = TextRun {
        len: name.len(),
        font: window.text_style().font(),
        color: white(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(name, px(11.), &[run], None);
    let height = px(15.);
    let above = caret.origin.y - height;
    let top = if above < window.content_mask().bounds.origin.y {
        caret.bottom()
    } else {
        above
    };
    let origin = point(caret.origin.x, top);
    let label = Bounds::new(origin, size(line.width + px(6.), height));
    window.paint_quad(fill(label, color));
    line.paint(
        origin + point(px(3.), px(0.)),
        height,
        TextAlign::Left,
        None,
        window,
        cx,
    )
    .ok();
}

fn apply_edit(
    state: &mut EditorState,
    edit: &TextEdit,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    let text = state.text();
    let range = lsp_types::Range::new(
        text.offset_to_position(edit.range.start),
        text.offset_to_position(edit.range.end),
    );
    let edit = lsp_types::TextEdit::new(range, edit.new_text.clone());
    // Otherwise it would refuse changes by others as well.
    let is_readonly = !state.is_editable();
    state.set_readonly(false, cx);
    state.apply_lsp_edits(&vec![edit], window, cx);
    state.set_readonly(is_readonly, cx);
}

impl Focusable for SharedEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

impl Render for SharedEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let peers = self.peers.clone();
        div()
            .relative()
            .size_full()
            // The editor's own history does not know whose edit is whose.
            .capture_action(cx.listener(|this, _: &Undo, window, cx| {
                cx.stop_propagation();
                this.undo(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| {
                cx.stop_propagation();
                this.redo(window, cx);
            }))
            .child(
                Editor::new(&self.state)
                    .readonly(self.read_only)
                    .bordered(false)
                    .size_full(),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, cx| {
                        let state = state.read(cx);
                        let carets: Vec<_> = peers
                            .iter()
                            .filter_map(|peer| {
                                let place = state.range_to_bounds(&(peer.head..peer.head))?;
                                Some((place, peer.color, peer.name.clone()))
                            })
                            .collect();
                        let bounds = state.input_bounds();
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            for (mut place, color, name) in carets {
                                place.size = size(px(2.), place.size.height);
                                window.paint_quad(fill(place, color));
                                paint_name(name, place, color, window, cx);
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests;
