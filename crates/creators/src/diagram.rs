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
        };
        let edge = |from: u32, to: u32, text: &str, arrow: Arrow, bend: f32| Edge {
            from,
            to,
            text: text.to_owned(),
            arrow,
            bend,
            dash: Dash::Solid,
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
    let lines: Vec<_> = text.trim().lines().map(escape_typst).collect();
    lines.join(" \\\n")
}

fn latex_text(text: &str) -> String {
    let lines: Vec<_> = text.trim().lines().map(escape_latex).collect();
    lines.join(" \\\\ ")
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
}
