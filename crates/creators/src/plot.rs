//! Plots: lines, points, bars and histograms from columns of a CSV file
//! or from a formula. LaTeX gets pgfplots, Typst gets Lilaq. Files are
//! read when the document compiles, so a plot follows its data.

use serde::{Deserialize, Serialize};

use crate::{
    Code, Creator, FOLDER, Language, Need,
    diagram::with_formulas,
    formula::Formula,
    table::{add, escape_latex, escape_typst, indent, is_typst_label},
};

/// The version of Lilaq that plots are written for.
pub const LILAQ: &str = "0.7.0";
/// Old enough for the TeX Live of RHEL 9, new enough for good labels.
const COMPAT: &str = "compat=1.16";
/// The folder of created plots, in which their paths start.
const PLOTS: &str = "plots";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Line,
    /// Points without a line.
    Points,
    /// A line with a mark at each point.
    Both,
    Bars,
    /// Bars that count how many values fall in each of `bins` ranges.
    Histogram,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Points,
        Self::Both,
        Self::Bars,
        Self::Histogram,
    ];
}

/// What marks each point of a line or of points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Circle,
    Square,
    Triangle,
    Diamond,
    Cross,
    Plus,
    Star,
}

impl Mark {
    pub const ALL: [Self; 7] = [
        Self::Circle,
        Self::Square,
        Self::Triangle,
        Self::Diamond,
        Self::Cross,
        Self::Plus,
        Self::Star,
    ];

    fn typst(self) -> &'static str {
        match self {
            Self::Circle => "o",
            Self::Square => "s",
            Self::Triangle => "^",
            Self::Diamond => "d",
            Self::Cross => "x",
            Self::Plus => "+",
            Self::Star => "star",
        }
    }

    fn latex(self) -> &'static str {
        match self {
            Self::Circle => "*",
            Self::Square => "square*",
            Self::Triangle => "triangle*",
            Self::Diamond => "diamond*",
            Self::Cross => "x",
            Self::Plus => "+",
            Self::Star => "star",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDotted,
}

impl LineStyle {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Dashed, Self::Dotted, Self::DashDotted];
}

/// How a line or points look, past their colour. What is not set is as the
/// package draws it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// Of the marks, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_size: Option<f32>,
    /// Of the line, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_width: Option<f32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub line_style: LineStyle,
    /// A smooth curve through the points, rather than straight pieces.
    #[serde(default, skip_serializing_if = "is_default")]
    pub smooth: bool,
}

impl Look {
    /// Lilaq's settings for it, for a series of `kind`.
    fn typst(&self, kind: Kind) -> Vec<String> {
        let mut style = Vec::new();
        let has_marks = matches!(kind, Kind::Points | Kind::Both);
        let has_line = matches!(kind, Kind::Line | Kind::Both);
        if has_marks {
            if let Some(mark) = self.mark {
                style.push(format!("mark: \"{}\"", mark.typst()));
            }
            if let Some(size) = positive(self.mark_size) {
                style.push(format!("mark-size: {}pt", number(size)));
            }
        }
        if has_line {
            let mut stroke = Vec::new();
            if let Some(width) = positive(self.line_width) {
                stroke.push(format!("thickness: {}pt", number(width)));
            }
            let dash = match self.line_style {
                LineStyle::Solid => None,
                LineStyle::Dashed => Some("dashed"),
                LineStyle::Dotted => Some("dotted"),
                LineStyle::DashDotted => Some("dash-dotted"),
            };
            if let Some(dash) = dash {
                stroke.push(format!("dash: \"{dash}\""));
            }
            if !stroke.is_empty() {
                style.push(format!("stroke: ({})", stroke.join(", ")));
            }
            if self.smooth {
                style.push("smooth: true".into());
            }
        }
        style
    }

