//! The figure creator: pictures side by side, each with a caption of its
//! own, cropped and drawn on by hand. A picture is edited in a large view:
//! drag to draw an arrow or to choose what to keep, click to put text. The
//! figure goes into a file of its own under `created/figures`.

use std::{
    cell::Cell,
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, ExternalPaths, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    ParentElement as _, PathBuilder, PathPromptOptions, Pixels, Point, Render, RenderImage,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    Task, Window,
    assets::IconName,
    canvas,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div, img, point,
    prelude::FluentBuilder as _,
    px, rgb,
};
use ream_creators::{
    Creator as _, Language,
    figure::{Crop, Figure, Mark, Panel, Spot},
};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Deselect, Duplicate, EditText, NextShape, NudgeDown, NudgeLeft, NudgeRight, NudgeUp,
    PreviousShape, RedoChange, RemoveSelected, UndoChange, Workspace,
    created::{bottom, finishing, group, toolbar},
    diagram_creator::KEY_CONTEXT,
    table_creator::{ChangedByHand, creator_language, name_from, relative},
};
use crate::preview::to_image;

/// The folder for created figures, in the folder of the main file.
pub(super) const FOLDER: &str = "created/figures";
/// Where pictures from outside the project are copied to, in the project.
pub(super) const PICTURE_FOLDER: &str = "pictures";
const PREVIEW_DELAY: Duration = Duration::from_millis(300);
/// The view in which a picture is edited.
const AREA: (f32, f32) = (520.0, 300.0);
/// How many changes can be undone.
const MAX_UNDO: usize = 200;
/// Colours that stand out on most pictures.
const COLORS: [(&str, u32); 5] = [
    (tr_mark!("Red"), 0xd62728),
    (tr_mark!("Yellow"), 0xffd60a),
    (tr_mark!("White"), 0xffffff),
    (tr_mark!("Black"), 0x000000),
    (tr_mark!("Blue"), 0x1f77b4),
];
/// What both languages can show; Typst also reads GIF, SVG and WebP.
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "pdf", "gif", "svg", "webp", "eps"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Arrow,
    Text,
    Crop,
}

/// What the pointer is doing in the view, in parts of the whole picture.
#[derive(Clone, Copy, Debug)]
enum Drag {
    Arrow(Spot),
    Crop(Spot),
    Move(usize, Spot),
}

/// A picture in the window, with the fields that edit it.
struct Row {
    /// With its full path while it is edited.
    panel: Panel,
    /// Width over height, to fit it into the view.
    aspect: f32,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(super) struct FigureCreator {
    rows: Vec<Row>,
    /// The picture in the large view.
    pub(super) selected: usize,
    pub(super) mark: Option<usize>,
    pub(super) tool: Tool,
    color: u32,
    drag: Option<Drag>,
    pointer: Option<Spot>,
    view: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    text: Entity<InputState>,
    columns: u32,
    width: Entity<InputState>,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    advanced: bool,
    /// Crops and marks before each change, and those undone.
    past: Vec<Vec<(Crop, Vec<Mark>)>>,
    future: Vec<Vec<(Crop, Vec<Mark>)>>,
    preview: Option<Arc<RenderImage>>,
    code: SharedString,
    lost: Vec<String>,
    pub(super) problem: Option<SharedString>,
    overwrites_changes: bool,
    language: Language,
    compiler: Arc<Mutex<Option<Compiler>>>,
    /// Where the preview compiles, with copies of the pictures.
    scratch: Arc<Option<tempfile::TempDir>>,
    previewing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn input(text: &str, hint: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let hint = hint.to_owned();
    let text = text.to_owned();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(hint)
            .default_value(text)
    })
}

/// Width over height of a picture, or 3:2 if it cannot be read.
fn aspect_of(path: &Path) -> f32 {
    image::image_dimensions(path)
        .ok()
        .filter(|(width, height)| *width > 0 && *height > 0)
        .map_or(1.5, |(width, height)| width as f32 / height as f32)
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|it| it.to_str())
        .is_some_and(|it| PICTURES.contains(&it.to_ascii_lowercase().as_str()))
}

fn clamp(spot: Spot) -> Spot {
    [spot[0].clamp(0.0, 1.0), spot[1].clamp(0.0, 1.0)]
}

/// A place on the picture after cropping, as a place on the whole picture.
fn to_whole(crop: Crop, spot: Spot) -> Spot {
    let crop = crop.sane();
    [
        crop.left + spot[0] * (1.0 - crop.left - crop.right),
        crop.top + spot[1] * (1.0 - crop.top - crop.bottom),
    ]
}

/// A place on the whole picture, as one on what is left after cropping.
fn to_cropped(crop: Crop, spot: Spot) -> Spot {
    let crop = crop.sane();
    [
        (spot[0] - crop.left) / (1.0 - crop.left - crop.right),
        (spot[1] - crop.top) / (1.0 - crop.top - crop.bottom),
    ]
}

fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

fn color_of(mark: &Mark) -> u32 {
    let (Mark::Arrow { color, .. } | Mark::Text { color, .. }) = mark;
    color
        .as_deref()
        .and_then(|it| u32::from_str_radix(it.trim_start_matches('#'), 16).ok())
        .unwrap_or(COLORS[0].1)
}

