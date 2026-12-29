//! The slide creator: a talk as a list of slides, each with a layout, a
//! title, text in points and notes for the speaker, with a preview of the
//! slide from the Typst code. It goes into a file of its own under
//! `created/slides`, which a Beamer or Typst main file includes.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash as _, Hasher as _},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, PathPromptOptions, PromptButton, PromptLevel, Render, RenderImage,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
    },
    div, img, px, rgb,
};
use ream_creators::{
    Creator as _, Language,
    slides::{ACCENT, Deck, FOLDER, Layout, Slide},
};
use ream_project::encoding::read_text;
use ream_typeset::{pdf::Document as Pdf, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, finishing, group},
    figure_creator::PICTURE_FOLDER,
    table_creator::{ChangedByHand, creator_language, relative},
};
use crate::{
    player::{Mode, looks_like_slides, present},
    preview::to_image,
};

const PREVIEW_DELAY: Duration = Duration::from_millis(300);
/// A PDF file shown as slides is read whole, up to this size.
const MAX_PDF: u64 = 300 * 1024 * 1024;
const ACCENTS: [(&str, &str); 5] = [
    (tr_mark!("Blue"), ACCENT),
    (tr_mark!("Green"), "2E7D32"),
    (tr_mark!("Red"), "A4262C"),
    (tr_mark!("Purple"), "6A1B9A"),
    (tr_mark!("Grey"), "333333"),
];

/// The fields of one slide.
struct Row {
    layout: Layout,
    title: Entity<InputState>,
    text: Entity<TextareaState>,
    right: Entity<TextareaState>,
    /// A full path while it is edited.
    picture: String,
    steps: bool,
    notes: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}

pub(super) struct SlideCreator {
    title: Entity<InputState>,
    subtitle: Entity<InputState>,
    author: Entity<InputState>,
    institution: Entity<InputState>,
    date: Entity<InputState>,
    accent: String,
    rows: Vec<Row>,
    selected: usize,
    preview: Option<Arc<RenderImage>>,
    /// Pictures are copied here for the preview, as Typst reads only
    /// files in its folder.
    scratch: Option<tempfile::TempDir>,
    compiler: Option<Compiler>,
    pub(super) problem: Option<SharedString>,
    overwrites_changes: bool,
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

fn area(
    text: &str,
    hint: &str,
    rows: (usize, usize),
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextareaState> {
    let (hint, text) = (hint.to_owned(), text.to_owned());
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(rows.0, rows.1)
            .placeholder(hint)
            .default_value(text)
    })
}

fn small(id: impl Into<gpui_kit::ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).small().outline().label(label)
}

pub(super) fn layout_name(layout: Layout) -> &'static str {
    match layout {
        Layout::Title => tr!("Title"),
        Layout::Section => tr!("Section"),
        Layout::Outline => tr!("Outline"),
        Layout::Points => tr!("Points"),
        Layout::Columns => tr!("Two columns"),
        Layout::Picture => tr!("Picture"),
        Layout::Key => tr!("Key message"),
    }
}

impl SlideCreator {
    pub(super) fn new(deck: &Deck, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title = input(&deck.title, tr!("The title of the talk"), window, cx);
        let subtitle = input(&deck.subtitle, tr!("Subtitle"), window, cx);
        let author = input(&deck.author, tr!("Author"), window, cx);
        let institution = input(
            &deck.institution,
            tr!("University, faculty or company"),
            window,
            cx,
        );
        let date = input(&deck.date, tr!("Empty for the day it is built"), window, cx);
        let subscriptions = [&title, &subtitle, &author, &institution, &date]
            .into_iter()
            .map(|field| Self::follow(field, window, cx))
            .collect();
        let mut creator = Self {
            title,
            subtitle,
            author,
            institution,
            date,
            accent: deck.accent.clone(),
            rows: Vec::new(),
            selected: 0,
            preview: None,
            scratch: tempfile::tempdir().ok(),
            compiler: None,
            problem: None,
            overwrites_changes: false,
            previewing: None,
            _subscriptions: subscriptions,
        };
        for slide in &deck.slides {
            let row = creator.row(slide, window, cx);
            creator.rows.push(row);
        }
        creator.refresh(cx);
        creator
    }

