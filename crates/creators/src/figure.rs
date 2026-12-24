//! Figures: one or more pictures side by side, each with a caption of its
//! own, cropped, and with arrows or text on top. LaTeX gets subcaption,
//! adjustbox for cropping and TikZ for what is on top; Typst needs no
//! package, as a small function in the file does the cropping.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, FOLDER, Language, Need,
    table::{add, escape_latex, escape_typst, is_typst_label},
};

/// The folder of created figures, in which their paths start.
const FIGURES: &str = "figures";

/// A place on a picture, as parts of its width and height from the top
/// left, after cropping.
pub type Spot = [f32; 2];

/// Something on top of a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Mark {
    Arrow {
        from: Spot,
        to: Spot,
        /// Six hexadecimal digits; red otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Text {
        at: Spot,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
}

impl Mark {
    fn color(&self) -> (u8, u8, u8) {
        let (Self::Arrow { color, .. } | Self::Text { color, .. }) = self;
        let hex = color
            .as_deref()
            .map(|it| it.trim().trim_start_matches('#').to_ascii_lowercase())
            .filter(|it| it.len() == 6 && it.chars().all(|it| it.is_ascii_hexdigit()));
        let Some(hex) = hex else {
            return (214, 39, 40);
        };
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0);
        (channel(0), channel(2), channel(4))
    }
}

/// How much is cut away at each side, as parts of the width or height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    #[serde(default)]
    pub left: f32,
    #[serde(default)]
    pub top: f32,
    #[serde(default)]
    pub right: f32,
    #[serde(default)]
    pub bottom: f32,
}

impl Crop {
    /// Within reason: each side at most 45 %, so that something is left.
    pub fn sane(self) -> Self {
        let side = |it: f32| {
            if it.is_finite() {
                it.clamp(0.0, 0.45)
            } else {
                0.0
            }
        };
        Self {
            left: side(self.left),
            top: side(self.top),
            right: side(self.right),
            bottom: side(self.bottom),
        }
    }

    pub fn is_none(&self) -> bool {
        let it = self.sane();
        it.left == 0.0 && it.top == 0.0 && it.right == 0.0 && it.bottom == 0.0
    }
}

/// One picture of a figure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// From the created file's folder, as Typst reads it.
    pub path: String,
    /// Its own caption, under it: (a), (b) and so on.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Crop::is_none")]
    pub crop: Crop,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
}

impl Panel {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            ..Self::default()
        }
    }
}

fn two() -> u32 {
    2
}

fn whole() -> f32 {
    1.0
}

