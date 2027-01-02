//! The listing creator: code with line numbers and marked lines, or an
//! algorithm in steps, with a preview from the Typst code. It goes into a
//! file of its own under `created/listings`.

use std::{env, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Render, RenderImage, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
    },
    div, img, px,
};
use ream_creators::{
    Creator as _, Language,
    listing::{Kind, LANGUAGES, Listing},
};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, finishing, group},
    table_creator::{ChangedByHand, creator_language, name_from},
};
use crate::preview::to_image;

/// The folder for created listings, in the folder of the main file.
pub(super) const FOLDER: &str = "created/listings";
const PREVIEW_DELAY: Duration = Duration::from_millis(300);

pub(super) struct ListingCreator {
    kind: Kind,
    /// Typst's name of the programming language.
    code_language: String,
    text: Entity<TextareaState>,
    numbers: bool,
    first: Entity<InputState>,
    marked: Entity<InputState>,
    caption: Entity<InputState>,
    label: Entity<InputState>,
    preview: Option<Arc<RenderImage>>,
    code: SharedString,
    lost: Vec<String>,
    pub(super) problem: Option<SharedString>,
    overwrites_changes: bool,
    language: Language,
    compiler: Option<Compiler>,
    previewing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn input(text: &str, hint: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let (hint, text) = (hint.to_owned(), text.to_owned());
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(hint)
            .default_value(text)
    })
}

fn small(id: impl Into<gpui_kit::ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).small().outline().label(label)
}