    fn follow(
        field: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(field, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refresh(cx);
            }
        })
    }

    fn follow_area(
        field: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(field, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refresh(cx);
            }
        })
    }

    fn row(&mut self, slide: &Slide, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let title = input(&slide.title, tr!("The title of the slide"), window, cx);
        let text = area(
            &slide.text,
            tr!("- A point\n  - Under it\nOr plain text"),
            (5, 10),
            window,
            cx,
        );
        let right = area(&slide.right, tr!("The right column"), (5, 10), window, cx);
        let notes = area(
            &slide.notes,
            tr!("What to say; only you see it, in the player"),
            (2, 5),
            window,
            cx,
        );
        let subscriptions = vec![
            Self::follow(&title, window, cx),
            Self::follow_area(&text, window, cx),
            Self::follow_area(&right, window, cx),
        ];
        Row {
            layout: slide.layout,
            title,
            text,
            right,
            picture: slide.picture.clone(),
            steps: slide.steps,
            notes,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn deck(&self, cx: &App) -> Deck {
        let value = |it: &Entity<InputState>| it.read(cx).value().trim().to_owned();
        let area = |it: &Entity<TextareaState>| it.read(cx).value().trim_end().to_owned();
        Deck {
            title: value(&self.title),
            subtitle: value(&self.subtitle),
            author: value(&self.author),
            institution: value(&self.institution),
            date: value(&self.date),
            accent: self.accent.clone(),
            slides: self
                .rows
                .iter()
                .map(|row| Slide {
                    layout: row.layout,
                    title: value(&row.title),
                    text: area(&row.text),
                    right: area(&row.right),
                    picture: row.picture.clone(),
                    steps: row.steps,
                    notes: area(&row.notes),
                })
                .collect(),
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

    /// The selected slide, at its last step, drawn by Typst.
    fn show_preview(&mut self, cx: &mut Context<Self>) {
        let mut deck = self.deck(cx);
        let Some(folder) = self.scratch.as_ref().map(|it| it.path().to_path_buf()) else {
            return;
        };
        for slide in &mut deck.slides {
            if slide.picture.is_empty() {
                continue;
            }
            slide.picture = copy_for_preview(&folder, &slide.picture).unwrap_or_default();
        }
        let pages = deck.slide_of_pages();
        let Some(page) = pages.iter().rposition(|it| *it == self.selected) else {
            self.preview = None;
            return;
        };
        let main = folder.join("slides.typ");
        if self.compiler.is_none() {
            self.compiler = Compiler::new(&folder, &main).ok();
        }
        let Some(compiler) = &mut self.compiler else {
            return;
        };
        let output = compiler.compile(&[(main, deck.write(Language::Typst).text)]);
        let image = output
            .pdf
            .and_then(|pdf| Pdf::open(Arc::new(pdf)).ok())
            .and_then(|pdf| pdf.render(page, 0.8));
        self.preview = image.map(to_image);
    }

    fn add_slide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = (self.selected + 1).min(self.rows.len());
        let row = self.row(&Slide::new(Layout::Points, "", ""), window, cx);
        self.rows.insert(at, row);
        self.selected = at;
        self.refresh(cx);
    }

    fn move_slide(&mut self, index: usize, later: bool, cx: &mut Context<Self>) {
        let other = if later {
            index + 1
        } else {
            index.wrapping_sub(1)
        };
        if other < self.rows.len() {
            self.rows.swap(index, other);
            self.selected = other;
            self.refresh(cx);
        }
    }

    fn remove_slide(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.rows.len() > 1 && index < self.rows.len() {
            self.rows.remove(index);
            self.selected = self.selected.min(self.rows.len() - 1);
            self.refresh(cx);
        }
    }

    fn choose_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let index = self.selected;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = answer.await else {
                return;
            };
            this.update(cx, |this, cx| {
                if let (Some(file), Some(row)) = (files.first(), this.rows.get_mut(index)) {
                    row.picture = file.to_string_lossy().into_owned();
                    this.refresh(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(super) fn set_picture(&mut self, index: usize, path: &Path) {
        self.rows[index].picture = path.to_string_lossy().into_owned();
    }
}

/// A copy of the picture at `path` in `folder`, under a name that changes
/// with it, as the compiler keeps what it read.
fn copy_for_preview(folder: &Path, path: &str) -> Option<String> {
    let source = PathBuf::from(path);
    let meta = fs::metadata(&source).ok()?;
    let mut hasher = DefaultHasher::new();
    (&source, meta.len(), meta.modified().ok()).hash(&mut hasher);
    let ending = source.extension().map_or(String::new(), |it| {
        it.to_string_lossy().to_ascii_lowercase()
    });
    let name = format!("picture-{:x}.{ending}", hasher.finish());
    let copy = folder.join(&name);
    if !copy.exists() {
        fs::copy(&source, &copy).ok()?;
    }
    Some(name)
}

impl Render for SlideCreator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger, border, accent_bg) = (
            theme.muted_foreground,
            theme.danger,
            theme.border,
            theme.accent,
        );
        let field = |name: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(90.)).text_sm().child(name))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).aria_label(name).small()),
                )
        };
        let label = |name: &'static str| div().text_sm().child(name);

        // The list of slides.
        let mut list = div()
            .id("slide-list")
            .flex()
            .flex_col()
            .gap_1()
            .w(px(210.))
            .h(px(520.))
            .overflow_y_scroll();
        for (index, row) in self.rows.iter().enumerate() {
            let title = row.title.read(cx).value().trim().to_owned();
            let title = if row.layout == Layout::Title {
                self.title.read(cx).value().trim().to_owned()
            } else {
                title
            };
            let selected = index == self.selected;
            list = list.child(
                div()
                    .id(("slide", index))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when_selected(selected, accent_bg)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = index;
                        this.refresh(cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_sm()
                            .child(format!("{}. {}", index + 1, layout_name(row.layout)))
                            .child(div().text_xs().text_color(muted).child(title)),
                    )
                    .when_some_selected(selected, |it| {
                        it.child(
                            Button::new(("earlier", index))
                                .xsmall()
                                .ghost()
                                .icon(IconName::ChevronUp)
                                .tooltip(tr!("Move earlier"))
                                .disabled(index == 0)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_slide(index, false, cx)
                                })),
                        )
                        .child(
                            Button::new(("later", index))
                                .xsmall()
                                .ghost()
                                .icon(IconName::ChevronDown)
                                .tooltip(tr!("Move later"))
                                .disabled(index + 1 == self.rows.len())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_slide(index, true, cx)
                                })),
                        )
                        .child(
                            Button::new(("remove", index))
                                .xsmall()
                                .ghost()
                                .icon(IconName::Trash)
                                .tooltip(tr!("Remove the slide"))
                                .disabled(self.rows.len() == 1)
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.remove_slide(index, cx)),
                                ),
                        )
                    }),
            );
        }
        let list = div().flex().flex_col().gap_2().child(list).child(
            small("add-slide", tr!("Add slide"))
                .icon(IconName::Plus)
                .on_click(cx.listener(|this, _, window, cx| this.add_slide(window, cx))),
        );

        // The selected slide.
        let selected = self.selected.min(self.rows.len().saturating_sub(1));
        let mut editor = div().flex().flex_col().gap_2().flex_1();
        if let Some(row) = self.rows.get(selected) {
            let mut layouts = group(border);
            for (index, layout) in Layout::ALL.into_iter().enumerate() {
                layouts = layouts.child(
                    small(("layout", index), layout_name(layout))
                        .selected(row.layout == layout)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(row) = this.rows.get_mut(selected) {
                                row.layout = layout;
                            }
                            this.refresh(cx);
                        })),
                );
            }
            editor = editor.child(div().flex().flex_wrap().child(layouts));
            match row.layout {
                Layout::Title => {
                    let mut accents = group(border);
                    for (index, (name, hex)) in ACCENTS.into_iter().enumerate() {
                        accents = accents.child(
                            Button::new(("accent", index))
                                .accessibility_label(ream_i18n::text(name))
                                .small()
                                .outline()
                                .child(
                                    div()
                                        .size(px(14.))
                                        .rounded_sm()
                                        .bg(rgb(u32::from_str_radix(hex, 16).unwrap_or(0))),
                                )
                                .selected(self.accent.eq_ignore_ascii_case(hex))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.accent = hex.to_owned();
                                    this.refresh(cx);
                                })),
                        );
                    }
                    editor = editor
                        .child(field(tr!("Title"), &self.title))
                        .child(field(tr!("Subtitle"), &self.subtitle))
                        .child(field(tr!("Author"), &self.author))
                        .child(field(tr!("Institution"), &self.institution))
                        .child(field(tr!("Date"), &self.date))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(90.)).text_sm().child(tr!("Colour")))
                                .child(accents),
                        );
                }
                layout => {
                    editor = editor.child(field(tr!("Title"), &row.title));
                    if layout.has_text() {
                        let text = div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .child(Textarea::new(&row.text).aria_label(tr!("Text"))),
                            )
                            .children((layout == Layout::Columns).then(|| {
                                div().flex_1().child(
                                    Textarea::new(&row.right).aria_label(tr!("The right column")),
                                )
                            }));
                        editor = editor.child(text);
                    }
                    if layout == Layout::Picture {
                        let name = Path::new(&row.picture)
                            .file_name()
                            .map_or(String::new(), |it| it.to_string_lossy().into_owned());
                        editor = editor.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    small("choose-picture", tr!("Choose picture…"))
                                        .icon(IconName::ImagePlus)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.choose_picture(window, cx)
                                        })),
                                )
                                .child(div().text_sm().text_color(muted).child(name)),
                        );
                    }
                    if layout.has_text() && layout != Layout::Key {
                        editor = editor.child(
                            div().child(
                                small("steps", tr!("One point at a time"))
                                    .icon(IconName::ListOrdered)
                                    .selected(row.steps)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(row) = this.rows.get_mut(selected) {
                                            row.steps = !row.steps;
                                        }
                                        this.refresh(cx);
                                    })),
                            ),
                        );
                    }
                }
            }
            editor = editor
                .child(label(tr!("Notes")))
                .child(Textarea::new(&row.notes).aria_label(tr!("Notes")));
        }

        let preview = div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(360.))
            .child(
                div()
                    .h(px(203.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(border)
                    .bg(gpui_kit::white())
                    .overflow_hidden()
                    .children(
                        self.preview
                            .clone()
                            .map(|it| img(it).size_full().object_fit(ObjectFit::Contain)),
                    ),
            )
            .child(div().text_xs().text_color(muted).child(tr!(
                "A line that starts with - is a point; two spaces in front put it under the one before, and 1. numbers it. *Bold* is bold, and formulas go between dollars, written as the document's language writes them."
            )));

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().gap_3().child(list).child(editor).child(preview))
            .child(bottom(
                "slides-help",
                vec![
                    tr!(
                        "The preview shows the slide with all its points, made by Typst. {insert} inserts.",
                        insert = super::diagram_creator::shortcut("enter")
                    )
                    .into(),
                ],
            ))
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
    }
}

