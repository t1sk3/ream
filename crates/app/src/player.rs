//! Showing slides: the audience sees the slide, full screen; the speaker
//! sees it too, with the next one, the notes and the time. With two
//! screens each gets one; with one, S switches between the two views.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render,
    RenderImage, SharedString, Styled as _, StyledImage as _, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, img, px, rgb,
};
use ream_typeset::pdf::Document;

use crate::preview::to_image;

/// The pages and where the talk is.
pub struct Player {
    pdf: Arc<Document>,
    count: usize,
    page: usize,
    /// For each page, the notes of its slide, when Ream made the slides.
    notes: Vec<String>,
    /// Nothing shows to the audience.
    is_black: bool,
    started: Instant,
    /// Rendered pages, by page and width in pixels.
    images: HashMap<(usize, u32), Arc<RenderImage>>,
    windows: Vec<AnyWindowHandle>,
    _clock: Task<()>,
}

impl Player {
    fn new(pdf: Arc<Document>, notes: Vec<String>, cx: &mut Context<Self>) -> Self {
        let count = pdf.page_sizes().len();
        // The clock in the speaker's view goes on.
        let clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            pdf,
            count,
            page: 0,
            notes,
            is_black: false,
            started: Instant::now(),
            images: HashMap::new(),
            windows: Vec::new(),
            _clock: clock,
        }
    }

    fn go(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page.min(self.count.saturating_sub(1));
        self.is_black = false;
        cx.notify();
    }

    /// The page drawn about `width` pixels wide.
    fn image(&mut self, page: usize, width: f32) -> Option<Arc<RenderImage>> {
        // Steps of 200 pixels, so that a resize does not render it anew.
        let width = ((width / 200.).ceil() * 200.).clamp(200., 4000.) as u32;
        if let Some(image) = self.images.get(&(page, width)) {
            return Some(image.clone());
        }
        let (page_width, _) = *self.pdf.page_sizes().get(page)?;
        let scale = width as f32 / page_width.max(1.);
        let image = to_image(self.pdf.render(page, scale)?);
        if self.images.len() > 40 {
            self.images.clear();
        }
        self.images.insert((page, width), image.clone());
        Some(image)
    }

    /// After the key that ends it, as its window is busy with the key.
    fn close(&mut self, cx: &mut App) {
        let windows = std::mem::take(&mut self.windows);
        cx.defer(move |cx| {
            for window in windows {
                window
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, view: &mut bool, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "right" | "down" | "pagedown" | "space" | "enter" | "n" => self.go(self.page + 1, cx),
            "left" | "up" | "pageup" | "backspace" | "p" => {
                self.go(self.page.saturating_sub(1), cx)
            }
            "home" => self.go(0, cx),
            "end" => self.go(self.count, cx),
            "b" | "." => {
                self.is_black = !self.is_black;
                cx.notify();
            }
            "s" => {
                *view = !*view;
                cx.notify();
            }
            "r" => {
                self.started = Instant::now();
                cx.notify();
            }
            "escape" | "q" => self.close(cx),
            _ => {}
        }
    }
}

/// A window of the player: the slide alone, or the speaker's view.
pub struct PlayerView {
    player: Entity<Player>,
    speaker: bool,
    focus: FocusHandle,
}

impl Focusable for PlayerView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn time(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let (page, count, is_black, notes, elapsed) = {
            let player = self.player.read(cx);
            (
                player.page,
                player.count,
                player.is_black,
                player.notes.get(player.page).cloned().unwrap_or_default(),
                player.started.elapsed(),
            )
        };
        let base = div()
            .track_focus(&self.focus)
            .size_full()
            .bg(rgb(0x000000))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let mut speaker = this.speaker;
                this.player
                    .update(cx, |it, cx| it.key(event, &mut speaker, cx));
                if speaker != this.speaker {
                    this.speaker = speaker;
                    cx.notify();
                }
            }));
        let slide = |player: &Entity<Player>, page: usize, width: f32, cx: &mut Context<Self>| {
            player
                .update(cx, |it, _| it.image(page, width))
                .map(|it| img(it).size_full().object_fit(ObjectFit::Contain))
        };
        if !self.speaker {
            let shown = (!is_black)
                .then(|| slide(&self.player, page, f32::from(size.width), cx))
                .flatten();
            return base.flex().items_center().justify_center().children(shown);
        }
        // The speaker: this slide large, the next one small, notes below.
        let width = f32::from(size.width);
        let current = slide(&self.player, page, width * 0.62, cx);
        let next = (page + 1 < count)
            .then(|| slide(&self.player, page + 1, width * 0.34, cx))
            .flatten();
        let light = rgb(0xdddddd);
        let notes: SharedString = if notes.trim().is_empty() {
            tr!("No notes for this slide.").into()
        } else {
            notes.into()
        };
        base.flex()
            .flex_col()
            .p_4()
            .gap_3()
            .text_color(light)
            .child(
                div()
                    .flex()
                    .gap_4()
                    .h(px(f32::from(size.height) * 0.62))
                    .child(
                        div()
                            .w(px(width * 0.62))
                            .h_full()
                            .opacity(if is_black { 0.3 } else { 1. })
                            .children(current),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .child(div().text_sm().child(tr!("Next")))
                            .child(div().h(px(width * 0.34 * 9. / 16.)).children(next))
                            .child(
                                div()
                                    .text_3xl()
                                    .child(time(elapsed)),
                            )
                            .child(div().text_sm().child(tr!(
                                "Slide {page} of {count}",
                                page = (page + 1).to_string(),
                                count = count.to_string()
                            ))),
                    ),
            )
            .child(div().flex_1().text_xl().child(notes))
            .child(div().text_xs().child(tr!(
                "→ or Space: next · ←: back · B: black · S: switch view · R: clock from zero · Esc: stop"
            )))
    }
}

