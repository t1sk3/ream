//! The text of the pages for a screen reader. It is only collected while one
//! is there, and only for the pages near the one that is read.

use std::{collections::BTreeMap, ops::RangeInclusive, rc::Rc, sync::Arc};

use gpui_kit::{
    AccessibleAction, AnyElement, App, AppContext as _, Context, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, Point, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, div, prelude::FluentBuilder as _, px,
};
use ream_typeset::pdf::{Document, Paragraph};

use super::Preview;

/// So many pages before and after the visible one have their text. More would
/// make every frame of a long document slow.
const REACH: usize = 3;

/// Where the keyboard is reading: a page, or a paragraph on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    page: usize,
    paragraph: Option<usize>,
}

struct Text {
    /// The build that it is from.
    build: u64,
    paragraphs: Rc<[Paragraph]>,
}

#[derive(Default)]
pub(super) struct Reading {
    texts: BTreeMap<usize, Text>,
    task: Option<Task<()>>,
    place: Option<Place>,
}

impl Reading {
    /// How many stops a page has after its own: its paragraphs, or the remark
    /// that there are none.
    fn stops(&self, page: usize) -> usize {
        let text = self.texts.get(&page);
        text.map_or(0, |text| text.paragraphs.len().max(1))
    }

    fn step(&self, from: Place, back: bool, pages: usize) -> Option<Place> {
        let Place { page, paragraph } = from;
        if back {
            return match paragraph {
                Some(0) => Some(Place {
                    page,
                    paragraph: None,
                }),
                Some(index) => Some(Place {
                    page,
                    paragraph: Some(index - 1),
                }),
                None => {
                    let page = page.checked_sub(1)?;
                    let paragraph = self.stops(page).checked_sub(1);
                    Some(Place { page, paragraph })
                }
            };
        }
        let next = paragraph.map_or(0, |index| index + 1);
        if next < self.stops(page) {
            return Some(Place {
                page,
                paragraph: Some(next),
            });
        }
        (page + 1 < pages).then_some(Place {
            page: page + 1,
            paragraph: None,
        })
    }
}

impl Preview {
    /// The page that the upper part of the pane shows.
    fn page_in_view(&self) -> usize {
        let third = f32::from(self.scroll.bounds().size.height) / 3.;
        let top = -f32::from(self.scroll.offset().y);
        self.layout.locate((0., top + third)).0
    }

    /// Where a screen reader is when the preview has the focus.
    fn reading_place(&self) -> Place {
        let start = |page| Place {
            page,
            paragraph: None,
        };
        // A new build may have fewer pages or paragraphs.
        match self.reading.place {
            Some(place) if place.page < self.pages.len() => {
                let stops = self.reading.stops(place.page);
                let is_there = place.paragraph.is_none_or(|index| index < stops);
                if is_there { place } else { start(place.page) }
            }
            _ => start(self.page_in_view()),
        }
    }

