//! Diagrams: shapes with text on a grid, joined by arrows. LaTeX gets
//! TikZ, Typst gets Fletcher. Places are in grid steps, with y going down
//! as on the screen: `column` centimetres across and `row` down, between
//! the centres of shapes. Fletcher widens a step where a shape needs it.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, Language, Need,
    table::{add, escape_latex, escape_typst, indent, is_typst_label, number},
};

/// The version of Fletcher that diagrams are written for.
pub const FLETCHER: &str = "0.6.0";
/// As TikZ's `very thick`.
const THICK: &str = "1.2pt";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Rectangle,
    Rounded,
    Circle,
    Ellipse,
    Diamond,
    /// Only the text, without an outline.
    Text,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arrow {
    /// An arrowhead at the end.
    #[default]
    Forward,
    /// At the start.
    Back,
    Both,
    /// A line only.
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// What edges name it by; stays when the node moves.
    pub id: u32,
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub shape: Shape,
    /// Six hexadecimal digits, such as `#d6e6ff`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// A thicker outline.
    #[serde(default, skip_serializing_if = "is_default")]
    pub thick: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub from: u32,
    pub to: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub arrow: Arrow,
    /// Degrees; positive bends to the left of the way from `from` to `to`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bend: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub dash: Dash,
    #[serde(default, skip_serializing_if = "is_default")]
    pub thick: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Centimetres between the centres of neighbouring columns.
    #[serde(default = "three")]
    pub column: f32,
    /// And rows.
    #[serde(default = "row")]
    pub row: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

fn three() -> f32 {
    3.0
}

fn row() -> f32 {
    1.8
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Default for Diagram {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            column: three(),
            row: row(),
            caption: String::new(),
            label: String::new(),
        }
    }
}

