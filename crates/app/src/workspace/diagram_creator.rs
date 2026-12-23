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
    App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement as _, PathBuilder,
    Pixels, Point, Render, RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Task, Window, canvas,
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Selected {
    Node(u32),
    Edge(usize),
}

pub(super) struct DiagramCreator {
    diagram: Diagram,
    selected: Option<Selected>,
    /// The node that a new arrow starts at, while connecting.
    connecting: Option<u32>,
    /// The node being dragged, and where on it the pointer took it.
    dragging: Option<(u32, Point<f32>)>,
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
            selected: None,
            connecting: None,
            dragging: None,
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
        self.select(None, window, cx);
        self.refresh(cx);
    }

    // Places: grid steps of the model and pixels of the canvas.

    fn to_canvas(&self, x: f32, y: f32) -> Point<f32> {
        point(MARGIN + x * STEP.0, MARGIN + y * STEP.1)
    }

    /// Where in the canvas the pointer is, in grid steps.
    fn to_grid(&self, position: Point<Pixels>) -> Point<f32> {
        let origin = self.canvas.get().origin;
        let x = f32::from(position.x - origin.x);
        let y = f32::from(position.y - origin.y);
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
        self.refresh(cx);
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
            self.select(None, window, cx);
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((id, grip)) = self.dragging else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = None;
            return self.refresh(cx);
        }
        let at = self.to_grid(event.position);
        let (x, y) = (snap(at.x - grip.x).max(0.0), snap(at.y - grip.y).max(0.0));
        if let Some(node) = self.diagram.nodes.iter_mut().find(|it| it.id == id)
            && (node.x, node.y) != (x, y)
        {
            node.x = x;
            node.y = y;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            self.show_place(window, cx);
            self.refresh(cx);
        }
    }

    /// Follows the diagram with the preview and the code, once changes pause.
    fn refresh(&mut self, cx: &mut Context<Self>) {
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

fn paint(drawing: Drawing, bounds: Bounds<Pixels>, accent: gpui_kit::Hsla, window: &mut Window) {
    let origin = bounds.origin;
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let accent = theme.blue;
        let mono = theme.mono_font_family.clone();

        // The canvas grows with the diagram.
        let (wide, high) = self
            .diagram
            .nodes
            .iter()
            .fold((4.0f32, 3.0f32), |(x, y), it| {
                (x.max(it.x + 1.0), y.max(it.y + 1.0))
            });
        let size = (MARGIN * 2.0 + wide * STEP.0, MARGIN * 2.0 + high * STEP.1);
        let drawing = self.drawing();
        let bounds = self.canvas.clone();
        let painter = canvas(
            move |found, _, _| bounds.set(found),
            move |found, (), window, _| paint(drawing, found, accent, window),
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
        let surface = div()
            .id("diagram-canvas")
            .relative()
            .min_w_full()
            .w(px(size.0))
            .h(px(size.1))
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
            );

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
                    .small()
                    .outline()
                    .label(name)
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

        let has_node = matches!(self.selected, Some(Selected::Node(_)));
        let has_edge = matches!(self.selected, Some(Selected::Edge(_)));
        let edge = match self.selected {
            Some(Selected::Edge(index)) => self.diagram.edges.get(index).cloned(),
            _ => None,
        };
        let swatches: Vec<_> = FILLS
            .iter()
            .map(|&(name, color)| {
                Button::new(("diagram-fill", color as usize))
                    .xsmall()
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
        let mut selection = div().flex().flex_wrap().items_center().gap_1();
        if has_node {
            selection = selection
                .children(swatches)
                .child(small_button(
                    "no-fill",
                    tr!("No colour"),
                    cx,
                    |this, _, cx| {
                        if let Some(node) = this.selected_node() {
                            node.fill = None;
                        }
                        this.refresh(cx);
                    },
                ))
                .child(
                    small_button("connect", tr!("Arrow to…"), cx, |this, _, cx| {
                        if let Some(Selected::Node(id)) = this.selected {
                            this.connecting = Some(id);
                        }
                        cx.notify();
                    })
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
            selection = selection.child(small_button("arrow", arrow, cx, |this, _, cx| {
                if let Some(edge) = this.selected_edge() {
                    edge.arrow = match edge.arrow {
                        Arrow::Forward => Arrow::Both,
                        Arrow::Both => Arrow::Back,
                        Arrow::Back => Arrow::None,
                        Arrow::None => Arrow::Forward,
                    };
                }
                this.refresh(cx);
            }));
            if self.advanced {
                let dash = match edge.dash {
                    Dash::Solid => tr!("Solid"),
                    Dash::Dashed => tr!("Dashed"),
                    Dash::Dotted => tr!("Dotted"),
                };
                selection = selection.child(small_button("dash", dash, cx, |this, _, cx| {
                    if let Some(edge) = this.selected_edge() {
                        edge.dash = match edge.dash {
                            Dash::Solid => Dash::Dashed,
                            Dash::Dashed => Dash::Dotted,
                            Dash::Dotted => Dash::Solid,
                        };
                    }
                    this.refresh(cx);
                }));
            }
            selection = selection
                .child(small_button(
                    "bend-left",
                    tr!("Bend left"),
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            edge.bend = (edge.bend + 15.0).min(90.0);
                        }
                        this.refresh(cx);
                    },
                ))
                .child(small_button(
                    "bend-right",
                    tr!("Bend right"),
                    cx,
                    |this, _, cx| {
                        if let Some(edge) = this.selected_edge() {
                            edge.bend = (edge.bend - 15.0).max(-90.0);
                        }
                        this.refresh(cx);
                    },
                ));
            selection = selection.child(small_button(
                "reverse",
                tr!("Turn around"),
                cx,
                |this, _, cx| {
                    if let Some(edge) = this.selected_edge() {
                        std::mem::swap(&mut edge.from, &mut edge.to);
                    }
                    this.refresh(cx);
                },
            ));
        }
        // More of the selected shape or arrow.
        let mut more = div().flex().flex_wrap().items_center().gap_1();
        let is_thick = match self.selected {
            Some(Selected::Node(id)) => self.diagram.node(id).is_some_and(|it| it.thick),
            Some(Selected::Edge(index)) => self.diagram.edges.get(index).is_some_and(|it| it.thick),
            None => false,
        };
        if self.advanced && (has_node || has_edge) {
            more = more.child(
                small_button("thick", tr!("Thick"), cx, |this, _, cx| {
                    if let Some(node) = this.selected_node() {
                        node.thick = !node.thick;
                    } else if let Some(edge) = this.selected_edge() {
                        edge.thick = !edge.thick;
                    }
                    this.refresh(cx);
                })
                .selected(is_thick),
            );
        }
        if self.advanced && has_node {
            let place = |name: &'static str, input: &Entity<InputState>| {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(name))
                    .child(div().w(px(64.)).child(Input::new(input).small()))
            };
            more = more
                .child(small_button("front", tr!("To front"), cx, |this, _, cx| {
                    this.move_selected_to(true, cx)
                }))
                .child(small_button("back", tr!("To back"), cx, |this, _, cx| {
                    this.move_selected_to(false, cx)
                }))
                .child(place(tr!("Across"), &self.across))
                .child(place(tr!("Down"), &self.down));
        }
        if has_node || has_edge {
            selection = selection.child(
                small_button("remove", tr!("Remove"), cx, |this, window, cx| {
                    this.remove_selected(window, cx)
                })
                .danger(),
            );
        }

        let field = |name: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(80.)).text_sm().child(name))
                .child(div().flex_1().child(Input::new(input).small()))
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .children(shape_buttons)
                    .child(small_button("add", tr!("Add shape"), cx, |this, window, cx| {
                        this.add_node(None, window, cx)
                    }))
                    .child(
                        small_button("arrange", tr!("Tidy up"), cx, |this, window, cx| {
                            this.diagram.arrange();
                            this.show_place(window, cx);
                            this.refresh(cx);
                        })
                        .tooltip(tr!("Puts each shape below the ones that lead to it")),
                    )
                    .child(
                        small_button("advanced", tr!("More options"), cx, |this, _, cx| {
                            this.advanced = !this.advanced;
                            cx.notify();
                        })
                        .selected(self.advanced),
                    ),
            )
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
                    .id("diagram-scroll")
                    .max_h(px(300.))
                    .overflow_scroll()
                    .rounded_md()
                    .border_1()
                    .border_color(border)
                    .child(surface),
            )
            .child(div().text_xs().text_color(muted).child(tr!(
                "Double-click to add a shape, drag to move it, and click a shape or an arrow to change it."
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.text).small().disabled(!has_node && !has_edge)))
                    .child(selection),
            )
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
                        .child(div().w(px(80.)).child(Input::new(&self.column).small()))
                        .child(div().text_xs().text_color(muted).child(tr!("cm across,")))
                        .child(div().w(px(80.)).child(Input::new(&self.row).small()))
                        .child(div().text_xs().text_color(muted).child(tr!("cm down"))),
                )
            })
            .child(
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
                            .children(self.preview.clone().map(|it| img(it).max_w_full().max_h(px(184.)).object_fit(ObjectFit::Contain))),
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
                    }),
            )
            .children(self.lost.iter().map(|it| div().text_sm().text_color(warning).child(it.clone())))
            .children(self.problem.clone().map(|it| div().text_sm().text_color(danger).child(it)))
    }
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
    ) {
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
        window.open_dialog(cx, move |dialog, _, _| {
            let save = save.clone();
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            dialog
                .title(tr!("Diagram"))
                .w(px(860.))
                .child(creator.clone())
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
    }

    /// Writes the diagram to a file of its own and includes it at the caret.
    pub(super) fn save_diagram(
        &mut self,
        diagram: &Diagram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let name = name_from(&diagram.label, &diagram.caption, "diagram");
        self.save_created(FOLDER, &name, |_| diagram.clone(), window, cx)
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
