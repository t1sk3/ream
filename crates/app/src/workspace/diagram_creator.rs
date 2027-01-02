//! The diagram creator: shapes with text on a grid that snap into place,
//! arrows between them, and ready-made diagrams to start from. It shows
//! the diagram as it will look, painted the way TikZ and Fletcher draw
//! it, with a preview of the real thing below. The diagram goes into a
//! file of its own under `created/diagrams`.

use std::{
    cell::Cell,
    env,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::Result;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    ParentElement as _, PathBuilder, Pixels, Point, Render, RenderImage, ScrollEvent, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task,
    Window,
    assets::IconName,
    base::input::Escape,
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
    diagram::{Arrow, Dash, Diagram, Edge, FLETCHER, Node, Shape, Start},
};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, finishing, group, toolbar},
    table_creator::{ChangedByHand, creator_language, name_from},
};
use crate::preview::to_image;

/// The folder for created diagrams, in the folder of the main file.
pub(super) const FOLDER: &str = "created/diagrams";
/// Pixels of a grid step on the canvas, across and down, for the default
/// distances of 3 and 1.8 centimetres.
const STEP: (f32, f32) = (120.0, 72.0);
/// Room around the grid.
const MARGIN: f32 = 70.0;
/// The size of a shape on the canvas.
const BOX: (f32, f32) = (100.0, 40.0);
const PREVIEW_DELAY: Duration = Duration::from_millis(300);
/// Light enough for black text.
const FILLS: [(&str, u32); 5] = [
    (tr_mark!("Yellow"), 0xfff2b3),
    (tr_mark!("Green"), 0xd4f0d4),
    (tr_mark!("Blue"), 0xd6e6ff),
    (tr_mark!("Red"), 0xffd6d6),
    (tr_mark!("Grey"), 0xe8e8e8),
];

gpui_kit::actions!(
    diagram,
    [
        RemoveSelected,
        Deselect,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown,
        NextShape,
        PreviousShape,
        EditText,
        Duplicate,
        UndoChange,
        RedoChange,
    ]
);

/// Where the keys of the canvas work.
pub const KEY_CONTEXT: &str = "DiagramCanvas";

/// How many changes can be undone.
const MAX_UNDO: usize = 200;

/// The height of the canvas, which shows a part of the endless plane.
const CANVAS_HEIGHT: f32 = 340.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Selected {
    Node(u32),
    Edge(usize),
}

