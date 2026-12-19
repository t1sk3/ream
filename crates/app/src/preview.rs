use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use futures_channel::oneshot;
use gpui_kit::{
    AppContext as _, Context, EventEmitter, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Render, RenderImage, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, black,
    component::ActiveTheme as _, div, img, px, rgba,
};
use rustex_typeset::{
    Output, Place, Problem, Spot, Target,
    latex::{self, Cancel, Engine},
    pdf::{PageImage, render_pages},
    typst,
};

use crate::{languages::language_of, settings::Settings, tools::Tools};

/// Page size on screen relative to the document's own points.
const ZOOM: f32 = 1.25;

/// Space around and between pages.
const GAP: f32 = 16.;

/// The user wants to see the source of something in the preview.
pub struct OpenSource(pub Place);

impl EventEmitter<OpenSource> for Preview {}

#[derive(Clone)]
enum Compiler {
    /// Fast enough to run on every change.
    Typst(Arc<Mutex<typst::Compiler>>),
    /// Runs on the saved files.
    Latex(Arc<latex::Builder>),
}

struct Page {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

/// The rendered pages of one main file and what its compiler said.
pub struct Preview {
    /// Folder that the files in [`Self::problems`] are relative to.
    folder: PathBuf,
    compiler: Compiler,
    pages: Vec<Page>,
    /// The document the pages show.
    pub pdf: Option<Arc<Vec<u8>>>,
    /// Lines of the raw LaTeX log.
    pub log: Option<Rc<Vec<SharedString>>>,
    pub problems: Vec<Problem>,
    pub status: SharedString,
    scroll: ScrollHandle,
    /// Points out where a jump went.
    marker: Option<Spot>,
    jump: Task<()>,
    task: Task<()>,
    cancel: Cancel,
    /// Who waits for the end of the current build.
    waiting: Vec<oneshot::Sender<()>>,
}

/// Whether a file of this name can be compiled on its own.
pub fn can_compile(path: &Path) -> bool {
    let extension = path.extension().and_then(|it| it.to_str());
    matches!(extension, Some("typ" | "tex" | "ltx"))
}

impl Preview {
    /// `root` is the project folder; Typst files may use anything inside it.
    pub fn new(root: Option<&Path>, main: &Path) -> Result<Self> {
        let parent = main.parent().unwrap_or(Path::new("/"));
        let (folder, compiler) = if language_of(main) == "typst" {
            let root = root.filter(|root| main.starts_with(root)).unwrap_or(parent);
            let compiler = typst::Compiler::new(root, main)?;
            (root, Compiler::Typst(Arc::new(Mutex::new(compiler))))
        } else {
            (
                parent,
                Compiler::Latex(Arc::new(latex::Builder::new(main)?)),
            )
        };
        Ok(Self {
            folder: folder.to_path_buf(),
            compiler,
            pages: Vec::new(),
            pdf: None,
            log: None,
            problems: Vec::new(),
            status: "".into(),
            scroll: ScrollHandle::new(),
            marker: None,
            jump: Task::ready(()),
            task: Task::ready(()),
            cancel: Cancel::default(),
            waiting: Vec::new(),
        })
    }

    /// Whether to recompile on every change instead of on saving.
    pub fn is_live(&self) -> bool {
        matches!(self.compiler, Compiler::Typst(_))
    }

    pub fn path_of(&self, place: &Place) -> PathBuf {
        self.folder.join(&place.file)
    }

    /// Scrolls to where the text at a caret ended up.
    pub fn show_text_at(
        &mut self,
        file: PathBuf,
        (offset, line): (usize, usize),
        cx: &mut Context<Self>,
    ) {
        let compiler = self.compiler.clone();
        self.jump = cx.spawn(async move |this, cx| {
            let spot = cx.background_spawn(async move {
                match compiler {
                    Compiler::Typst(compiler) => {
                        let compiler = compiler.lock().expect("compiler lock");
                        Ok(compiler.spot_of(&file, offset))
                    }
                    Compiler::Latex(builder) => builder.spot_of(&file, line),
                }
            });
            let spot = spot.await;
            this.update(cx, |this, cx| match spot {
                Ok(Some(spot)) => this.show(spot, cx),
                Ok(None) => this.report("This text is not in the preview", cx),
                Err(error) => this.report(format!("Cannot jump: {error:#}"), cx),
            })
            .ok();
        });
    }

    /// Goes where a point on a page leads: to its source or along its link.
    fn follow(&mut self, page: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let origin = self.scroll.bounds().origin + self.scroll.offset();
        let spot = Spot {
            page,
            x: (f32::from(position.x - origin.x) - GAP) / ZOOM,
            y: (f32::from(position.y - origin.y) - self.top_of(page)) / ZOOM,
        };
        let compiler = self.compiler.clone();
        self.jump = cx.spawn(async move |this, cx| {
            let target = cx.background_spawn(async move {
                match compiler {
                    Compiler::Typst(compiler) => {
                        let compiler = compiler.lock().expect("compiler lock");
                        Ok(compiler.target_at(spot))
                    }
                    Compiler::Latex(builder) => builder.target_at(spot),
                }
            });
            let target = target.await;
            this.update(cx, |this, cx| match target {
                Ok(Some(Target::Source(place))) => cx.emit(OpenSource(place)),
                Ok(Some(Target::Spot(spot))) => this.show(spot, cx),
                // A shared document must not start other programs.
                Ok(Some(Target::Url(url))) if is_web_address(&url) => cx.open_url(&url),
                Ok(_) => {}
                Err(error) => this.report(format!("Cannot jump: {error:#}"), cx),
            })
            .ok();
        });
    }

