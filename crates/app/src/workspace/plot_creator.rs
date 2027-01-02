//! The plot creator: lines, points, bars and histograms from a formula or
//! from columns of a CSV file, with a preview from the Typst code. The plot
//! goes into a file of its own under `created/plots`, and reads its data
//! files when the document compiles.

use std::{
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
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, PathPromptOptions, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div, img,
    prelude::FluentBuilder as _,
    px, rgb,
};
use ream_creators::{
    Creator as _, Language,
    plot::{Data, Kind, LILAQ, LineStyle, Look, Mark, Plot, Range, Series},
};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, finishing, group, toolbar},
    table_creator::{ChangedByHand, creator_language, name_from, relative},
};
use crate::preview::to_image;

/// The folder for created plots, in the folder of the main file.
pub(super) const FOLDER: &str = "created/plots";
const PREVIEW_DELAY: Duration = Duration::from_millis(300);
/// Colours that read well on paper, as Lilaq's and pgfplots' first ones.
const COLORS: [(&str, u32); 5] = [
    (tr_mark!("Blue"), 0x1f77b4),
    (tr_mark!("Orange"), 0xff7f0e),
    (tr_mark!("Green"), 0x2ca02c),
    (tr_mark!("Red"), 0xd62728),
    (tr_mark!("Purple"), 0x9467bd),
];

