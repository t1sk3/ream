//! The comment or the grammar advice that floats beside its text while the
//! mouse is there.

use std::time::Duration;

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Pixels, Point, StatefulInteractiveElement as _, Styled as _, Task, Window, anchored,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    deferred, div,
    prelude::FluentBuilder as _,
    px,
};
use rustex_collab::comments::State;

use super::{Workspace, comments::render_notes};
use crate::shared_editor::{About, Pointed};

/// Moving the mouse across the text should not make things flash.
const BEFORE: Duration = Duration::from_millis(250);
/// Enough to move the mouse onto the popup.
const AFTER: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(super) struct CommentPopup {
    shown: Option<(About, Point<Pixels>)>,
    has_mouse: bool,
    /// Shows or hides it soon.
    timer: Option<Task<()>>,
}

impl Workspace {
    pub(super) fn on_pointed(&mut self, pointed: &Pointed, cx: &mut Context<Self>) {
        let popup = &mut self.comments.popup;
        match pointed {
            Pointed::At(about, _) if popup.shown.as_ref().is_some_and(|it| it.0 == *about) => {
                popup.timer = None;
            }
            Pointed::At(about, place) => {
                self.set_popup_soon(Some((about.clone(), *place)), BEFORE, cx);
            }
            Pointed::Nothing => self.set_popup_soon(None, AFTER, cx),
            Pointed::Busy => {
                popup.timer = None;
                popup.has_mouse = false;
                if popup.shown.take().is_some() {
                    cx.notify();
                }
            }
        }
    }

    fn set_popup_soon(
        &mut self,
        shown: Option<(About, Point<Pixels>)>,
        delay: Duration,
        cx: &mut Context<Self>,
    ) {
        self.comments.popup.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                let popup = &mut this.comments.popup;
                if !popup.has_mouse && popup.shown != shown {
                    popup.shown = shown;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn render_comment_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (about, place) = self.comments.popup.shown.as_ref()?;
        self.active_document()?;
        let cards = match about {
            About::Comments(ids) => self.render_comment_cards(ids, cx),
            About::Grammar(remark) => {
                let muted = cx.theme().muted_foreground;
                let how = div().text_xs().text_color(muted);
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(remark.clone())
                        .child(how.child("Right-click to correct it or to leave it as it is.")),
                ]
            }
        };
        if cards.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let popup = div()
            .id("comment-popup")
            .occlude()
            .w(px(320.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .text_sm()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_lg()
            .on_hover(cx.listener(|this, is_over: &bool, _, cx| {
                this.comments.popup.has_mouse = *is_over;
                if *is_over {
                    this.comments.popup.timer = None;
                } else {
                    this.set_popup_soon(None, AFTER, cx);
                }
            }))
            .children(cards);
        let popup = anchored()
            .position(*place)
            .snap_to_window_with_margin(px(8.))
            .child(popup);
        Some(deferred(popup).into_any_element())
    }

    fn render_comment_cards(&self, ids: &[u64], cx: &Context<Self>) -> Vec<Div> {
        let comments = ids.iter().filter_map(|id| self.comments.all.get(*id));
        let comments = comments.filter(|it| it.state == State::Open);
        let muted = cx.theme().muted_foreground;
        let is_viewer = self.is_viewer(cx);
        comments
            .map(|comment| {
                let id = comment.id;
                let button = |name: &'static str, label: &'static str| {
                    Button::new((name, id)).xsmall().ghost().label(label)
                };
                let answer = cx.listener(move |this, _, window: &mut Window, cx| {
                    this.on_pointed(&Pointed::Busy, cx);
                    this.answer_comment(id, window, cx);
                });
                let resolve = cx.listener(move |this, _, _, cx| {
                    this.on_pointed(&Pointed::Busy, cx);
                    this.change_comment(id, State::Resolved, cx);
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(render_notes(comment, muted))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(button("popup-answer", "Answer").on_click(answer))
                            .when(!is_viewer, |row| {
                                row.child(button("popup-resolve", "Resolve").on_click(resolve))
                            }),
                    )
            })
            .collect()
    }

    #[cfg(test)]
    pub(super) fn popup_shows(&self) -> Option<usize> {
        self.comments.popup.shown.as_ref().map(|it| match &it.0 {
            About::Comments(ids) => ids.len(),
            About::Grammar(_) => 0,
        })
    }
}