pub(super) struct DiagramCreator {
    diagram: Diagram,
    /// The canvas, which takes the keys.
    focus: FocusHandle,
    /// Earlier versions, the newest last, and those that were undone.
    past: Vec<Diagram>,
    future: Vec<Diagram>,
    /// The version that `past` ends after.
    last: Diagram,
    /// What was typed into last, so that typing is undone at once and not
    /// letter by letter; and what is typed into now.
    typed: Option<Selected>,
    now_typing: Option<Selected>,
    selected: Option<Selected>,
    /// The node that a new arrow starts at, while connecting.
    connecting: Option<u32>,
    /// The node being dragged, and where on it the pointer took it.
    dragging: Option<(u32, Point<f32>)>,
    /// How far the plane is moved in the canvas, in pixels.
    view: Point<f32>,
    /// Where the pointer took the empty plane to move it, and the view then.
    panning: Option<(Point<Pixels>, Point<f32>)>,
    /// The view goes to what is drawn once the canvas has a size.
    wants_centering: bool,
    /// Shapes that double-clicks add.
    shape: Shape,
    /// Every option, and the code beside the preview.
    advanced: bool,
    /// Where the canvas was drawn last, in the window.
    canvas: Rc<Cell<Bounds<Pixels>>>,
    /// The text of what is selected.
    text: Entity<InputState>,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    column: Entity<InputState>,
    row: Entity<InputState>,
    /// The place of the selected shape, in steps across and down.
    across: Entity<InputState>,
    down: Entity<InputState>,
    preview: Option<Arc<RenderImage>>,
    code: SharedString,
    lost: Vec<String>,
    pub(super) problem: Option<SharedString>,
    /// Saving was asked once already, and the changes by hand may go.
    overwrites_changes: bool,
    language: Language,
    compiler: Arc<Mutex<Option<Compiler>>>,
    previewing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl DiagramCreator {
    pub(super) fn new(
        diagram: &Diagram,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            |text: &str, placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder)
                        .default_value(text.to_owned())
                })
            };
        let text = input(
            "",
            tr!("Text of the shape or arrow; formulas go between $ signs"),
            window,
            cx,
        );
        let caption = input(
            &diagram.caption,
            tr!("Such as “How a request is handled”"),
            window,
            cx,
        );
        let label = input(&diagram.label, tr!("Such as fig:flow"), window, cx);
        let (across, down) = diagram.steps();
        let column = input(&across.to_string(), "3", window, cx);
        let row = input(&down.to_string(), "1.8", window, cx);
        let across = input("", "0", window, cx);
        let down = input("", "0", window, cx);
        let mut subscriptions =
            vec![
                cx.subscribe_in(&text, window, |this, input, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        let value = input.read(cx).value().to_string();
                        this.set_text(value, cx);
                    }
                }),
            ];
        for (input, is_across) in [(&across, true), (&down, false)] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                move |this, input, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        let value = input.read(cx).value().trim().replace(',', ".");
                        this.set_place(value.parse().ok(), is_across, cx);
                    }
                },
            ));
        }
        for other in [&caption, &label, &column, &row] {
            subscriptions.push(cx.subscribe_in(
                other,
                window,
                |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                },
            ));
        }
        let mut creator = Self {
            diagram: diagram.clone(),
            focus: cx.focus_handle(),
            past: Vec::new(),
            future: Vec::new(),
            last: diagram.clone(),
            typed: None,
            now_typing: None,
            selected: None,
            connecting: None,
            dragging: None,
            view: point(0.0, 0.0),
            panning: None,
            wants_centering: true,
            shape: Shape::Rounded,
            advanced: false,
            canvas: Rc::default(),
            text,
            caption,
            label,
            column,
            row,
            across,
            down,
            preview: None,
            code: SharedString::default(),
            lost: Vec::new(),
            problem: None,
            overwrites_changes: false,
            language,
            compiler: Arc::default(),
            previewing: None,
            _subscriptions: subscriptions,
        };
        creator.advanced = creator.is_advanced();
        creator.refresh(cx);
        creator
    }

    /// The canvas, and the selected shape or arrow, for tests.
    #[cfg(test)]
    pub(super) fn canvas_focus(&self) -> FocusHandle {
        self.focus.clone()
    }

    #[cfg(test)]
    pub(super) fn selected_name(&self) -> String {
        match self.selected {
            Some(Selected::Node(id)) => format!("node {id}"),
            Some(Selected::Edge(index)) => format!("edge {index}"),
            None => "nothing".into(),
        }
    }

    /// The diagram as it will be saved.
    pub(super) fn diagram(&self, cx: &App) -> Diagram {
        let mut diagram = self.diagram.clone();
        diagram.caption = self.caption.read(cx).value().trim().to_owned();
        diagram.label = self.label.read(cx).value().trim().to_owned();
        let number = |input: &Entity<InputState>| -> Option<f32> {
            input.read(cx).value().trim().replace(',', ".").parse().ok()
        };
        let (across, down) = Diagram::default().steps();
        diagram.column = number(&self.column).unwrap_or(across);
        diagram.row = number(&self.row).unwrap_or(down);
        diagram
    }

    /// Whether the diagram uses more than the simple options.
    fn is_advanced(&self) -> bool {
        let default = Diagram::default();
        self.diagram.edges.iter().any(|it| it.dash != Dash::Solid)
            || (self.diagram.column, self.diagram.row) != (default.column, default.row)
    }

    fn start_from(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        self.diagram.nodes = start.diagram().nodes;
        self.diagram.edges = start.diagram().edges;
        self.wants_centering = true;
        self.select(None, window, cx);
        self.refresh(cx);
    }

    // Places: grid steps of the model and pixels of the canvas.

    fn to_canvas(&self, x: f32, y: f32) -> Point<f32> {
        point(
            MARGIN + x * STEP.0 + self.view.x,
            MARGIN + y * STEP.1 + self.view.y,
        )
    }

    /// Moves the view so that what is drawn is in the middle. Returns false
    /// before the canvas has been laid out.
    fn center_view(&mut self) -> bool {
        let size = self.canvas.get().size;
        let (wide, high) = (f32::from(size.width), f32::from(size.height));
        if wide <= 0.0 || high <= 0.0 {
            return false;
        }
        let mut found: Option<(f32, f32, f32, f32)> = None;
        for node in &self.diagram.nodes {
            let (x, y) = (MARGIN + node.x * STEP.0, MARGIN + node.y * STEP.1);
            let (width, height) = Self::half_size(node);
            let (left, top, right, bottom) = (x - width, y - height, x + width, y + height);
            found = Some(match found {
                None => (left, top, right, bottom),
                Some((a, b, c, d)) => (a.min(left), b.min(top), c.max(right), d.max(bottom)),
            });
        }
        let (left, top, right, bottom) = found.unwrap_or((MARGIN, MARGIN, MARGIN, MARGIN));
        self.view = point(
            wide / 2.0 - (left + right) / 2.0,
            high / 2.0 - (top + bottom) / 2.0,
        );
        true
    }

    /// Shapes moved above or left of the others start the grid again, so
    /// that the places stay positive; the view moves along, and nothing
    /// seems to move.
    fn normalize(&mut self) {
        let lowest = |place: fn(&Node) -> f32| {
            let places = self.diagram.nodes.iter().map(place);
            places.fold(f32::INFINITY, f32::min)
        };
        let (x, y) = (lowest(|it| it.x), lowest(|it| it.y));
        let shift = (
            if x < 0.0 { -x } else { 0.0 },
            if y < 0.0 { -y } else { 0.0 },
        );
        if shift == (0.0, 0.0) {
            return;
        }
        for node in &mut self.diagram.nodes {
            node.x += shift.0;
            node.y += shift.1;
        }
        self.view.x -= shift.0 * STEP.0;
        self.view.y -= shift.1 * STEP.1;
    }

    /// Where in the canvas the pointer is, in grid steps.
    fn to_grid(&self, position: Point<Pixels>) -> Point<f32> {
        let origin = self.canvas.get().origin;
        let x = f32::from(position.x - origin.x) - self.view.x;
        let y = f32::from(position.y - origin.y) - self.view.y;
        point((x - MARGIN) / STEP.0, (y - MARGIN) / STEP.1)
    }

    /// Half the width and height of a shape on the canvas.
    fn half_size(node: &Node) -> (f32, f32) {
        let chars = node.text.chars().count() as f32;
        match node.shape {
            Shape::Circle => {
                let radius = (chars * 3.6 + 14.0).clamp(20.0, 40.0);
                (radius, radius)
            }
            Shape::Diamond => ((chars * 4.5 + 30.0).clamp(36.0, 70.0), 26.0),
            _ => (
                (chars * 3.8 + 16.0).clamp(BOX.0 / 3.0, BOX.0 * 0.9),
                BOX.1 / 2.0,
            ),
        }
    }

    fn node_at(&self, position: Point<Pixels>) -> Option<u32> {
        let at = self.to_grid(position);
        let at = self.to_canvas(at.x, at.y);
        self.diagram.nodes.iter().rev().find_map(|node| {
            let center = self.to_canvas(node.x, node.y);
            let (width, height) = Self::half_size(node);
            let inside = (at.x - center.x).abs() <= width && (at.y - center.y).abs() <= height;
            inside.then_some(node.id)
        })
    }

    fn edge_at(&self, position: Point<Pixels>) -> Option<usize> {
        let at = self.to_grid(position);
        let at = self.to_canvas(at.x, at.y);
        self.diagram.edges.iter().position(|edge| {
            let points = self.edge_points(edge);
            points
                .windows(2)
                .any(|it| distance_to_segment(at, it[0], it[1]) < 6.0)
        })
    }

    /// The line of an edge on the canvas, from border to border, bent as
    /// it will be.
    fn edge_points(&self, edge: &Edge) -> Vec<Point<f32>> {
        let (Some(from), Some(to)) = (self.diagram.node(edge.from), self.diagram.node(edge.to))
        else {
            return Vec::new();
        };
        let start = self.to_canvas(from.x, from.y);
        if edge.from == edge.to {
            // A loop above the shape.
            let (_, height) = Self::half_size(from);
            let top = point(start.x, start.y - height);
            return (0..=16)
                .map(|step| {
                    let angle = std::f32::consts::PI * (0.15 + 0.7 * step as f32 / 16.0);
                    point(top.x - 14.0 * angle.cos() * 1.4, top.y - 22.0 * angle.sin())
                })
                .collect();
        }
        let end = self.to_canvas(to.x, to.y);
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        let (along, left) = ((dx / length, dy / length), (dy / length, -dx / length));
        // As TikZ bends: leaving at the angle of the bend, to the left of
        // the way, with handles of 0.3925 of its length.
        let (sin, cos) = edge.bend.to_radians().sin_cos();
        let reach = 0.3925 * length;
        let first = point(
            start.x + reach * (along.0 * cos + left.0 * sin),
            start.y + reach * (along.1 * cos + left.1 * sin),
        );
        let second = point(
            end.x + reach * (-along.0 * cos + left.0 * sin),
            end.y + reach * (-along.1 * cos + left.1 * sin),
        );
        let curve: Vec<_> = (0..=32)
            .map(|step| {
                let t = step as f32 / 32.0;
                let u = 1.0 - t;
                let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                point(
                    a * start.x + b * first.x + c * second.x + d * end.x,
                    a * start.y + b * first.y + c * second.y + d * end.y,
                )
            })
            .collect();
        let inside = |point: &Point<f32>, node: &Node, center: Point<f32>| {
            let (width, height) = Self::half_size(node);
            match node.shape {
                Shape::Circle | Shape::Ellipse => {
                    let (x, y) = ((point.x - center.x) / width, (point.y - center.y) / height);
                    x * x + y * y <= 1.0
                }
                Shape::Diamond => {
                    (point.x - center.x).abs() / width + (point.y - center.y).abs() / height <= 1.0
                }
                _ => (point.x - center.x).abs() <= width && (point.y - center.y).abs() <= height,
            }
        };
        curve
            .into_iter()
            .filter(|it| !inside(it, from, start) && !inside(it, to, end))
            .collect()
    }

    // Changes.

    fn select(&mut self, selected: Option<Selected>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = selected;
        let text = match selected {
            Some(Selected::Node(id)) => self.diagram.node(id).map(|it| it.text.clone()),
            Some(Selected::Edge(index)) => self.diagram.edges.get(index).map(|it| it.text.clone()),
            None => None,
        };
        self.text.update(cx, |it, cx| {
            it.set_value(text.unwrap_or_default(), window, cx)
        });
        self.show_place(window, cx);
        cx.notify();
    }

    /// Shows the place of the selected shape in its fields.
    fn show_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = match self.selected {
            Some(Selected::Node(id)) => self.diagram.node(id).map(|it| (it.x, it.y)),
            _ => None,
        };
        let (across, down) = place.map_or((String::new(), String::new()), |(x, y)| {
            (x.to_string(), y.to_string())
        });
        self.across
            .update(cx, |it, cx| it.set_value(across, window, cx));
        self.down
            .update(cx, |it, cx| it.set_value(down, window, cx));
    }

    fn set_place(&mut self, value: Option<f32>, is_across: bool, cx: &mut Context<Self>) {
        let Some(value) = value.filter(|it| it.is_finite() && (0.0..=100.0).contains(it)) else {
            return;
        };
        let Some(node) = self.selected_node() else {
            return;
        };
        let place = if is_across { &mut node.x } else { &mut node.y };
        if *place != value {
            *place = value;
            self.refresh(cx);
        }
    }

    /// Shapes later in the list are drawn over earlier ones.
    fn move_selected_to(&mut self, front: bool, cx: &mut Context<Self>) {
        let Some(Selected::Node(id)) = self.selected else {
            return;
        };
        let Some(at) = self.diagram.nodes.iter().position(|it| it.id == id) else {
            return;
        };
        let node = self.diagram.nodes.remove(at);
        if front {
            self.diagram.nodes.push(node);
        } else {
            self.diagram.nodes.insert(0, node);
        }
        self.refresh(cx);
    }

    fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        match self.selected {
            Some(Selected::Node(id)) => {
                if let Some(node) = self.diagram.nodes.iter_mut().find(|it| it.id == id) {
                    node.text = text;
                }
            }
            Some(Selected::Edge(index)) => {
                if let Some(edge) = self.diagram.edges.get_mut(index) {
                    edge.text = text;
                }
            }
            None => return,
        }
        self.now_typing = self.selected;
        self.refresh(cx);
    }

    /// Keeps the version before a change, to undo it.
    fn remember(&mut self) {
        if self.diagram != self.last {
            let joins = self.now_typing.is_some() && self.now_typing == self.typed;
            let before = std::mem::replace(&mut self.last, self.diagram.clone());
            if !joins {
                self.past.push(before);
                if self.past.len() > MAX_UNDO {
                    self.past.remove(0);
                }
            }
            self.future.clear();
            self.typed = self.now_typing;
        }
        self.now_typing = None;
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
        to.push(std::mem::replace(&mut self.diagram, version));
        self.last = self.diagram.clone();
        self.typed = None;
        self.connecting = None;
        let selected = self.selected.filter(|it| match *it {
            Selected::Node(id) => self.diagram.node(id).is_some(),
            Selected::Edge(index) => index < self.diagram.edges.len(),
        });
        self.select(selected, window, cx);
        self.refresh(cx);
    }

    /// Moves the selected shape by half a step.
    fn nudge(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.selected_node() else {
            return;
        };
        node.x = snap(node.x + x);
        node.y = snap(node.y + y);
        self.show_place(window, cx);
        self.refresh(cx);
    }

    /// Selects the next shape, or the one before.
    fn select_next(&mut self, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.diagram.nodes.len();
        if count == 0 {
            return;
        }
        let at = match self.selected {
            Some(Selected::Node(id)) => self.diagram.nodes.iter().position(|it| it.id == id),
            _ => None,
        };
        let next = match (at, is_back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
        };
        let id = self.diagram.nodes[next].id;
        self.select(Some(Selected::Node(id)), window, cx);
    }

    /// A copy of the selected shape beside it.
    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Selected::Node(id)) = self.selected else {
            return;
        };
        let Some(mut node) = self.diagram.node(id).cloned() else {
            return;
        };
        node.id = self.diagram.free_id();
        node.x += 1.0;
        node.text = copy_name(&node.text);
        let id = node.id;
        self.diagram.nodes.push(node);
        self.select(Some(Selected::Node(id)), window, cx);
        self.show_place(window, cx);
        self.refresh(cx);
    }

    /// Escape: stops drawing an arrow, or lets go of the selection. Without
    /// either, the window closes as usual.
    fn deselect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connecting.take().is_some() {
            cx.notify();
        } else if self.selected.is_some() {
            self.select(None, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn selected_node(&mut self) -> Option<&mut Node> {
        let Some(Selected::Node(id)) = self.selected else {
            return None;
        };
        self.diagram.nodes.iter_mut().find(|it| it.id == id)
    }

    fn selected_edge(&mut self) -> Option<&mut Edge> {
        let Some(Selected::Edge(index)) = self.selected else {
            return None;
        };
        self.diagram.edges.get_mut(index)
    }

    /// A new shape at `x`, `y`, or beside the selected one.
    fn add_node(&mut self, at: Option<Point<f32>>, window: &mut Window, cx: &mut Context<Self>) {
        let at = at.unwrap_or_else(|| {
            let below = self
                .diagram
                .nodes
                .iter()
                .map(|it| it.y + 1.0)
                .fold(0.0, f32::max);
            point(0.0, below)
        });
        let id = self.diagram.free_id();
        self.diagram.nodes.push(Node {
            id,
            x: snap(at.x),
            y: snap(at.y),
            text: String::new(),
            shape: self.shape,
            fill: None,
            thick: false,
        });
        // A new shape after a selected one follows it.
        if let Some(Selected::Node(from)) = self.selected {
            self.diagram.edges.push(Edge {
                from,
                to: id,
                text: String::new(),
                arrow: Arrow::Forward,
                bend: 0.0,
                dash: Dash::Solid,
                thick: false,
            });
        }
        self.select(Some(Selected::Node(id)), window, cx);
        self.text.update(cx, |it, cx| it.focus(window, cx));
        self.refresh(cx);
    }

    fn remove_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selected {
            Some(Selected::Node(id)) => {
                self.diagram.nodes.retain(|it| it.id != id);
                self.diagram.edges.retain(|it| it.from != id && it.to != id);
            }
            Some(Selected::Edge(index)) if index < self.diagram.edges.len() => {
                self.diagram.edges.remove(index);
            }
            _ => return,
        }
        self.select(None, window, cx);
        self.refresh(cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let node = self.node_at(event.position);
        if let (Some(from), Some(to)) = (self.connecting, node) {
            self.connecting = None;
            self.diagram.edges.push(Edge {
                from,
                to,
                text: String::new(),
                arrow: Arrow::Forward,
                bend: 0.0,
                dash: Dash::Solid,
                thick: false,
            });
            let index = self.diagram.edges.len() - 1;
            self.select(Some(Selected::Edge(index)), window, cx);
            return self.refresh(cx);
        }
        self.connecting = None;
        if let Some(id) = node {
            let grid = self.to_grid(event.position);
            let node = self.diagram.node(id).expect("found above");
            self.dragging = Some((id, point(grid.x - node.x, grid.y - node.y)));
            self.select(Some(Selected::Node(id)), window, cx);
        } else if let Some(index) = self.edge_at(event.position) {
            self.select(Some(Selected::Edge(index)), window, cx);
        } else if event.click_count >= 2 {
            let at = self.to_grid(event.position);
            self.select(None, window, cx);
            self.add_node(Some(at), window, cx);
        } else {
            // The empty plane moves along with the pointer.
            self.panning = Some((event.position, self.view));
            self.select(None, window, cx);
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some((from, view)) = self.panning {
            if event.pressed_button != Some(MouseButton::Left) {
                self.panning = None;
                return;
            }
            self.view = point(
                view.x + f32::from(event.position.x - from.x),
                view.y + f32::from(event.position.y - from.y),
            );
            return cx.notify();
        }
        let Some((id, grip)) = self.dragging else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = None;
            return self.refresh(cx);
        }
        let at = self.to_grid(event.position);
        let (x, y) = (snap(at.x - grip.x), snap(at.y - grip.y));
        if let Some(node) = self.diagram.nodes.iter_mut().find(|it| it.id == id)
            && (node.x, node.y) != (x, y)
        {
            node.x = x;
            node.y = y;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panning = None;
        if self.dragging.take().is_some() {
            self.show_place(window, cx);
            self.refresh(cx);
        }
    }

    /// Follows the diagram with the preview and the code, once changes pause.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.normalize();
        self.remember();
        let diagram = self.diagram(cx);
        let written = diagram.write(self.language);
        self.code = written.text.into();
        self.lost = written.lost;
        let typst = diagram.write(Language::Typst).text;
        let compiler = self.compiler.clone();
        self.previewing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let image = cx
                .background_spawn(async move { preview(&compiler, &typst) })
                .await;
            this.update(cx, |this, cx| {
                match image {
                    Some(image) => this.preview = Some(image),
                    None => this.preview = None,
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

/// The diagram as Typst draws it. The first one may wait for Fletcher to
/// be downloaded.
fn preview(compiler: &Mutex<Option<Compiler>>, code: &str) -> Option<Arc<RenderImage>> {
    let mut compiler = compiler.lock().ok()?;
    let main = env::temp_dir().join("ream-diagram-preview.typ");
    if compiler.is_none() {
        *compiler = Compiler::new(&env::temp_dir(), &main).ok();
    }
    let page = format!(
        "#import \"@preview/fletcher:{FLETCHER}\"\n#set page(width: auto, height: auto, margin: 8pt)\n"
    );
    let output = compiler
        .as_mut()?
        .compile(&[(main, format!("{page}{code}"))]);
    let page = render_pages(output.pdf?, 2.0).ok()?.into_iter().next()?;
    Some(to_image(page))
}

/// The text of a copy is the same, except for one famous sheep.
fn copy_name(text: &str) -> String {
    match text.trim() {
        "Dolly" => "Dolly II".into(),
        _ => text.into(),
    }
}

/// To half grid steps.
fn snap(value: f32) -> f32 {
    (value * 2.0).round() / 2.0
}

fn distance_to_segment(at: Point<f32>, a: Point<f32>, b: Point<f32>) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((at.x - a.x) * dx + (at.y - a.y) * dy) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (a.x + t * dx - at.x, a.y + t * dy - at.y);
    (x * x + y * y).sqrt()
}

/// The outline of a shape, as points around it.
fn outline(shape: Shape, center: Point<f32>, (width, height): (f32, f32)) -> Vec<Point<f32>> {
    match shape {
        Shape::Circle | Shape::Ellipse => (0..=36)
            .map(|step| {
                let angle = step as f32 / 36.0 * std::f32::consts::TAU;
                point(
                    center.x + width * angle.cos(),
                    center.y + height * angle.sin(),
                )
            })
            .collect(),
        Shape::Diamond => vec![
            point(center.x, center.y - height),
            point(center.x + width, center.y),
            point(center.x, center.y + height),
            point(center.x - width, center.y),
            point(center.x, center.y - height),
        ],
        Shape::Rounded => {
            // Corners cut a little, which reads as rounded at this size.
            let cut = 5.0;
            let (left, right) = (center.x - width, center.x + width);
            let (top, bottom) = (center.y - height, center.y + height);
            vec![
                point(left + cut, top),
                point(right - cut, top),
                point(right, top + cut),
                point(right, bottom - cut),
                point(right - cut, bottom),
                point(left + cut, bottom),
                point(left, bottom - cut),
                point(left, top + cut),
                point(left + cut, top),
            ]
        }
        Shape::Rectangle | Shape::Text => {
            let (left, right) = (center.x - width, center.x + width);
            let (top, bottom) = (center.y - height, center.y + height);
            vec![
                point(left, top),
                point(right, top),
                point(right, bottom),
                point(left, bottom),
                point(left, top),
            ]
        }
    }
}

fn pixels(origin: Point<Pixels>, at: Point<f32>) -> Point<Pixels> {
    point(origin.x + px(at.x), origin.y + px(at.y))
}

/// What the canvas paints: outlines, fills, lines and arrowheads.
struct Drawing {
    fills: Vec<(Vec<Point<f32>>, u32)>,
    /// With whether they are selected, and thick.
    lines: Vec<(Vec<Point<f32>>, bool, bool)>,
    heads: Vec<Vec<Point<f32>>>,
}

impl DiagramCreator {
    fn drawing(&self) -> Drawing {
        let mut drawing = Drawing {
            fills: Vec::new(),
            lines: Vec::new(),
            heads: Vec::new(),
        };
        for node in &self.diagram.nodes {
            let center = self.to_canvas(node.x, node.y);
            let outline = outline(node.shape, center, Self::half_size(node));
            let color = node
                .fill
                .as_deref()
                .and_then(|it| u32::from_str_radix(it.trim_start_matches('#'), 16).ok());
            if let Some(color) = color {
                drawing.fills.push((outline.clone(), color));
            }
            let is_selected =
                self.selected == Some(Selected::Node(node.id)) || self.connecting == Some(node.id);
            if node.shape != Shape::Text || is_selected {
                drawing.lines.push((outline, is_selected, node.thick));
            }
        }
        for (index, edge) in self.diagram.edges.iter().enumerate() {
            let points = self.edge_points(edge);
            if points.len() < 2 {
                continue;
            }
            let is_selected = self.selected == Some(Selected::Edge(index));
            let head = |tip: Point<f32>, before: Point<f32>| {
                let (dx, dy) = (tip.x - before.x, tip.y - before.y);
                let length = (dx * dx + dy * dy).sqrt().max(0.01);
                let (ux, uy) = (dx / length, dy / length);
                vec![
                    point(tip.x - 9.0 * ux + 4.5 * uy, tip.y - 9.0 * uy - 4.5 * ux),
                    tip,
                    point(tip.x - 9.0 * ux - 4.5 * uy, tip.y - 9.0 * uy + 4.5 * ux),
                ]
            };
            let last = points.len() - 1;
            if matches!(edge.arrow, Arrow::Forward | Arrow::Both) {
                drawing.heads.push(head(points[last], points[last - 1]));
            }
            if matches!(edge.arrow, Arrow::Back | Arrow::Both) {
                drawing.heads.push(head(points[0], points[1]));
            }
            // Dashes as pieces of the line.
            let pieces: Vec<Vec<Point<f32>>> = match edge.dash {
                Dash::Solid => vec![points],
                Dash::Dashed | Dash::Dotted => {
                    let keep = if edge.dash == Dash::Dashed { 2 } else { 1 };
                    points
                        .chunks(keep + 1)
                        .map(|it| it[..it.len().min(keep + 1)].to_vec())
                        .step_by(2)
                        .collect()
                }
            };
            for piece in pieces {
                drawing.lines.push((piece, is_selected, edge.thick));
            }
        }
        drawing
    }
}

fn paint(
    drawing: Drawing,
    bounds: Bounds<Pixels>,
    view: Point<f32>,
    accent: gpui_kit::Hsla,
    window: &mut Window,
) {
    let origin = bounds.origin;
    // A dot where the grid has a whole step, so that the plane reads as one.
    let (wide, high) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let dot = rgb(0xcfcfcf);
    let mut x = (MARGIN + view.x).rem_euclid(STEP.0);
    while x < wide {
        let mut y = (MARGIN + view.y).rem_euclid(STEP.1);
        while y < high {
            let at = pixels(origin, point(x - 1.0, y - 1.0));
            window.paint_quad(gpui_kit::fill(
                Bounds::new(at, gpui_kit::size(px(2.0), px(2.0))),
                dot,
            ));
            y += STEP.1;
        }
        x += STEP.0;
    }
    for (points, color) in drawing.fills {
        let mut path = PathBuilder::fill();
        path.move_to(pixels(origin, points[0]));
        for at in &points[1..] {
            path.line_to(pixels(origin, *at));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    }
    for (points, is_selected, is_thick) in drawing.lines {
        let width = if is_selected || is_thick { 2.0 } else { 1.0 };
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(pixels(origin, points[0]));
        for at in &points[1..] {
            path.line_to(pixels(origin, *at));
        }
        if let Ok(path) = path.build() {
            if is_selected {
                window.paint_path(path, accent);
            } else {
                window.paint_path(path, gpui_kit::black());
            }
        }
    }
    for points in drawing.heads {
        let mut path = PathBuilder::fill();
        path.move_to(pixels(origin, points[0]));
        path.line_to(pixels(origin, points[1]));
        path.line_to(pixels(origin, points[2]));
        path.line_to(pixels(origin, points[0]));
        if let Ok(path) = path.build() {
            window.paint_path(path, gpui_kit::black());
        }
    }
}

impl Render for DiagramCreator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.wants_centering {
            if self.center_view() {
                self.wants_centering = false;
            } else {
                // The canvas gets its size in this frame.
                window.request_animation_frame();
            }
        }
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let accent = theme.blue;

        let has_node = matches!(self.selected, Some(Selected::Node(_)));
        let has_edge = matches!(self.selected, Some(Selected::Edge(_)));
        let is_focused = self.focus.is_focused(window);
        let surface = self.render_surface(cx);
        let shape_buttons = self.render_shape_buttons(cx);
        let starts = self.render_starts(cx);
        let selection = self.render_selection(cx);
        let more = self.render_more(cx);
        let field = |name: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(80.)).text_sm().child(name))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).aria_label(name).small()),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            // The large buttons by themselves, the small ones in groups.
            .child(div().flex().flex_wrap().gap_1().children(shape_buttons))
            .child(self.render_edit_buttons(cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(tr!("Start from:")))
                    .children(starts),
            )
            .child(
                div()
                    .id("diagram-frame")
                    .overflow_hidden()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_focused { accent } else { border })
                    .child(surface),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            // Back to the canvas, rather than closing the window.
                            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.focus, cx);
                            }))
                            .child(
                                Input::new(&self.text)
                                    .aria_label(tr!("Text of the shape or arrow"))
                                    .small()
                                    .disabled(!has_node && !has_edge),
                            ),
                    ),
            )
            .child(selection)
            .when(self.advanced && (has_node || has_edge), |it| it.child(more))
            .child(field(tr!("Caption"), &self.caption))
            .child(field(tr!("Label"), &self.label))
            .when(self.advanced, |it| {
                it.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(80.)).text_sm().child(tr!("Distances")))
                        .child(
                            div().w(px(80.)).child(
                                Input::new(&self.column)
                                    .aria_label(tr!("Distance across, in cm"))
                                    .small(),
                            ),
                        )
                        .child(div().text_xs().text_color(muted).child(tr!("cm across,")))
                        .child(
                            div().w(px(80.)).child(
                                Input::new(&self.row)
                                    .aria_label(tr!("Distance down, in cm"))
                                    .small(),
                            ),
                        )
                        .child(div().text_xs().text_color(muted).child(tr!("cm down"))),
                )
            })
            .child(self.render_output(cx))
            .child(
                bottom(
                    "diagram-help",
                    vec![
                        tr!(
                            "Double-click to add a shape, drag to move it, and click a shape or an arrow to change it. Drag the empty canvas, or scroll, to move around."
                        )
                        .into(),
                        tr!(
                            "On the canvas: Delete removes, the arrow keys move, Tab goes to the next shape, Enter edits the text and Escape comes back, {duplicate} duplicates, {undo} undoes. {insert} inserts.",
                            duplicate = shortcut("d"),
                            undo = shortcut("z"),
                            insert = shortcut("enter")
                        )
                        .into(),
                    ],
                )
                .child(
                    icon_button("advanced", IconName::SlidersHorizontal, tr!("More options"), cx, |this, _, cx| {
                        this.advanced = !this.advanced;
                        cx.notify();
                    })
                    .selected(self.advanced),
                ),
            )
            .children(self.lost.iter().map(|it| div().text_sm().text_color(warning).child(it.clone())))
            .children(self.problem.clone().map(|it| div().text_sm().text_color(danger).child(it)))
    }
}