    /// Reads the next page that is needed, if any, in the background. Then the
    /// preview renders again, which starts the next one.
    pub(super) fn read_pages(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_a11y_active() {
            self.reading = Reading::default();
            return;
        }
        let Some(document) = self.document.clone() else {
            return;
        };
        let current = self.reading_place().page;
        let near = near(current, self.pages.len());
        self.reading.texts.retain(|page, _| near.contains(page));
        if self.reading.task.is_some() {
            return;
        }
        let build = self.build;
        let mut wanted: Vec<_> = near.collect();
        wanted.sort_by_key(|page| page.abs_diff(current));
        let is_missing = |page: &usize| {
            let text = self.reading.texts.get(page);
            text.is_none_or(|text| text.build != build)
        };
        let Some(page) = wanted.into_iter().find(is_missing) else {
            return;
        };
        self.reading.task = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move { paragraphs_of(&document, page) });
            let paragraphs = read.await;
            this.update(cx, |this, cx| {
                this.reading.task = None;
                this.reading.texts.insert(
                    page,
                    Text {
                        build,
                        paragraphs: paragraphs.into(),
                    },
                );
                cx.notify();
            })
            .ok();
        }));
    }

    /// Ctrl with an arrow goes to the next or previous paragraph, or Option on
    /// macOS, where the system has the other keys.
    pub(super) fn read_on(
        &mut self,
        event: &KeyDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keys = &event.keystroke;
        let modifiers = keys.modifiers;
        let is_one = modifiers.number_of_modifiers() == 1 && (modifiers.control || modifiers.alt);
        let back = match keys.key.as_str() {
            "up" => true,
            "down" => false,
            _ => return false,
        };
        if !is_one || !window.is_a11y_active() {
            return false;
        }
        let place = self.reading_place();
        if let Some(place) = self.reading.step(place, back, self.pages.len()) {
            self.read_at(place, cx);
        }
        true
    }

    fn read_at(&mut self, place: Place, cx: &mut Context<Self>) {
        self.reading.place = Some(place);
        let text = self.reading.texts.get(&place.page);
        let paragraph = (place.paragraph).and_then(|index| text?.paragraphs.get(index));
        let height = self.layout.pages.get(place.page).map_or(0., |it| it.1);
        let (top, bottom) = match paragraph {
            Some(paragraph) => (paragraph.area[1], paragraph.area[3]),
            None => (0., height),
        };
        let top = self.layout.position_of(place.page, (0., top)).1;
        let bottom = self.layout.position_of(place.page, (0., bottom)).1;
        let pane = f32::from(self.scroll.bounds().size.height);
        let shown = -f32::from(self.scroll.offset().y);
        if top < shown || bottom > shown + pane {
            let end = f32::from(self.scroll.max_offset().y).max(0.);
            let y = (top - super::layout::GAP).clamp(0., end);
            self.scroll
                .set_offset(Point::new(self.scroll.offset().x, px(-y)));
        }
        cx.notify();
    }

    /// Scrolling by hand starts at the page that it leads to.
    pub(super) fn stop_reading(&mut self) {
        self.reading.place = None;
    }

    /// The page that a screen reader is at itself, before its text.
    pub(super) fn page_read(&self, window: &Window) -> Option<usize> {
        if !window.is_a11y_active() {
            return None;
        }
        let place = self.reading_place();
        place.paragraph.is_none().then_some(place.page)
    }

    /// The text over the picture of a page. It cannot be seen.
    pub(super) fn render_text(&self, page: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(text) = self.reading.texts.get(&page) else {
            return Vec::new();
        };
        let current = self.reading_place();
        let zoom = self.layout.zoom;
        let line = |index: usize, text: SharedString, [left, top, right, bottom]: [f32; 4]| {
            let place = Place {
                page,
                paragraph: Some(index),
            };
            let this = cx.weak_entity();
            div()
                .id(("paragraph", index))
                .role(Role::Label)
                .aria_value(text)
                .absolute()
                .left(px(left * zoom))
                .top(px(top * zoom))
                .w(px((right - left) * zoom))
                .h(px((bottom - top) * zoom))
                .when(place == current, |it| it.aria_active_descendant())
                .on_a11y_action(
                    AccessibleAction::ScrollIntoView,
                    move |_, _, cx: &mut App| {
                        this.update(cx, |this, cx| this.read_at(place, cx)).ok();
                    },
                )
                .into_any_element()
        };
        if text.paragraphs.is_empty() {
            let (width, height) = self.layout.pages[page];
            let none = tr!("There is no text on this page, only a picture or nothing");
            return vec![line(0, none.into(), [0., 0., width, height])];
        }
        let paragraphs = text.paragraphs.iter().enumerate();
        paragraphs
            .map(|(index, it)| line(index, spoken(it), it.area))
            .collect()
    }
}

fn near(page: usize, count: usize) -> RangeInclusive<usize> {
    page.saturating_sub(REACH)..=(page + REACH).min(count.saturating_sub(1))
}

fn paragraphs_of(document: &Arc<Document>, page: usize) -> Vec<Paragraph> {
    document.paragraphs(page).unwrap_or_default()
}

fn spoken(paragraph: &Paragraph) -> SharedString {
    if paragraph.is_formula {
        tr!("Formula: {formula}", formula = paragraph.text).into()
    } else {
        paragraph.text.clone().into()
    }
}

#[cfg(test)]
mod tests;
