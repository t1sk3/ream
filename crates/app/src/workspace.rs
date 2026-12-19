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
    pdf::{PageImage, render_pages},
    typst::{Compiler, Problem},
};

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

/// One open document beside its preview.
pub struct Workspace {
    file: Option<TextFile>,
    editor: Entity<SharedEditor>,
    compiler: Option<Arc<Mutex<Compiler>>>,
    pages: Vec<Page>,
    problems: Vec<Problem>,
    status: SharedString,
    preview: Task<()>,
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
        let doc = SharedText::new(&text).expect("a new document accepts any text");
        let editor = cx.new(|cx| SharedEditor::new(doc, window, cx));
        let subscription = cx.subscribe_in(&editor, window, |this, _, _: &Changed, window, cx| {
            this.update_preview(window, cx);
        });
        let (compiler, status) = match compiler_for(file.as_ref().map(TextFile::path)) {
            Ok(compiler) => (Some(Arc::new(Mutex::new(compiler))), "".into()),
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
            _subscription: subscription,
        };
        this.update_preview(window, cx);
        this
    }

    /// Recompiles in the background once typing pauses briefly. Replacing the
    /// task drops an older result before it can overwrite a newer one.
    fn update_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(compiler) = self.compiler.clone() else {
            return;
        };
        let editor = self.editor.clone();
        let scale = window.scale_factor() * ZOOM;
        self.preview = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let text = editor.read_with(cx, |editor, _| editor.text());
            let (pages, problems) = cx
                .background_spawn(async move {
                    let output = compiler.lock().expect("compiler lock").compile(&text);
                    let pages = output.pdf.map(|pdf| render_pages(pdf, scale));
                    (pages, output.problems)
                })
                .await;
            this.update(cx, |this, cx| {
                match pages {
                    Some(Ok(pages)) => {
                        let pages = pages.into_iter().map(|page| to_page(page, scale));
                        for old in std::mem::replace(&mut this.pages, pages.collect()) {
                            cx.drop_image(old.image, None);
                        }
                        this.status = "".into();
                    }
                    Some(Err(error)) => this.status = format!("Preview failed: {error:#}").into(),
                    // Keep the last good pages while the text has errors.
                    None => {}
                }
                this.problems = problems;
                cx.notify();
            })
            .ok();
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        self.status = match &self.file {
            None => "This sample has no file to save to.".into(),
            Some(file) => match file.save(&self.editor.read(cx).text()) {
                Ok(()) => "Saved".into(),
                Err(error) => format!("Could not save: {error}").into(),
            },
        };
        cx.notify();
    }
}

fn compiler_for(path: Option<&Path>) -> Result<Compiler, SharedString> {
    let path = path.unwrap_or(Path::new("/welcome.typ"));
    if path.extension().is_none_or(|it| it != "typ") {
        return Err("No preview for this file type yet.".into());
    }
    let root = path.parent().unwrap_or(Path::new("/"));
    Compiler::new(root, path).map_err(|error| format!("No preview: {error:#}").into())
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
            SharedString::from(format!("{kind}: {}{hints}", problem.message))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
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
                    .child(problem.unwrap_or_else(|| self.status.clone())),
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