impl FigureCreator {
    pub(super) fn new(
        figure: &Figure,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let width = input(
            &format!("{}", (figure.width() * 100.0).round()),
            "100",
            window,
            cx,
        );
        let caption = input(&figure.caption, tr!("Such as “The test site”"), window, cx);
        let label = input(&figure.label, tr!("Such as fig:site"), window, cx);
        let text = input("", tr!("Text on the picture"), window, cx);
        let mut subscriptions = Vec::new();
        for it in [&width, &caption, &label] {
            subscriptions.push(Self::follow(it, window, cx));
        }
        subscriptions.push(
            cx.subscribe_in(&text, window, |this, _, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    this.set_text(cx);
                }
            }),
        );
        let mut creator = Self {
            rows: Vec::new(),
            selected: 0,
            mark: None,
            tool: Tool::Arrow,
            color: COLORS[0].1,
            drag: None,
            pointer: None,
            view: Rc::default(),
            focus: cx.focus_handle(),
            text,
            columns: figure.columns,
            width,
            caption,
            label,
            advanced: figure.width() < 1.0 || !figure.label.is_empty(),
            past: Vec::new(),
            future: Vec::new(),
            preview: None,
            code: SharedString::default(),
            lost: Vec::new(),
            problem: None,
            overwrites_changes: false,
            language,
            compiler: Arc::default(),
            scratch: Arc::new(
                tempfile::Builder::new()
                    .prefix("ream-figure-")
                    .tempdir()
                    .ok(),
            ),
            previewing: None,
            _subscriptions: subscriptions,
        };
        for panel in &figure.panels {
            creator.advanced |= !panel.label.is_empty();
            creator.add_row(panel.clone(), window, cx);
        }
        creator.refresh(cx);
        creator
    }

    fn follow(
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refresh(cx);
            }
        })
    }

    fn add_row(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        let caption = input(&panel.caption, tr!("Its own caption"), window, cx);
        let label = input(&panel.label, tr!("Label"), window, cx);
        let subscriptions = vec![
            Self::follow(&caption, window, cx),
            Self::follow(&label, window, cx),
        ];
        self.rows.push(Row {
            aspect: aspect_of(Path::new(&panel.path)),
            panel,
            caption,
            label,
            _subscriptions: subscriptions,
        });
        // The crops and marks of before no longer line up with the rows.
        self.past.clear();
        self.future.clear();
    }

    fn add_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = answer.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.add_files(&files, window, cx))
                .ok();
        })
        .detach();
    }

    /// Adds the pictures among `files`, and says which were not.
    /// Where the view is in the window, after it was drawn.
    #[cfg(test)]
    pub(super) fn view_bounds(&self) -> Bounds<Pixels> {
        self.view.get()
    }

    pub(super) fn add_files(
        &mut self,
        files: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (pictures, others): (Vec<_>, Vec<_>) = files.iter().partition(|it| is_picture(it));
        for file in pictures {
            self.add_row(Panel::new(&file.to_string_lossy()), window, cx);
        }
        self.selected = self.rows.len().saturating_sub(1).min(self.selected.max(
            // The first new picture is shown.
            self.rows.len().saturating_sub(files.len()),
        ));
        self.mark = None;
        self.problem = (!others.is_empty()).then(|| {
            tr!(
                "Not a picture: {files}. PNG, JPEG and PDF work in both languages.",
                files = others
                    .iter()
                    .filter_map(|it| it.file_name())
                    .map(|it| it.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .into()
        });
        self.refresh(cx);
    }

    fn remove_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.rows.len() {
            self.rows.remove(index);
            self.past.clear();
            self.future.clear();
            self.selected = self.selected.min(self.rows.len().saturating_sub(1));
            self.mark = None;
            self.refresh(cx);
        }
    }

    fn move_row(&mut self, index: usize, later: bool, cx: &mut Context<Self>) {
        let other = if later {
            index + 1
        } else {
            index.wrapping_sub(1)
        };
        if index < self.rows.len() && other < self.rows.len() {
            self.rows.swap(index, other);
            self.past.clear();
            self.future.clear();
            if self.selected == index {
                self.selected = other;
            } else if self.selected == other {
                self.selected = index;
            }
            self.refresh(cx);
        }
    }

    /// The figure as it will be saved, with full paths to its pictures.
    pub(super) fn figure(&self, cx: &App) -> Figure {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let width = text(&self.width)
            .trim_end_matches('%')
            .trim()
            .replace(',', ".")
            .parse::<f32>()
            .ok()
            .filter(|it| it.is_finite())
            .map_or(1.0, |it| (it / 100.0).clamp(0.1, 1.0));
        Figure {
            panels: self
                .rows
                .iter()
                .map(|row| Panel {
                    caption: text(&row.caption),
                    label: text(&row.label),
                    ..row.panel.clone()
                })
                .collect(),
            columns: self.columns,
            width,
            caption: text(&self.caption),
            label: text(&self.label),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let figure = self.figure(cx);
        let mut shown = figure.clone();
        // The code shows the pictures as they will be found from the figure.
        for panel in &mut shown.panels {
            if let Some(name) = Path::new(&panel.path).file_name() {
                panel.path = format!("../../{}", name.to_string_lossy());
            }
        }
        let written = shown.write(self.language);
        self.code = written.text.into();
        self.lost = written.lost;
        let compiler = self.compiler.clone();
        let scratch = self.scratch.clone();
        self.previewing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let image = cx
                .background_spawn(async move { preview(&compiler, &scratch, figure) })
                .await;
            this.update(cx, |this, cx| {
                this.preview = image;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn snapshot(&self) -> Vec<(Crop, Vec<Mark>)> {
        self.rows
            .iter()
            .map(|it| (it.panel.crop, it.panel.marks.clone()))
            .collect()
    }

    /// Keeps the crops and marks as they are now, to undo what comes.
    fn remember(&mut self) {
        self.past.push(self.snapshot());
        if self.past.len() > MAX_UNDO {
            self.past.remove(0);
        }
        self.future.clear();
    }

    fn undo(&mut self, is_redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = if is_redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        let Some(version) = from.pop() else {
            return;
        };
        to.push(
            self.rows
                .iter()
                .map(|it| (it.panel.crop, it.panel.marks.clone()))
                .collect(),
        );
        for (row, (crop, marks)) in self.rows.iter_mut().zip(version) {
            row.panel.crop = crop;
            row.panel.marks = marks;
        }
        let count = self.marks().len();
        self.mark = self.mark.filter(|it| *it < count);
        self.show_text(window, cx);
        self.refresh(cx);
    }

    fn marks(&self) -> &[Mark] {
        self.rows
            .get(self.selected)
            .map_or(&[], |it| it.panel.marks.as_slice())
    }

    fn panel_mut(&mut self) -> Option<&mut Panel> {
        self.rows.get_mut(self.selected).map(|it| &mut it.panel)
    }

    /// Where the picture is drawn in the view: its corner and size.
    fn picture_box(&self) -> (Point<f32>, f32, f32) {
        let aspect = self.rows.get(self.selected).map_or(1.5, |it| it.aspect);
        let (width, height) = if aspect > AREA.0 / AREA.1 {
            (AREA.0, AREA.0 / aspect)
        } else {
            (AREA.1 * aspect, AREA.1)
        };
        (
            point((AREA.0 - width) / 2.0, (AREA.1 - height) / 2.0),
            width,
            height,
        )
    }

    /// The place under the pointer, in parts of the whole picture.
    fn spot_at(&self, position: Point<Pixels>) -> Spot {
        let origin = self.view.get().origin;
        let (corner, width, height) = self.picture_box();
        [
            (f32::from(position.x - origin.x) - corner.x) / width,
            (f32::from(position.y - origin.y) - corner.y) / height,
        ]
    }

    /// A place in parts of the whole picture, in pixels of the view.
    fn to_view(&self, spot: Spot) -> Point<f32> {
        let (corner, width, height) = self.picture_box();
        point(corner.x + spot[0] * width, corner.y + spot[1] * height)
    }

    /// The mark under the pointer, if any: near the line of an arrow, or on
    /// a text.
    fn mark_at(&self, position: Point<Pixels>) -> Option<usize> {
        let crop = self.rows.get(self.selected)?.panel.crop;
        let origin = self.view.get().origin;
        let at = point(
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        );
        let marks = self.marks();
        (0..marks.len()).rev().find(|index| match &marks[*index] {
            Mark::Arrow { from, to, .. } => {
                let (a, b) = (
                    self.to_view(to_whole(crop, *from)),
                    self.to_view(to_whole(crop, *to)),
                );
                distance_to_line(at, a, b) < 8.0
            }
            Mark::Text { at: spot, text, .. } => {
                let center = self.to_view(to_whole(crop, *spot));
                let half = (text.chars().count() as f32 * 3.8 + 8.0).min(AREA.0 * 0.45);
                (at.x - center.x).abs() < half && (at.y - center.y).abs() < 11.0
            }
        })
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        if self.rows.is_empty() {
            return;
        }
        let spot = self.spot_at(event.position);
        if self.tool != Tool::Crop
            && let Some(index) = self.mark_at(event.position)
        {
            self.remember();
            self.mark = Some(index);
            self.drag = Some(Drag::Move(index, spot));
            self.show_text(window, cx);
            return cx.notify();
        }
        let spot = clamp(spot);
        match self.tool {
            Tool::Arrow => self.drag = Some(Drag::Arrow(spot)),
            Tool::Crop => self.drag = Some(Drag::Crop(spot)),
            Tool::Text => {
                let typed = self.text.read(cx).value().trim().to_owned();
                let text = if typed.is_empty() || self.mark.is_some() {
                    tr!("Text").to_owned()
                } else {
                    typed
                };
                self.remember();
                let color = Some(hex(self.color));
                let Some(panel) = self.panel_mut() else {
                    return;
                };
                let at = clamp(to_cropped(panel.crop, spot));
                panel.marks.push(Mark::Text { at, text, color });
                self.mark = Some(panel.marks.len() - 1);
                self.show_text(window, cx);
                // The text is typed straight away.
                self.text.update(cx, |it, cx| it.focus(window, cx));
                self.refresh(cx);
            }
        }
        self.pointer = Some(spot);
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        let spot = self.spot_at(event.position);
        if let Drag::Move(index, last) = drag {
            let Some(panel) = self.panel_mut() else {
                return;
            };
            let crop = panel.crop.sane();
            let scale = |it: f32, cut: f32| it / (1.0 - cut).max(0.1);
            let (dx, dy) = (
                scale(spot[0] - last[0], crop.left + crop.right),
                scale(spot[1] - last[1], crop.top + crop.bottom),
            );
            let shift = |it: &mut Spot| *it = clamp([it[0] + dx, it[1] + dy]);
            match panel.marks.get_mut(index) {
                Some(Mark::Arrow { from, to, .. }) => {
                    shift(from);
                    shift(to);
                }
                Some(Mark::Text { at, .. }) => shift(at),
                None => {}
            }
            self.drag = Some(Drag::Move(index, spot));
            return self.refresh(cx);
        }
        self.pointer = Some(clamp(spot));
        cx.notify();
    }

    fn on_mouse_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(drag), Some(end)) = (self.drag.take(), self.pointer.take()) else {
            self.drag = None;
            // A mark that was only clicked did not change.
            if self.past.last() == Some(&self.snapshot()) {
                self.past.pop();
            }
            return cx.notify();
        };
        let (_, width, height) = self.picture_box();
        let far = |a: Spot, b: Spot| ((a[0] - b[0]) * width).hypot((a[1] - b[1]) * height) > 10.0;
        match drag {
            Drag::Arrow(start) if far(start, end) => {
                self.remember();
                let color = Some(hex(self.color));
                if let Some(panel) = self.panel_mut() {
                    let (from, to) = (
                        clamp(to_cropped(panel.crop, start)),
                        clamp(to_cropped(panel.crop, end)),
                    );
                    panel.marks.push(Mark::Arrow { from, to, color });
                    self.mark = Some(panel.marks.len() - 1);
                }
            }
            Drag::Crop(start) => {
                let (left, right) = (start[0].min(end[0]), start[0].max(end[0]));
                let (top, bottom) = (start[1].min(end[1]), start[1].max(end[1]));
                let crop = if far(start, end) {
                    Crop {
                        left,
                        top,
                        right: 1.0 - right,
                        bottom: 1.0 - bottom,
                    }
                    .sane()
                } else {
                    // A click keeps the whole picture.
                    Crop::default()
                };
                self.set_crop(crop);
            }
            _ => {}
        }
        self.show_text(window, cx);
        self.refresh(cx);
    }

    /// Crops the picture; marks stay where they are on it.
    pub(super) fn set_crop(&mut self, crop: Crop) {
        let Some(old) = self.rows.get(self.selected).map(|it| it.panel.crop) else {
            return;
        };
        if old == crop {
            return;
        }
        self.remember();
        let Some(panel) = self.panel_mut() else {
            return;
        };
        let keep = |it: &mut Spot| *it = clamp(to_cropped(crop, to_whole(old, *it)));
        for mark in &mut panel.marks {
            match mark {
                Mark::Arrow { from, to, .. } => {
                    keep(from);
                    keep(to);
                }
                Mark::Text { at, .. } => keep(at),
            }
        }
        panel.crop = crop;
    }

    /// The field shows the text of the selected text.
    fn show_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = match self.mark.and_then(|it| self.marks().get(it)) {
            Some(Mark::Text { text, .. }) => text.clone(),
            _ => return,
        };
        if self.text.read(cx).value() != text.as_str() {
            self.text
                .update(cx, |it, cx| it.set_value(text, window, cx));
        }
    }

    fn set_text(&mut self, cx: &mut Context<Self>) {
        let typed = self.text.read(cx).value().to_string();
        let Some(index) = self.mark else {
            return;
        };
        if let Some(Mark::Text { text, .. }) =
            self.panel_mut().and_then(|it| it.marks.get_mut(index))
            && *text != typed
        {
            *text = typed;
            self.refresh(cx);
        }
    }

    fn set_color(&mut self, color: u32, cx: &mut Context<Self>) {
        self.color = color;
        if let Some(index) = self.mark {
            self.remember();
            if let Some(Mark::Arrow { color: it, .. } | Mark::Text { color: it, .. }) =
                self.panel_mut().and_then(|it| it.marks.get_mut(index))
            {
                *it = Some(hex(color));
            }
        }
        self.refresh(cx);
    }

    /// Removes the selected mark, or without one the picture itself.
    pub(super) fn remove_selected(&mut self, cx: &mut Context<Self>) {
        match self.mark.take() {
            Some(index) => {
                self.remember();
                if let Some(panel) = self.panel_mut()
                    && index < panel.marks.len()
                {
                    panel.marks.remove(index);
                }
                self.refresh(cx);
            }
            None => self.remove_row(self.selected, cx),
        }
    }

    fn nudge(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(index) = self.mark else {
            return;
        };
        self.remember();
        let shift = |it: &mut Spot| *it = clamp([it[0] + x, it[1] + y]);
        match self.panel_mut().and_then(|it| it.marks.get_mut(index)) {
            Some(Mark::Arrow { from, to, .. }) => {
                shift(from);
                shift(to);
            }
            Some(Mark::Text { at, .. }) => shift(at),
            None => {}
        }
        self.refresh(cx);
    }

    fn select_next(&mut self, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.marks().len();
        if count == 0 {
            return;
        }
        self.mark = Some(match (self.mark, is_back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(it), false) => (it + 1) % count,
            (Some(it), true) => (it + count - 1) % count,
        });
        self.show_text(window, cx);
        cx.notify();
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mark) = self.mark.and_then(|it| self.marks().get(it)).cloned() else {
            return;
        };
        self.remember();
        let shift = |it: Spot| clamp([it[0] + 0.04, it[1] + 0.04]);
        let copy = match mark {
            Mark::Arrow { from, to, color } => Mark::Arrow {
                from: shift(from),
                to: shift(to),
                color,
            },
            Mark::Text { at, text, color } => Mark::Text {
                at: shift(at),
                text,
                color,
            },
        };
        if let Some(panel) = self.panel_mut() {
            panel.marks.push(copy);
            self.mark = Some(panel.marks.len() - 1);
        }
        self.show_text(window, cx);
        self.refresh(cx);
    }

    fn select_picture(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.selected {
            self.selected = index;
            self.mark = None;
            self.drag = None;
            cx.notify();
        }
    }
}

