use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, black,
    component::ActiveTheme as _, div, img, px,
};
use rustex_typeset::{
    Output, Problem,
    latex::{self, Cancel},
    pdf::{PageImage, render_pages},
    typst,
};

use crate::{languages::language_of, settings::Settings};

/// Page size on screen relative to the document's own points.
const ZOOM: f32 = 1.25;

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
    task: Task<()>,
    cancel: Cancel,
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
            task: Task::ready(()),
            cancel: Cancel::default(),
        })
    }

    /// Whether to recompile on every change instead of on saving.
    pub fn is_live(&self) -> bool {
        matches!(self.compiler, Compiler::Typst(_))
    }

    pub fn path_of(&self, problem: &Problem) -> Option<PathBuf> {
        Some(self.folder.join(&problem.place.as_ref()?.file))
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
        if !live {
            self.status = "Building…".into();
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
                .background_spawn(async move { build(&compiler, &open, &cancel, scale) })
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
                cx.notify();
            })
            .ok();
        });
    }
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
    open: &[(PathBuf, String)],
    cancel: &Cancel,
    scale: f32,
) -> Result<Option<Built>> {
    let output = match compiler {
        Compiler::Typst(compiler) => Some(compiler.lock().expect("compiler lock").compile(open)),
        Compiler::Latex(builder) => builder.build(cancel)?,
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
            .bg(cx.theme().muted)
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .children(self.pages.iter().map(|page| {
                div()
                    .flex_none()
                    .bg(black())
                    .child(
                        img(page.image.clone())
                            .w(px(page.width))
                            .h(px(page.height))
                            .opacity(if dim { 0.7 } else { 1.0 }),
                    )
                    .w(px(page.width))
            }))
    }
}