fn is_whole(it: &f32) -> bool {
    *it == 1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub panels: Vec<Panel>,
    /// Pictures next to each other; more go on the next row.
    #[serde(default = "two")]
    pub columns: u32,
    /// Of the width of the text, from 0.1 to 1.
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub width: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Default for Figure {
    fn default() -> Self {
        Self {
            panels: Vec::new(),
            columns: two(),
            width: whole(),
            caption: String::new(),
            label: String::new(),
        }
    }
}

/// A number as both languages read it, with three decimals at most.
fn number(value: f32) -> String {
    let rounded = (f64::from(value) * 1000.0).round() / 1000.0;
    format!("{rounded}")
}

/// `path`, relative to `folder`, as a path from where `folder` is; `..`
/// is taken away where it can be.
pub(crate) fn join(folder: &str, path: &str) -> String {
    let path = path.replace('\\', "/");
    // A full path, as long as its document has no place of its own yet.
    if path.starts_with('/') || path.get(1..3) == Some(":/") {
        return path;
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|it| !it.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|it| *it != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

fn typst_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// What the Typst files need to crop pictures and draw on them.
const TYPST_HELPERS: &str = r#"// A picture cropped by parts of its sides, with marks drawn on top.
#let ream-panel(path, crop: (0, 0, 0, 0), marks: ()) = layout(size => {
  let (cut-left, cut-top, cut-right, cut-bottom) = crop
  let width = size.width
  let full = width / (1 - cut-left - cut-right)
  let height = measure(image(path, width: full)).height
  // With both sizes given, the frame cannot shrink it.
  let picture = image(path, width: full, height: height)
  let shown = height * (1 - cut-top - cut-bottom)
  // Only the picture is cut; what is on top may reach over its edge.
  box(width: width, height: shown, {
    box(clip: true, width: width, height: shown, place(top + left, dx: -full * cut-left, dy: -height * cut-top, picture))
    for mark in marks { mark(width, shown) }
  })
})
// A part of a figure is 1a when referred to, and (a) under its picture.
#let ream-part(part) = numbering("1a", ..counter(figure.where(kind: image)).get(), part)
#let ream-arrow(from, to, color) = (width, height) => {
  let (x1, y1) = (from.at(0) * width, from.at(1) * height)
  let (x2, y2) = (to.at(0) * width, to.at(1) * height)
  let angle = calc.atan2((x2 - x1).pt(), (y2 - y1).pt())
  let head = 3mm
  let side = turn => (x2 - head * calc.cos(angle + turn), y2 - head * calc.sin(angle + turn))
  place(top + left, line(start: (x1, y1), end: (x2, y2), stroke: 1.5pt + color))
  place(top + left, polygon(fill: color, (x2, y2), side(25deg), side(-25deg)))
}
#let ream-text(at, body, color) = (width, height) => {
  // Long text wraps, centred on its place, as in LaTeX.
  let body = block(width: 0.9 * width, align(center, text(fill: color, weight: "bold", body)))
  let size = measure(body)
  place(top + left, dx: at.at(0) * width - size.width / 2, dy: at.at(1) * height - size.height / 2, body)
}
"#;

impl Figure {
    /// Pictures next to each other, within reason.
    pub fn columns(&self) -> u32 {
        let count = u32::try_from(self.panels.len().max(1)).unwrap_or(1);
        self.columns.clamp(1, 6).min(count)
    }

    /// The width, within reason.
    pub fn width(&self) -> f32 {
        if self.width.is_finite() {
            self.width.clamp(0.1, 1.0)
        } else {
            1.0
        }
    }

    fn label_for_typst(&self, label: &str, lost: &mut Vec<String>) -> Option<String> {
        if label.is_empty() {
            None
        } else if is_typst_label(label) {
            Some(format!(" <{label}>"))
        } else {
            lost.push(tr!(
                "Typst cannot use {label} as a label: only letters, digits and the signs - _ : . are allowed",
                label = label.to_owned()
            ));
            None
        }
    }