/// Whether a figure says of itself what Magritte's painting says.
pub(super) fn is_treachery(figure: &Figure) -> bool {
    figure
        .panels
        .iter()
        .flat_map(|it| &it.marks)
        .any(|mark| match mark {
            Mark::Text { text, .. } => {
                let text: String = text
                    .to_lowercase()
                    .chars()
                    .filter(|it| it.is_alphabetic())
                    .collect();
                text == "cecinestpasunepipe"
            }
            Mark::Arrow { .. } => false,
        })
}

fn distance_to_line(at: Point<f32>, a: Point<f32>, b: Point<f32>) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((at.x - a.x) * dx + (at.y - a.y) * dy) / length).clamp(0.0, 1.0)
    };
    (at.x - a.x - t * dx).hypot(at.y - a.y - t * dy)
}

/// The figure drawn by Typst. Pictures are copied next to the code, under
/// names that change with them, as the compiler keeps what it read.
fn preview(
    compiler: &Mutex<Option<Compiler>>,
    scratch: &Option<tempfile::TempDir>,
    mut figure: Figure,
) -> Option<Arc<RenderImage>> {
    if figure.panels.is_empty() {
        return None;
    }
    let folder = scratch.as_ref()?.path();
    for panel in &mut figure.panels {
        let source = PathBuf::from(&panel.path);
        let meta = fs::metadata(&source).ok()?;
        let mut hasher = DefaultHasher::new();
        (&source, meta.len(), meta.modified().ok()).hash(&mut hasher);
        let ending = source.extension().map_or(String::new(), |it| {
            it.to_string_lossy().to_ascii_lowercase()
        });
        let name = format!("picture-{:x}.{ending}", hasher.finish());
        let copy = folder.join(&name);
        if !copy.exists() {
            fs::copy(&source, &copy).ok()?;
        }
        panel.path = name;
    }
    let main = folder.join("figure.typ");
    let mut compiler = compiler.lock().ok()?;
    if compiler.is_none() {
        *compiler = Compiler::new(folder, &main).ok();
    }
    let code = figure.write(Language::Typst).text;
    let text = format!("#set page(width: 16cm, height: auto, margin: 8pt)\n{code}");
    let output = compiler.as_mut()?.compile(&[(main, text)]);
    let page = render_pages(output.pdf?, 1.5).ok()?.into_iter().next()?;
    Some(to_image(page))
}

