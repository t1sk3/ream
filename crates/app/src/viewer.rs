//! Shows files that are not text: images, PDF figures, and for everything else
//! what it is.

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AppContext as _, Context, EventEmitter, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, SvgRenderer, Task, Window, canvas,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div, img,
    prelude::FluentBuilder as _,
    px, white,
};
use ream_toolchain::on_path;
use ream_typeset::{eps, fonts, media, pdf::Document};

use crate::{
    insert::conversion,
    preview::to_image,
    table::{self, Table, is_table},
};

/// A figure has few pages. More would take a lot of memory.
const MAX_PAGES: usize = 10;
const MAX_FILE: u64 = 300 * 1024 * 1024;
/// Vector images are drawn larger than they are shown, up to this many pixels.
const MAX_PIXELS: f32 = 24e6;
const USUAL_SCALE: f32 = 2.;
const ZOOMS: (f32, f32) = (0.02, 16.);
const MARGIN: f32 = 16.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image(ImageFormat),
    Pdf,
    Eps,
    Font,
    Table,
    Video,
    Sound,
    /// What to call it, for files that the system can open without running
    /// anything.
    Known(&'static str),
    Unknown,
}

impl Kind {
    pub fn of(path: &Path) -> Self {
        let extension = path.extension().and_then(|it| it.to_str());
        match extension.unwrap_or_default().to_lowercase().as_str() {
            "png" => Self::Image(ImageFormat::Png),
            "jpg" | "jpeg" => Self::Image(ImageFormat::Jpeg),
            "gif" => Self::Image(ImageFormat::Gif),
            "webp" => Self::Image(ImageFormat::Webp),
            "svg" => Self::Image(ImageFormat::Svg),
            "bmp" => Self::Image(ImageFormat::Bmp),
            "tif" | "tiff" => Self::Image(ImageFormat::Tiff),
            "pdf" => Self::Pdf,
            "eps" => Self::Eps,
            "otf" | "ttf" | "ttc" | "otc" => Self::Font,
            _ if is_table(path) => Self::Table,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => Self::Video,
            "mp3" | "ogg" | "opus" | "wav" | "flac" | "m4a" => Self::Sound,
            "woff" | "woff2" => Self::Known(tr!("Font")),
            "xlsx" | "ods" => Self::Known(tr!("Spreadsheet")),
            "docx" | "odt" => Self::Known(tr!("Text document")),
            "pptx" | "odp" => Self::Known(tr!("Presentation")),
            "zip" | "gz" | "xz" | "7z" | "tar" => Self::Known(tr!("Archive")),
            _ => Self::Unknown,
        }
    }

    /// Whether Ream draws it. The others may turn out to be text.
    pub fn is_shown(self) -> bool {
        !matches!(self, Self::Known(_) | Self::Unknown)
    }

    /// Whether it can be changed in the editor as well.
    fn is_text(self) -> bool {
        matches!(self, Self::Image(ImageFormat::Svg) | Self::Table)
    }

    /// Whether it can be drawn at any size.
    fn is_vector(self) -> bool {
        matches!(
            self,
            Self::Image(ImageFormat::Svg) | Self::Pdf | Self::Eps | Self::Font
        )
    }

    /// Whether the compiler for a language can put it into a document.
    fn fits_into(self, language: &str) -> bool {
        use ImageFormat::{Gif, Jpeg, Png, Svg, Webp};
        match language {
            "typst" => matches!(self, Self::Image(Png | Jpeg | Gif | Webp | Svg) | Self::Pdf),
            "latex" => matches!(self, Self::Image(Png | Jpeg) | Self::Pdf | Self::Eps),
            _ => false,
        }
    }
}