    fn report(&mut self, status: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = status.into();
        cx.notify();
    }

    /// Distance of a page from the top of all pages.
    fn top_of(&self, page: usize) -> f32 {
        let above = self.pages.iter().take(page);
        GAP + above.map(|page| page.height + GAP).sum::<f32>()
    }

    fn show(&mut self, spot: Spot, cx: &mut Context<Self>) {
        let third = f32::from(self.scroll.bounds().size.height) / 3.;
        let y = self.top_of(spot.page) + spot.y * ZOOM - third;
        let y = y.clamp(0., f32::from(self.scroll.max_offset().y).max(0.));
        self.scroll
            .set_offset(Point::new(self.scroll.offset().x, px(-y)));
        self.marker = Some(spot);
        cx.notify();
        self.jump = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.marker = None;
                cx.notify();
            })
            .ok();
        });
    }

    /// Resolves after the build that runs or is about to start. Fails if the
    /// preview is closed before.
    pub fn next_build(&mut self) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.waiting.push(sender);
        receiver
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Compiles in the background with the unsaved text of `open` files. A
    /// newer build replaces an older one, whose result is dropped.
    pub fn refresh(
        &mut self,
        open: Vec<(PathBuf, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel.cancel();
        self.cancel = Cancel::default();
        let cancel = self.cancel.clone();
        let compiler = self.compiler.clone();
        let scale = window.scale_factor() * ZOOM;
        let live = self.is_live();
        let engine = Tools::shared(cx).read(cx).latex_engine();
        if !live {
            self.status = match &engine {
                Some(Engine::Tectonic(_)) if self.pages.is_empty() => {
                    "Building… Tectonic downloads missing packages, so the first time takes minutes"
                        .into()
                }
                _ => "Building…".into(),
            };
            cx.notify();
        }
        self.task = cx.spawn(async move |this, cx| {
            if live {
                // Wait until typing pauses briefly.
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
            }
            let start = Instant::now();
            let result = cx
                .background_spawn(async move {
                    build(&compiler, engine.as_ref(), &open, &cancel, scale)
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(None) => return,
                    Ok(Some(Built {
                        document,
                        problems,
                        log,
                    })) => {
                        // Keep the last good pages while the text has errors.
                        if let Some((pdf, pages)) = document {
                            this.pdf = Some(pdf);
                            let pages = pages.into_iter().map(|page| to_page(page, scale));
                            for old in std::mem::replace(&mut this.pages, pages.collect()) {
                                cx.drop_image(old.image, None);
                            }
                        }
                        this.log = log.map(|log| {
                            let lines = log.lines().map(|line| line.to_string().into());
                            Rc::new(lines.collect())
                        });
                        this.problems = problems;
                        this.status = if live {
                            "".into()
                        } else {
                            format!("Built in {:.1} s", start.elapsed().as_secs_f32()).into()
                        };
                    }
                    Err(error) => this.status = format!("Preview failed: {error:#}").into(),
                }
                for waiting in this.waiting.drain(..) {
                    waiting.send(()).ok();
                }
                cx.notify();
            })
            .ok();
        });
    }
}

fn is_web_address(url: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|start| url.starts_with(start))
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

struct Built {
    /// Missing if the text has errors.
    document: Option<(Arc<Vec<u8>>, Vec<PageImage>)>,
    problems: Vec<Problem>,
    log: Option<String>,
}

/// `None` if cancelled.
fn build(
    compiler: &Compiler,
    engine: Option<&Engine>,
    open: &[(PathBuf, String)],
    cancel: &Cancel,
    scale: f32,
) -> Result<Option<Built>> {
    let output = match compiler {
        Compiler::Typst(compiler) => Some(compiler.lock().expect("compiler lock").compile(open)),
        Compiler::Latex(builder) => {
            let engine = engine.context("LaTeX is not installed")?;
            builder.build(engine, cancel)?
        }
    };
    let Some(Output { pdf, problems, log }) = output else {
        return Ok(None);
    };
    let document = pdf
        .map(|pdf| anyhow::Ok((Arc::new(pdf.clone()), render_pages(pdf, scale)?)))
        .transpose()?;
    Ok(Some(Built {
        document,
        problems,
        log,
    }))
}

fn to_page(page: PageImage, scale: f32) -> Page {
    let zoom = ZOOM / scale;
    let (width, height) = (page.width, page.height);
    let mut pixels = page.rgba;
    // GPUI wants BGRA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer =
        image::RgbaImage::from_raw(width, height, pixels).expect("a page has four bytes per pixel");
    let frame = image::Frame::new(buffer);
    Page {
        image: Arc::new(RenderImage::new(smallvec::smallvec![frame])),
        width: width as f32 * zoom,
        height: height as f32 * zoom,
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dim = cx.theme().is_dark() && cx.global::<Settings>().dim_pages;
        div()
            .id("preview")
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .bg(cx.theme().muted)
            .p(px(GAP))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(self.pages.iter().enumerate().map(|(index, page)| {
                let marker = self.marker.filter(|spot| spot.page == index);
                div()
                    .relative()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if event.click_count == 2 || event.modifiers.secondary(cx) {
                                this.follow(index, event.position, cx);
                            }
                        }),
                    )
                    .flex_none()
                    .bg(black())
                    .child(
                        img(page.image.clone())
                            .w(px(page.width))
                            .h(px(page.height))
                            .opacity(if dim { 0.7 } else { 1.0 }),
                    )
                    .w(px(page.width))
                    .children(marker.map(|spot| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px((spot.y - 12.) * ZOOM))
                            .h(px(16. * ZOOM))
                            .bg(rgba(0xffc80055))
                    }))
            }))
    }
}
