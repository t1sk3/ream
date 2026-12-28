//! The page design: paper, margins, font, spacing, headers and footers,
//! headings and a title page, for the whole document. It is kept in
//! `created/page` next to the main file, which uses it after its own
//! settings; see `ream_creators::page`.

use std::{
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Render, RenderImage, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Task, Window,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div, img, px, rgb,
};
use ream_creators::{
    Creator as _, Language, imports,
    page::{self, Font, Line, PageDesign, Paper, Spacing, TitlePage},
};
use ream_project::{TextFile, encoding::read_text};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::{
    Workspace,
    created::{bottom, finishing, group},
    table_creator::{ChangedByHand, creator_language},
};
use crate::preview::to_image;

const PREVIEW_DELAY: Duration = Duration::from_millis(300);
/// The colours headings can have, and none.
const COLORS: [(&str, Option<&str>); 5] = [
    (tr_mark!("Black"), None),
    (tr_mark!("Blue"), Some("1F4E79")),
    (tr_mark!("Green"), Some("2E7D32")),
    (tr_mark!("Red"), Some("A4262C")),
    (tr_mark!("Grey"), Some("595959")),
];

/// A header or footer: what goes left, in the middle and right.
struct LineFields([Entity<InputState>; 3]);

impl LineFields {
    fn new(line: &Line, window: &mut Window, cx: &mut App) -> Self {
        let hints = [tr!("Left"), tr!("Middle"), tr!("Right")];
        let texts = [&line.left, &line.center, &line.right];
        Self(std::array::from_fn(|it| {
            input(texts[it], hints[it], window, cx)
        }))
    }

    fn line(&self, cx: &App) -> Line {
        let [left, center, right] = self.0.each_ref().map(|it| it.read(cx).value().to_string());
        Line {
            left,
            center,
            right,
        }
    }
}