/// A picture or a page, with its size at 100 %.
struct Page {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

enum Content {
    Pages(Pages),
    Table(Table),
}

struct Pages {
    shown: Vec<Page>,
    /// How many there are.
    count: usize,
    info: String,
    /// What to say below or instead of the pictures.
    note: Option<String>,
}

/// The user wants to change the file in the editor.
pub struct EditAsText;

impl EventEmitter<EditAsText> for Viewer {}

pub struct Viewer {
    path: PathBuf,
    kind: Kind,
    /// Of the file that is shown.
    version: Option<(u64, SystemTime)>,
    pages: Option<Pages>,
    table: Option<Rc<Table>>,
    problem: Option<SharedString>,
    /// `None` fits the picture into the pane.
    zoom: Option<f32>,
    pane: (f32, f32),
    /// How much larger than shown at 100 % vector images are drawn.
    scale: f32,
    loading: Task<()>,
}

impl Viewer {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            kind: Kind::of(&path),
            path,
            version: None,
            pages: None,
            table: None,
            problem: None,
            zoom: None,
            pane: (0., 0.),
            scale: USUAL_SCALE,
            loading: Task::ready(()),
        };
        this.reload(cx);
        this
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file, when it is a PDF, which can be shown as slides.
    pub fn pdf_path(&self) -> Option<&Path> {
        (self.kind == Kind::Pdf).then_some(self.path.as_path())
    }

    pub fn title(&self) -> SharedString {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned().into()
    }