impl Diagram {
    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|it| it.id == id)
    }

    /// An id that no node has.
    pub fn free_id(&self) -> u32 {
        self.nodes.iter().map(|it| it.id + 1).max().unwrap_or(0)
    }

    /// Edges whose ends are both there.
    fn edges(&self) -> impl Iterator<Item = &Edge> {
        self.edges
            .iter()
            .filter(|it| self.node(it.from).is_some() && self.node(it.to).is_some())
    }

    /// Places the shapes in rows by the arrows between them: each below
    /// the ones that lead to it, and in its row near those it is joined to.
    /// Arrows that lead back, as in a loop of a flowchart, do not count.
    pub fn arrange(&mut self) {
        let count = self.nodes.len();
        let index: std::collections::HashMap<u32, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(at, it)| (it.id, at))
            .collect();
        let links: Vec<(usize, usize)> = self
            .edges()
            .filter(|it| it.from != it.to)
            .map(|it| (index[&it.from], index[&it.to]))
            .collect();
        let after = |node: usize| links.iter().filter(move |it| it.0 == node).map(|it| it.1);

        // Depth first from shapes that nothing leads to, then the rest; an
        // arrow to a shape still being visited leads back.
        let has_way_in: Vec<bool> = (0..count)
            .map(|it| links.iter().any(|l| l.1 == it))
            .collect();
        let roots = (0..count).filter(|it| !has_way_in[*it]);
        let mut state = vec![0u8; count];
        let mut back = std::collections::HashSet::new();
        let mut order = Vec::new();
        for root in roots.chain(0..count) {
            if state[root] != 0 {
                continue;
            }
            let mut stack = vec![(root, after(root).collect::<Vec<_>>())];
            state[root] = 1;
            while let Some((node, next)) = stack.last_mut() {
                let node = *node;
                if let Some(to) = next.pop() {
                    match state[to] {
                        0 => {
                            state[to] = 1;
                            stack.push((to, after(to).collect()));
                        }
                        1 => {
                            back.insert((node, to));
                        }
                        _ => {}
                    }
                } else {
                    state[node] = 2;
                    order.push(node);
                    stack.pop();
                }
            }
        }
        order.reverse();
        let forward: Vec<(usize, usize)> = links
            .iter()
            .copied()
            .filter(|it| !back.contains(it))
            .collect();
        let mut row = vec![0usize; count];
        for &node in &order {
            for &(from, to) in &forward {
                if from == node {
                    row[to] = row[to].max(row[node] + 1);
                }
            }
        }

        // Rows in the order of the shapes, then sorted a few times by the
        // mean place of their neighbours in the row above, and below.
        let rows = row.iter().max().map_or(0, |it| it + 1);
        let mut lines: Vec<Vec<usize>> = vec![Vec::new(); rows];
        for node in 0..count {
            lines[row[node]].push(node);
        }
        let mut place = vec![0.0f32; count];
        let set_places = |lines: &[Vec<usize>], place: &mut [f32]| {
            for line in lines {
                for (at, &node) in line.iter().enumerate() {
                    place[node] = at as f32;
                }
            }
        };
        set_places(&lines, &mut place);
        for sweep in 0..4 {
            let downwards = sweep % 2 == 0;
            let range: Vec<usize> = if downwards {
                (1..rows).collect()
            } else {
                (0..rows.saturating_sub(1)).rev().collect()
            };
            for at in range {
                let mean = |node: usize| {
                    let near: Vec<f32> = forward
                        .iter()
                        .filter_map(|&(from, to)| match downwards {
                            true if to == node => Some(place[from]),
                            false if from == node => Some(place[to]),
                            _ => None,
                        })
                        .collect();
                    if near.is_empty() {
                        place[node]
                    } else {
                        near.iter().sum::<f32>() / near.len() as f32
                    }
                };
                let mut keyed: Vec<(f32, usize)> =
                    lines[at].iter().map(|&it| (mean(it), it)).collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
                lines[at] = keyed.into_iter().map(|it| it.1).collect();
                set_places(&lines, &mut place);
            }
        }

        // Each row centred under the widest, then moved under the mean
        // place of what it is joined to, above and then below, keeping
        // a step between shapes.
        let widest = lines.iter().map(Vec::len).max().unwrap_or(0) as f32;
        let mut x = vec![0.0f32; count];
        for line in &lines {
            let start = (widest - line.len() as f32) / 2.0;
            for (at, &node) in line.iter().enumerate() {
                x[node] = start + at as f32;
            }
        }
        let rows_down: Vec<usize> = (1..rows).collect();
        let rows_up: Vec<usize> = (0..rows.saturating_sub(1)).rev().collect();
        for (range, downwards) in [(&rows_down, true), (&rows_up, false), (&rows_down, true)] {
            for &at in range {
                let wanted: Vec<f32> = lines[at]
                    .iter()
                    .map(|&node| {
                        let near: Vec<f32> = forward
                            .iter()
                            .filter_map(|&(from, to)| match downwards {
                                true if to == node && row[from] + 1 == at => Some(x[from]),
                                false if from == node && row[to] == at + 1 => Some(x[to]),
                                _ => None,
                            })
                            .collect();
                        if near.is_empty() {
                            x[node]
                        } else {
                            near.iter().sum::<f32>() / near.len() as f32
                        }
                    })
                    .collect();
                let mut placed = wanted.clone();
                for at in 1..placed.len() {
                    placed[at] = placed[at].max(placed[at - 1] + 1.0);
                }
                let shift = wanted.iter().zip(&placed).map(|(a, b)| a - b).sum::<f32>()
                    / placed.len().max(1) as f32;
                for (&node, place) in lines[at].iter().zip(placed) {
                    x[node] = place + shift;
                }
            }
        }
        // To half steps, from 0.
        let least = x.iter().copied().fold(f32::INFINITY, f32::min);
        for node in 0..count {
            self.nodes[node].x = ((x[node] - least) * 2.0).round() / 2.0;
            self.nodes[node].y = row[node] as f32;
        }
        // Arrows back up go around the shapes between, on the outside.
        let ids: Vec<u32> = self.nodes.iter().map(|it| it.id).collect();
        let places: Vec<(f32, f32)> = self.nodes.iter().map(|it| (it.x, it.y)).collect();
        let middle = places.iter().map(|it| it.0).sum::<f32>() / count.max(1) as f32;
        for edge in &mut self.edges {
            let (Some(from), Some(to)) = (
                ids.iter().position(|it| *it == edge.from),
                ids.iter().position(|it| *it == edge.to),
            ) else {
                continue;
            };
            if back.contains(&(from, to)) && places[to].1 < places[from].1 && edge.bend == 0.0 {
                // Going up, left of the way is the left of the page.
                let right = places[from].0.max(places[to].0) >= middle;
                edge.bend = if right { -50.0 } else { 50.0 };
            }
        }
    }

    /// The distances across and down, within reason.
    pub fn steps(&self) -> (f32, f32) {
        let sane = |it: f32, default: f32| {
            if it.is_finite() && it >= 0.5 {
                it.min(20.0)
            } else {
                default
            }
        };
        (sane(self.column, three()), sane(self.row, row()))
    }

    fn color(fill: &Option<String>) -> Option<String> {
        let hex = fill
            .as_deref()?
            .trim()
            .trim_start_matches('#')
            .to_ascii_lowercase();
        (hex.len() == 6 && hex.chars().all(|it| it.is_ascii_hexdigit())).then_some(hex)
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let mut lines = vec![
            {
                let (across, down) = self.steps();
                // Fletcher takes the gaps between shapes; these leave about
                // as much room as TikZ does for shapes of usual size.
                format!(
                    "spacing: ({}cm, {}cm),",
                    number(across * 0.5),
                    number(down * 0.55)
                )
            },
            "node-stroke: 0.6pt,".to_owned(),
        ];
        for node in &self.nodes {
            let mut settings = vec![format!("({}, {})", number(node.x), number(node.y))];
            settings.push(format!("[{}]", typst_text(&node.text)));
            match node.shape {
                // Else Fletcher makes short text round.
                Shape::Rectangle => settings.push("shape: \"rect\"".into()),
                Shape::Rounded => settings.push("shape: \"rect\", corner-radius: 4pt".into()),
                Shape::Circle => settings.push("shape: \"circle\"".into()),
                Shape::Ellipse => settings.push("shape: \"ellipse\"".into()),
                Shape::Diamond => settings.push("shape: \"diamond\"".into()),
                Shape::Text => settings.push("stroke: none".into()),
            }
            if let Some(hex) = Self::color(&node.fill) {
                settings.push(format!("fill: rgb(\"#{hex}\")"));
            }
            if node.thick && node.shape != Shape::Text {
                settings.push(format!("stroke: {THICK}"));
            }
            lines.push(format!("fletcher.node({}),", settings.join(", ")));
        }
        for edge in self.edges() {
            let (from, to) = (self.node(edge.from).unwrap(), self.node(edge.to).unwrap());
            let marks = match (edge.dash, edge.arrow) {
                (Dash::Solid, Arrow::Forward) => "->",
                (Dash::Solid, Arrow::Back) => "<-",
                (Dash::Solid, Arrow::Both) => "<->",
                (Dash::Solid, Arrow::None) => "-",
                (Dash::Dashed, Arrow::Forward) => "-->",
                (Dash::Dashed, Arrow::Back) => "<--",
                (Dash::Dashed, Arrow::Both) => "<-->",
                (Dash::Dashed, Arrow::None) => "--",
                (Dash::Dotted, Arrow::Forward) => "..>",
                (Dash::Dotted, Arrow::Back) => "<..",
                (Dash::Dotted, Arrow::Both) => "<..>",
                (Dash::Dotted, Arrow::None) => "..",
            };
            let mut settings = vec![format!("({}, {})", number(from.x), number(from.y))];
            if from.id != to.id {
                settings.push(format!("({}, {})", number(to.x), number(to.y)));
            }
            settings.push(format!("\"{marks}\""));
            if !edge.text.trim().is_empty() {
                settings.push(format!("[{}]", typst_text(&edge.text)));
            }
            if edge.thick {
                settings.push(format!("stroke: {THICK}"));
            }
            if from.id == to.id {
                // A loop, above the shape as in TikZ.
                settings.push("loop: top".to_owned());
            } else if edge.bend.is_finite() && edge.bend != 0.0 {
                settings.push(format!(
                    "bend: {}deg",
                    number(edge.bend.clamp(-180.0, 180.0))
                ));
            }
            lines.push(format!("fletcher.edge({}),", settings.join(", ")));
        }
        let diagram = format!(
            "fletcher.diagram(\n{}\n)",
            lines
                .iter()
                .map(|it| format!("  {it}"))
                .collect::<Vec<_>>()
                .join("\n")
        );

        let label = if self.label.is_empty() {
            None
        } else if is_typst_label(&self.label) {
            Some(format!(" <{}>", self.label))
        } else {
            lost.push(tr!(
                "Typst cannot use {label} as a label: only letters, digits and the signs - _ : . are allowed",
                label = self.label.clone()
            ));
            None
        };
        let text = if self.caption.is_empty() && label.is_none() {
            format!("#align(center, {diagram})\n")
        } else {
            let caption = if self.caption.is_empty() {
                String::new()
            } else {
                format!("  caption: [{}],\n", escape_typst(&self.caption))
            };
            format!(
                "#figure(\n  {},\n{caption}){}\n",
                indent(&diagram),
                label.unwrap_or_default()
            )
        };
        Code {
            text,
            needs: vec![Need::Typst {
                name: "fletcher".into(),
                version: FLETCHER.into(),
            }],
            lost,
        }
    }

    fn latex(&self) -> Code {
        let mut needs = vec![Need::package("tikz")];
        let (across, down) = self.steps();
        let mut picture = String::from("\\begin{tikzpicture}\n");
        let mut names = std::collections::HashMap::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let name = format!("n{index}");
            names.insert(node.id, name.clone());
            let mut style = vec![];
            match node.shape {
                Shape::Rectangle => style.push("draw".to_owned()),
                Shape::Rounded => style.push("draw, rounded corners".to_owned()),
                Shape::Circle => style.push("draw, circle".to_owned()),
                Shape::Ellipse => {
                    add(&mut needs, library("shapes.geometric"));
                    style.push("draw, ellipse".to_owned());
                }
                Shape::Diamond => {
                    add(&mut needs, library("shapes.geometric"));
                    style.push("draw, diamond, aspect=2".to_owned());
                }
                Shape::Text => {}
            }
            if node.shape != Shape::Text {
                style.push("inner sep=6pt".to_owned());
                if node.thick {
                    style.push("very thick".to_owned());
                }
            }
            if node.text.contains('\n') {
                style.push("align=center".to_owned());
            }
            if let Some(hex) = Self::color(&node.fill) {
                let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0);
                style.push(format!(
                    "fill={{rgb,255:red,{};green,{};blue,{}}}",
                    channel(0),
                    channel(2),
                    channel(4)
                ));
            }
            let style = if style.is_empty() {
                String::new()
            } else {
                format!("[{}]", style.join(", "))
            };
            picture += &format!(
                "  \\node{style} ({name}) at ({}, {}) {{{}}};\n",
                number(node.x * across),
                number(-node.y * down),
                latex_text(&node.text)
            );
        }
        for edge in self.edges() {
            let (from, to) = (&names[&edge.from], &names[&edge.to]);
            let mut style = vec![
                match edge.arrow {
                    Arrow::Forward => "->",
                    Arrow::Back => "<-",
                    Arrow::Both => "<->",
                    Arrow::None => "-",
                }
                .to_owned(),
            ];
            match edge.dash {
                Dash::Solid => {}
                Dash::Dashed => style.push("dashed".into()),
                Dash::Dotted => style.push("dotted".into()),
            }
            if edge.thick {
                style.push("very thick".into());
            }
            let bend = if from == to {
                "[loop above]".to_owned()
            } else if edge.bend.is_finite() && edge.bend != 0.0 {
                let side = if edge.bend > 0.0 { "left" } else { "right" };
                format!("[bend {side}={}]", number(edge.bend.abs().min(180.0)))
            } else {
                String::new()
            };
            let label = if edge.text.trim().is_empty() {
                String::new()
            } else {
                format!(" node[auto] {{{}}}", latex_text(&edge.text))
            };
            picture += &format!(
                "  \\draw[{}] ({from}) to{bend}{label} ({to});\n",
                style.join(", ")
            );
        }
        picture += "\\end{tikzpicture}\n";
        let picture = picture
            .lines()
            .map(|it| format!("  {it}\n"))
            .collect::<String>();
        let text = if self.caption.is_empty() && self.label.is_empty() {
            format!("\\begin{{center}}\n{picture}\\end{{center}}\n")
        } else {
            let mut float = String::from("\\begin{figure}[htbp]\n  \\centering\n");
            float += &picture;
            if !self.caption.is_empty() {
                float += &format!("  \\caption{{{}}}\n", escape_latex(&self.caption));
            }
            if !self.label.is_empty() {
                float += &format!("  \\label{{{}}}\n", self.label);
            }
            float + "\\end{figure}\n"
        };
        Code {
            text,
            needs,
            lost: Vec::new(),
        }
    }
}