    /// The pgfplots options for it, for a series of `kind`.
    fn latex(&self, kind: Kind) -> Vec<String> {
        let mut style = Vec::new();
        let has_marks = matches!(kind, Kind::Points | Kind::Both);
        let has_line = matches!(kind, Kind::Line | Kind::Both);
        if has_marks {
            if let Some(mark) = self.mark {
                style.push(format!("mark={}", mark.latex()));
            }
            // pgfplots measures from the middle, Lilaq across.
            if let Some(size) = positive(self.mark_size) {
                style.push(format!("mark size={}pt", number(size / 2.0)));
            }
        }
        if has_line {
            if let Some(width) = positive(self.line_width) {
                style.push(format!("line width={}pt", number(width)));
            }
            match self.line_style {
                LineStyle::Solid => {}
                LineStyle::Dashed => style.push("dashed".into()),
                LineStyle::Dotted => style.push("dotted".into()),
                LineStyle::DashDotted => style.push("dashdotted".into()),
            }
            if self.smooth {
                style.push("smooth".into());
            }
        }
        // Marks keep their own outline, not the dashes of the line.
        if has_marks && self.line_style != LineStyle::Solid {
            style.push("mark options={solid}".into());
        }
        style
    }
}

/// A size that can be drawn: above nothing, and not absurd.
fn positive(value: Option<f32>) -> Option<f64> {
    value
        .filter(|it| it.is_finite() && *it > 0.0)
        .map(|it| f64::from(it.min(100.0)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "type")]
pub enum Data {
    /// Columns of a CSV file, counted from 0, whose path is relative to
    /// the plot's file.
    File {
        path: String,
        x: usize,
        y: usize,
        /// A column of errors in y, to draw as error bars.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<usize>,
        /// The first row names the columns.
        #[serde(default)]
        header: bool,
        /// What separates the columns: a comma, a semicolon or a tab.
        #[serde(default = "comma", skip_serializing_if = "is_comma")]
        delimiter: char,
    },
    Formula {
        formula: String,
        from: f64,
        to: f64,
        #[serde(default = "samples")]
        samples: u32,
    },
}

fn comma() -> char {
    ','
}

fn is_comma(it: &char) -> bool {
    *it == ','
}

fn samples() -> u32 {
    100
}

fn ten() -> u32 {
    10
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: Kind,
    pub data: Data,
    /// Its name in the legend; the legend shows when one has a name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Six hexadecimal digits; else the next colour of the cycle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default = "ten")]
    pub bins: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub look: Look,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Range {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plot {
    #[serde(default)]
    pub series: Vec<Series>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y_label: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub x_log: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub y_log: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub x_range: Range,
    #[serde(default, skip_serializing_if = "is_default")]
    pub y_range: Range,
    /// Centimetres.
    #[serde(default = "width")]
    pub width: f32,
    #[serde(default = "height")]
    pub height: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

fn width() -> f32 {
    8.0
}

fn height() -> f32 {
    5.5
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Default for Plot {
    fn default() -> Self {
        Self {
            series: Vec::new(),
            title: String::new(),
            x_label: String::new(),
            y_label: String::new(),
            x_log: false,
            y_log: false,
            x_range: Range::default(),
            y_range: Range::default(),
            width: width(),
            height: height(),
            caption: String::new(),
            label: String::new(),
        }
    }
}

impl Series {
    pub fn formula(formula: &str, from: f64, to: f64) -> Self {
        Self {
            kind: Kind::Line,
            data: Data::Formula {
                formula: formula.to_owned(),
                from,
                to,
                samples: samples(),
            },
            label: String::new(),
            color: None,
            bins: ten(),
            look: Look::default(),
        }
    }
}

/// Text in which formulas between dollars stay.
fn typst_text(text: &str) -> String {
    with_formulas(text.trim(), escape_typst)
}

fn latex_text(text: &str) -> String {
    with_formulas(text.trim(), escape_latex)
}

/// A number as both languages read it.
fn number(value: f64) -> String {
    if value.is_finite() {
        let text = format!("{value}");
        if text.len() > 14 {
            format!("{value:e}")
        } else {
            text
        }
    } else {
        "0".into()
    }
}

/// Six hexadecimal digits, or nothing.
fn color(it: &Option<String>) -> Option<String> {
    let hex = it
        .as_deref()?
        .trim()
        .trim_start_matches('#')
        .to_ascii_lowercase();
    (hex.len() == 6 && hex.chars().all(|it| it.is_ascii_hexdigit())).then_some(hex)
}

/// Escapes a path for a TeX argument; LaTeX cannot read some names at all.
fn latex_path(path: &str) -> String {
    path.replace('\\', "/")
}

impl Plot {
    /// The sizes, within reason.
    pub fn size(&self) -> (f32, f32) {
        let sane = |it: f32, default: f32| {
            if it.is_finite() && it >= 2.0 {
                it.min(40.0)
            } else {
                default
            }
        };
        (sane(self.width, width()), sane(self.height, height()))
    }

    /// Whether the legend is shown: when a series has a name.
    pub fn has_legend(&self) -> bool {
        self.series.iter().any(|it| !it.label.trim().is_empty())
    }

    fn typst(&self) -> Code {
        let mut lost = Vec::new();
        let mut before = Vec::new();
        let mut settings = Vec::new();
        let (width, height) = self.size();
        settings.push(format!("width: {}cm", crate::table::number(width)));
        settings.push(format!("height: {}cm", crate::table::number(height)));
        if !self.title.trim().is_empty() {
            settings.push(format!("title: [{}]", typst_text(&self.title)));
        }
        if !self.x_label.trim().is_empty() {
            settings.push(format!("xlabel: [{}]", typst_text(&self.x_label)));
        }
        if !self.y_label.trim().is_empty() {
            settings.push(format!("ylabel: [{}]", typst_text(&self.y_label)));
        }
        if self.x_log {
            settings.push("xscale: \"log\"".into());
        }
        if self.y_log {
            settings.push("yscale: \"log\"".into());
        }
        let limits = |range: &Range| {
            let end = |it: Option<f64>| it.map_or("auto".to_owned(), number);
            format!("({}, {})", end(range.min), end(range.max))
        };
        if self.x_range != Range::default() {
            settings.push(format!("xlim: {}", limits(&self.x_range)));
        }
        if self.y_range != Range::default() {
            settings.push(format!("ylim: {}", limits(&self.y_range)));
        }
        if self.has_legend() {
            settings.push("legend: (position: top + left)".into());
        }
        let mut plots = Vec::new();
        for (index, series) in self.series.iter().enumerate() {
            let name = format!("data-{}", index + 1);
            let mut style = Vec::new();
            if !series.label.trim().is_empty() {
                style.push(format!("label: [{}]", typst_text(&series.label)));
            }
            if let Some(hex) = color(&series.color) {
                // Bars are filled; lines and points have a colour.
                let key = match series.kind {
                    Kind::Bars | Kind::Histogram => "fill",
                    _ => "color",
                };
                style.push(format!("{key}: rgb(\"#{hex}\")"));
            }
            let (xs, ys, error) = match &series.data {
                Data::File {
                    path,
                    x,
                    y,
                    error,
                    header,
                    delimiter,
                } => {
                    let delimiter = match delimiter {
                        ';' => ", delimiter: \";\"",
                        '\t' => ", delimiter: \"\\t\"",
                        _ => "",
                    };
                    let needed = [Some(*x), Some(*y), *error];
                    let filled = needed
                        .iter()
                        .flatten()
                        .map(|it| format!("row.at({it}, default: \"\").trim() != \"\""))
                        .collect::<Vec<_>>()
                        .join(" and ");
                    let skip = if *header { ".slice(1)" } else { "" };
                    before.push(format!(
                        "#let {name} = csv(\"{}\"{delimiter}){skip}.filter(row => {filled})",
                        path.replace('\\', "/").replace('"', "\\\"")
                    ));
                    let column = |it: usize| format!("{name}.map(row => float(row.at({it})))");
                    (column(*x), column(*y), error.map(column))
                }
                Data::Formula {
                    formula,
                    from,
                    to,
                    samples,
                } => match Formula::parse(formula) {
                    Ok(formula) => {
                        let samples = (*samples).clamp(2, 10_000);
                        let xs = format!(
                            "lilaq.linspace({}, {}, num: {samples})",
                            number(*from),
                            number(*to)
                        );
                        let ys = format!("x => {}", formula.typst());
                        (xs, ys, None)
                    }
                    Err(error) => {
                        lost.push(error.to_string());
                        continue;
                    }
                },
            };
            style.extend(series.look.typst(series.kind));
            let line = match series.kind {
                Kind::Line => {
                    style.push("mark: none".into());
                    if let Some(error) = &error {
                        style.push(format!("yerr: {error}"));
                    }
                    format!("lilaq.plot({xs}, {ys}, {})", style.join(", "))
                }
                Kind::Both => {
                    if let Some(error) = &error {
                        style.push(format!("yerr: {error}"));
                    }
                    format!("lilaq.plot({xs}, {ys}, {})", style.join(", "))
                }
                Kind::Points => {
                    if let Some(error) = &error {
                        style.push(format!("yerr: {error}"));
                    }
                    style.push("stroke: none".into());
                    format!("lilaq.plot({xs}, {ys}, {})", style.join(", "))
                }
                Kind::Bars => format!("lilaq.bar({xs}, {ys}, {})", style.join(", ")),
                Kind::Histogram => {
                    // Lilaq has no histograms: the bins are counted here.
                    let bins = series.bins.clamp(1, 500);
                    let values = if matches!(series.data, Data::File { .. }) {
                        ys.clone()
                    } else {
                        format!("{xs}.map({ys})")
                    };
                    before.push(format!(
                        "#let {name}-bins = {{\n  let values = {values}\n  let (low, high) = (calc.min(..values), calc.max(..values))\n  let step = if high > low {{ (high - low) / {bins} }} else {{ 1 }}\n  let counts = range({bins}).map(i => values.filter(v => calc.min(int((v - low) / step), {}) == i).len())\n  (range({bins}).map(i => low + (i + 0.5) * step), counts, step)\n}}",
                        bins - 1
                    ));
                    style.push(format!("width: {name}-bins.at(2)"));
                    format!(
                        "lilaq.bar({name}-bins.at(0), {name}-bins.at(1), {})",
                        style.join(", ")
                    )
                }
            };
            plots.push(line.replace(", )", ")"));
        }
        let mut lines: Vec<String> = settings.into_iter().map(|it| format!("{it},")).collect();
        lines.extend(plots.into_iter().map(|it| format!("{it},")));
        let diagram = format!(
            "lilaq.diagram(\n{}\n)",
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
        let body = if self.caption.is_empty() && label.is_none() {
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
        let before = before
            .iter()
            .map(|it| format!("{it}\n"))
            .collect::<String>();
        Code {
            text: format!("{before}{body}"),
            needs: vec![Need::Typst {
                name: "lilaq".into(),
                version: LILAQ.into(),
            }],
            lost,
        }
    }

    fn latex(&self) -> Code {
        let mut lost = Vec::new();
        let mut needs = vec![
            Need::package("pgfplots"),
            Need::Library {
                command: "pgfplotsset".into(),
                name: COMPAT.into(),
            },
        ];
        let (width, height) = self.size();
        let mut options = vec![
            format!("width={}cm", crate::table::number(width)),
            format!("height={}cm", crate::table::number(height)),
        ];
        if !self.title.trim().is_empty() {
            options.push(format!("title={{{}}}", latex_text(&self.title)));
        }
        if !self.x_label.trim().is_empty() {
            options.push(format!("xlabel={{{}}}", latex_text(&self.x_label)));
        }
        if !self.y_label.trim().is_empty() {
            options.push(format!("ylabel={{{}}}", latex_text(&self.y_label)));
        }
        if self.x_log {
            options.push("xmode=log".into());
        }
        if self.y_log {
            options.push("ymode=log".into());
        }
        for (axis, range) in [("x", &self.x_range), ("y", &self.y_range)] {
            if let Some(min) = range.min {
                options.push(format!("{axis}min={}", number(min)));
            }
            if let Some(max) = range.max {
                options.push(format!("{axis}max={}", number(max)));
            }
        }
        if self.has_legend() {
            options.push("legend pos=north west".into());
        }
        let mut plots = String::new();
        for series in &self.series {
            let mut style = Vec::new();
            match series.kind {
                Kind::Line => style.push("mark=none".to_owned()),
                Kind::Points => style.push("only marks".to_owned()),
                Kind::Both => {}
                Kind::Bars => style.push("ybar, mark=none".to_owned()),
                Kind::Histogram => {
                    add(
                        &mut needs,
                        Need::Library {
                            command: "usepgfplotslibrary".into(),
                            name: "statistics".into(),
                        },
                    );
                    let mut hist = vec![format!("bins={}", series.bins.clamp(1, 500))];
                    // Else pgfplots spreads the bins over the domain of a
                    // formula, not over its values as Typst does.
                    if let Some((low, high)) = formula_range(&series.data) {
                        hist.push(format!(
                            "data min={}, data max={}",
                            number(low),
                            number(high)
                        ));
                    }
                    style.push(format!("hist={{{}}}, mark=none", hist.join(", ")));
                }
            }
            style.extend(series.look.latex(series.kind));
            if let Some(hex) = color(&series.color) {
                let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0);
                style.push(format!(
                    "color={{rgb,255:red,{};green,{};blue,{}}}",
                    channel(0),
                    channel(2),
                    channel(4)
                ));
            }
            // Filled with the colour of the line, as Lilaq does.
            if matches!(series.kind, Kind::Bars | Kind::Histogram) {
                style.push("fill".into());
            }
            let source = match &series.data {
                Data::File {
                    path,
                    x,
                    y,
                    error,
                    header,
                    delimiter,
                } => {
                    let separator = match delimiter {
                        ';' => "semicolon",
                        '\t' => "tab",
                        _ => "comma",
                    };
                    let mut table = vec![format!("col sep={separator}")];
                    if !header {
                        table.push("header=false".into());
                    }
                    if series.kind == Kind::Histogram {
                        table.push(format!("y index={y}"));
                    } else {
                        table.push(format!("x index={x}"));
                        table.push(format!("y index={y}"));
                        if let Some(error) = error {
                            table.push(format!("y error index={error}"));
                        }
                    }
                    // LaTeX reads from the folder of the main file, which
                    // holds the folder of created files.
                    let from_main = join(&format!("{FOLDER}/{PLOTS}"), path);
                    format!("table[{}] {{{}}}", table.join(", "), latex_path(&from_main))
                }
                Data::Formula {
                    formula,
                    from,
                    to,
                    samples,
                } => match Formula::parse(formula) {
                    Ok(formula) => {
                        style.push(format!("domain={}:{}", number(*from), number(*to)));
                        style.push(format!("samples={}", (*samples).clamp(2, 10_000)));
                        format!("{{{}}}", formula.pgfplots())
                    }
                    Err(error) => {
                        lost.push(error.to_string());
                        continue;
                    }
                },
            };
            // Keys after this one belong to the error bars.
            if let Data::File { error: Some(_), .. } = &series.data
                && series.kind != Kind::Histogram
            {
                style.push("error bars/.cd, y dir=both, y explicit".into());
            }
            let style = style.join(", ");
            // With +, the colours of the cycle stay.
            plots += &format!("      \\addplot+[{style}] {source};\n");
            if !series.label.trim().is_empty() {
                plots += &format!("      \\addlegendentry{{{}}}\n", latex_text(&series.label));
            }
        }
        let picture = format!(
            "  \\begin{{tikzpicture}}\n    \\begin{{axis}}[{}]\n{}    \\end{{axis}}\n  \\end{{tikzpicture}}\n",
            options.join(", "),
            plots
        );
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
        Code { text, needs, lost }
    }
}

/// The lowest and highest value of a formula at its samples.
fn formula_range(data: &Data) -> Option<(f64, f64)> {
    let Data::Formula {
        formula,
        from,
        to,
        samples,
    } = data
    else {
        return None;
    };
    let formula = Formula::parse(formula).ok()?;
    let samples = (*samples).clamp(2, 10_000);
    let values = (0..samples)
        .map(|at| formula.at(from + (to - from) * f64::from(at) / f64::from(samples - 1)))
        .filter(|it| it.is_finite());
    let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
        (low.min(it), high.max(it))
    });
    (low <= high).then_some((low, high))
}

/// `path`, relative to `folder`, as a path from where `folder` is; `..`
/// is taken away where it can be.
fn join(folder: &str, path: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|it| !it.is_empty()).collect();
    let path = path.replace('\\', "/");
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

impl Creator for Plot {
    const KIND: &'static str = "plot";

    fn name() -> &'static str {
        tr!("plot creator")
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

    fn file(kind: Kind) -> Series {
        Series {
            kind,
            data: Data::File {
                path: "../../data.csv".into(),
                x: 0,
                y: 1,
                error: None,
                header: true,
                delimiter: ',',
            },
            label: String::new(),
            color: None,
            bins: 10,
            look: Look::default(),
        }
    }

    #[test]
    fn paths_are_found_from_the_main_file_in_latex() {
        assert_eq!(join("created/plots", "../../data.csv"), "data.csv");
        assert_eq!(join("created/plots", "../../../up.csv"), "../up.csv");
        assert_eq!(join("created/plots", "here.csv"), "created/plots/here.csv");
        let plot = Plot {
            series: vec![file(Kind::Line)],
            ..Plot::default()
        };
        let latex = plot.write(Language::Latex);
        assert!(
            latex
                .text
                .contains("table[col sep=comma, x index=0, y index=1] {data.csv}"),
            "{}",
            latex.text
        );
        let typst = plot.write(Language::Typst).text;
        assert!(
            typst.contains("csv(\"../../data.csv\").slice(1)"),
            "{typst}"
        );
    }

    #[test]
    fn histograms_load_their_library_only_when_there() {
        let mut plot = Plot {
            series: vec![file(Kind::Bars)],
            ..Plot::default()
        };
        let statistics = |plot: &Plot| {
            plot.write(Language::Latex)
                .needs
                .iter()
                .any(|it| matches!(it, Need::Library { name, .. } if name == "statistics"))
        };
        assert!(!statistics(&plot));
        plot.series.push(file(Kind::Histogram));
        assert!(statistics(&plot));
        assert!(plot.write(Language::Typst).text.contains("data-2-bins"));
    }

    #[test]
    fn wrong_formulas_are_said_and_left_out() {
        let plot = Plot {
            series: vec![
                Series::formula("x +", 0.0, 1.0),
                Series::formula("x^2", 0.0, 1.0),
            ],
            ..Plot::default()
        };
        for language in [Language::Latex, Language::Typst] {
            let code = plot.write(language);
            assert_eq!(code.lost.len(), 1, "{code:?}");
            assert_eq!(
                code.text.matches("x^2").count() + code.text.matches("calc.pow").count(),
                1
            );
        }
    }

    #[test]
    fn marks_and_lines_look_as_chosen() {
        let look = Look {
            mark: Some(Mark::Diamond),
            mark_size: Some(6.0),
            line_width: Some(1.5),
            line_style: LineStyle::Dashed,
            smooth: true,
        };
        let mut both = Series::formula("x", 0.0, 1.0);
        both.kind = Kind::Both;
        both.look = look.clone();
        let plot = Plot {
            series: vec![both.clone()],
            ..Plot::default()
        };
        let typst = plot.write(Language::Typst).text;
        for part in [
            "mark: \"d\"",
            "mark-size: 6pt",
            "stroke: (thickness: 1.5pt, dash: \"dashed\")",
            "smooth: true",
        ] {
            assert!(typst.contains(part), "{part} in {typst}");
        }
        let latex = plot.write(Language::Latex).text;
        for part in [
            "mark=diamond*",
            "mark size=3pt",
            "line width=1.5pt",
            "dashed",
            "smooth",
            "mark options={solid}",
        ] {
            assert!(latex.contains(part), "{part} in {latex}");
        }

        // Points have no line, a line no marks.
        let mut points = both.clone();
        points.kind = Kind::Points;
        let plot = Plot {
            series: vec![points],
            ..Plot::default()
        };
        let typst = plot.write(Language::Typst).text;
        assert!(
            typst.contains("mark: \"d\"") && !typst.contains("thickness"),
            "{typst}"
        );
        let mut line = both;
        line.kind = Kind::Line;
        let plot = Plot {
            series: vec![line],
            ..Plot::default()
        };
        let latex = plot.write(Language::Latex).text;
        assert!(
            latex.contains("line width") && !latex.contains("diamond"),
            "{latex}"
        );

        // Nothing chosen writes nothing new, and old files read the same.
        let plain = Plot {
            series: vec![Series::formula("x", 0.0, 1.0)],
            ..Plot::default()
        };
        assert!(!serde_json::to_string(&plain).unwrap().contains("look"));
        assert!(!plain.write(Language::Typst).text.contains("stroke:"));
    }

    #[test]
    fn files_with_little_in_them_open() {
        let plot: Plot = serde_json::from_str(
            r#"{"series":[{"data":{"type":"formula","formula":"x","from":0,"to":1}}]}"#,
        )
        .unwrap();
        assert_eq!(plot.size(), (8.0, 5.5));
        assert_eq!(plot.series[0].bins, 10);
        let Data::Formula { samples, .. } = plot.series[0].data else {
            panic!("not a formula");
        };
        assert_eq!(samples, 100);
    }
}