    fn typst_panel(panel: &Panel) -> String {
        let crop = panel.crop.sane();
        let mut arguments = vec![typst_string(&panel.path)];
        if !crop.is_none() {
            arguments.push(format!(
                "crop: ({}, {}, {}, {})",
                number(crop.left),
                number(crop.top),
                number(crop.right),
                number(crop.bottom)
            ));
        }
        if !panel.marks.is_empty() {
            let marks: Vec<_> = panel
                .marks
                .iter()
                .map(|mark| {
                    let (red, green, blue) = mark.color();
                    let color = format!("rgb({red}, {green}, {blue})");
                    let spot = |it: &Spot| format!("({}, {})", number(it[0]), number(it[1]));
                    match mark {
                        Mark::Arrow { from, to, .. } => {
                            format!("ream-arrow({}, {}, {color})", spot(from), spot(to))
                        }
                        Mark::Text { at, text, .. } => {
                            format!("ream-text({}, [{}], {color})", spot(at), escape_typst(text))
                        }
                    }
                })
                .collect();
            // A comma keeps one mark an array.
            arguments.push(format!("marks: ({},)", marks.join(", ")));
        }
        format!("ream-panel({})", arguments.join(", "))
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let width = format!("{}%", number(self.width() * 100.0));
        let body = if let [panel] = self.panels.as_slice() {
            format!("block(width: {width}, {})", Self::typst_panel(panel))
        } else {
            let cells: Vec<_> = self
                .panels
                .iter()
                .map(|panel| {
                    let caption = if panel.caption.is_empty() {
                        String::new()
                    } else {
                        format!(", caption: [{}]", escape_typst(&panel.caption))
                    };
                    let label = self
                        .label_for_typst(&panel.label, &mut lost)
                        .unwrap_or_default();
                    format!(
                        "    [#figure({}{caption}, kind: \"subfigure\", supplement: [], numbering: ream-part){label}],",
                        Self::typst_panel(panel)
                    )
                })
                .collect();
            format!(
                "block(width: {width}, {{\n    // Each figure counts its parts from (a).\n    counter(figure.where(kind: \"subfigure\")).update(0)\n    show figure.caption: it => [(#context it.counter.display(\"a\")) #it.body]\n    grid(\n    columns: ({}),\n    gutter: 1em,\n    align: bottom,\n{}\n    )\n  }})",
                vec!["1fr"; self.columns() as usize].join(", "),
                cells.join("\n")
            )
        };
        let label = self.label_for_typst(&self.label, &mut lost);
        let text = if self.caption.is_empty() && label.is_none() {
            format!("#align(center, {body})\n")
        } else {
            let caption = if self.caption.is_empty() {
                String::new()
            } else {
                format!("  caption: [{}],\n", escape_typst(&self.caption))
            };
            format!(
                "#figure(\n  {body},\n  kind: image,\n{caption}){}\n",
                label.unwrap_or_default()
            )
        };
        Code {
            text: format!("{TYPST_HELPERS}\n{text}"),
            needs: Vec::new(),
            lost,
        }
    }

    fn latex_panel(panel: &Panel, needs: &mut Vec<Need>) -> String {
        let crop = panel.crop.sane();
        let path = join(&format!("{FOLDER}/{FIGURES}"), &panel.path);
        let picture = if crop.is_none() {
            format!("\\includegraphics[width=\\linewidth]{{{path}}}")
        } else {
            add(needs, Need::package("adjustbox"));
            // adjustbox cuts by parts of the picture: left, bottom, right, top.
            format!(
                "\\adjincludegraphics[trim={{{{{}\\width}} {{{}\\height}} {{{}\\width}} {{{}\\height}}}}, clip, width=\\linewidth]{{{path}}}",
                number(crop.left),
                number(crop.bottom),
                number(crop.right),
                number(crop.top)
            )
        };
        if panel.marks.is_empty() {
            return format!("    {picture}\n");
        }
        add(needs, Need::package("tikz"));
        let mut marks = String::new();
        for mark in &panel.marks {
            let (red, green, blue) = mark.color();
            let color = format!("{{rgb,255:red,{red};green,{green};blue,{blue}}}");
            // TikZ counts up from the bottom.
            let spot = |it: &Spot| format!("({}, {})", number(it[0]), number(1.0 - it[1]));
            marks += &match mark {
                Mark::Arrow { from, to, .. } => format!(
                    "        \\draw[->, >=stealth, line width=1.5pt, color={color}] {} -- {};\n",
                    spot(from),
                    spot(to)
                ),
                Mark::Text { at, text, .. } => format!(
                    "        \\node[text={color}, font=\\bfseries, align=center, text width=0.9\\linewidth] at {} {{{}}};\n",
                    spot(at),
                    escape_latex(text)
                ),
            };
        }
        format!(
            "    \\begin{{tikzpicture}}\n      \\node[anchor=south west, inner sep=0] (picture) at (0,0) {{{picture}}};\n      \\begin{{scope}}[x={{(picture.south east)}}, y={{(picture.north west)}}, overlay]\n{marks}      \\end{{scope}}\n    \\end{{tikzpicture}}\n"
        )
    }