/// Small helpers for the list, to keep it readable.
trait Selected: Sized {
    fn when_selected(self, selected: bool, color: gpui_kit::Hsla) -> Self;
    fn when_some_selected(self, selected: bool, then: impl FnOnce(Self) -> Self) -> Self;
}

impl<T: gpui_kit::Styled> Selected for T {
    fn when_selected(self, selected: bool, color: gpui_kit::Hsla) -> Self {
        if selected { self.bg(color) } else { self }
    }

    fn when_some_selected(self, selected: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if selected { then(self) } else { self }
    }
}

/// A deck for a new talk: a title slide and a first slide of points.
pub(super) fn new_deck(author: &str) -> Deck {
    Deck {
        title: tr!("The Title of Your Talk").to_owned(),
        author: author.to_owned(),
        slides: vec![
            Slide::new(Layout::Title, "", ""),
            Slide::new(Layout::Points, "", ""),
        ],
        ..Deck::default()
    }
}

/// The deck with the paths of its pictures relative to the folder of
/// `file`, where it is written.
pub(super) fn with_paths_from(deck: &Deck, file: &Path) -> Deck {
    let mut deck = deck.clone();
    let folder = file.parent().unwrap_or(Path::new(""));
    let folder = folder.canonicalize().unwrap_or(folder.to_path_buf());
    for slide in &mut deck.slides {
        if Path::new(&slide.picture).is_absolute() {
            let source = PathBuf::from(&slide.picture);
            let source = source.canonicalize().unwrap_or(source);
            slide.picture = relative(&folder, &source);
        }
    }
    deck
}