/// A series in the window, with the fields that edit it.
struct Row {
    /// Its file, if any, has a full path while it is edited.
    series: Series,
    /// Names of the columns of its file.
    columns: Vec<String>,
    formula: Entity<InputState>,
    from: Entity<InputState>,
    to: Entity<InputState>,
    label: Entity<InputState>,
    bins: Entity<InputState>,
    mark_size: Entity<InputState>,
    line_width: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(super) struct PlotCreator {
    rows: Vec<Row>,
    title: Entity<InputState>,
    x_label: Entity<InputState>,
    y_label: Entity<InputState>,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    x_min: Entity<InputState>,
    x_max: Entity<InputState>,
    y_min: Entity<InputState>,
    y_max: Entity<InputState>,
    width: Entity<InputState>,
    height: Entity<InputState>,
    x_log: bool,
    y_log: bool,
    advanced: bool,
    /// The next row gets an id that no other row had, for its buttons.
    next_id: usize,
    ids: Vec<usize>,
    preview: Option<Arc<RenderImage>>,
    code: SharedString,
    lost: Vec<String>,
    pub(super) problem: Option<SharedString>,
    overwrites_changes: bool,
    language: Language,
    compiler: Arc<Mutex<Option<Compiler>>>,
    /// Where the preview compiles, with copies of the data files.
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

fn number_text(it: Option<f64>) -> String {
    it.map_or(String::new(), |it| it.to_string())
}

/// A number as typed, with a point or a comma.
fn parse(text: &str) -> Option<f64> {
    let it: f64 = text.trim().replace(',', ".").parse().ok()?;
    it.is_finite().then_some(it)
}

impl PlotCreator {
    pub(super) fn new(
        plot: &Plot,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = input(&plot.title, tr!("Title"), window, cx);
        let x_label = input(&plot.x_label, tr!("Such as Time (s)"), window, cx);
        let y_label = input(&plot.y_label, tr!("Such as Speed (m/s)"), window, cx);
        let caption = input(&plot.caption, tr!("Such as “Speed over time”"), window, cx);
        let label = input(&plot.label, tr!("Such as fig:speed"), window, cx);
        let x_min = input(&number_text(plot.x_range.min), tr!("auto"), window, cx);
        let x_max = input(&number_text(plot.x_range.max), tr!("auto"), window, cx);
        let y_min = input(&number_text(plot.y_range.min), tr!("auto"), window, cx);
        let y_max = input(&number_text(plot.y_range.max), tr!("auto"), window, cx);
        let (width, height) = plot.size();
        let width = input(&width.to_string(), "8", window, cx);
        let height = input(&height.to_string(), "5.5", window, cx);
        let mut subscriptions = Vec::new();
        for it in [
            &title, &x_label, &y_label, &caption, &label, &x_min, &x_max, &y_min, &y_max, &width,
            &height,
        ] {
            subscriptions.push(Self::follow(it, window, cx));
        }
        let mut creator = Self {
            rows: Vec::new(),
            title,
            x_label,
            y_label,
            caption,
            label,
            x_min,
            x_max,
            y_min,
            y_max,
            width,
            height,
            x_log: plot.x_log,
            y_log: plot.y_log,
            advanced: false,
            next_id: 0,
            ids: Vec::new(),
            preview: None,
            code: SharedString::default(),
            lost: Vec::new(),
            problem: None,
            overwrites_changes: false,
            language,
            compiler: Arc::default(),
            scratch: Arc::new(tempfile::Builder::new().prefix("ream-plot-").tempdir().ok()),
            previewing: None,
            _subscriptions: subscriptions,
        };
        for series in &plot.series {
            let columns = match &series.data {
                Data::File { path, .. } => {
                    columns_of(Path::new(path)).map_or(Vec::new(), |it| it.0)
                }
                Data::Formula { .. } => Vec::new(),
            };
            creator.add_row(series.clone(), columns, window, cx);
        }
        creator.advanced = is_advanced(plot);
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

    fn add_row(
        &mut self,
        series: Series,
        columns: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (formula, from, to) = match &series.data {
            Data::Formula {
                formula, from, to, ..
            } => (formula.clone(), from.to_string(), to.to_string()),
            Data::File { .. } => (String::new(), String::new(), String::new()),
        };
        let formula = input(&formula, tr!("Such as 2x^2 + sin(x)"), window, cx);
        let from = input(&from, "0", window, cx);
        let to = input(&to, "10", window, cx);
        let label = input(&series.label, tr!("Name in the legend"), window, cx);
        let bins = input(&series.bins.to_string(), "10", window, cx);
        let size = |it: Option<f32>| it.map_or(String::new(), |it| it.to_string());
        let mark_size = input(&size(series.look.mark_size), tr!("as usual"), window, cx);
        let line_width = input(&size(series.look.line_width), tr!("as usual"), window, cx);
        let fields = [&formula, &from, &to, &label, &bins, &mark_size, &line_width];
        let mut subscriptions: Vec<_> = fields
            .into_iter()
            .map(|it| Self::follow(it, window, cx))
            .collect();
        subscriptions.push(cx.subscribe_in(
            &formula,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter {
                    secondary: false, ..
                } = event
                {
                    this.next_formula(input, window, cx);
                }
            },
        ));
        self.rows.push(Row {
            series,
            columns,
            formula,
            from,
            to,
            label,
            bins,
            mark_size,
            line_width,
            _subscriptions: subscriptions,
        });
        self.ids.push(self.next_id);
        self.next_id += 1;
    }

    /// Enter in a formula goes to the next one, and after the last one
    /// adds another.
    fn next_formula(
        &mut self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.rows.iter().position(|it| it.formula == *input) else {
            return;
        };
        let is_formula = |row: &Row| matches!(row.series.data, Data::Formula { .. });
        let next = self.rows.iter().skip(at + 1).position(is_formula);
        let next = match next {
            Some(offset) => at + 1 + offset,
            None => {
                self.add_formula(window, cx);
                self.rows.len() - 1
            }
        };
        self.rows[next]
            .formula
            .update(cx, |it, cx| it.focus(window, cx));
    }

    fn add_formula(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_row(Series::formula("x^2", 0.0, 5.0), Vec::new(), window, cx);
        self.refresh(cx);
    }

    fn add_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = answer.await else {
                return;
            };
            let Some(file) = files.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.add_file_at(&file, window, cx))
                .ok();
        })
        .detach();
    }

    /// Plots the first two columns of `file`, or counts the values of its
    /// only one.
    pub(super) fn add_file_at(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match columns_of(file) {
            Ok((columns, header, delimiter)) => {
                let single = columns.len() < 2;
                let series = Series {
                    kind: if single { Kind::Histogram } else { Kind::Line },
                    data: Data::File {
                        path: file.to_string_lossy().into_owned(),
                        x: 0,
                        y: usize::from(!single),
                        error: None,
                        header,
                        delimiter,
                    },
                    label: String::new(),
                    color: None,
                    bins: 10,
                    look: Default::default(),
                };
                if header && !single {
                    // Its columns name the axes, unless they have names.
                    for (input, name) in
                        [(&self.x_label, &columns[0]), (&self.y_label, &columns[1])]
                    {
                        if input.read(cx).value().trim().is_empty() {
                            let name = name.clone();
                            input.update(cx, |it, cx| it.set_value(name, window, cx));
                        }
                    }
                }
                self.problem = None;
                self.add_row(series, columns, window, cx);
            }
            Err(error) => {
                self.problem = Some(
                    tr!(
                        "Nothing imported: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                );
            }
        }
        self.refresh(cx);
    }

    /// The plot as it will be saved, with full paths to its files.
    pub(super) fn plot(&self, cx: &App) -> Plot {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let number = |input: &Entity<InputState>| parse(&text(input));
        let series = self
            .rows
            .iter()
            .map(|row| {
                let mut series = row.series.clone();
                series.label = text(&row.label);
                if let Some(bins) = number(&row.bins) {
                    series.bins = (bins as u32).clamp(1, 500);
                }
                let size = |input| number(input).filter(|it| *it > 0.0).map(|it| it as f32);
                series.look.mark_size = size(&row.mark_size);
                series.look.line_width = size(&row.line_width);
                if let Data::Formula {
                    formula, from, to, ..
                } = &mut series.data
                {
                    *formula = text(&row.formula);
                    *from = number(&row.from).unwrap_or(*from);
                    *to = number(&row.to).unwrap_or(*to);
                }
                series
            })
            .collect();
        let (width, height) = Plot::default().size();
        Plot {
            series,
            title: text(&self.title),
            x_label: text(&self.x_label),
            y_label: text(&self.y_label),
            x_log: self.x_log,
            y_log: self.y_log,
            x_range: Range {
                min: number(&self.x_min),
                max: number(&self.x_max),
            },
            y_range: Range {
                min: number(&self.y_min),
                max: number(&self.y_max),
            },
            width: number(&self.width).map_or(width, |it| it as f32),
            height: number(&self.height).map_or(height, |it| it as f32),
            caption: text(&self.caption),
            label: text(&self.label),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let plot = self.plot(cx);
        let mut shown = plot.clone();
        // The code shows the files as they will be found from the plot.
        for series in &mut shown.series {
            if let Data::File { path, .. } = &mut series.data
                && let Some(name) = Path::new(path).file_name()
            {
                *path = format!("../../{}", name.to_string_lossy());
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
                .background_spawn(async move { preview(&compiler, &scratch, plot) })
                .await;
            this.update(cx, |this, cx| {
                this.preview = image;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

/// The names of the columns of a CSV file, whether its first row names
/// them, and what separates them.
fn columns_of(file: &Path) -> Result<(Vec<String>, bool, char)> {
    let table = crate::table::Table::read(&fs::read(file)?)?;
    let cells = table.cells();
    let first = cells.first().cloned().unwrap_or_default();
    let is_number = |it: &String| it.trim().is_empty() || parse(it).is_some();
    let header = !first.iter().all(is_number);
    let columns = first
        .iter()
        .enumerate()
        .map(|(at, it)| {
            if header && !it.trim().is_empty() {
                it.trim().to_owned()
            } else {
                tr!("Column {n}", n = at + 1)
            }
        })
        .collect();
    Ok((columns, header, table.delimiter()))
}

/// The plot drawn by Typst. Data files are copied next to the code, under
/// names that change with them, as the compiler keeps what it read.
fn preview(
    compiler: &Mutex<Option<Compiler>>,
    scratch: &Option<tempfile::TempDir>,
    mut plot: Plot,
) -> Option<Arc<RenderImage>> {
    let folder = scratch.as_ref()?.path();
    for series in &mut plot.series {
        if let Data::File { path, .. } = &mut series.data {
            let source = PathBuf::from(&*path);
            let meta = fs::metadata(&source).ok()?;
            let mut hasher = DefaultHasher::new();
            (&source, meta.len(), meta.modified().ok()).hash(&mut hasher);
            let name = format!("data-{:x}.csv", hasher.finish());
            let copy = folder.join(&name);
            if !copy.exists() {
                fs::copy(&source, &copy).ok()?;
            }
            *path = name;
        }
    }
    let main = folder.join("plot.typ");
    let mut compiler = compiler.lock().ok()?;
    if compiler.is_none() {
        *compiler = Compiler::new(folder, &main).ok();
    }
    let code = plot.write(Language::Typst).text;
    let text = format!(
        "#import \"@preview/lilaq:{LILAQ}\"\n#set page(width: auto, height: auto, margin: 8pt)\n{code}"
    );
    let output = compiler.as_mut()?.compile(&[(main, text)]);
    let page = render_pages(output.pdf?, 2.0).ok()?.into_iter().next()?;
    Some(to_image(page))
}

/// Whether the plot uses more than the simple options.
fn is_advanced(plot: &Plot) -> bool {
    let default = Plot::default();
    plot.x_log
        || plot.y_log
        || plot.x_range != Range::default()
        || plot.y_range != Range::default()
        || plot.size() != default.size()
        || plot.series.iter().any(|it| {
            it.color.is_some()
                || it.look != Look::default()
                || matches!(it.data, Data::File { error: Some(_), .. })
        })
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Line => tr!("Line"),
        Kind::Points => tr!("Points"),
        Kind::Both => tr!("Line and points"),
        Kind::Bars => tr!("Bars"),
        Kind::Histogram => tr!("Histogram"),
    }
}

fn mark_name(mark: Mark) -> &'static str {
    match mark {
        Mark::Circle => tr!("Circle"),
        Mark::Square => tr!("Square"),
        Mark::Triangle => tr!("Triangle"),
        Mark::Diamond => tr!("Diamond"),
        Mark::Cross => tr!("Cross"),
        Mark::Plus => tr!("Plus"),
        Mark::Star => tr!("Star"),
    }
}

fn mark_icon(mark: Mark) -> IconName {
    match mark {
        Mark::Circle => IconName::Circle,
        Mark::Square => IconName::Square,
        Mark::Triangle => IconName::Triangle,
        Mark::Diamond => IconName::Diamond,
        Mark::Cross => IconName::X,
        Mark::Plus => IconName::Plus,
        Mark::Star => IconName::Star,
    }
}

fn line_style_name(style: LineStyle) -> &'static str {
    match style {
        LineStyle::Solid => tr!("Solid"),
        LineStyle::Dashed => tr!("Dashed"),
        LineStyle::Dotted => tr!("Dotted"),
        LineStyle::DashDotted => tr!("Dash-dot"),
    }
}

fn small(id: impl Into<gpui_kit::ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).small().outline().label(label)
}

impl PlotCreator {
    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row = &self.rows[index];
        let id = self.ids[index];
        let muted = cx.theme().muted_foreground;
        let kinds: Vec<_> = Kind::ALL
            .into_iter()
            .map(|kind| {
                small(
                    SharedString::from(format!("kind-{id}-{kind:?}")),
                    kind_name(kind),
                )
                .small()
                .selected(row.series.kind == kind)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rows[index].series.kind = kind;
                    this.refresh(cx);
                }))
            })
            .collect();
        let mut data = div().flex().flex_wrap().items_center().gap_1();
        match &row.series.data {
            Data::Formula { .. } => {
                data = data
                    .child(div().text_xs().text_color(muted).child("y ="))
                    .child(
                        div()
                            .w(px(220.))
                            .child(Input::new(&row.formula).aria_label(tr!("Formula")).small()),
                    )
                    .child(div().text_xs().text_color(muted).child(tr!("from x =")))
                    .child(
                        div()
                            .w(px(56.))
                            .child(Input::new(&row.from).aria_label(tr!("First x")).small()),
                    )
                    .child(div().text_xs().text_color(muted).child(tr!("to")))
                    .child(
                        div()
                            .w(px(56.))
                            .child(Input::new(&row.to).aria_label(tr!("Last x")).small()),
                    );
            }
            Data::File {
                path, x, y, error, ..
            } => {
                let name = Path::new(path)
                    .file_name()
                    .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                data = data.child(div().text_sm().child(name));
                let is_histogram = row.series.kind == Kind::Histogram;
                let choices = |axis: &'static str, chosen: Option<usize>, none: bool| {
                    let mut buttons: Vec<Button> = Vec::new();
                    if none {
                        buttons.push(
                            small(SharedString::from(format!("{axis}-{id}-none")), tr!("none"))
                                .small()
                                .selected(chosen.is_none()),
                        );
                    }
                    for (at, column) in row.columns.iter().enumerate() {
                        buttons.push(
                            small(
                                SharedString::from(format!("{axis}-{id}-{at}")),
                                column.clone(),
                            )
                            .small()
                            .selected(chosen == Some(at)),
                        );
                    }
                    buttons
                };
                let pick = |axis: &'static str,
                            buttons: Vec<Button>,
                            offset: usize,
                            cx: &mut Context<Self>| {
                    buttons
                        .into_iter()
                        .enumerate()
                        .map(move |(at, button)| {
                            let column = at.checked_sub(offset);
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                if let Data::File { x, y, error, .. } =
                                    &mut this.rows[index].series.data
                                {
                                    match (axis, column) {
                                        ("x", Some(it)) => *x = it,
                                        ("y", Some(it)) => *y = it,
                                        ("error", it) => *error = it,
                                        _ => {}
                                    }
                                }
                                this.refresh(cx);
                            }))
                        })
                        .collect::<Vec<_>>()
                };
                if !is_histogram {
                    let buttons = choices("x", Some(*x), false);
                    data = data
                        .child(div().text_xs().text_color(muted).child("x:"))
                        .children(pick("x", buttons, 0, cx));
                }
                let buttons = choices("y", Some(*y), false);
                data = data
                    .child(div().text_xs().text_color(muted).child(if is_histogram {
                        tr!("values:")
                    } else {
                        "y:"
                    }))
                    .children(pick("y", buttons, 0, cx));
                if self.advanced && !is_histogram {
                    let buttons = choices("error", *error, true);
                    data = data
                        .child(div().text_xs().text_color(muted).child(tr!("errors:")))
                        .children(pick("error", buttons, 1, cx));
                }
            }
        }
        let mut more = div().flex().flex_wrap().items_center().gap_1();
        if row.series.kind == Kind::Histogram {
            more = more
                .child(div().text_xs().text_color(muted).child(tr!("Bins")))
                .child(
                    div()
                        .w(px(56.))
                        .child(Input::new(&row.bins).aria_label(tr!("Bins")).small()),
                );
        }
        if self.advanced {
            for (name, color) in COLORS {
                let hex = format!("#{color:06x}");
                let chosen = row.series.color.as_deref() == Some(hex.as_str());
                more = more.child(
                    Button::new(SharedString::from(format!("color-{id}-{color}")))
                        .small()
                        .outline()
                        .selected(chosen)
                        .tooltip(ream_i18n::translation(name).unwrap_or(name))
                        .child(div().size(px(12.)).rounded_sm().bg(rgb(color)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.rows[index].series.color = Some(hex.clone());
                            this.refresh(cx);
                        })),
                );
            }
            more = more.child(
                small(
                    SharedString::from(format!("color-{id}-auto")),
                    tr!("Any colour"),
                )
                .small()
                .selected(row.series.color.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rows[index].series.color = None;
                    this.refresh(cx);
                })),
            );
        }
        let has_marks = matches!(row.series.kind, Kind::Points | Kind::Both);
        let has_line = matches!(row.series.kind, Kind::Line | Kind::Both);
        let border = cx.theme().border;
        let mut look = toolbar();
        if self.advanced && has_marks {
            let chosen = row.series.look.mark;
            let marks = group(border)
                .child(div().text_xs().text_color(muted).child(tr!("Marks")))
                .children(Mark::ALL.into_iter().map(|mark| {
                    Button::new(SharedString::from(format!("mark-{id}-{mark:?}")))
                        .small()
                        .ghost()
                        .icon(mark_icon(mark))
                        .tooltip(mark_name(mark))
                        .selected(chosen == Some(mark))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let look = &mut this.rows[index].series.look;
                            look.mark = (look.mark != Some(mark)).then_some(mark);
                            this.refresh(cx);
                        }))
                }))
                .child(div().text_xs().text_color(muted).child(tr!("size")))
                .child(
                    div().w(px(64.)).child(
                        Input::new(&row.mark_size)
                            .aria_label(tr!("Size of the marks"))
                            .small(),
                    ),
                )
                .child(div().text_xs().text_color(muted).child("pt"));
            look = look.child(marks);
        }
        if self.advanced && has_line {
            let chosen = row.series.look.line_style;
            let line = group(border)
                .child(div().text_xs().text_color(muted).child(tr!("Line")))
                .children(LineStyle::ALL.into_iter().map(|style| {
                    small(
                        SharedString::from(format!("line-{id}-{style:?}")),
                        line_style_name(style),
                    )
                    .ghost()
                    .selected(chosen == style)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rows[index].series.look.line_style = style;
                        this.refresh(cx);
                    }))
                }))
                .child(div().text_xs().text_color(muted).child(tr!("thickness")))
                .child(
                    div().w(px(64.)).child(
                        Input::new(&row.line_width)
                            .aria_label(tr!("Thickness of the line"))
                            .small(),
                    ),
                )
                .child(div().text_xs().text_color(muted).child("pt"))
                .child(
                    small(SharedString::from(format!("smooth-{id}")), tr!("Smooth"))
                        .icon(IconName::Spline)
                        .ghost()
                        .tooltip(tr!(
                            "A curve through the points, rather than straight pieces"
                        ))
                        .selected(row.series.look.smooth)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let look = &mut this.rows[index].series.look;
                            look.smooth = !look.smooth;
                            this.refresh(cx);
                        })),
                );
            look = look.child(line);
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .children(kinds)
                    .child(div().flex_1())
                    .child(
                        div().w(px(180.)).child(
                            Input::new(&row.label)
                                .aria_label(tr!("Name in the legend"))
                                .small(),
                        ),
                    )
                    .child(
                        small(SharedString::from(format!("remove-{id}")), tr!("Remove"))
                            .icon(IconName::Trash)
                            .small()
                            .danger()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.rows.remove(index);
                                this.ids.remove(index);
                                this.refresh(cx);
                            })),
                    ),
            )
            .child(data)
            .child(more)
            .child(look)
    }
}