/// Starts the talk from the first page of `pdf`. With two screens, the
/// audience gets the other one, full screen, and the speaker this one.
pub fn present(pdf: Arc<Document>, notes: Vec<String>, cx: &mut App) {
    let player = cx.new(|cx| Player::new(pdf, notes, cx));
    let displays = cx.displays();
    let primary = cx.primary_display();
    let other = displays
        .iter()
        .find(|it| Some(it.id()) != primary.as_ref().map(|it| it.id()))
        .cloned();
    let audience_display = other.clone().or(primary.clone());
    let mut views = vec![(audience_display, false)];
    if other.is_some() {
        views.push((primary, true));
    }
    for (display, speaker) in views {
        let bounds = display
            .as_ref()
            .map(|it| it.bounds())
            .unwrap_or_else(|| Bounds::centered(None, gpui_kit::size(px(1280.), px(720.)), cx));
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(tr!("Ream: Slides").into()),
                ..Default::default()
            }),
            window_bounds: Some(if speaker {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Fullscreen(bounds)
            }),
            display_id: display.as_ref().map(|it| it.id()),
            app_id: Some("ream".into()),
            focus: true,
            ..Default::default()
        };
        let shared = player.clone();
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            let view = cx.new(|cx| PlayerView {
                player: shared,
                speaker,
                focus: cx.focus_handle(),
            });
            window.focus(&view.read(cx).focus.clone(), cx);
            view
        });
        let player = player.clone();
        cx.spawn(async move |cx| {
            let Ok((window, view)) = opened.await else {
                return;
            };
            player.update(cx, |it, _| it.windows.push(window));
            // Each view follows the player.
            view.update(cx, |it, cx| {
                cx.observe(&it.player, |_, _, cx| cx.notify()).detach();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    /// Three pages of slides, made by Typst.
    fn pdf() -> Arc<Document> {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main.typ");
        let mut compiler = ream_typeset::typst::Compiler::new(folder.path(), &main).unwrap();
        let text =
            "#set page(paper: \"presentation-16-9\")\nOne #pagebreak() Two #pagebreak() Three";
        let pdf = compiler.compile(&[(main, text.into())]).pdf.unwrap();
        Arc::new(Document::open(Arc::new(pdf)).unwrap())
    }

    #[gpui_kit::test]
    fn keys_move_through_the_talk_and_escape_ends_it(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(crate::settings::Settings::default(), cx));
        let before = cx.windows().len();
        cx.update(|cx| present(pdf(), vec!["".into(), "Say two".into(), "".into()], cx));
        cx.run_until_parked();
        let windows = cx.windows();
        assert_eq!(windows.len(), before + 1);
        let window = *windows.last().unwrap();
        let page = |cx: &mut TestAppContext| {
            window
                .update(cx, |root, _, cx| {
                    let root = root.downcast::<gpui_kit::base::Root>().unwrap();
                    let view = root
                        .read(cx)
                        .view()
                        .clone()
                        .downcast::<PlayerView>()
                        .unwrap();
                    view.read(cx).player.read(cx).page
                })
                .unwrap()
        };
        cx.simulate_keystrokes(window, "right space");
        cx.run_until_parked();
        assert_eq!(page(cx), 2);
        cx.simulate_keystrokes(window, "right left");
        cx.run_until_parked();
        assert_eq!(page(cx), 1);
        // The speaker's view, with the notes, draws.
        cx.simulate_keystrokes(window, "s");
        cx.run_until_parked();
        cx.simulate_keystrokes(window, "escape");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before);
    }

    #[test]
    fn the_clock_reads_minutes_and_seconds() {
        assert_eq!(time(Duration::from_secs(65)), "1:05");
        assert_eq!(time(Duration::from_secs(3600)), "60:00");
    }
}