/// The deck of a created file, with full paths to its pictures.
pub(super) fn with_full_paths(mut deck: Deck, file: &Path) -> Deck {
    let folder = file.parent().unwrap_or(Path::new(""));
    for slide in &mut deck.slides {
        if !slide.picture.is_empty() {
            slide.picture = folder.join(&slide.picture).to_string_lossy().into_owned();
        }
    }
    deck
}

impl Workspace {
    pub(super) fn ask_for_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let Some(language) = creator_language(&document.read(cx).place()) else {
            self.status = tr!("Slides can only go into LaTeX and Typst documents").into();
            return cx.notify();
        };
        if language == Language::Latex {
            let document = document.read(cx);
            let main = self
                .main_file_of(document, cx)
                .unwrap_or_else(|| document.place());
            let text = if Some(main.as_path()) == document.path() {
                document.text(cx)
            } else {
                read_text(&main).unwrap_or_default()
            };
            if !text.contains("{beamer}") {
                self.status = tr!(
                    "Slides go into a Beamer document, which starts with \\documentclass{beamer}. File → New from Template… has one."
                )
                .into();
                return cx.notify();
            }
        }
        let author = cx.global::<crate::settings::Settings>().name.clone();
        self.open_slide_creator(&new_deck(&author), None, window, cx);
    }

    /// The window of the slide creator. Slides from `file` are saved back
    /// there; new ones go to a file of their own, included at the caret.
    pub(super) fn open_slide_creator(
        &mut self,
        deck: &Deck,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SlideCreator> {
        let creator = cx.new(|cx| SlideCreator::new(deck, window, cx));
        let workspace = cx.entity();
        let is_new = file.is_none();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let deck = creator.read(cx).deck(cx);
                let saved = match &file {
                    None => workspace.update(cx, |it, cx| it.save_slides(&deck, window, cx)),
                    Some(file) => {
                        let is_sure = creator.read(cx).overwrites_changes;
                        workspace.update(cx, |it, cx| {
                            let mut deck = deck;
                            let paths = deck.slides.iter_mut().map(|it| &mut it.picture);
                            it.bring_in(paths, PICTURE_FOLDER)?;
                            let deck = with_paths_from(&deck, file);
                            it.save_created_again(&deck, file, is_sure, window, cx)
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
        let content = creator.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = save.clone();
            let label = if is_new { tr!("Insert") } else { tr!("Save") };
            let finish = save.clone();
            dialog
                .title(tr!("Slides"))
                .w(px(1100.))
                .child(finishing(content.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-slides")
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

    /// Writes the slides to a file of their own and includes it at the caret.
    pub(super) fn save_slides(
        &mut self,
        deck: &Deck,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let mut deck = deck.clone();
        self.bring_in(
            deck.slides.iter_mut().map(|it| &mut it.picture),
            PICTURE_FOLDER,
        )?;
        self.save_created(FOLDER, "talk", &deck, with_paths_from, window, cx)
            .map(|_| ())
    }

    /// The PDF to show as slides: the preview of the active document, or a
    /// PDF file that is open. With its notes, when Ream made the slides.
    /// `whole` is the PDF of the whole document, if it was built for this.
    fn slides_to_show(
        &mut self,
        whole: Option<Arc<Vec<u8>>>,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<Pdf>, Vec<String>)> {
        if let Some(viewer) = self.shown_viewer() {
            let Some(path) = viewer.read(cx).pdf_path().map(Path::to_path_buf) else {
                self.status = tr!("Open the slides first").into();
                cx.notify();
                return None;
            };
            let opened = fs::metadata(&path)
                .ok()
                .filter(|it| it.len() <= MAX_PDF)
                .and_then(|_| fs::read(&path).ok())
                .and_then(|bytes| Pdf::open(Arc::new(bytes)).ok());
            if opened.is_none() {
                self.status = tr!("This PDF cannot be shown as slides").into();
                cx.notify();
            }
            return opened.map(|it| (Arc::new(it), Vec::new()));
        }
        let Some(preview) = self.active_preview(cx) else {
            self.status = tr!("Open the slides first").into();
            cx.notify();
            return None;
        };
        let pdf = match whole {
            Some(whole) => Pdf::open(whole).ok().map(Arc::new),
            None => preview.read(cx).document(),
        };
        let Some(pdf) = pdf else {
            self.status = tr!("Build the slides first: there is nothing to show yet").into();
            cx.notify();
            return None;
        };
        let main = preview.read(cx).main().to_path_buf();
        let count = pdf.page_sizes().len();
        let notes = notes_of(&self.text_of(&main, cx), &main)
            .filter(|it| it.len() == count)
            .unwrap_or_default();
        Some((pdf, notes))
    }

    /// Shows the PDF of the active document as slides, from the first. A
    /// document whose pages are not wider than high asks first.
    pub(super) fn present(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let preview = self.active_preview(cx);
        let preview = preview.filter(|_| self.shown_viewer().is_none());
        if let Some(preview) = preview.filter(|it| it.read(cx).builds_notes()) {
            self.with_whole(&preview, window, cx, move |this, pdf, window, cx| {
                this.present_pdf(mode, Some(pdf), window, cx);
            });
        } else {
            self.present_pdf(mode, None, window, cx);
        }
    }

    fn present_pdf(
        &mut self,
        mode: Mode,
        whole: Option<Arc<Vec<u8>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((pdf, notes)) = self.slides_to_show(whole, cx) else {
            return;
        };
        let first = pdf.page_sizes().first().copied();
        if first.is_none_or(|(width, height)| looks_like_slides(width, height)) {
            return present(pdf, notes, mode, cx);
        }
        let answer = window.prompt(
            PromptLevel::Info,
            tr!("This document does not look like slides. Present anyway?"),
            Some(tr!("Its pages are higher than they are wide.")),
            &[
                PromptButton::new(tr!("Present")),
                PromptButton::cancel(tr!("Cancel")),
            ],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(0) {
                cx.update(|cx| present(pdf, notes, mode, cx));
            }
        })
        .detach();
    }
}

/// The notes for each page, from the slides of the creator that `main`
/// includes: one deck, which makes all the pages.
fn notes_of(main_text: &str, main: &Path) -> Option<Vec<String>> {
    let folder = main.parent()?;
    let mut decks = main_text.lines().filter_map(|line| {
        let included = ream_creators::included(line)?;
        if !included.contains(FOLDER) {
            return None;
        }
        let mut path = folder.join(included);
        if path.extension().is_none() {
            path.set_extension("tex");
        }
        let opened = ream_creators::open(&read_text(&path).ok()?).ok()?;
        opened.model::<Deck>().ok()
    });
    let deck = decks.next()?;
    if decks.next().is_some() {
        return None;
    }
    Some(
        deck.slide_of_pages()
            .into_iter()
            .map(|slide| deck.slides[slide].notes.clone())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_follow_the_pages_of_the_one_deck() {
        let folder = tempfile::tempdir().unwrap();
        let mut steps = Slide::new(Layout::Points, "Why", "- a\n- b");
        steps.steps = true;
        steps.notes = "Say why".into();
        let deck = Deck {
            slides: vec![Slide::new(Layout::Title, "", ""), steps],
            ..Deck::default()
        };
        let written = ream_creators::write(&deck, Language::Latex, "").unwrap();
        fs::create_dir_all(folder.path().join(FOLDER)).unwrap();
        fs::write(folder.path().join(FOLDER).join("talk.tex"), written.text).unwrap();
        let main = folder.path().join("main.tex");
        let text = "\\begin{document}\n\\input{created/slides/talk}\n\\end{document}\n";
        assert_eq!(notes_of(text, &main).unwrap(), ["", "Say why", "Say why"]);
        assert_eq!(notes_of("\\begin{document}\n", &main), None);
    }
}