    pub fn moved_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.kind = Kind::of(&path);
        self.path = path;
        self.version = None;
        self.reload(cx);
    }

    /// Reads the file again if it is another one than before.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let state = fs::metadata(&self.path).and_then(|it| Ok((it.len(), it.modified()?)));
        let Ok(version) = state else {
            // Programs may replace a file by deleting it first.
            return;
        };
        if self.version != Some(version) {
            self.version = Some(version);
            self.load(cx);
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if !self.kind.is_shown() {
            return cx.notify();
        }
        let (path, kind, scale) = (self.path.clone(), self.kind, self.scale);
        let svg = cx.svg_renderer();
        self.loading = cx.spawn(async move |this, cx| {
            let pages = cx
                .background_spawn(async move { read(&path, kind, scale, &svg) })
                .await;
            this.update(cx, |this, cx| {
                let old = match pages {
                    Ok(Content::Pages(pages)) => {
                        this.problem = None;
                        this.pages.replace(pages)
                    }
                    Ok(Content::Table(table)) => {
                        this.problem = None;
                        this.table = Some(Rc::new(table));
                        None
                    }
                    Err(error) => {
                        this.table = None;
                        this.problem = Some(
                            tr!(
                                "Cannot show this file: {error}",
                                error = crate::problem::explain(&error)
                            )
                            .into(),
                        );
                        this.pages.take()
                    }
                };
                for page in old.into_iter().flat_map(|it| it.shown) {
                    cx.drop_image(page.image, None);
                }
                // Only now it is known how much the pane enlarges it.
                this.sharpen(cx);
                cx.notify();
            })
            .ok();
        });
    }

    /// Frees what is on the graphics card.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        for page in self.pages.take().into_iter().flat_map(|it| it.shown) {
            cx.drop_image(page.image, None);
        }
    }

    fn fitting_zoom(&self) -> f32 {
        let Some(pages) = &self.pages else { return 1. };
        let width = pages.shown.iter().map(|it| it.width).fold(1., f32::max);
        let across = (self.pane.0 - 2. * MARGIN) / width;
        // A single one is shown as a whole, several below each other.
        let down = match pages.shown.as_slice() {
            [page] => (self.pane.1 - 2. * MARGIN) / page.height.max(1.),
            _ => f32::INFINITY,
        };
        // Small pictures would only get blurred.
        let largest = if self.kind.is_vector() { 4. } else { 1. };
        across.min(down).clamp(ZOOMS.0, largest)
    }

    fn zoom(&self) -> f32 {
        self.zoom.unwrap_or_else(|| self.fitting_zoom())
    }

    pub fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.zoom = Some((self.zoom() * factor).clamp(ZOOMS.0, ZOOMS.1));
        self.sharpen(cx);
        cx.notify();
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        self.zoom = None;
        self.sharpen(cx);
        cx.notify();
    }

    /// Draws vector images again if they are too small for the zoom.
    fn sharpen(&mut self, cx: &mut Context<Self>) {
        let zoom = self.zoom();
        if self.kind.is_vector() && self.pages.is_some() && zoom > self.scale {
            self.scale = zoom * 1.5;
            self.load(cx);
        }
    }

    fn measured(&mut self, pane: (f32, f32), cx: &mut Context<Self>) {
        if self.pane != pane {
            self.pane = pane;
            self.sharpen(cx);
            cx.notify();
        }
    }

    fn info(&self) -> String {
        let size = self.version.map(|it| size_of(it.0)).unwrap_or_default();
        if let Some(table) = &self.table {
            return format!("{}, {size}", table.info());
        }
        let kind = match (&self.pages, self.kind) {
            (Some(pages), _) => pages.info.clone(),
            (None, Kind::Known(name)) => name.to_string(),
            (None, Kind::Unknown) => tr!("Unknown kind of file").to_string(),
            (None, _) => return size,
        };
        format!("{kind}, {size}")
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = |id: &'static str, label: String, hint: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .tooltip(hint)
                .accessibility_label(hint)
        };
        let path = self.path.clone();
        let folder_path = self.path.clone();
        let is_picture = self.pages.as_ref().is_some_and(|it| !it.shown.is_empty());
        let is_media = matches!(self.kind, Kind::Video | Kind::Sound);
        // Anything else could be a program.
        let can_open = self.kind != Kind::Unknown;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().flex_1().min_w_0().truncate().child(self.info()))
            .when(self.kind.is_text(), |bar| {
                bar.child(
                    Button::new("as-text")
                        .ghost()
                        .xsmall()
                        .label(tr!("Edit as text"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(EditAsText))),
                )
            })
            .when(can_open, |bar| {
                bar.child(
                    Button::new("open-outside")
                        .ghost()
                        .xsmall()
                        .label(if is_media {
                            tr!("Play")
                        } else {
                            tr!("Open in another program")
                        })
                        .on_click(move |_, _, cx| cx.open_with_system(&path)),
                )
            })
            .child(
                Button::new("reveal")
                    .ghost()
                    .xsmall()
                    .label(tr!("Show in folder"))
                    .on_click(move |_, _, cx| cx.reveal_path(&folder_path)),
            )
            .when(is_picture, |bar| {
                bar.child(
                    button("smaller", "−".into(), tr!("Make it smaller"))
                        .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1. / 1.25, cx))),
                )
                .child(
                    button(
                        "fit",
                        tr!(
                            "{percent}%",
                            percent = ream_i18n::decimal(f64::from(self.zoom()) * 100., 0)
                        ),
                        tr!("Fit it into the window"),
                    )
                    .selected(self.zoom.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.fit(cx))),
                )
                .child(
                    button("larger", "+".into(), tr!("Make it larger"))
                        .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.25, cx))),
                )
            })
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let zoom = self.zoom();
        let this = cx.weak_entity();
        let measure = canvas(
            move |bounds, _, cx| {
                // Not while drawing.
                cx.defer(move |cx| {
                    let pane = (bounds.size.width.into(), bounds.size.height.into());
                    this.update(cx, |this, cx| this.measured(pane, cx)).ok();
                });
            },
            |_, (), _, _| {},
        );
        let text = match (&self.problem, self.kind) {
            (Some(problem), _) => Some(problem.clone()),
            (None, Kind::Known(_)) => {
                Some(tr!("Ream cannot show this kind of file itself.").into())
            }
            (None, Kind::Unknown) => Some(tr!("This file is not text.").into()),
            _ => self
                .pages
                .as_ref()
                .and_then(|it| it.note.clone())
                .map(SharedString::from),
        };
        let pages = self.pages.iter().flat_map(|it| &it.shown).map(|page| {
            let (width, height) = (px(page.width * zoom), px(page.height * zoom));
            // White, like the paper it will be on.
            div()
                .flex_none()
                .w(width)
                .h(height)
                .bg(white())
                .child(img(page.image.clone()).w(width).h(height))
        });
        let pages: Vec<_> = pages.collect();
        let hidden = self
            .pages
            .as_ref()
            .filter(|it| it.count > it.shown.len())
            .map(|it| {
                let shown = it.shown.len();
                trn!(
                    it.count,
                    "The first {shown} of {n} page",
                    "The first {shown} of {n} pages",
                    shown = shown
                )
            });
        let muted = cx.theme().muted_foreground;
        let view = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().muted)
            .child(self.render_bar(cx));
        if let Some(table) = self.table.clone() {
            let table = table::render(table, cx);
            return view.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.theme().background)
                    .child(table),
            );
        }
        view.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(measure.absolute().size_full())
                .child(
                    div().id("picture").size_full().overflow_scroll().child(
                        div()
                            .min_w_full()
                            .min_h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_4()
                            .p(px(MARGIN))
                            .text_color(muted)
                            .children(text)
                            .children(pages)
                            .children(hidden),
                    ),
                ),
        )
    }
}