/// Ready-made diagrams to start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Flowchart,
    Tree,
    MindMap,
    StateMachine,
}

impl Start {
    pub const ALL: [Start; 4] = [
        Start::Flowchart,
        Start::Tree,
        Start::MindMap,
        Start::StateMachine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Start::Flowchart => tr!("Flowchart"),
            Start::Tree => tr!("Tree"),
            Start::MindMap => tr!("Mind map"),
            Start::StateMachine => tr!("State machine"),
        }
    }

    pub fn diagram(self) -> Diagram {
        let node = |id: u32, x: f32, y: f32, text: &str, shape: Shape| Node {
            id,
            x,
            y,
            text: text.to_owned(),
            shape,
            fill: None,
            thick: false,
        };
        let edge = |from: u32, to: u32, text: &str, arrow: Arrow, bend: f32| Edge {
            from,
            to,
            text: text.to_owned(),
            arrow,
            bend,
            dash: Dash::Solid,
            thick: false,
        };
        let (nodes, edges) = match self {
            Start::Flowchart => (
                vec![
                    node(0, 0.0, 0.0, tr!("Start"), Shape::Rounded),
                    node(1, 0.0, 1.0, tr!("Do something"), Shape::Rectangle),
                    node(2, 0.0, 2.0, tr!("Done?"), Shape::Diamond),
                    node(3, 0.0, 3.0, tr!("End"), Shape::Rounded),
                    node(4, 1.0, 2.0, tr!("Change it"), Shape::Rectangle),
                ],
                vec![
                    edge(0, 1, "", Arrow::Forward, 0.0),
                    edge(1, 2, "", Arrow::Forward, 0.0),
                    edge(2, 3, tr!("yes"), Arrow::Forward, 0.0),
                    edge(2, 4, tr!("no"), Arrow::Forward, 0.0),
                    edge(4, 1, "", Arrow::Forward, 0.0),
                ],
            ),
            Start::Tree => (
                vec![
                    node(0, 1.0, 0.0, tr!("Root"), Shape::Rectangle),
                    node(1, 0.0, 1.0, "A", Shape::Rectangle),
                    node(2, 2.0, 1.0, "B", Shape::Rectangle),
                    node(3, 1.5, 2.0, "B1", Shape::Rectangle),
                    node(4, 2.5, 2.0, "B2", Shape::Rectangle),
                ],
                vec![
                    edge(0, 1, "", Arrow::None, 0.0),
                    edge(0, 2, "", Arrow::None, 0.0),
                    edge(2, 3, "", Arrow::None, 0.0),
                    edge(2, 4, "", Arrow::None, 0.0),
                ],
            ),
            Start::MindMap => {
                let mut center = node(0, 1.0, 1.0, tr!("Topic"), Shape::Ellipse);
                center.fill = Some("#d6e6ff".into());
                let ideas = [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0), (2.0, 2.0)];
                let mut nodes = vec![center];
                let mut edges = Vec::new();
                for (index, (x, y)) in ideas.into_iter().enumerate() {
                    let id = index as u32 + 1;
                    let text = tr!("Idea {n}", n = id);
                    nodes.push(node(id, x, y, &text, Shape::Rounded));
                    edges.push(edge(0, id, "", Arrow::None, 0.0));
                }
                (nodes, edges)
            }
            Start::StateMachine => (
                vec![
                    node(0, 0.0, 0.0, "q0", Shape::Circle),
                    node(1, 1.0, 0.0, "q1", Shape::Circle),
                    node(2, 2.0, 0.0, "q2", Shape::Circle),
                ],
                vec![
                    edge(0, 1, "a", Arrow::Forward, 0.0),
                    edge(1, 1, "b", Arrow::Forward, 0.0),
                    edge(1, 2, "a", Arrow::Forward, 30.0),
                    edge(2, 0, "b", Arrow::Forward, 30.0),
                ],
            ),
        };
        Diagram {
            nodes,
            edges,
            ..Diagram::default()
        }
    }
}