impl ListingCreator {
    pub(super) fn new(
        listing: &Listing,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let body = listing.text.clone();
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(8, 16)
                .placeholder(tr!("Paste or type the code, or the steps of the algorithm"))
                .default_value(body)
        });
        let first = input(&listing.first.to_string(), "1", window, cx);
        let marked = input(&listing.marked, tr!("Such as 3-5, 8"), window, cx);
        let caption = input(
            &listing.caption,
            tr!("Such as “Reading the data”"),
            window,
            cx,
        );
        let label = input(&listing.label, tr!("Such as lst:read"), window, cx);
        let mut subscriptions =
            vec![
                cx.subscribe_in(&text, window, |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                }),
            ];
        for field in [&first, &marked, &caption, &label] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                },
            ));
        }
        let mut creator = Self {
            kind: listing.kind,
            code_language: listing.language.clone(),
            text,
            numbers: listing.numbers,
            first,
            marked,
            caption,
            label,
            preview: None,
            code: SharedString::default(),
            lost: Vec::new(),
            problem: None,
            overwrites_changes: false,
            language,
            compiler: None,
            previewing: None,
            _subscriptions: subscriptions,
        };
        creator.refresh(cx);
        creator
    }

    pub(super) fn listing(&self, cx: &App) -> Listing {
        let first = self.first.read(cx).value().trim().parse().unwrap_or(1);
        Listing {
            kind: self.kind,
            language: self.code_language.clone(),
            text: self.text.read(cx).value().to_string(),
            numbers: self.numbers,
            first: first.max(1),
            marked: self.marked.read(cx).value().trim().to_owned(),
            caption: self.caption.read(cx).value().trim().to_owned(),
            label: self.label.read(cx).value().trim().to_owned(),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.previewing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            this.update(cx, |this, cx| {
                this.show_preview(cx);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The preview is made from the Typst code, which is quick.
    fn show_preview(&mut self, cx: &mut Context<Self>) {
        let listing = self.listing(cx);
        let written = listing.write(self.language);
        self.lost = written.lost;
        self.code = written.text.into();
        let code = listing.write(Language::Typst).text;
        let main = env::temp_dir().join("ream-listing-preview.typ");
        if self.compiler.is_none() {
            self.compiler = Compiler::new(&env::temp_dir(), &main).ok();
        }
        let Some(compiler) = &mut self.compiler else {
            return;
        };
        let page = "#set page(width: 14cm, height: auto, margin: 8pt)\n";
        let output = compiler.compile(&[(main, format!("{page}{code}"))]);
        let image = output
            .pdf
            .and_then(|pdf| render_pages(pdf, 2.0).ok())
            .and_then(|pages| pages.into_iter().next());
        if let Some(image) = image {
            self.preview = Some(to_image(image));
        }
    }
}

impl Render for ListingCreator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let mono = theme.mono_font_family.clone();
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
        let kinds = group(border)
            .child(
                small("kind-code", tr!("Code"))
                    .icon(IconName::SquareTerminal)
                    .selected(self.kind == Kind::Code)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kind = Kind::Code;
                        this.refresh(cx);
                    })),
            )
            .child(
                small("kind-algorithm", tr!("Algorithm"))
                    .icon(IconName::ListOrdered)
                    .selected(self.kind == Kind::Algorithm)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kind = Kind::Algorithm;
                        this.refresh(cx);
                    })),
            );
        let languages = (self.kind == Kind::Code).then(|| {
            let mut languages = group(border);
            for (index, (shown, name, _)) in LANGUAGES.iter().enumerate() {
                let name = *name;
                let shown = if name.is_empty() {
                    tr!("Plain text")
                } else {
                    *shown
                };
                languages = languages.child(
                    small(("code-language", index), shown)
                        .selected(self.code_language == name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.code_language = name.to_owned();
                            this.refresh(cx);
                        })),
                );
            }
            languages
        });
        let numbers = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                small("numbers", tr!("Line numbers"))
                    .icon(IconName::ListOrdered)
                    .selected(self.numbers)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.numbers = !this.numbers;
                        this.refresh(cx);
                    })),
            )
            .child(div().text_sm().child(tr!("First line")))
            .child(
                div().w(px(60.)).child(
                    Input::new(&self.first)
                        .aria_label(tr!("First line"))
                        .small(),
                ),
            )
            .child(div().text_sm().child(tr!("Marked lines")))
            .child(
                div().w(px(140.)).child(
                    Input::new(&self.marked)
                        .aria_label(tr!("Marked lines"))
                        .small(),
                ),
            );
        let hint = match self.kind {
            Kind::Code => tr!("The code is shown as it is, coloured by its language."),
            Kind::Algorithm => tr!(
                "One step on each line. Spaces or tabs in front indent a step; if, then, else, for, each, do, while, repeat, until and return are bold. Formulas go between dollars, written as the document's language writes them."
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(kinds)
                    .children(languages),
            )
            .child(
                div()
                    .font_family(mono.clone())
                    .text_sm()
                    .child(Textarea::new(&self.text)),
            )
            .child(div().text_xs().text_color(muted).child(hint))
            .child(numbers)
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
                            .id("listing-preview")
                            .flex_1()
                            .h(px(200.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .p_2()
                            .bg(gpui_kit::white())
                            .rounded_md()
                            .overflow_y_scroll()
                            .children(self.preview.clone().map(|it| {
                                img(it).max_w_full().object_fit(ObjectFit::Contain)
                            })),
                    )
                    .child(
                        div()
                            .id("listing-code")
                            .flex_1()
                            .h(px(200.))
                            .overflow_scroll()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(border)
                            .font_family(mono)
                            .text_xs()
                            .whitespace_nowrap()
                            .children(
                                self.code
                                    .lines()
                                    .map(|line| div().child(SharedString::from(line.to_owned()))),
                            ),
                    ),
            )
            .child(bottom(
                "listing-help",
                vec![
                    tr!(
                        "Marked lines get a yellow background, by the numbers shown. {insert} inserts.",
                        insert = super::diagram_creator::shortcut("enter")
                    )
                    .into(),
                ],
            ))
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
    pub(super) fn ask_for_listing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status =
                tr!("Code and algorithms can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        // Selected text becomes the code.
        let document = document.read(cx);
        let (one, other) = document.editor.read(cx).selection(cx);
        let text = document
            .text(cx)
            .get(one.min(other)..one.max(other))
            .unwrap_or_default()
            .to_owned();
        let listing = Listing {
            text,
            ..Listing::default()
        };
        self.open_listing_creator(&listing, language, None, window, cx);
    }

    /// The window of the listing creator. A listing from `file` is saved
    /// back there; a new one goes to a file of its own, included at the caret.
    pub(super) fn open_listing_creator(
        &mut self,
        listing: &Listing,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ListingCreator> {
        let creator = cx.new(|cx| ListingCreator::new(listing, language, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let listing = creator.read(cx).listing(cx);
                let saved = if listing.text.trim().is_empty() {
                    Err(anyhow::anyhow!(tr!("Type or paste something first")))
                } else {
                    match &file {
                        None => {
                            workspace.update(cx, |it, cx| it.save_listing(&listing, window, cx))
                        }
                        Some(file) => {
                            let is_sure = creator.read(cx).overwrites_changes;
                            workspace.update(cx, |it, cx| {
                                it.save_created_again(&listing, file, is_sure, window, cx)
                            })
                        }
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
        let content = creator.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = save.clone();
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            let finish = save.clone();
            dialog
                .title(tr!("Code or Algorithm"))
                .w(px(860.))
                .child(finishing(content.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-listing")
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
        creator
    }

    /// Writes the listing to a file of its own and includes it at the caret.
    pub(super) fn save_listing(
        &mut self,
        listing: &Listing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let fallback = match listing.kind {
            Kind::Code => "listing",
            Kind::Algorithm => "algorithm",
        };
        let name = name_from(&listing.label, &listing.caption, fallback);
        self.save_created(FOLDER, &name, listing, |it, _| it.clone(), window, cx)
            .map(|_| ())
    }
}