fn small(id: impl Into<gpui_kit::ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).small().label(label)
}

/// The view's drawing: what is cut away, marks, and what is being drawn.
struct Drawing {
    /// Pixels of the view: the picture's corner and size.
    picture: (Point<f32>, f32, f32),
    /// What is kept, in pixels.
    kept: (Point<f32>, Point<f32>),
    /// From, to, colour, selected.
    arrows: Vec<(Point<f32>, Point<f32>, u32, bool)>,
    /// A rectangle being chosen to keep.
    cropping: Option<(Point<f32>, Point<f32>)>,
    /// Text boxes that are selected.
    selected_text: Option<(Point<f32>, f32)>,
}

fn paint(drawing: Drawing, bounds: Bounds<Pixels>, accent: Hsla, window: &mut Window) {
    let origin = bounds.origin;
    let at = |it: Point<f32>| point(origin.x + px(it.x), origin.y + px(it.y));
    let quad = |from: Point<f32>, to: Point<f32>| {
        Bounds::from_corners(
            at(point(from.x.min(to.x), from.y.min(to.y))),
            at(point(from.x.max(to.x), from.y.max(to.y))),
        )
    };
    let (corner, width, height) = drawing.picture;
    let end = point(corner.x + width, corner.y + height);
    let (keep_from, keep_to) = drawing.kept;
    // What is cut away is dimmed, around what is kept.
    let shade = gpui_kit::hsla(0.0, 0.0, 0.0, 0.55);
    for (from, to) in [
        (corner, point(end.x, keep_from.y)),
        (point(corner.x, keep_to.y), end),
        (point(corner.x, keep_from.y), point(keep_from.x, keep_to.y)),
        (point(keep_to.x, keep_from.y), point(end.x, keep_to.y)),
    ] {
        if to.x > from.x && to.y > from.y {
            window.paint_quad(gpui_kit::fill(quad(from, to), shade));
        }
    }
    let outline = |from: Point<f32>, to: Point<f32>, color: Hsla, window: &mut Window| {
        let mut path = PathBuilder::stroke(px(1.5));
        path.move_to(at(from));
        path.line_to(at(point(to.x, from.y)));
        path.line_to(at(to));
        path.line_to(at(point(from.x, to.y)));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    if let Some((from, to)) = drawing.cropping {
        outline(from, to, accent, window);
    }
    for (from, to, color, is_selected) in drawing.arrows {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy).max(0.01);
        let (ux, uy) = (dx / length, dy / length);
        let head = 12.0_f32.min(length);
        let base = point(to.x - ux * head, to.y - uy * head);
        if is_selected {
            let mut path = PathBuilder::stroke(px(7.0));
            path.move_to(at(from));
            path.line_to(at(to));
            if let Ok(path) = path.build() {
                window.paint_path(path, accent.opacity(0.5));
            }
        }
        let mut path = PathBuilder::stroke(px(3.0));
        path.move_to(at(from));
        path.line_to(at(base));
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
        let mut path = PathBuilder::fill();
        path.move_to(at(to));
        path.line_to(at(point(
            base.x - uy * head * 0.5,
            base.y + ux * head * 0.5,
        )));
        path.line_to(at(point(
            base.x + uy * head * 0.5,
            base.y - ux * head * 0.5,
        )));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    }
    if let Some((center, half)) = drawing.selected_text {
        outline(
            point(center.x - half, center.y - 11.0),
            point(center.x + half, center.y + 11.0),
            accent,
            window,
        );
    }
}

