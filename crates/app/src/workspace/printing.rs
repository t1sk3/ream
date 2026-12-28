//! Printing the preview: choosing a printer, copies, pages and both sides.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputState},
        radio::{Radio, RadioGroup},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::Workspace;
use crate::print::{Cups, Job, Printer};

pub(super) struct PrintDialog {
    printers: Vec<Printer>,
    chosen: usize,
    copies: Entity<InputState>,
    pages: Entity<InputState>,
    two_sided: bool,
    pub(super) problem: Option<SharedString>,
}

impl Workspace {
    pub(super) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preview = self.active_preview(cx);
        if let Some(preview) = preview.filter(|it| it.read(cx).builds_notes()) {
            let name = name_of(preview.read(cx).main());
            self.with_whole(&preview, window, cx, |this, pdf, window, cx| {
                this.print_pdf(pdf, name, window, cx);
            });
        } else if let Some((pdf, name)) = self.pdf_to_print(cx) {
            self.print_pdf(pdf, name, window, cx);
        } else {
            cx.notify();
        }
    }

    fn print_pdf(
        &mut self,
        pdf: Arc<Vec<u8>>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cfg!(windows) {
            self.print_elsewhere(pdf, name, cx);
            return cx.notify();
        }
        let printers = match Cups::default().printers() {
            Ok(printers) if !printers.is_empty() => printers,
            Ok(_) => {
                self.status =
                    tr!("No printer is set up. Add one in the settings of your system.").into();
                return cx.notify();
            }
            Err(error) => {
                self.status = format!("{error:#}").into();
                return cx.notify();
            }
        };
        let copies = cx.new(|cx| InputState::new(window, cx).default_value("1"));
        let pages =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("All, or for example 1-3, 5")));
        let dialog = cx.new(|_| PrintDialog {
            printers,
            chosen: 0,
            copies,
            pages,
            two_sided: false,
            problem: None,
        });
        let workspace = cx.entity();
        let send = {
            let dialog = dialog.clone();
            Rc::new(move |cx: &mut App| -> bool {
                let job = dialog.read(cx).job(cx);
                let sent = job.and_then(|job| {
                    let file = keep_for_printing(&pdf, &name)?;
                    Cups::default()
                        .print(&job, &file)
                        .map(|id| (job.printer, id))
                });
                match sent {
                    Ok((printer, id)) => {
                        workspace.update(cx, |it, cx| {
                            let printer = printer.replace('_', " ");
                            it.status =
                                tr!("Sent to {printer} as {id}.", printer = printer, id = id)
                                    .into();
                            cx.notify();
                        });
                        true
                    }
                    Err(error) => {
                        dialog.update(cx, |it, cx| {
                            it.problem = Some(format!("{error:#}").into());
                            cx.notify();
                        });
                        false
                    }
                }
            })
        };
        window.open_dialog(cx, move |it, _, _| {
            let (on_enter, on_click) = (send.clone(), send.clone());
            it.title(tr!("Print"))
                .w(px(420.))
                .child(dialog.clone())
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("print")
                                .flex_1()
                                .primary()
                                .label(tr!("Print"))
                                .on_click(move |_, window, cx| {
                                    if on_click(cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
                .on_ok(move |_, _, cx| on_enter(cx))
        });
    }

    /// The PDF of the open document, and a name for it.
    fn pdf_to_print(&mut self, cx: &mut Context<Self>) -> Option<(Arc<Vec<u8>>, String)> {
        let main = self
            .active_document()
            .and_then(|document| self.main_file_of(document.read(cx), cx));
        let preview = self.active_preview(cx);
        let Some((main, preview)) = main.zip(preview) else {
            self.status = tr!("This file has no preview to print").into();
            return None;
        };
        let Some(pdf) = preview.read(cx).whole_pdf() else {
            self.status = tr!("Nothing to print yet: there is no finished preview").into();
            return None;
        };
        Some((pdf, name_of(&main)))
    }

    fn print_elsewhere(&mut self, pdf: Arc<Vec<u8>>, name: String, cx: &mut Context<Self>) {
        let result = keep_for_printing(&pdf, &name)
            .and_then(|file| crate::print::print_on_windows(&file).map(|()| file));
        match result {
            Ok(_) => self.status = tr!("Sent to the program that prints PDF files.").into(),
            Err(_) => {
                // At least the reader that opens PDFs can print them.
                if let Ok(file) = keep_for_printing(&pdf, &name) {
                    cx.open_with_system(&file);
                }
                self.status = tr!("Opened in your PDF reader: print it from there.").into();
            }
        }
    }
}

fn name_of(main: &Path) -> String {
    let name = main.file_stem();
    name.map_or("document".into(), |it| it.to_string_lossy().into_owned())
}

/// CUPS reads the file while it takes the job; other programs later, so it
/// stays until the next time.
fn keep_for_printing(pdf: &[u8], name: &str) -> anyhow::Result<PathBuf> {
    let folder = std::env::temp_dir().join("ream-print");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{name}.pdf"));
    std::fs::write(&file, pdf)?;
    Ok(file)
}

impl PrintDialog {
    fn job(&self, cx: &gpui_kit::App) -> anyhow::Result<Job> {
        let printer = self.printers.get(self.chosen);
        let copies = self.copies.read(cx).value().trim().parse().unwrap_or(0);
        Ok(Job {
            printer: printer.map(|it| it.name.clone()).unwrap_or_default(),
            copies,
            pages: self.pages.read(cx).value().to_string(),
            two_sided: self.two_sided,
        })
    }
}

impl Render for PrintDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let label = |text: &str| div().text_sm().text_color(muted).child(text.to_string());
        let mut printers = RadioGroup::vertical("printers")
            .selected_index(Some(self.chosen))
            .on_change(cx.listener(|this, index: &usize, _, cx| {
                this.chosen = *index;
                cx.notify();
            }));
        for (index, printer) in self.printers.iter().enumerate() {
            let name = printer.name.replace('_', " ");
            let name = if printer.is_default {
                format!("{name} (default)")
            } else {
                name
            };
            printers = printers.child(Radio::new(("printer", index)).label(name));
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(label(tr!("Printer")))
            .child(printers)
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .w(px(90.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(label(tr!("Copies")))
                            .child(Input::new(&self.copies).aria_label(tr!("Copies"))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(label(tr!("Pages")))
                            .child(Input::new(&self.pages).aria_label(tr!("Pages"))),
                    ),
            )
            .child(
                Checkbox::new("two-sided")
                    .label(tr!("Both sides of the paper"))
                    .checked(self.two_sided)
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.two_sided = *on;
                        cx.notify();
                    })),
            )
            .when_some(self.problem.clone(), |it, problem| {
                it.child(div().text_sm().text_color(cx.theme().danger).child(problem))
            })
    }
}