fn read(path: &Path, kind: Kind, scale: f32, svg: &SvgRenderer) -> Result<Content> {
    let pages = match kind {
        Kind::Table => {
            let size = fs::metadata(path)?.len();
            ensure!(size <= MAX_FILE, "it is too large");
            return Ok(Content::Table(Table::read(&fs::read(path)?)?));
        }
        Kind::Font => {
            let (pdf, info) = fonts::sample(path)?;
            let mut pages = read_pdf(pdf, scale)?;
            pages.info = info;
            pages
        }
        Kind::Eps => {
            let program = eps::PROGRAMS.iter().find_map(|it| on_path(it));
            let program = program
                .context("this needs Ghostscript. LaTeX may still be able to use the figure")?;
            let mut pages = read_pdf(eps::to_pdf(&program, path)?, scale)?;
            pages.info = pages.info.replacen("PDF", "EPS", 1);
            pages
        }
        Kind::Video | Kind::Sound => read_media(path, kind, svg)?,
        _ => read_picture(path, kind, scale, svg)?,
    };
    Ok(Content::Pages(pages))
}

fn read_media(path: &Path, kind: Kind, svg: &SvgRenderer) -> Result<Pages> {
    let is_video = kind == Kind::Video;
    let info = if is_video {
        media::video_info(path)
    } else {
        media::Info {
            length: media::sound_length(path),
            size: None,
        }
    };
    let name = if is_video { tr!("Video") } else { tr!("Sound") };
    let length = info.length.map(media::clock);
    let size = info.size.map(|it| format!("{} × {} pixels", it.0, it.1));
    let parts = [Some(name.to_string()), length, size];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    let mut pages = Pages {
        shown: Vec::new(),
        count: 0,
        info: parts.join(", "),
        note: None,
    };
    if !is_video {
        pages.note = Some(tr!("\"Play\" opens the sound in another program.").into());
        return Ok(pages);
    }
    match media::still(path, info.length) {
        Ok(still) => {
            let image = Image::from_bytes(ImageFormat::Png, still).to_image_data(svg.clone())?;
            let size = image.size(0);
            pages.shown.push(Page {
                image,
                width: size.width.0 as f32,
                height: size.height.0 as f32,
            });
            pages.count = 1;
        }
        Err(error) => {
            pages.note = Some(tr!(
                "No still picture: {error}.",
                error = crate::problem::explain(&error)
            ))
        }
    }
    Ok(pages)
}