fn library(name: &str) -> Need {
    Need::Library {
        command: "usetikzlibrary".into(),
        name: name.into(),
    }
}

/// Text of a shape or an arrow, where a new line breaks it.
fn typst_text(text: &str) -> String {
    let lines: Vec<_> = text
        .trim()
        .lines()
        .map(|it| with_formulas(it, escape_typst))
        .collect();
    lines.join(" \\\n")
}

fn latex_text(text: &str) -> String {
    let lines: Vec<_> = text
        .trim()
        .lines()
        .map(|it| with_formulas(it, escape_latex))
        .collect();
    lines.join(" \\\\ ")
}

/// Text in which formulas between dollars stay as they are, written in
/// the language of the document; the rest is escaped. A lone dollar is
/// text.
pub(crate) fn with_formulas(line: &str, escape: fn(&str) -> String) -> String {
    // The escapes trim; spaces next to a formula belong.
    let escape = |text: &str| {
        let start = &text[..text.len() - text.trim_start().len()];
        let end = &text[text.trim_end().len()..];
        if text.trim().is_empty() {
            text.to_owned()
        } else {
            format!("{start}{}{end}", escape(text.trim()))
        }
    };
    let mut written = String::new();
    let mut rest = line;
    while let Some(start) = rest.find('$') {
        let Some(length) = rest[start + 1..].find('$') else {
            break;
        };
        let end = start + 1 + length;
        written += &escape(&rest[..start]);
        written += &rest[start..=end];
        rest = &rest[end + 1..];
    }
    written + &escape(rest)
}

