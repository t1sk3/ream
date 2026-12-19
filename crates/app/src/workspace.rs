use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, Window, component::ActiveTheme as _, div, img, px,
};
use rustex_collab::SharedText;
use rustex_project::TextFile;
use rustex_typeset::{
    Output, Problem,
    latex::{self, Cancel},
    pdf::{PageImage, render_pages},
    typst,
};

use crate::languages::language_of;
use crate::shared_editor::{Changed, SharedEditor};

gpui_kit::actions!(rustex, [Save]);

const WELCOME: &str =
    "= Welcome to Rustex\n\nEdit this text and watch the page change: $e^(i pi) + 1 = 0$\n";

/// Page size on screen relative to the document's own points.
const ZOOM: f32 = 1.25;

struct Page {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

#[derive(Clone)]
enum Compiler {
    /// Fast enough to run on every change.
    Typst(Arc<Mutex<typst::Compiler>>),
    /// Runs on the saved files.
    Latex(Arc<latex::Builder>),
}

/// One open document beside its preview.
pub struct Workspace {
    file: Option<TextFile>,
    editor: Entity<SharedEditor>,
    compiler: Option<Compiler>,
    pages: Vec<Page>,
    problems: Vec<Problem>,
    status: SharedString,
    preview: Task<()>,
    cancel: Cancel,
    _subscription: Subscription,
}

impl Workspace {
    pub fn new(
        document: Option<(TextFile, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (file, text) = match document {
            Some((file, text)) => (Some(file), text),
            None => (None, WELCOME.to_string()),
        };
        let language = file
            .as_ref()
            .map_or("typst", |file| language_of(file.path()));
        let doc = SharedText::new(&text).expect("a new document accepts any text");
        let editor = cx.new(|cx| SharedEditor::new(doc, language, window, cx));
        let subscription = cx.subscribe_in(&editor, window, |this, _, _: &Changed, window, cx| {
            if matches!(this.compiler, Some(Compiler::Typst(_))) {
                this.update_preview(window, cx);
            }
        });
        let (compiler, status) = match compiler_for(file.as_ref().map(TextFile::path)) {
            Ok(compiler) => (Some(compiler), "".into()),
            Err(reason) => (None, reason),
        };
        let mut this = Self {
            file,
            editor,
            compiler,
            pages: Vec::new(),
            problems: Vec::new(),
            status,
            preview: Task::ready(()),
            cancel: Cancel::default(),
            _subscription: subscription,
        };
        this.update_preview(window, cx);
        this
    }

    /// Compiles in the background. A newer build replaces an older one, whose
    /// result is dropped.
    fn update_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(compiler) = self.compiler.clone() else {
            return;
        };
        self.cancel.cancel();
        self.cancel = Cancel::default();
        let cancel = self.cancel.clone();
        let editor = self.editor.clone();
        let scale = window.scale_factor() * ZOOM;
        if matches!(compiler, Compiler::Latex(_)) {
            self.status = "Building…".into();
            cx.notify();
        }
        self.preview = cx.spawn(async move |this, cx| {
            let text = if matches!(compiler, Compiler::Typst(_)) {
                // Wait until typing pauses briefly.
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                editor.read_with(cx, |editor, _| editor.text())
            } else {
                String::new()
            };
            let result = cx
                .background_spawn(async move { build(&compiler, &text, &cancel, scale) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(None) => return,
                    Ok(Some((pages, problems))) => {
                        // Keep the last good pages while the text has errors.
                        if let Some(pages) = pages {
                            let pages = pages.into_iter().map(|page| to_page(page, scale));
                            for old in std::mem::replace(&mut this.pages, pages.collect()) {
                                cx.drop_image(old.image, None);
                            }
                        }
                        this.problems = problems;
                        this.status = "".into();
                    }
                    Err(error) => this.status = format!("Preview failed: {error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status = match &self.file {
            None => "This sample has no file to save to.".into(),
            Some(file) => match file.save(&self.editor.read(cx).text()) {
                Ok(()) => "Saved".into(),
                Err(error) => format!("Could not save: {error}").into(),
            },
        };
        if self.status == "Saved" && matches!(self.compiler, Some(Compiler::Latex(_))) {
            self.update_preview(window, cx);
        }
        cx.notify();
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

type Built = (Option<Vec<PageImage>>, Vec<Problem>);

/// `None` if cancelled; no pages if the document has errors.
fn build(
    compiler: &Compiler,
    text: &str,
    cancel: &Cancel,
    scale: f32,
) -> anyhow::Result<Option<Built>> {
    let output = match compiler {
        Compiler::Typst(compiler) => Some(compiler.lock().expect("compiler lock").compile(text)),
        Compiler::Latex(builder) => builder.build(cancel)?,
    };
    let Some(Output { pdf, problems }) = output else {
        return Ok(None);
    };
    let pages = pdf.map(|pdf| render_pages(pdf, scale)).transpose()?;
    Ok(Some((pages, problems)))
}

fn compiler_for(path: Option<&Path>) -> Result<Compiler, SharedString> {
    let path = path.unwrap_or(Path::new("/welcome.typ"));
    let compiler = match language_of(path) {
        "typst" => {
            let root = path.parent().unwrap_or(Path::new("/"));
            typst::Compiler::new(root, path)
                .map(|compiler| Compiler::Typst(Arc::new(Mutex::new(compiler))))
        }
        "latex"
            if path
                .extension()
                .is_some_and(|it| it == "tex" || it == "ltx") =>
        {
            latex::Builder::new(path).map(|builder| Compiler::Latex(Arc::new(builder)))
        }
        _ => return Err("No preview for this file type.".into()),
    };
    compiler.map_err(|error| format!("No preview: {error:#}").into())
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
    Page {
        image: Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
            buffer
        )])),
        width: width as f32 * zoom,
        height: height as f32 * zoom,
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let problem = self.problems.first().map(|problem| {
            let kind = if problem.is_error { "Error" } else { "Warning" };
            let hints: String = problem.hints.iter().map(|it| format!(" ({it})")).collect();
            let place = problem.place.as_ref().map_or(String::new(), |place| {
                format!(" in {}, line {}", place.file.display(), place.line)
            });
            SharedString::from(format!("{kind}{place}: {}{hints}", problem.message))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex_1().min_w_0().child(self.editor.clone()))
                    .child(
                        div()
                            .id("preview")
                            .flex_1()
                            .min_w_0()
                            .overflow_scroll()
                            .border_l_1()
                            .border_color(theme.border)
                            .bg(theme.muted)
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .children(self.pages.iter().map(|page| {
                                img(page.image.clone())
                                    .flex_none()
                                    .w(px(page.width))
                                    .h(px(page.height))
                            })),
                    ),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_sm()
                    .child(if self.status.is_empty() {
                        problem.unwrap_or_default()
                    } else {
                        self.status.clone()
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui_kit::{Focusable as _, TestAppContext, base::Root, test::TestWindowExt as _};

    use super::*;

    #[gpui_kit::test]
    fn typing_then_saving_writes_the_file(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("note.txt");
        fs::write(&path, "text").unwrap();
        let document = TextFile::open(&path).unwrap();
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Workspace::new(Some(document), window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let focus = workspace.read(cx).editor.focus_handle(cx);
            window.focus(&focus, cx);
            window.render_frame(cx);
            window.input("new ", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            window.press(crate::SAVE_KEY, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new text");
        workspace.read_with(cx, |workspace, _| assert_eq!(workspace.status, "Saved"));
    }
}