fn read_picture(path: &Path, kind: Kind, scale: f32, svg: &SvgRenderer) -> Result<Pages> {
    let size = fs::metadata(path)?.len();
    ensure!(size <= MAX_FILE, "it is too large");
    let bytes = fs::read(path)?;
    match kind {
        Kind::Image(ImageFormat::Svg) => {
            let natural = svg.render_single_frame(&bytes, 0.5)?.size(0);
            let (width, height) = (natural.width.0 as f32, natural.height.0 as f32);
            let scale = bounded(scale, width, height);
            // It draws at twice the size it is asked for.
            let image = svg.render_single_frame(&bytes, scale / 2.)?;
            Ok(Pages {
                shown: vec![Page {
                    image,
                    width,
                    height,
                }],
                count: 1,
                note: None,
                info: tr!(
                    "Vector image, {width} × {height}",
                    width = ream_i18n::decimal(f64::from(width), 0),
                    height = ream_i18n::decimal(f64::from(height), 0)
                ),
            })
        }
        Kind::Image(format) => {
            let image = Image::from_bytes(format, bytes).to_image_data(svg.clone())?;
            let size = image.size(0);
            let (width, height) = (size.width.0, size.height.0);
            Ok(Pages {
                shown: vec![Page {
                    image,
                    width: width as f32,
                    height: height as f32,
                }],
                count: 1,
                note: None,
                info: format!("{width} × {height} pixels"),
            })
        }
        _ => read_pdf(bytes, scale),
    }
}

fn read_pdf(bytes: Vec<u8>, scale: f32) -> Result<Pages> {
    let document = Document::open(Arc::new(bytes))?;
    let sizes = document.page_sizes();
    let (width, height) = *sizes.first().context("it has no pages")?;
    let shown = sizes.iter().enumerate().take(MAX_PAGES);
    let shown = shown.filter_map(|(index, &(width, height))| {
        // Points are a little larger than pixels.
        let (wide, high) = (width * 4. / 3., height * 4. / 3.);
        let scale = bounded(scale, wide, high) * 4. / 3.;
        Some(Page {
            image: to_image(document.render(index, scale)?),
            width: wide,
            height: high,
        })
    });
    let count = sizes.len();
    let [width, height] = [width, height].map(|it| it / 72. * 25.4);
    Ok(Pages {
        shown: shown.collect(),
        count,
        note: None,
        info: trn!(
            count,
            "PDF, {n} page, {width} × {height} mm",
            "PDF, {n} pages, {width} × {height} mm",
            width = format!("{width:.0}"),
            height = format!("{height:.0}")
        ),
    })
}

fn bounded(scale: f32, width: f32, height: f32) -> f32 {
    scale.min((MAX_PIXELS / (width * height).max(1.)).sqrt())
}

pub(crate) fn size_of(bytes: u64) -> String {
    match bytes {
        0..1000 => trn!(bytes, "{n} byte", "{n} bytes"),
        1000..1_000_000 => tr!(
            "{size} KB",
            size = ream_i18n::decimal(bytes as f64 / 1e3, 0)
        ),
        _ => tr!(
            "{size} MB",
            size = ream_i18n::decimal(bytes as f64 / 1e6, 1)
        ),
    }
}

impl Viewer {
    /// Whether the file can go into a document, or why not. `None` for files
    /// that nobody would put there.
    pub fn fits_into(&self, language: &str) -> Option<Result<(), &'static str>> {
        if let Some(table) = &self.table {
            return Some(table.code_for("", language).map(|_| ()));
        }
        matches!(
            self.kind,
            Kind::Image(_) | Kind::Pdf | Kind::Eps | Kind::Video
        )
        .then(|| {
            let fits = self.kind.fits_into(language) || conversion(self.kind, language).is_some();
            fits.then_some(())
                .ok_or(tr!("The compiler cannot read this format"))
        })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }
}

#[cfg(test)]
impl Viewer {
    pub fn table_size(&self) -> Option<(usize, usize)> {
        Some(self.table.as_ref()?.size())
    }

    /// The size of the first picture, how many there are, and the problem.
    pub fn state(&self) -> (Option<(f32, f32)>, usize, Option<SharedString>) {
        let pages = self.pages.as_ref();
        let first = pages.and_then(|it| it.shown.first());
        let size = first.map(|it| (it.width, it.height));
        (size, pages.map_or(0, |it| it.count), self.problem.clone())
    }
}