/// Ctrl with a key, or Cmd on macOS, as people write it.
pub(super) fn shortcut(key: &str) -> String {
    let key = if key == "enter" {
        "Enter".to_owned()
    } else {
        key.to_uppercase()
    };
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// The outline of a shape, small, for its button.
fn shape_icon(shape: Shape, color: Hsla) -> AnyElement {
    if shape == Shape::Text {
        return div().h(px(18.)).text_sm().child("Aa").into_any_element();
    }
    let half = match shape {
        Shape::Circle => (8.0, 8.0),
        _ => (13.0, 8.0),
    };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = point(
                f32::from(bounds.size.width) / 2.0,
                f32::from(bounds.size.height) / 2.0,
            );
            let points = outline(shape, center, half);
            let mut path = PathBuilder::stroke(px(1.2));
            path.move_to(pixels(bounds.origin, points[0]));
            for at in &points[1..] {
                path.line_to(pixels(bounds.origin, *at));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(30.))
    .h(px(18.))
    .into_any_element()
}

fn icon_button(
    id: &'static str,
    icon: IconName,
    label: impl Into<SharedString>,
    cx: &mut Context<DiagramCreator>,
    action: impl Fn(&mut DiagramCreator, &mut Window, &mut Context<DiagramCreator>) + 'static,
) -> Button {
    small_button(id, label, cx, action).icon(icon)
}

fn small_button(
    id: &'static str,
    label: impl Into<SharedString>,
    cx: &mut Context<DiagramCreator>,
    action: impl Fn(&mut DiagramCreator, &mut Window, &mut Context<DiagramCreator>) + 'static,
) -> Button {
    Button::new(id)
        .small()
        .outline()
        .label(label)
        .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
}

impl Workspace {
    pub(super) fn ask_for_diagram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status = tr!("Diagrams can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        self.open_diagram_creator(&Start::Flowchart.diagram(), language, None, window, cx);
    }

    /// The window of the diagram creator. A diagram from `file` is saved
    /// back there; a new one goes to a file of its own, included at the caret.
    pub(super) fn open_diagram_creator(
        &mut self,
        diagram: &Diagram,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DiagramCreator> {
        let creator = cx.new(|cx| DiagramCreator::new(diagram, language, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let diagram = creator.read(cx).diagram(cx);
                let saved = match &file {
                    None => workspace.update(cx, |it, cx| it.save_diagram(&diagram, window, cx)),
                    Some(file) => {
                        let is_sure = creator.read(cx).overwrites_changes;
                        workspace.update(cx, |it, cx| {
                            it.save_created_again(&diagram, file, is_sure, window, cx)
                        })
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
        let opened = creator.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = save.clone();
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            let finish = save.clone();
            dialog
                .title(tr!("Diagram"))
                .w(px(860.))
                .child(finishing(creator.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-diagram")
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
        opened
    }

    /// Writes the diagram to a file of its own and includes it at the caret.
    pub(super) fn save_diagram(
        &mut self,
        diagram: &Diagram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let name = name_from(&diagram.label, &diagram.caption, "diagram");
        self.save_created(FOLDER, &name, diagram, |it, _| it.clone(), window, cx)
            .map(|_| ())
    }
}

/// The parts of the window.
impl DiagramCreator {
    /// The canvas with the shapes, which takes the keys and the mouse.
    fn render_surface(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let accent = cx.theme().blue;
        let drawing = self.drawing();
        let bounds = self.canvas.clone();
        let view = self.view;
        let painter = canvas(
            move |found, _, _| bounds.set(found),
            move |found, (), window, _| paint(drawing, found, view, accent, window),
        );
        let texts = self.diagram.nodes.iter().map(|node| {
            let center = self.to_canvas(node.x, node.y);
            let (width, height) = Self::half_size(node);
            div()
                .absolute()
                .left(px(center.x - width))
                .top(px(center.y - height))
                .w(px(width * 2.0))
                .h(px(height * 2.0))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(gpui_kit::black())
                .child(SharedString::from(node.text.clone()))
        });
        let labels = self
            .diagram
            .edges
            .iter()
            .filter(|it| !it.text.is_empty())
            .filter_map(|edge| {
                let points = self.edge_points(edge);
                let middle = *points.get(points.len() / 2)?;
                let before = *points.get(points.len() / 2 - 1)?;
                // Beside the line, on its left, as TikZ and Fletcher put it.
                let (dx, dy) = (middle.x - before.x, middle.y - before.y);
                let length = (dx * dx + dy * dy).sqrt().max(0.01);
                let (x, y) = (middle.x + 14.0 * dy / length, middle.y - 14.0 * dx / length);
                Some(
                    div()
                        .absolute()
                        .left(px(x - 50.0))
                        .top(px(y - 8.0))
                        .w(px(100.0))
                        .h(px(16.0))
                        .flex()
                        .justify_center()
                        .items_center()
                        .text_xs()
                        .text_color(gpui_kit::black())
                        .child(SharedString::from(edge.text.clone())),
                )
            });
        div()
            .id("diagram-canvas")
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_action(
                cx.listener(|this, _: &RemoveSelected, window, cx| {
                    this.remove_selected(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Deselect, window, cx| this.deselect(window, cx)))
            .on_action(
                cx.listener(|this, _: &NudgeLeft, window, cx| this.nudge(-0.5, 0.0, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeRight, window, cx| this.nudge(0.5, 0.0, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeUp, window, cx| this.nudge(0.0, -0.5, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeDown, window, cx| this.nudge(0.0, 0.5, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NextShape, window, cx| this.select_next(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousShape, window, cx| {
                    this.select_next(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &EditText, window, cx| {
                if this.selected.is_some() {
                    this.text.update(cx, |it, cx| it.focus(window, cx));
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &Duplicate, window, cx| this.duplicate(window, cx)))
            .on_action(cx.listener(|this, _: &UndoChange, window, cx| this.undo(false, window, cx)))
            .on_action(cx.listener(|this, _: &RedoChange, window, cx| this.undo(true, window, cx)))
            .relative()
            .w_full()
            .h(px(CANVAS_HEIGHT))
            .overflow_hidden()
            .bg(gpui_kit::white())
            .child(painter.absolute().size_full())
            .children(texts.collect::<Vec<_>>())
            .children(labels.collect::<Vec<_>>())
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
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(20.));
                this.view.x += f32::from(delta.x);
                this.view.y += f32::from(delta.y);
                cx.notify();
            }))
    }

    /// A large button for each kind of shape, with its picture.
    fn render_shape_buttons(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let foreground = cx.theme().foreground;
        let shapes = [
            (Shape::Rectangle, tr!("Box")),
            (Shape::Rounded, tr!("Rounded")),
            (Shape::Circle, tr!("Circle")),
            (Shape::Ellipse, tr!("Ellipse")),
            (Shape::Diamond, tr!("Diamond")),
            (Shape::Text, tr!("Text only")),
        ];
        let selected_shape = match self.selected {
            Some(Selected::Node(id)) => self.diagram.node(id).map(|it| it.shape),
            _ => None,
        }
        .unwrap_or(self.shape);
        let shape_buttons: Vec<_> = shapes
            .into_iter()
            .map(|(shape, name)| {
                Button::new(SharedString::from(format!("shape-{name}")))
                    .outline()
                    .w(px(72.))
                    .h(px(46.))
                    .tooltip(name)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_0p5()
                            .child(shape_icon(shape, foreground))
                            .child(div().text_xs().child(name)),
                    )
                    .selected(selected_shape == shape)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shape = shape;
                        if let Some(node) = this.selected_node() {
                            node.shape = shape;
                        }
                        this.refresh(cx);
                    }))
            })
            .collect();
        shape_buttons
    }

    /// Ready-made diagrams to start from.
    fn render_starts(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let starts: Vec<_> = Start::ALL
            .into_iter()
            .map(|start| {
                Button::new(SharedString::from(format!("start-{}", start.name())))
                    .small()
                    .ghost()
                    .label(start.name())
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.start_from(start, window, cx)),
                    )
            })
            .collect();

        starts
    }

    /// What can be done with the selected shape or arrow.
    fn render_selection(&self, cx: &mut Context<Self>) -> Div {
        let border = cx.theme().border;
        let has_node = matches!(self.selected, Some(Selected::Node(_)));
        let edge = match self.selected {
            Some(Selected::Edge(index)) => self.diagram.edges.get(index).cloned(),
            _ => None,
        };
        let swatches: Vec<_> = FILLS
            .iter()
            .map(|&(name, color)| {
                Button::new(("diagram-fill", color as usize))
                    .small()
                    .outline()
                    .disabled(!has_node)
                    .tooltip(ream_i18n::translation(name).unwrap_or(name))
                    .child(div().size(px(12.)).rounded_sm().bg(rgb(color)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(node) = this.selected_node() {
                            node.fill = Some(format!("#{color:06x}"));
                        }
                        this.refresh(cx);
                    }))
            })
            .collect();
        let mut selection = toolbar();
        if has_node {
            let colours = group(border).children(swatches).child(icon_button(
                "no-fill",
                IconName::Eraser,
                tr!("No colour"),
                cx,
                |this, _, cx| {
                    if let Some(node) = this.selected_node() {
                        node.fill = None;
                    }
                    this.refresh(cx);
                },
            ));
            selection = selection.child(colours).child(
                icon_button(
                    "connect",
                    IconName::MoveRight,
                    tr!("Arrow to…"),
                    cx,
                    |this, _, cx| {
                        if let Some(Selected::Node(id)) = this.selected {
                            this.connecting = Some(id);
                        }
                        cx.notify();
                    },
                )
                .selected(self.connecting.is_some())
                .tooltip(tr!("Then click the shape that the arrow goes to")),
            );
        }
        if let Some(edge) = &edge {
            let arrow = match edge.arrow {
                Arrow::Forward => tr!("Arrow at the end"),
                Arrow::Back => tr!("Arrow at the start"),
                Arrow::Both => tr!("Arrows at both ends"),
                Arrow::None => tr!("No arrowheads"),
            };
            let mut heads = group(border).child(icon_button(
                "arrow",
                IconName::ArrowRight,
                arrow,
                cx,
                |this, _, cx| {
                    if let Some(edge) = this.selected_edge() {
                        edge.arrow = match edge.arrow {
                            Arrow::Forward => Arrow::Both,
                            Arrow::Both => Arrow::Back,
                            Arrow::Back => Arrow::None,
                            Arrow::None => Arrow::Forward,
                        };
                    }
                    this.refresh(cx);
                },
            ));
            if self.advanced {
                let dash = match edge.dash {
                    Dash::Solid => tr!("Solid"),
                    Dash::Dashed => tr!("Dashed"),
                    Dash::Dotted => tr!("Dotted"),
                };
                heads = heads.child(icon_button(
                    "dash",
                    IconName::Ellipsis,
                    dash,
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            edge.dash = match edge.dash {
                                Dash::Solid => Dash::Dashed,
                                Dash::Dashed => Dash::Dotted,
                                Dash::Dotted => Dash::Solid,
                            };
                        }
                        this.refresh(cx);
                    },
                ));
            }
            let bends = group(border)
                .child(icon_button(
                    "bend-left",
                    IconName::Spline,
                    tr!("Bend left"),
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            edge.bend = (edge.bend + 15.0).min(90.0);
                        }
                        this.refresh(cx);
                    },
                ))
                .child(icon_button(
                    "bend-right",
                    IconName::Spline,
                    tr!("Bend right"),
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            edge.bend = (edge.bend - 15.0).max(-90.0);
                        }
                        this.refresh(cx);
                    },
                ))
                .child(icon_button(
                    "reverse",
                    IconName::ArrowLeftRight,
                    tr!("Turn around"),
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            std::mem::swap(&mut edge.from, &mut edge.to);
                        }
                        this.refresh(cx);
                    },
                ));
            selection = selection.child(heads).child(bends);
        }
        selection
    }

    /// The advanced options of the selected shape or arrow.
    fn render_more(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let has_node = matches!(self.selected, Some(Selected::Node(_)));
        let has_edge = matches!(self.selected, Some(Selected::Edge(_)));
        // More of the selected shape or arrow.
        let mut more = toolbar();
        let is_thick = match self.selected {
            Some(Selected::Node(id)) => self.diagram.node(id).is_some_and(|it| it.thick),
            Some(Selected::Edge(index)) => self.diagram.edges.get(index).is_some_and(|it| it.thick),
            None => false,
        };
        if self.advanced && (has_node || has_edge) {
            more = more.child(
                group(border).child(
                    icon_button("thick", IconName::Bold, tr!("Thick"), cx, |this, _, cx| {
                        if let Some(node) = this.selected_node() {
                            node.thick = !node.thick;
                        } else if let Some(edge) = this.selected_edge() {
                            edge.thick = !edge.thick;
                        }
                        this.refresh(cx);
                    })
                    .selected(is_thick),
                ),
            );
        }
        if self.advanced && has_node {
            let place = |name: &'static str, input: &Entity<InputState>| {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(name))
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(input).aria_label(name).small()),
                    )
            };
            more = more
                .child(
                    group(border)
                        .child(icon_button(
                            "front",
                            IconName::BringToFront,
                            tr!("To front"),
                            cx,
                            |this, _, cx| this.move_selected_to(true, cx),
                        ))
                        .child(icon_button(
                            "back",
                            IconName::SendToBack,
                            tr!("To back"),
                            cx,
                            |this, _, cx| this.move_selected_to(false, cx),
                        )),
                )
                .child(
                    group(border)
                        .child(place(tr!("Across"), &self.across))
                        .child(place(tr!("Down"), &self.down)),
                );
        }
        more
    }

    /// Adding, removing, undoing and tidying up.
    fn render_edit_buttons(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let border = theme.border;
        let has_node = matches!(self.selected, Some(Selected::Node(_)));
        let has_edge = matches!(self.selected, Some(Selected::Edge(_)));
        toolbar()
            .child(
                group(border)
                    .child(icon_button(
                        "add",
                        IconName::SquarePlus,
                        tr!("Add shape"),
                        cx,
                        |this, window, cx| this.add_node(None, window, cx),
                    ))
                    .child(
                        icon_button(
                            "duplicate",
                            IconName::Copy,
                            tr!("Duplicate"),
                            cx,
                            |this, window, cx| this.duplicate(window, cx),
                        )
                        .disabled(!has_node),
                    )
                    .child(
                        icon_button(
                            "remove",
                            IconName::Trash,
                            tr!("Remove"),
                            cx,
                            |this, window, cx| this.remove_selected(window, cx),
                        )
                        .disabled(!has_node && !has_edge),
                    ),
            )
            .child(
                group(border)
                    .child(
                        icon_button(
                            "undo",
                            IconName::Undo2,
                            tr!("Undo"),
                            cx,
                            |this, window, cx| this.undo(false, window, cx),
                        )
                        .disabled(self.past.is_empty()),
                    )
                    .child(
                        icon_button(
                            "redo",
                            IconName::Redo2,
                            tr!("Redo"),
                            cx,
                            |this, window, cx| this.undo(true, window, cx),
                        )
                        .disabled(self.future.is_empty()),
                    ),
            )
            .child(
                group(border)
                    .child(
                        icon_button(
                            "arrange",
                            IconName::WandSparkles,
                            tr!("Tidy up"),
                            cx,
                            |this, window, cx| {
                                this.diagram.arrange();
                                this.wants_centering = true;
                                this.show_place(window, cx);
                                this.refresh(cx);
                            },
                        )
                        .tooltip(tr!("Puts each shape below the ones that lead to it")),
                    )
                    .child(icon_button(
                        "show-all",
                        IconName::Scan,
                        tr!("Show all"),
                        cx,
                        |this, _, cx| {
                            this.wants_centering = true;
                            cx.notify();
                        },
                    )),
            )
    }

    /// The compiled diagram, and its code with more options.
    fn render_output(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, mono) = (theme.border, theme.mono_font_family.clone());
        div()
            .flex()
            .gap_2()
            .child(
                div()
                    .id("diagram-preview")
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
                        .id("diagram-code")
                        .flex_1()
                        .max_h(px(220.))
                        .overflow_scroll()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .font_family(mono)
                        .text_xs()
                        .whitespace_nowrap()
                        .children(
                            self.code
                                .lines()
                                .map(|line| div().child(SharedString::from(line.to_owned()))),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_keep_their_text() {
        assert_eq!(copy_name("Start"), "Start");
        assert_eq!(copy_name("Dolly"), "Dolly II");
    }

    #[test]
    fn places_snap_to_half_steps() {
        assert_eq!(snap(0.2), 0.0);
        assert_eq!(snap(0.3), 0.5);
        assert_eq!(snap(1.74), 1.5);
        assert_eq!(snap(-0.2), 0.0);
    }

    #[test]
    fn lines_are_near_or_not() {
        let (a, b) = (point(0.0, 0.0), point(10.0, 0.0));
        assert_eq!(distance_to_segment(point(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(point(14.0, 3.0), a, b), 5.0);
    }
}