impl Creator for Diagram {
    const KIND: &'static str = "diagram";

    fn name() -> &'static str {
        tr!("diagram creator")
    }

    fn write(&self, language: Language) -> Code {
        match language {
            Language::Typst => self.typst(),
            Language::Latex => self.latex(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, x: f32, y: f32, shape: Shape) -> Node {
        Node {
            id,
            x,
            y,
            text: format!("N{id}"),
            shape,
            fill: None,
            thick: false,
        }
    }

    fn edge(from: u32, to: u32) -> Edge {
        Edge {
            from,
            to,
            text: String::new(),
            arrow: Arrow::Forward,
            bend: 0.0,
            dash: Dash::Solid,
            thick: false,
        }
    }

    #[test]
    fn libraries_come_only_with_the_shapes_that_need_them() {
        let mut diagram = Diagram {
            nodes: vec![
                node(0, 0.0, 0.0, Shape::Rounded),
                node(1, 1.0, 0.0, Shape::Circle),
            ],
            edges: vec![edge(0, 1)],
            ..Diagram::default()
        };
        assert_eq!(
            diagram.write(Language::Latex).needs,
            [Need::package("tikz")]
        );
        diagram.nodes[1].shape = Shape::Diamond;
        assert!(
            diagram
                .write(Language::Latex)
                .needs
                .contains(&library("shapes.geometric"))
        );
        let typst = diagram.write(Language::Typst);
        assert_eq!(typst.needs.len(), 1);
        assert!(
            typst.text.contains("fletcher.edge((0, 0), (1, 0), \"->\")"),
            "{}",
            typst.text
        );
    }

    #[test]
    fn places_go_down_in_tikz_and_edges_need_both_ends() {
        let mut diagram = Diagram {
            nodes: vec![
                node(4, 0.0, 0.0, Shape::Text),
                node(9, 1.0, 2.0, Shape::Rectangle),
            ],
            edges: vec![edge(4, 9), edge(4, 77)],
            ..Diagram::default()
        };
        diagram.nodes[1].fill = Some("#FFEEAA".into());
        diagram.nodes[0].fill = Some("orange".into());
        let latex = diagram.write(Language::Latex).text;
        assert!(latex.contains("\\node (n0) at (0, 0) {N4};"), "{latex}");
        assert!(latex.contains("(n1) at (3, -3.6)"), "{latex}");
        assert!(
            latex.contains("fill={rgb,255:red,255;green,238;blue,170}"),
            "{latex}"
        );
        assert_eq!(latex.matches("\\draw").count(), 1, "{latex}");
        assert!(!latex.contains("orange"));
        let typst = diagram.write(Language::Typst).text;
        assert_eq!(typst.matches("fletcher.edge").count(), 1, "{typst}");
        assert!(typst.contains("fill: rgb(\"#ffeeaa\")"), "{typst}");
    }

    #[test]
    fn bends_loops_and_dashes() {
        let mut diagram = Diagram {
            nodes: vec![
                node(0, 0.0, 0.0, Shape::Rectangle),
                node(1, 1.0, 0.0, Shape::Rectangle),
            ],
            edges: vec![edge(0, 1), edge(1, 1)],
            ..Diagram::default()
        };
        diagram.edges[0].bend = -40.0;
        diagram.edges[0].dash = Dash::Dotted;
        diagram.edges[0].arrow = Arrow::Both;
        diagram.edges[1].bend = 20.0;
        let latex = diagram.write(Language::Latex).text;
        assert!(
            latex.contains("\\draw[<->, dotted] (n0) to[bend right=40] (n1);"),
            "{latex}"
        );
        assert!(latex.contains("to[loop above] (n1)"), "{latex}");
        let typst = diagram.write(Language::Typst).text;
        assert!(typst.contains("\"<..>\", bend: -40deg"), "{typst}");
        assert!(
            typst.contains("fletcher.edge((1, 0), \"->\", loop: top)"),
            "{typst}"
        );
    }

    #[test]
    fn old_and_odd_files_still_open() {
        let diagram: Diagram = serde_json::from_str(r#"{"nodes":[{"id":1,"x":0,"y":0}]}"#).unwrap();
        assert_eq!(diagram.steps(), (3.0, 1.8));
        assert_eq!(diagram.free_id(), 2);
        let odd = Diagram {
            column: f32::NAN,
            row: 0.0,
            ..Diagram::default()
        };
        assert_eq!(odd.steps(), (3.0, 1.8));
    }

    #[test]
    fn formulas_stay_as_they_are() {
        assert_eq!(
            with_formulas("cost $x_1$ & 5%", escape_latex),
            "cost $x_1$ \\& 5\\%"
        );
        assert_eq!(with_formulas("only $5", escape_latex), "only \\$5");
        assert_eq!(
            with_formulas("$a$ and $b$ #", escape_typst),
            "$a$ and $b$ \\#"
        );
    }

    #[test]
    fn arranging_puts_steps_below_what_leads_to_them() {
        let mut flow = Start::Flowchart.diagram();
        for node in &mut flow.nodes {
            (node.x, node.y) = (7.0, 7.0);
        }
        flow.arrange();
        let place = |id: u32| {
            let it = flow.node(id).unwrap();
            (it.x, it.y)
        };
        // The way back from "Change it" does not count: it stays a step,
        // and bends around the shapes between.
        assert_ne!(flow.edges[4].bend, 0.0);
        assert_eq!(place(0).1, 0.0);
        assert_eq!(place(1).1, 1.0);
        assert_eq!(place(2).1, 2.0);
        assert_eq!((place(3).1, place(4).1), (3.0, 3.0));
        assert_ne!(place(3).0, place(4).0);

        let mut tree = Start::Tree.diagram();
        tree.arrange();
        let root = tree.node(0).unwrap();
        assert_eq!(root.y, 0.0);
        let rows: Vec<f32> = tree.nodes.iter().map(|it| it.y).collect();
        assert_eq!(rows, [0.0, 1.0, 1.0, 2.0, 2.0]);
        // B's children stay together, under B rather than under A.
        let x = |id: u32| tree.node(id).unwrap().x;
        assert!(x(2) > x(1) && x(3) > x(1) && x(4) > x(1), "{tree:?}");

        // Shapes on their own, and a loop of arrows, still get places.
        let mut ring = Diagram {
            nodes: (0..3).map(|it| node(it, 0.0, 0.0, Shape::Circle)).collect(),
            edges: (0..3)
                .map(|it| Edge {
                    from: it,
                    to: (it + 1) % 3,
                    text: String::new(),
                    arrow: Arrow::Forward,
                    bend: 0.0,
                    dash: Dash::Solid,
                    thick: false,
                })
                .collect(),
            ..Diagram::default()
        };
        ring.nodes.push(node(9, 0.0, 0.0, Shape::Text));
        ring.arrange();
        let mut places: Vec<_> = ring
            .nodes
            .iter()
            .map(|it| (it.x as i32 * 10, it.y as i32))
            .collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), 4, "{places:?}");
    }
}