impl FigureCreator {
    fn drawing(&self) -> Drawing {
        let picture = self.picture_box();
        let crop = self
            .rows
            .get(self.selected)
            .map_or(Crop::default(), |it| it.panel.crop);
        let kept = (
            self.to_view(to_whole(crop, [0.0, 0.0])),
            self.to_view(to_whole(crop, [1.0, 1.0])),
        );
        let mut arrows: Vec<_> = self
            .marks()
            .iter()
            .enumerate()
            .filter_map(|(index, mark)| match mark {
                Mark::Arrow { from, to, .. } => Some((
                    self.to_view(to_whole(crop, *from)),
                    self.to_view(to_whole(crop, *to)),
                    color_of(mark),
                    self.mark == Some(index),
                )),
                Mark::Text { .. } => None,
            })
            .collect();
        let mut cropping = None;
        match (self.drag, self.pointer) {
            (Some(Drag::Arrow(start)), Some(end)) => {
                arrows.push((self.to_view(start), self.to_view(end), self.color, false));
            }
            (Some(Drag::Crop(start)), Some(end)) => {
                cropping = Some((self.to_view(start), self.to_view(end)));
            }
            _ => {}
        }
        let selected_text = match self.mark.and_then(|it| self.marks().get(it)) {
            Some(Mark::Text { at, text, .. }) => Some((
                self.to_view(to_whole(crop, *at)),
                (text.chars().count() as f32 * 3.8 + 8.0).min(AREA.0 * 0.45),
            )),
            _ => None,
        };
        Drawing {
            picture,
            kept,
            arrows,
            cropping,
            selected_text,
        }
    }