pub(super) struct PageCreator {
    paper: Paper,
    two_sided: bool,
    /// Top, bottom, inner and outer.
    margins: [Entity<InputState>; 4],
    font: Font,
    size: u32,
    spacing: Spacing,
    header: LineFields,
    footer: LineFields,
    sans_headings: bool,
    heading_color: Option<String>,
    has_title_page: bool,
    /// Title, subtitle, author, kind, supervisor, institution and date.
    title_page: [Entity<InputState>; 7],
    /// The main file makes a title page of its own.
    own_title_page: bool,
    pages: Vec<Arc<RenderImage>>,
    code: SharedString,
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

/// A number of centimetres, with a point or a comma.
fn centimetres(text: &str) -> Option<f32> {
    text.trim()
        .trim_end_matches("cm")
        .trim()
        .replace(',', ".")
        .parse()
        .ok()
        .filter(|it: &f32| it.is_finite() && *it > 0.)
}

/// The text of the margin as typed: 2.5 rather than 2.50.
fn shown(value: f32) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl PageCreator {
    pub(super) fn new(
        design: &PageDesign,
        language: Language,
        own_title_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let margins = std::array::from_fn(|it| {
            let hint = [tr!("Top"), tr!("Bottom"), tr!("Inner"), tr!("Outer")][it];
            input(&shown(design.margins[it]), hint, window, cx)
        });
        let page = design.title_page.clone().unwrap_or_else(|| TitlePage {
            title: tr!("The Title").to_owned(),
            ..TitlePage::default()
        });
        let texts = [
            (&page.title, tr!("Title")),
            (&page.subtitle, tr!("Subtitle")),
            (&page.author, tr!("Author")),
            (
                &page.kind,
                tr!("Such as “A thesis submitted for the degree of Master of Science”"),
            ),
            (&page.supervisor, tr!("Such as “Supervisor: Prof. A. Name”")),
            (&page.institution, tr!("University, faculty or company")),
            (&page.date, tr!("Empty for the day it is built")),
        ];
        let title_page = texts.map(|(text, hint)| input(text, hint, window, cx));
        let header = LineFields::new(&design.header, window, cx);
        let footer = LineFields::new(&design.footer, window, cx);
        let fields: Vec<Entity<InputState>> = margins
            .iter()
            .chain(&title_page)
            .chain(&header.0)
            .chain(&footer.0)
            .cloned()
            .collect();
        let subscriptions = fields
            .iter()
            .map(|field| {
                cx.subscribe_in(field, window, |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                })
            })
            .collect();
        let mut creator = Self {
            paper: design.paper,
            two_sided: design.two_sided,
            margins,
            font: design.font,
            size: design.size(),
            spacing: design.spacing,
            header,
            footer,
            sans_headings: design.sans_headings,
            heading_color: design.heading_color.clone(),
            has_title_page: design.title_page.is_some(),
            title_page,
            own_title_page,
            pages: Vec::new(),
            code: SharedString::default(),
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

    pub(super) fn design(&self, cx: &App) -> PageDesign {
        let defaults = PageDesign::default();
        let margins = std::array::from_fn(|it| {
            centimetres(&self.margins[it].read(cx).value()).unwrap_or(defaults.margins[it])
        });
        let [title, subtitle, author, kind, supervisor, institution, date] = self
            .title_page
            .each_ref()
            .map(|it| it.read(cx).value().trim().to_owned());
        PageDesign {
            paper: self.paper,
            margins,
            two_sided: self.two_sided,
            font: self.font,
            size: self.size,
            spacing: self.spacing,
            header: self.header.line(cx),
            footer: self.footer.line(cx),
            sans_headings: self.sans_headings,
            heading_color: self.heading_color.clone(),
            title_page: self.has_title_page.then_some(TitlePage {
                title,
                subtitle,
                author,
                kind,
                supervisor,
                institution,
                date,
            }),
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

    /// The first pages of a sample document, made by Typst, which is quick.
    fn show_preview(&mut self, cx: &mut Context<Self>) {
        let design = self.design(cx);
        self.code = design.write(self.language).text.into();
        let sample = sample(&design);
        let main = env::temp_dir().join("ream-page-preview.typ");
        if self.compiler.is_none() {
            self.compiler = Compiler::new(&env::temp_dir(), &main).ok();
        }
        let Some(compiler) = &mut self.compiler else {
            return;
        };
        let output = compiler.compile(&[(main, sample)]);
        if let Some(pages) = output.pdf.and_then(|pdf| render_pages(pdf, 0.6).ok()) {
            self.pages = pages.into_iter().take(4).map(to_image).collect();
        }
    }
}

impl Render for PageCreator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let mono = theme.mono_font_family.clone();
        let row = |name: &'static str| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().w(px(110.)).text_sm().child(name))
        };
        let mut papers = group(border);
        for (index, paper) in Paper::ALL.into_iter().enumerate() {
            papers = papers.child(
                small(("paper", index), paper.name())
                    .selected(self.paper == paper)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.paper = paper;
                        this.refresh(cx);
                    })),
            );
        }
        let two_sided = small("two-sided", tr!("Two-sided"))
            .selected(self.two_sided)
            .on_click(cx.listener(|this, _, _, cx| {
                this.two_sided = !this.two_sided;
                this.refresh(cx);
            }));
        let margin_names = if self.two_sided {
            [tr!("Top"), tr!("Bottom"), tr!("Inner"), tr!("Outer")]
        } else {
            [tr!("Top"), tr!("Bottom"), tr!("Left"), tr!("Right")]
        };
        let mut margins = row(tr!("Margins (cm)"));
        for (name, field) in margin_names.into_iter().zip(&self.margins) {
            margins = margins.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(name))
                    .child(
                        div().w(px(52.)).child(
                            Input::new(field)
                                .aria_label(format!("{}: {name}", tr!("Margins (cm)")))
                                .small(),
                        ),
                    ),
            );
        }
        let mut fonts = group(border);
        for (index, font) in Font::ALL.into_iter().enumerate() {
            let name = match font {
                Font::Modern => tr!("Computer Modern"),
                Font::Libertinus => tr!("Libertinus"),
                Font::Sans => tr!("Sans serif"),
            };
            fonts = fonts.child(
                small(("font", index), name)
                    .selected(self.font == font)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.font = font;
                        this.refresh(cx);
                    })),
            );
        }
        let mut sizes = group(border);
        for size in [10, 11, 12] {
            sizes = sizes.child(
                small(("size", size as usize), format!("{size} pt"))
                    .selected(self.size == size)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.size = size;
                        this.refresh(cx);
                    })),
            );
        }
        let mut spacings = group(border);
        for (index, spacing) in Spacing::ALL.into_iter().enumerate() {
            let name = match spacing {
                Spacing::Single => tr!("Single"),
                Spacing::OneHalf => tr!("One and a half"),
                Spacing::Double => tr!("Double"),
            };
            spacings = spacings.child(
                small(("spacing", index), name)
                    .selected(self.spacing == spacing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.spacing = spacing;
                        this.refresh(cx);
                    })),
            );
        }
        let line = |name: &'static str, fields: &LineFields| {
            let mut out = row(name);
            let places = [tr!("Left"), tr!("Middle"), tr!("Right")];
            for (place, field) in places.into_iter().zip(&fields.0) {
                out = out.child(
                    div().w(px(118.)).child(
                        Input::new(field)
                            .aria_label(format!("{name}: {place}"))
                            .small(),
                    ),
                );
            }
            out
        };
        let mut colors = group(border);
        for (index, (name, color)) in COLORS.into_iter().enumerate() {
            let selected = self.heading_color.as_deref() == color;
            let swatch = match color {
                Some(hex) => div()
                    .size(px(14.))
                    .rounded_sm()
                    .bg(rgb(u32::from_str_radix(hex, 16).unwrap_or(0))),
                None => div().text_xs().child(tr!("Black")),
            };
            colors = colors.child(
                Button::new(("heading-color", index))
                    .accessibility_label(ream_i18n::text(name))
                    .small()
                    .outline()
                    .child(swatch)
                    .selected(selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.heading_color = color.map(str::to_owned);
                        this.refresh(cx);
                    })),
            );
        }
        let headings = row(tr!("Headings"))
            .child(
                small("sans-headings", tr!("Sans serif"))
                    .selected(self.sans_headings)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sans_headings = !this.sans_headings;
                        this.refresh(cx);
                    })),
            )
            .child(colors);
        let title_toggle = row(tr!("Title page")).child(
            small("title-page", tr!("Title page"))
                .selected(self.has_title_page)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.has_title_page = !this.has_title_page;
                    this.refresh(cx);
                })),
        );
        let title_fields =
            self.has_title_page.then(|| {
                let names = [
                    tr!("Title"),
                    tr!("Subtitle"),
                    tr!("Author"),
                    tr!("Kind"),
                    tr!("Supervisor"),
                    tr!("Institution"),
                    tr!("Date"),
                ];
                div().flex().flex_col().gap_1().children(
                    names
                        .into_iter()
                        .zip(&self.title_page)
                        .map(|(name, field)| {
                            row(name).child(
                                div()
                                    .flex_1()
                                    .child(Input::new(field).aria_label(name).small()),
                            )
                        }),
                )
            });
        let own_title = (self.has_title_page && self.own_title_page).then(|| {
            div().text_sm().text_color(warning).child(tr!(
                "The main file makes a title page of its own, which stays. Take it out, or turn off Title page here."
            ))
        });
        let settings = div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .child(row(tr!("Paper")).child(papers).child(two_sided))
            .child(margins)
            .child(row(tr!("Font")).child(fonts).child(sizes))
            .child(row(tr!("Line spacing")).child(spacings))
            .child(line(tr!("Header"), &self.header))
            .child(line(tr!("Footer"), &self.footer))
            .child(headings)
            .child(title_toggle)
            .children(title_fields)
            .children(own_title);
        let preview = div()
            .id("page-preview")
            .w(px(300.))
            .h(px(520.))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .p_2()
            .rounded_md()
            .bg(theme.muted)
            .overflow_y_scroll()
            .children(self.pages.iter().map(|page| {
                img(page.clone())
                    .w_full()
                    .object_fit(ObjectFit::Contain)
                    .border_1()
                    .border_color(border)
            }));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().gap_3().child(settings).child(preview))
            .child(
                div()
                    .id("page-code")
                    .h(px(110.))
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
            )
            .child(bottom(
                "page-help",
                vec![
                    tr!(
                        "In headers and footers, {page} is the page number, {chapter} the chapter, and {title} the title."
                    )
                    .into(),
                    tr!("The preview is a sample text, made by Typst.").into(),
                ],
            ))
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
    }
}