    fn latex(&self) -> Code {
        let mut lost = Vec::new();
        for panel in &self.panels {
            let ending = std::path::Path::new(&panel.path)
                .extension()
                .map_or(String::new(), |it| {
                    it.to_string_lossy().to_ascii_lowercase()
                });
            if !["png", "jpg", "jpeg", "pdf", "eps"].contains(&ending.as_str()) {
                lost.push(tr!(
                    "LaTeX cannot show {file}: save it as PNG, JPEG or PDF",
                    file = panel
                        .path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                ));
            }
        }
        let mut needs = vec![Need::package("graphicx")];
        let width = self.width();
        let mut body = String::new();
        if let [panel] = self.panels.as_slice() {
            body += &format!("  \\begin{{minipage}}{{{}\\linewidth}}\n", number(width));
            body += &Self::latex_panel(panel, &mut needs);
            body += "  \\end{minipage}\n";
        } else {
            add(&mut needs, Need::package("subcaption"));
            let columns = self.columns() as usize;
            // A little room between the pictures of a row.
            let each = width / columns as f32 - 0.02;
            for (index, panel) in self.panels.iter().enumerate() {
                if index > 0 {
                    body += if index % columns == 0 {
                        "\n  \\par\\medskip\n"
                    } else {
                        "\\hfill\n"
                    };
                }
                body += &format!(
                    "  \\begin{{subfigure}}[b]{{{}\\linewidth}}\n    \\centering\n",
                    number(each)
                );
                body += &Self::latex_panel(panel, &mut needs);
                if !panel.caption.is_empty() {
                    body += &format!("    \\caption{{{}}}\n", escape_latex(&panel.caption));
                }
                if !panel.label.is_empty() {
                    body += &format!("    \\label{{{}}}\n", panel.label);
                }
                body += "  \\end{subfigure}";
            }
            body += "\n";
            if width < 1.0 {
                body = format!(
                    "  \\begin{{minipage}}{{{}\\linewidth}}\n{body}  \\end{{minipage}}\n",
                    number(width)
                );
            }
        }
        let text = if self.caption.is_empty() && self.label.is_empty() {
            format!("\\begin{{center}}\n{body}\\end{{center}}\n")
        } else {
            let mut float = String::from("\\begin{figure}[htbp]\n  \\centering\n");
            float += &body;
            if !self.caption.is_empty() {
                float += &format!("  \\caption{{{}}}\n", escape_latex(&self.caption));
            }
            if !self.label.is_empty() {
                float += &format!("  \\label{{{}}}\n", self.label);
            }
            float + "\\end{figure}\n"
        };
        Code { text, needs, lost }
    }
}

impl Creator for Figure {
    const KIND: &'static str = "figure";

    fn name() -> &'static str {
        tr!("figure creator")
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

    fn four() -> Figure {
        let mut figure = Figure {
            caption: "Four views".into(),
            label: "fig:views".into(),
            ..Figure::default()
        };
        for name in ["north", "east", "south", "west"] {
            let mut panel = Panel::new(&format!("../../pictures/{name}.png"));
            panel.caption = name.into();
            panel.label = format!("fig:{name}");
            figure.panels.push(panel);
        }
        figure.panels[1].crop = Crop {
            left: 0.1,
            top: 0.2,
            right: 0.0,
            bottom: 0.05,
        };
        figure.panels[2].marks = vec![
            Mark::Arrow {
                from: [0.1, 0.1],
                to: [0.5, 0.5],
                color: None,
            },
            Mark::Text {
                at: [0.7, 0.2],
                text: "Here & there".into(),
                color: Some("#0000ff".into()),
            },
        ];
        figure
    }