    fn render_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let accent = cx.theme().blue;
        let muted = cx.theme().muted_foreground;
        let is_focused = self.focus.is_focused(window);
        let (corner, width, height) = self.picture_box();
        let crop = self
            .rows
            .get(self.selected)
            .map_or(Crop::default(), |it| it.panel.crop);
        let picture = self.rows.get(self.selected).map(|row| {
            img(PathBuf::from(&row.panel.path))
                .absolute()
                .left(px(corner.x))
                .top(px(corner.y))
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Fill)
        });
        let texts: Vec<_> = self
            .marks()
            .iter()
            .filter_map(|mark| match mark {
                Mark::Text { at, text, .. } => {
                    let center = self.to_view(to_whole(crop, *at));
                    let half = AREA.0 * 0.45;
                    Some(
                        div()
                            .absolute()
                            .left(px(center.x - half))
                            .top(px(center.y - 10.0))
                            .w(px(half * 2.0))
                            .h(px(20.0))
                            .flex()
                            .justify_center()
                            .items_center()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(rgb(color_of(mark)))
                            .child(SharedString::from(text.clone())),
                    )
                }
                Mark::Arrow { .. } => None,
            })
            .collect();
        let drawing = self.drawing();
        let bounds = self.view.clone();
        let painter = canvas(
            move |found, _, _| bounds.set(found),
            move |found, (), window, _| paint(drawing, found, accent, window),
        );
        div()
            .id("figure-view")
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &RemoveSelected, _, cx| this.remove_selected(cx)))
            .on_action(cx.listener(|this, _: &Deselect, _, cx| {
                if this.mark.take().is_none() {
                    cx.propagate();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NudgeLeft, _, cx| this.nudge(-0.01, 0.0, cx)))
            .on_action(cx.listener(|this, _: &NudgeRight, _, cx| this.nudge(0.01, 0.0, cx)))
            .on_action(cx.listener(|this, _: &NudgeUp, _, cx| this.nudge(0.0, -0.01, cx)))
            .on_action(cx.listener(|this, _: &NudgeDown, _, cx| this.nudge(0.0, 0.01, cx)))
            .on_action(
                cx.listener(|this, _: &NextShape, window, cx| this.select_next(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousShape, window, cx| {
                    this.select_next(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &EditText, window, cx| {
                this.text.update(cx, |it, cx| it.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &Duplicate, window, cx| this.duplicate(window, cx)))
            .on_action(cx.listener(|this, _: &UndoChange, window, cx| this.undo(false, window, cx)))
            .on_action(cx.listener(|this, _: &RedoChange, window, cx| this.undo(true, window, cx)))
            .relative()
            .w(px(AREA.0))
            .h(px(AREA.1))
            .flex_none()
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(if is_focused {
                accent
            } else {
                cx.theme().border
            })
            .bg(gpui_kit::hsla(0.0, 0.0, 0.5, 0.15))
            .cursor_crosshair()
            .children(picture)
            .child(painter.absolute().size_full())
            .children(texts)
            .when(self.rows.is_empty(), |it| {
                it.flex().items_center().justify_center().child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(tr!("Add pictures, or drop them here.")),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(event, window, cx)
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.on_mouse_move(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.on_mouse_up(window, cx)),
            )
    }

    fn render_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (muted, accent, border) = (theme.muted_foreground, theme.blue, theme.border);
        let count = self.rows.len();
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let name = Path::new(&row.panel.path)
                    .file_name()
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                let letter = char::from(b'a' + (index % 26) as u8);
                let is_selected = index == self.selected;
                div()
                    .id(("figure-row", index))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_selected { accent } else { border })
                    .on_click(cx.listener(move |this, _, _, cx| this.select_picture(index, cx)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                img(PathBuf::from(&row.panel.path))
                                    .w(px(48.))
                                    .h(px(32.))
                                    .flex_none()
                                    .object_fit(ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(SharedString::from(format!("({letter}) {name}"))),
                            )
                            .child(
                                Button::new(("earlier", index))
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::ChevronUp)
                                    .tooltip(tr!("Move earlier"))
                                    .disabled(index == 0)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_row(index, false, cx)
                                    })),
                            )
                            .child(
                                Button::new(("later", index))
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::ChevronDown)
                                    .tooltip(tr!("Move later"))
                                    .disabled(index + 1 == count)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_row(index, true, cx)
                                    })),
                            )
                            .child(
                                Button::new(("remove-picture", index))
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Trash)
                                    .tooltip(tr!("Remove the picture"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_row(index, cx)
                                    })),
                            ),
                    )
                    .child(
                        Input::new(&row.caption)
                            .aria_label(tr!("Caption of picture {number}", number = index + 1))
                            .small(),
                    )
                    .when(self.advanced, |it| {
                        it.child(
                            Input::new(&row.label)
                                .aria_label(tr!("Label of picture {number}", number = index + 1))
                                .small(),
                        )
                    })
            })
            .collect();
        div()
            .id("figure-pictures")
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w_0()
            .h(px(AREA.1))
            .overflow_y_scroll()
            .children(rows)
    }
}