/// A few pages of text with the design, in Typst.
fn sample(design: &PageDesign) -> String {
    let code = design.write(Language::Typst).text;
    let title = if design.title_page.is_some() {
        "#title-page()\n"
    } else {
        ""
    };
    format!(
        "{code}\n#set heading(numbering: \"1.1\")\n#show: page-design\n{title}\
         = Introduction\n#lorem(160)\n\n== Background\n#lorem(220)\n\n= Method\n#lorem(120)\n"
    )
}

/// Whether the main file makes a title page itself.
fn has_own_title_page(main: &str, language: Language) -> bool {
    match language {
        Language::Latex => {
            let text: String = main
                .lines()
                .map(|it| it.split('%').next().unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n");
            text.contains("\\maketitle") || text.contains("\\begin{titlepage}")
        }
        // A title page in Typst is any page, with nothing to tell it by.
        Language::Typst => false,
    }
}

impl Workspace {
    /// The main file of the active document, with its language.
    fn main_for_design(&self, cx: &App) -> Result<(PathBuf, Language)> {
        let Some(document) = self.active_document() else {
            bail!(tr!("Open a document first"));
        };
        let document = document.read(cx);
        if document.path().is_none() {
            bail!(tr!(
                "Save the document first: the page design goes next to it"
            ));
        }
        let main = self
            .main_file_of(document, cx)
            .unwrap_or_else(|| document.place());
        let Some(language) = creator_language(&main) else {
            bail!(tr!(
                "Pages can only be designed for LaTeX and Typst documents"
            ));
        };
        Ok((main, language))
    }

    pub(super) fn ask_for_page_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let (main, language) = match self.main_for_design(cx) {
            Ok(found) => found,
            Err(error) => {
                self.status = crate::problem::explain(&error).into();
                return cx.notify();
            }
        };
        let file = design_file(&main, language);
        let design = read_text(&file)
            .ok()
            .and_then(|it| ream_creators::open(&it).ok())
            .filter(|it| it.kind == PageDesign::KIND)
            .and_then(|it| it.model::<PageDesign>().ok());
        match design {
            Some(design) => self.open_page_creator(&design, language, Some(file), window, cx),
            None => {
                let design = PageDesign {
                    size: class_size(&self.text_of(&main, cx)).unwrap_or(11),
                    ..PageDesign::default()
                };
                self.open_page_creator(&design, language, None, window, cx)
            }
        };
    }

    /// The text of `path`, as it is open or on disk.
    pub(super) fn text_of(&self, path: &Path, cx: &App) -> String {
        self.project_texts(cx)
            .into_iter()
            .find(|it| is_same_file(&it.path, path))
            .map(|it| it.text)
            .or_else(|| read_text(path).ok())
            .unwrap_or_default()
    }

    /// The window of the page design. `file` is the design's file, if it
    /// has one already.
    pub(super) fn open_page_creator(
        &mut self,
        design: &PageDesign,
        language: Language,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PageCreator> {
        let main = file
            .as_deref()
            .and_then(main_of_design)
            .filter(|it| it.exists())
            .or_else(|| self.main_for_design(cx).ok().map(|it| it.0));
        let own_title_page = main
            .as_deref()
            .is_some_and(|it| has_own_title_page(&self.text_of(it, cx), language));
        let creator = cx.new(|cx| PageCreator::new(design, language, own_title_page, window, cx));
        let workspace = cx.entity();
        let save = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                let design = creator.read(cx).design(cx);
                let is_sure = creator.read(cx).overwrites_changes;
                let saved = match &main {
                    Some(main) => workspace.update(cx, |it, cx| {
                        it.save_page_design(&design, main, is_sure, window, cx)
                    }),
                    None => Err(anyhow::anyhow!(tr!("Open a document first"))),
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
            let finish = save.clone();
            dialog
                .title(tr!("Page Design"))
                .w(px(960.))
                .child(finishing(content.clone(), move |window, cx| {
                    finish(window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("save-page-design")
                                .flex_1()
                                .primary()
                                .label(tr!("Apply"))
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

    /// Writes the design next to `main`, and has `main` use it: the line
    /// that reads it, the title page, the size of the text, and in LaTeX the
    /// packages it needs.
    pub(super) fn save_page_design(
        &mut self,
        design: &PageDesign,
        main: &Path,
        is_sure: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let language = creator_language(main).context("not a document")?;
        let file = design_file(main, language);
        if !is_sure
            && let Ok(old) = read_text(&file)
            && ream_creators::open(&old).is_ok_and(|it| it.is_changed_by_hand)
        {
            return Err(ChangedByHand.into());
        }
        let written = ream_creators::write(design, language, "packages.typ")?;
        fs::create_dir_all(file.parent().context("no folder")?)?;
        let encoding = self.encoding_of(main, cx);
        let encoding = encoding.filter(|_| language == Language::Latex);
        let text_file = TextFile::missing(file).in_encoding(encoding);
        text_file.save(&written.text)?;

        let texts = self.project_texts(cx);
        let main_text = texts
            .iter()
            .find(|it| is_same_file(&it.path, main))
            .cloned()
            .context("the main file is not in the project")?;
        let path = format!("created/{}", page::FILE);
        let mut new = page::use_in_main(&main_text.text, language, &path, design);
        if language == Language::Latex {
            let folder = main.parent().unwrap_or(main).to_path_buf();
            let read = |name: &str| read_text(&folder.join(name)).ok();
            let plan = imports::latex::plan(&new, &written.code.needs, &read);
            new = imports::latex::apply(&new, &plan);
        }
        if new != main_text.text {
            self.change_text(&main_text, &new, window, cx)?;
        }
        let name = main
            .file_name()
            .map_or(String::new(), |it| it.to_string_lossy().into_owned());
        self.status = tr!("Applied the page design to {file}", file = name).into();
        self.scan_folder(cx);
        let workspace = cx.entity();
        window.defer(cx, move |_, cx| {
            workspace.update(cx, |it, cx| it.refresh_previews(true, |_| true, cx));
        });
        cx.notify();
        Ok(())
    }
}

/// Whether two paths name one file, also when one of them is spelled
/// another way, as macOS's `/private/var` and Windows's short names are.
fn is_same_file(one: &Path, other: &Path) -> bool {
    one == other
        || matches!(
            (one.canonicalize(), other.canonicalize()),
            (Ok(one), Ok(other)) if one == other
        )
}

/// `created/page.tex` or `.typ` in the folder of `main`.
fn design_file(main: &Path, language: Language) -> PathBuf {
    let folder = main.parent().unwrap_or(main);
    folder
        .join("created")
        .join(format!("{}.{}", page::FILE, language.ending()))
}

/// The main file a design belongs to: `main.tex` or `main.typ` two up, or
/// else the only file of the language there.
fn main_of_design(file: &Path) -> Option<PathBuf> {
    let ending = file.extension()?.to_str()?;
    let folder = file.parent()?.parent()?;
    let main = folder.join(format!("main.{ending}"));
    if main.exists() {
        return Some(main);
    }
    let mut found = fs::read_dir(folder)
        .ok()?
        .filter_map(|it| it.ok().map(|it| it.path()))
        .filter(|it| it.extension().is_some_and(|it| it == ending));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The size in `\documentclass[11pt]`.
fn class_size(text: &str) -> Option<u32> {
    let start = text.find("\\documentclass[")? + "\\documentclass[".len();
    let options = &text[start..start + text[start..].find(']')?];
    options
        .split(',')
        .find_map(|it| it.trim().strip_suffix("pt")?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_take_a_comma() {
        assert_eq!(centimetres("2,5"), Some(2.5));
        assert_eq!(centimetres(" 3 cm"), Some(3.));
        assert_eq!(centimetres("-1"), None);
        assert_eq!(shown(2.5), "2.5");
        assert_eq!(shown(3.0), "3");
    }

    #[test]
    fn the_preview_compiles_with_every_choice() {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("sample.typ");
        let mut compiler = Compiler::new(folder.path(), &main).unwrap();
        let header = Line {
            left: "{chapter}".into(),
            right: "{title} \\ # $ {".into(),
            ..Line::default()
        };
        for (index, font) in Font::ALL.into_iter().enumerate() {
            let design = PageDesign {
                paper: Paper::ALL[index],
                two_sided: index == 1,
                font,
                spacing: Spacing::ALL[index],
                header: header.clone(),
                sans_headings: index > 0,
                heading_color: COLORS[index + 1].1.map(str::to_owned),
                title_page: (index != 2).then(TitlePage::default),
                ..PageDesign::default()
            };
            let output = compiler.compile(&[(main.clone(), sample(&design))]);
            // The sans serif is offered for download where it is missing.
            let problems: Vec<_> = output
                .problems
                .iter()
                .filter(|it| ream_typeset::missing_font(&it.message) != Some("source sans 3"))
                .collect();
            assert!(
                output.pdf.is_some() && problems.is_empty(),
                "{:?}\n{}",
                output.problems,
                sample(&design)
            );
        }
    }

    #[test]
    fn title_pages_of_their_own_are_found() {
        let latex = |text| has_own_title_page(text, Language::Latex);
        assert!(latex("\\begin{document}\n\\maketitle\n"));
        assert!(!latex("% \\maketitle\n\\reamtitlepage\n"));
        assert_eq!(
            class_size("\\documentclass[a4paper, 12pt]{article}"),
            Some(12)
        );
        assert_eq!(class_size("\\documentclass{article}"), None);
    }
}