    #[test]
    fn four_pictures_in_two_rows_in_latex() {
        let code = four().write(Language::Latex);
        let text = &code.text;
        assert_eq!(
            text.matches("\\begin{subfigure}[b]{0.48\\linewidth}")
                .count(),
            4
        );
        assert_eq!(text.matches("\\par\\medskip").count(), 1, "{text}");
        assert!(text.contains("{pictures/north.png}"), "{text}");
        assert!(text.contains(
            "\\adjincludegraphics[trim={{0.1\\width} {0.05\\height} {0\\width} {0.2\\height}}, clip, width=\\linewidth]{pictures/east.png}"
        ), "{text}");
        assert!(text.contains("\\draw[->, >=stealth, line width=1.5pt, color={rgb,255:red,214;green,39;blue,40}] (0.1, 0.9) -- (0.5, 0.5);"), "{text}");
        assert!(text.contains("{Here \\& there}"), "{text}");
        assert!(text.contains("\\label{fig:west}"));
        assert!(text.ends_with("  \\caption{Four views}\n  \\label{fig:views}\n\\end{figure}\n"));
        let names: Vec<_> = code
            .needs
            .iter()
            .filter_map(|it| match it {
                Need::Package { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["graphicx", "subcaption", "adjustbox", "tikz"]);
    }

    #[test]
    fn four_pictures_in_two_rows_in_typst() {
        let code = four().write(Language::Typst);
        let text = &code.text;
        assert!(text.starts_with("// A picture cropped"));
        assert!(text.contains("columns: (1fr, 1fr)"), "{text}");
        assert!(
            text.contains("ream-panel(\"../../pictures/east.png\", crop: (0.1, 0.2, 0, 0.05))"),
            "{text}"
        );
        assert!(text.contains("marks: (ream-arrow((0.1, 0.1), (0.5, 0.5), rgb(214, 39, 40)), ream-text((0.7, 0.2), [Here & there], rgb(0, 0, 255)),)"), "{text}");
        assert!(
            text.contains(
                "kind: \"subfigure\", supplement: [], numbering: ream-part) <fig:north>]"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("  caption: [Four views],\n) <fig:views>\n"),
            "{text}"
        );
        assert!(code.needs.is_empty());
    }

    #[test]
    fn one_picture_is_no_grid() {
        let figure = Figure {
            panels: vec![Panel::new("a.png")],
            width: 0.5,
            ..Figure::default()
        };
        let latex = figure.write(Language::Latex).text;
        assert!(
            latex.starts_with("\\begin{center}\n  \\begin{minipage}{0.5\\linewidth}"),
            "{latex}"
        );
        assert!(!latex.contains("subfigure"));
        let typst = figure.write(Language::Typst).text;
        assert!(
            typst.contains("#align(center, block(width: 50%, ream-panel(\"a.png\")))"),
            "{typst}"
        );
    }

    #[test]
    fn latex_says_which_pictures_it_cannot_show() {
        let figure = Figure {
            panels: vec![Panel::new("a/b.svg"), Panel::new("/home/c.PNG")],
            ..Figure::default()
        };
        let code = figure.write(Language::Latex);
        assert_eq!(code.lost.len(), 1);
        assert!(code.lost[0].contains("b.svg"), "{:?}", code.lost);
        assert!(code.text.contains("{/home/c.PNG}"), "{}", code.text);
        assert!(figure.write(Language::Typst).lost.is_empty());
    }

    #[test]
    fn crops_stay_within_reason() {
        let crop = Crop {
            left: 0.9,
            top: -1.0,
            right: f32::NAN,
            bottom: 0.2,
        }
        .sane();
        assert_eq!(
            (crop.left, crop.top, crop.right, crop.bottom),
            (0.45, 0.0, 0.0, 0.2)
        );
    }

    #[test]
    fn little_files_open() {
        let figure: Figure = serde_json::from_str(r#"{"panels":[{"path":"a.png"}]}"#).unwrap();
        assert_eq!(figure.columns, 2);
        assert_eq!(figure.width, 1.0);
        assert_eq!(figure.panels[0].crop, Crop::default());
    }
}