impl Render for FigureCreator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.render_view(window, cx);
        let rows = self.render_rows(cx);
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let mono = theme.mono_font_family.clone();
        let field = |name: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_1()
                .child(div().w(px(80.)).text_sm().child(name))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).aria_label(name).small()),
                )
        };
        let tools = [
            (Tool::Arrow, IconName::MoveUpRight, tr!("Arrow")),
            (Tool::Text, IconName::Type, tr!("Text")),
            (Tool::Crop, IconName::Crop, tr!("Crop")),
        ]
        .map(|(tool, icon, name)| {
            small(SharedString::from(format!("tool-{tool:?}")), name)
                .icon(icon)
                .selected(self.tool == tool)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tool = tool;
                    cx.notify();
                }))
        });
        let colors = COLORS.map(|(name, color)| {
            Button::new(SharedString::from(format!("figure-color-{color:06x}")))
                .small()
                .selected(self.color == color)
                .tooltip(ream_i18n::translation(name).unwrap_or(name))
                .child(
                    div()
                        .size(px(12.))
                        .rounded_sm()
                        .border_1()
                        .border_color(muted)
                        .bg(rgb(color)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_color(color, cx)))
        });
        let columns = (1..=4u32).map(|count| {
            small(
                SharedString::from(format!("columns-{count}")),
                count.to_string(),
            )
            .selected(self.columns == count)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.columns = count;
                this.refresh(cx);
            }))
        });
        let is_cropped = self
            .rows
            .get(self.selected)
            .is_some_and(|it| !it.panel.crop.is_none());
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                toolbar()
                    .child(
                        group(border).child(
                            small("add-pictures", tr!("Add pictures…"))
                                .icon(IconName::ImagePlus)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_pictures(window, cx)),
                                ),
                        ),
                    )
                    .child(
                        group(border)
                            .child(div().px_1().text_sm().child(tr!("Side by side")))
                            .children(columns),
                    )
                    .child(group(border).children(tools))
                    .child(group(border).children(colors))
                    .child(
                        group(border).child(
                            small("whole-picture", tr!("Whole picture"))
                                .disabled(!is_cropped)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_crop(Crop::default());
                                    this.refresh(cx);
                                })),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                        this.add_files(paths.paths(), window, cx)
                    }))
                    .child(view)
                    .child(rows),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(80.)).text_sm().child(tr!("Text")))
                    .child(
                        div().flex_1().child(
                            Input::new(&self.text)
                                .aria_label(tr!("Text on the picture"))
                                .small(),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(field(tr!("Caption"), &self.caption))
                    .child(field(tr!("Label"), &self.label)),
            )
            .when(self.advanced, |it| {
                it.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().w(px(80.)).text_sm().child(tr!("Width")))
                        .child(
                            div().w(px(70.)).child(
                                Input::new(&self.width)
                                    .aria_label(tr!("Width in % of the text"))
                                    .small(),
                            ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(tr!("% of the width of the text")),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .id("figure-preview")
                            .flex_1()
                            .h(px(200.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .p_2()
                            .bg(gpui_kit::white())
                            .rounded_md()
                            .children(self.preview.clone().map(|it| {
                                img(it)
                                    .max_w_full()
                                    .max_h(px(184.))
                                    .object_fit(ObjectFit::Contain)
                            })),
                    )
                    .when(self.advanced, |it| {
                        it.child(
                            div()
                                .id("figure-code")
                                .flex_1()
                                .h(px(200.))
                                .overflow_scroll()
                                .p_2()
                                .rounded_md()
                                .border_1()
                                .border_color(border)
                                .font_family(mono)
                                .text_xs()
                                .whitespace_nowrap()
                                .children(
                                    self.code.lines().map(|line| {
                                        div().child(SharedString::from(line.to_owned()))
                                    }),
                                ),
                        )
                    }),
            )
            .child(
                bottom(
                    "figure-help",
                    vec![
                        tr!(
                            "Drag on the picture to draw an arrow. With Text, click where it goes and type. With Crop, drag over what to keep; a click keeps the whole picture."
                        )
                        .into(),
                        tr!(
                            "Click an arrow or a text to select it, and drag to move it. Delete removes it, the arrow keys move it, {duplicate} copies it and {undo} undoes. Without a selection, Delete removes the picture.",
                            duplicate = super::diagram_creator::shortcut("D"),
                            undo = super::diagram_creator::shortcut("Z")
                        )
                        .into(),
                        tr!(
                            "Each picture gets a letter, (a), (b) and so on, in the order of the list. {insert} inserts.",
                            insert = super::diagram_creator::shortcut("enter")
                        )
                        .into(),
                    ],
                )
                .child(
                    small("advanced", tr!("More options"))
                        .icon(IconName::SlidersHorizontal)
                        .selected(self.advanced)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.advanced = !this.advanced;
                            this.refresh(cx);
                        })),
                ),
            )
            .when(is_treachery(&self.figure(cx)), |it| {
                it.child(
                    div()
                        .text_xs()
                        .italic()
                        .text_color(muted)
                        .child("Nor is this a figure. It is a picture of one. (René Magritte, 1929)"),
                )
            })
            .children(
                self.lost
                    .iter()
                    .map(|it| div().text_sm().text_color(warning).child(it.clone())),
            )
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
    }
}