impl Render for PlotCreator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let mono = theme.mono_font_family.clone();
        let rows: Vec<_> = (0..self.rows.len())
            .map(|it| self.render_row(it, cx))
            .collect();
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
        let pair = |name: &'static str,
                    ends: [&'static str; 2],
                    a: &Entity<InputState>,
                    b: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().w(px(80.)).text_sm().child(name))
                .child(
                    div()
                        .w(px(70.))
                        .child(Input::new(a).aria_label(ends[0]).small()),
                )
                .child(div().text_xs().text_color(muted).child("–"))
                .child(
                    div()
                        .w(px(70.))
                        .child(Input::new(b).aria_label(ends[1]).small()),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                group(border)
                    .child(
                        small("add-formula", tr!("Add formula"))
                            .icon(IconName::SquareFunction).on_click(
                            cx.listener(|this, _, window, cx| this.add_formula(window, cx)),
                        ),
                    )
                    .child(
                        small("add-file", tr!("Add data from a file…"))
                            .icon(IconName::FileSpreadsheet)
                            .on_click(cx.listener(|this, _, window, cx| this.add_file(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("plot-series")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(250.))
                    .overflow_y_scroll()
                    .children(rows)
                    .when(self.rows.is_empty(), |it| {
                        it.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(tr!("Add a formula, or data from a CSV file, to plot.")),
                        )
                    }),
            )
            .child(field(tr!("Title"), &self.title))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(field(tr!("x axis"), &self.x_label))
                    .child(field(tr!("y axis"), &self.y_label)),
            )
            .when(self.advanced, |it| {
                it.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(pair(
                            tr!("x from"),
                            [tr!("Lowest x"), tr!("Highest x")],
                            &self.x_min,
                            &self.x_max,
                        ))
                        .child(pair(
                            tr!("y from"),
                            [tr!("Lowest y"), tr!("Highest y")],
                            &self.y_min,
                            &self.y_max,
                        ))
                        .child(
                            small("x-log", tr!("Logarithmic x"))
                                .selected(self.x_log)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.x_log = !this.x_log;
                                    this.refresh(cx);
                                })),
                        )
                        .child(
                            small("y-log", tr!("Logarithmic y"))
                                .selected(self.y_log)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.y_log = !this.y_log;
                                    this.refresh(cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().w(px(80.)).text_sm().child(tr!("Size")))
                        .child(
                            div().w(px(70.)).child(
                                Input::new(&self.width)
                                    .aria_label(tr!("Width in cm"))
                                    .small(),
                            ),
                        )
                        .child(div().text_xs().text_color(muted).child(tr!("cm wide,")))
                        .child(
                            div().w(px(70.)).child(
                                Input::new(&self.height)
                                    .aria_label(tr!("Height in cm"))
                                    .small(),
                            ),
                        )
                        .child(div().text_xs().text_color(muted).child(tr!("cm high"))),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(field(tr!("Caption"), &self.caption))
                    .child(field(tr!("Label"), &self.label)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .id("plot-preview")
                            .flex_1()
                            .h(px(220.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .p_2()
                            .bg(gpui_kit::white())
                            .rounded_md()
                            .children(self.preview.clone().map(|it| {
                                img(it)
                                    .max_w_full()
                                    .max_h(px(204.))
                                    .object_fit(ObjectFit::Contain)
                            })),
                    )
                    .when(self.advanced, |it| {
                        it.child(
                            div()
                                .id("plot-code")
                                .flex_1()
                                .h(px(220.))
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
                    "plot-help",
                    vec![
                        tr!(
                            "Enter in a formula goes to the next one, or adds one after the last. {insert} inserts.",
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
    pub(super) fn ask_for_plot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status = tr!("Plots can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        let plot = Plot {
            series: vec![Series::formula("x^2", 0.0, 5.0)],
            ..Plot::default()
        };
        self.open_plot_creator(&plot, language, None, window, cx);
    }

    /// The window of the plot creator. A plot from `file` is saved back
    /// there; a new one goes to a file of its own, included at the caret.
    pub(super) fn open_plot_creator(
        &mut self,
        plot: &Plot,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let creator = cx.new(|cx| PlotCreator::new(plot, language, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let plot = creator.read(cx).plot(cx);
                let saved = match &file {
                    None => workspace.update(cx, |it, cx| it.save_plot(&plot, window, cx)),
                    Some(file) => {
                        let is_sure = creator.read(cx).overwrites_changes;
                        workspace.update(cx, |it, cx| {
                            let mut plot = plot;
                            it.bring_in(data_paths(&mut plot), super::table_creator::DATA)?;
                            let plot = with_paths_from(&plot, file);
                            it.save_created_again(&plot, file, is_sure, window, cx)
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
            let finish = save.clone();
            dialog
                .title(tr!("Plot"))
                .w(px(860.))
                .child(finishing(creator.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-plot")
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

    /// Writes the plot to a file of its own and includes it at the caret.
    pub(super) fn save_plot(
        &mut self,
        plot: &Plot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let name = name_from(&plot.label, &plot.caption, "plot");
        let mut plot = plot.clone();
        self.bring_in(data_paths(&mut plot), super::table_creator::DATA)?;
        self.save_created(FOLDER, &name, &plot, with_paths_from, window, cx)
            .map(|_| ())
    }
}

/// The paths of the data files of `plot`.
fn data_paths(plot: &mut Plot) -> impl Iterator<Item = &mut String> {
    plot.series
        .iter_mut()
        .filter_map(|series| match &mut series.data {
            Data::File { path, .. } => Some(path),
            _ => None,
        })
}

/// The plot with the paths of its files relative to the folder of `file`,
/// where it is written.
pub(super) fn with_paths_from(plot: &Plot, file: &Path) -> Plot {
    let mut plot = plot.clone();
    let folder = file.parent().unwrap_or(Path::new(""));
    let folder = folder.canonicalize().unwrap_or(folder.to_path_buf());
    for series in &mut plot.series {
        if let Data::File { path, .. } = &mut series.data
            && Path::new(path).is_absolute()
        {
            let source = PathBuf::from(&*path);
            let source = source.canonicalize().unwrap_or(source);
            *path = relative(&folder, &source);
        }
    }
    plot
}

/// The plot of a created file, with full paths to its files.
pub(super) fn with_full_paths(mut plot: Plot, file: &Path) -> Plot {
    let folder = file.parent().unwrap_or(Path::new(""));
    for series in &mut plot.series {
        if let Data::File { path, .. } = &mut series.data {
            *path = folder.join(&*path).to_string_lossy().into_owned();
        }
    }
    plot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_go_from_the_plot_and_back() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("created/plots")).unwrap();
        fs::write(root.join("data.csv"), "a,b\n1,2\n").unwrap();
        let plot = Plot {
            series: vec![Series {
                data: Data::File {
                    path: root.join("data.csv").to_string_lossy().into_owned(),
                    x: 0,
                    y: 1,
                    error: None,
                    header: true,
                    delimiter: ',',
                },
                ..Series::formula("x", 0.0, 1.0)
            }],
            ..Plot::default()
        };
        let file = root.join("created/plots/p.typ");
        let saved = with_paths_from(&plot, &file);
        let Data::File { path, .. } = &saved.series[0].data else {
            panic!("no file");
        };
        assert_eq!(path, "../../data.csv");
        let opened = with_full_paths(saved, &file);
        let Data::File { path, .. } = &opened.series[0].data else {
            panic!("no file");
        };
        assert_eq!(
            Path::new(path).canonicalize().unwrap(),
            root.join("data.csv")
        );
    }

    #[test]
    fn columns_are_named_by_the_first_row_if_it_has_words() {
        let folder = tempfile::tempdir().unwrap();
        let named = folder.path().join("named.csv");
        fs::write(&named, "time;speed\n1;2\n").unwrap();
        assert_eq!(
            columns_of(&named).unwrap(),
            (vec!["time".to_owned(), "speed".to_owned()], true, ';')
        );
        let bare = folder.path().join("bare.csv");
        fs::write(&bare, "1,2\n3,4\n").unwrap();
        let (columns, header, _) = columns_of(&bare).unwrap();
        assert!(!header);
        assert_eq!(columns, ["Column 1", "Column 2"]);
    }
}