impl Workspace {
    pub(super) fn ask_for_figure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status = tr!("Figures can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        self.open_figure_creator(&Figure::default(), language, None, window, cx);
    }

    /// The window of the figure creator. A figure from `file` is saved
    /// back there; a new one goes to a file of its own, included at the
    /// caret.
    pub(super) fn open_figure_creator(
        &mut self,
        figure: &Figure,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FigureCreator> {
        let creator = cx.new(|cx| FigureCreator::new(figure, language, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let figure = creator.read(cx).figure(cx);
                let saved = if figure.panels.is_empty() {
                    Err(anyhow::anyhow!(tr!("Add a picture first")))
                } else {
                    match &file {
                        None => workspace.update(cx, |it, cx| it.save_figure(&figure, window, cx)),
                        Some(file) => {
                            let is_sure = creator.read(cx).overwrites_changes;
                            workspace.update(cx, |it, cx| {
                                let mut figure = figure;
                                let paths = figure.panels.iter_mut().map(|it| &mut it.path);
                                it.bring_in(paths, PICTURE_FOLDER)?;
                                let figure = with_paths_from(&figure, file);
                                it.save_created_again(&figure, file, is_sure, window, cx)
                            })
                        }
                    }
                };
                match saved {
                    Ok(()) => true,
                    Err(error) => {
                        creator.update(cx, |it, cx| {
                            it.overwrites_changes |= error.is::<ChangedByHand>();
                            it.problem = Some(crate::problem::explain(&error).into());
                            cx.notify();
                        });
                        false
                    }
                }
            })
        };
        let shown = creator.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = save.clone();
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            let finish = save.clone();
            let creator = shown.clone();
            dialog
                .title(tr!("Figure"))
                .w(px(860.))
                .child(finishing(creator.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-figure")
                                .flex_1()
                                .primary()
                                .label(label)
                                .on_click(move |_, window, cx| {
                                    if save(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
        creator
    }

    /// Writes the figure to a file of its own and includes it at the caret.
    pub(super) fn save_figure(
        &mut self,
        figure: &Figure,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let name = name_from(&figure.label, &figure.caption, "figure");
        let mut figure = figure.clone();
        self.bring_in(
            figure.panels.iter_mut().map(|it| &mut it.path),
            PICTURE_FOLDER,
        )?;
        self.save_created(FOLDER, &name, &figure, with_paths_from, window, cx)
            .map(|_| ())
    }
}

/// The figure with the paths of its pictures relative to the folder of
/// `file`, where it is written.
pub(super) fn with_paths_from(figure: &Figure, file: &Path) -> Figure {
    let mut figure = figure.clone();
    let folder = file.parent().unwrap_or(Path::new(""));
    let folder = folder.canonicalize().unwrap_or(folder.to_path_buf());
    for panel in &mut figure.panels {
        if Path::new(&panel.path).is_absolute() {
            let source = PathBuf::from(&panel.path);
            let source = source.canonicalize().unwrap_or(source);
            panel.path = relative(&folder, &source);
        }
    }
    figure
}

/// The figure of a created file, with full paths to its pictures.
pub(super) fn with_full_paths(mut figure: Figure, file: &Path) -> Figure {
    let folder = file.parent().unwrap_or(Path::new(""));
    for panel in &mut figure.panels {
        panel.path = folder.join(&panel.path).to_string_lossy().into_owned();
    }
    figure
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_from_the_crop_to_the_whole_picture_and_back() {
        let crop = Crop {
            left: 0.1,
            top: 0.2,
            right: 0.3,
            bottom: 0.0,
        };
        let whole = to_whole(crop, [0.5, 0.5]);
        assert!((whole[0] - 0.4).abs() < 1e-6 && (whole[1] - 0.6).abs() < 1e-6);
        let back = to_cropped(crop, whole);
        assert!((back[0] - 0.5).abs() < 1e-6 && (back[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_figure_may_know_what_it_is() {
        let mut figure = Figure {
            panels: vec![Panel::new("pipe.png")],
            ..Figure::default()
        };
        assert!(!is_treachery(&figure));
        figure.panels[0].marks.push(Mark::Text {
            at: [0.5, 0.9],
            text: "Ceci n’est pas une pipe.".into(),
            color: None,
        });
        assert!(is_treachery(&figure));
    }

    #[test]
    fn an_arrow_is_hit_near_its_line_only() {
        let (a, b) = (point(0.0, 0.0), point(100.0, 0.0));
        assert!(distance_to_line(point(50.0, 5.0), a, b) < 8.0);
        assert!(distance_to_line(point(120.0, 0.0), a, b) > 8.0);
        assert!(distance_to_line(point(50.0, 20.0), a, b) > 8.0);
    }
}
