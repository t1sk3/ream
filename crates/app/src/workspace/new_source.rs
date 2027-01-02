//! A new source for the bibliography: a form per kind of source, filled in
//! by hand or from a DOI, an ISBN or an arXiv number. It goes into the
//! project's BibTeX file, or into Typst's YAML if the document uses one,
//! and is cited at the caret.

use std::{path::PathBuf, rc::Rc};

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_language::{
    bibliography,
    source::{Field, Id, Kind, NewSource, find_same, yaml_sources},
};
use ream_project::TextFile;

use super::{
    Workspace,
    created::{finishing, group, toolbar},
    picker::Pick,
    rename::{Found, ProjectText},
};
use crate::languages::language_of;

/// A bibliography of the project, to look for the source in.
#[derive(Clone)]
pub(super) struct Bibliography {
    pub path: PathBuf,
    pub text: String,
}

pub(super) struct SourceForm {
    lookup: Entity<InputState>,
    looking: Option<Task<()>>,
    pub(super) kind: Kind,
    authors: Entity<InputState>,
    title: Entity<InputState>,
    year: Entity<InputState>,
    key: Entity<InputState>,
    fields: Vec<(Field, Entity<InputState>)>,
    /// Where it goes: YAML for Typst's Hayagriva, or else BibTeX.
    is_yaml: bool,
    bibliographies: Vec<Bibliography>,
    /// The key and file of the same source, if the project has it.
    pub(super) same: Option<(String, String)>,
    code: SharedString,
    /// The key it gets if none is typed.
    suggested: String,
    message: Option<SharedString>,
    pub(super) problem: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

const ALL_FIELDS: [Field; 17] = [
    Field::Journal,
    Field::Volume,
    Field::Issue,
    Field::Number,
    Field::Pages,
    Field::Editors,
    Field::Edition,
    Field::Publisher,
    Field::Place,
    Field::Institution,
    Field::Degree,
    Field::Doi,
    Field::Isbn,
    Field::Arxiv,
    Field::Url,
    Field::Accessed,
    // The book of a chapter and the site of a page share the journal's
    // field: see `container`.
    Field::BookTitle,
];

/// The field that holds a value: those of the container are one.
fn holder(field: Field) -> Field {
    match field {
        Field::BookTitle | Field::Site => Field::Journal,
        it => it,
    }
}

fn people(text: &str) -> Vec<String> {
    text.split(';')
        .map(|it| it.trim().to_owned())
        .filter(|it| !it.is_empty())
        .collect()
}

impl SourceForm {
    pub(super) fn new(
        is_yaml: bool,
        bibliographies: Vec<Bibliography>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = |hint: &str, window: &mut Window, cx: &mut Context<Self>| {
            let hint = hint.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let lookup = input(
            tr!("A DOI, ISBN or arXiv number, or a link to one"),
            window,
            cx,
        );
        let authors = input(tr!("Last, First; Last, First"), window, cx);
        let title = input("", window, cx);
        let year = input("", window, cx);
        let key = input("", window, cx);
        let fields: Vec<_> = ALL_FIELDS
            .iter()
            .filter(|it| holder(**it) == **it)
            .map(|field| (*field, input(field.hint(), window, cx)))
            .collect();
        let mut subscriptions = Vec::new();
        let all = [&authors, &title, &year, &key]
            .into_iter()
            .chain(fields.iter().map(|it| &it.1));
        for it in all {
            subscriptions.push(cx.subscribe_in(
                it,
                window,
                |this, _, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(cx);
                    }
                },
            ));
        }
        subscriptions.push(cx.subscribe_in(
            &lookup,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.look_up(window, cx);
                }
            },
        ));
        let mut form = Self {
            lookup,
            looking: None,
            kind: Kind::Article,
            authors,
            title,
            year,
            key,
            fields,
            is_yaml,
            bibliographies,
            same: None,
            code: SharedString::default(),
            suggested: String::new(),
            message: None,
            problem: None,
            _subscriptions: subscriptions,
        };
        form.refresh(cx);
        form
    }

    pub(super) fn lookup_field(&self) -> &Entity<InputState> {
        &self.lookup
    }

    fn input(&self, field: Field) -> &Entity<InputState> {
        let field = holder(field);
        &self
            .fields
            .iter()
            .find(|it| it.0 == field)
            .expect("every field has an input")
            .1
    }

    /// The source as the form says.
    pub(super) fn source(&self, cx: &App) -> NewSource {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let field = |field| text(self.input(field));
        let shows = |field: Field| self.kind.fields().iter().any(|it| holder(*it) == field);
        // What another kind had stays in the form, but not in the source.
        let shown = |it: Field| if shows(it) { field(it) } else { String::new() };
        NewSource {
            kind: self.kind,
            key: text(&self.key),
            authors: people(&text(&self.authors)),
            title: text(&self.title),
            year: text(&self.year),
            container: shown(Field::Journal),
            volume: shown(Field::Volume),
            issue: shown(Field::Issue),
            number: shown(Field::Number),
            pages: shown(Field::Pages),
            editors: people(&shown(Field::Editors)),
            edition: shown(Field::Edition),
            publisher: shown(Field::Publisher),
            place: shown(Field::Place),
            institution: shown(Field::Institution),
            degree: shown(Field::Degree),
            doi: shown(Field::Doi),
            isbn: shown(Field::Isbn),
            arxiv: shown(Field::Arxiv),
            url: shown(Field::Url),
            accessed: shown(Field::Accessed),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let source = self.source(cx);
        self.code = if self.is_yaml {
            source.to_yaml()
        } else {
            source.to_bibtex()
        }
        .into();
        self.same = self.bibliographies.iter().find_map(|it| {
            let key = find_same(&it.text, &source)?;
            let file = it.path.file_name()?.to_string_lossy().into_owned();
            Some((key, file))
        });
        self.suggested = source.key();
        cx.notify();
    }

    /// Fills the form from what was typed in the first field.
    pub(super) fn look_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.lookup.read(cx).value().to_string();
        let Some(id) = Id::find(&typed) else {
            self.message = Some(
                tr!("This is not a DOI, ISBN or arXiv number. Fill in the form by hand instead.")
                    .into(),
            );
            return cx.notify();
        };
        self.message = Some(tr!("Looking it up…").into());
        let asking = cx.background_spawn(async move {
            let (address, accept) = id.request();
            let answer = ream_toolchain::lookup::answer(&address, accept)?;
            id.read(&answer)
                .context(tr!("The answer did not have a source in it"))
        });
        self.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let found = asking.await;
            this.update_in(cx, |this, window, cx| {
                match found {
                    Ok(source) => {
                        this.message = None;
                        this.fill(&source, window, cx);
                    }
                    Err(error) => {
                        this.message = Some(
                            tr!(
                                "Not found: {error}",
                                error = crate::problem::explain(&error)
                            )
                            .into(),
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn fill(&mut self, source: &NewSource, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = source.kind;
        let set = |input: &Entity<InputState>, value: String, window: &mut Window, cx: &mut App| {
            input.update(cx, |it, cx| it.set_value(value, window, cx));
        };
        set(&self.authors, source.authors.join("; "), window, cx);
        set(&self.title, source.title.clone(), window, cx);
        set(&self.year, source.year.clone(), window, cx);
        set(&self.key, String::new(), window, cx);
        for (field, value) in [
            (Field::Journal, &source.container),
            (Field::Volume, &source.volume),
            (Field::Issue, &source.issue),
            (Field::Number, &source.number),
            (Field::Pages, &source.pages),
            (Field::Edition, &source.edition),
            (Field::Publisher, &source.publisher),
            (Field::Place, &source.place),
            (Field::Institution, &source.institution),
            (Field::Degree, &source.degree),
            (Field::Doi, &source.doi),
            (Field::Isbn, &source.isbn),
            (Field::Arxiv, &source.arxiv),
            (Field::Url, &source.url),
            (Field::Accessed, &source.accessed),
        ] {
            set(self.input(field), value.clone(), window, cx);
        }
        set(
            self.input(Field::Editors),
            source.editors.join("; "),
            window,
            cx,
        );
        self.refresh(cx);
    }
}

impl Render for SourceForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning, danger, border) = (
            theme.muted_foreground,
            theme.warning,
            theme.danger,
            theme.border,
        );
        let mono = theme.mono_font_family.clone();
        let row = |name: SharedString, input: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(110.)).flex_none().text_sm().child(name.clone()))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).aria_label(name).small()),
                )
        };
        let kinds = Kind::ALL.map(|kind| {
            Button::new(SharedString::from(format!("source-kind-{kind:?}")))
                .small()
                .label(kind.name())
                .selected(self.kind == kind)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    this.refresh(cx);
                }))
        });
        let container = match self.kind {
            Kind::Conference => Some(tr!("Proceedings")),
            Kind::Preprint => Some(tr!("Published in")),
            _ => None,
        };
        let fields: Vec<_> = self
            .kind
            .fields()
            .iter()
            .map(|field| {
                let name = match (holder(*field), container) {
                    (Field::Journal, Some(name)) => name,
                    _ => field.name(),
                };
                row(name.into(), self.input(*field))
            })
            .collect();
        // A preprint that was published since names its journal too.
        let fields = if self.kind == Kind::Preprint {
            let mut all = vec![row(
                container.unwrap_or_default().into(),
                self.input(Field::Journal),
            )];
            all.extend(fields);
            all
        } else {
            fields
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                toolbar()
                    .child(div().flex_1().child(Input::new(&self.lookup)))
                    .child(
                        Button::new("look-up")
                            .small()
                            .icon(IconName::Search)
                            .label(tr!("Fill in"))
                            .loading(self.looking.is_some() && self.message.is_some())
                            .on_click(cx.listener(|this, _, window, cx| this.look_up(window, cx))),
                    ),
            )
            .children(
                self.message
                    .clone()
                    .map(|it| div().text_sm().text_color(muted).child(it)),
            )
            .child(group(border).children(kinds))
            .child(row(tr!("Authors").into(), &self.authors))
            .child(row(tr!("Title").into(), &self.title))
            .child(row(tr!("Year").into(), &self.year))
            .children(fields)
            .child(
                row(tr!("Key").into(), &self.key).child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .when(self.key.read(cx).value().trim().is_empty(), |it| {
                            it.child(SharedString::from(self.suggested.clone()))
                        }),
                ),
            )
            .child(
                div()
                    .id("source-code")
                    .h(px(150.))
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
            .children(self.same.clone().map(|(key, file)| {
                div().text_sm().text_color(warning).child(tr!(
                    "This source is in {file} already, as {key}. Citing it uses that one.",
                    file = file,
                    key = key
                ))
            }))
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
    }
}

impl Workspace {
    pub(super) fn ask_for_new_source(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<SourceForm>> {
        if !self.may_write(cx) || self.active_document().is_none() {
            return None;
        }
        let yaml = self.yaml_bibliography(cx);
        let mut bibliographies: Vec<_> = self
            .project_texts(cx)
            .into_iter()
            .filter(|it| it.language == "bibtex")
            .map(|it| Bibliography {
                path: it.path,
                text: it.text,
            })
            .collect();
        if let Some(path) = &yaml
            && let Ok((_, text)) = TextFile::open(path)
        {
            bibliographies.push(Bibliography {
                path: path.clone(),
                text,
            });
        }
        let form = cx.new(|cx| SourceForm::new(yaml.is_some(), bibliographies, window, cx));
        let workspace = cx.entity();
        let add = {
            let form = form.clone();
            Rc::new(
                move |cite: bool, window: &mut Window, cx: &mut App| -> bool {
                    let (source, same) = {
                        let form = form.read(cx);
                        (form.source(cx), form.same.clone())
                    };
                    let added = match same {
                        Some((key, _)) => Ok(key),
                        None if source.title.is_empty() => Err(anyhow::anyhow!(tr!(
                            "Give it a title, or fill it in from a number first"
                        ))),
                        None => {
                            workspace.update(cx, |it, cx| it.add_new_source(&source, window, cx))
                        }
                    };
                    match added {
                        Ok(key) => {
                            if cite {
                                // The dialog gives the focus back first.
                                let workspace = workspace.clone();
                                window.defer(cx, move |window, cx| {
                                    workspace.update(cx, |it, cx| {
                                        it.picked(Pick::Source(key), window, cx)
                                    });
                                });
                            }
                            true
                        }
                        Err(error) => {
                            form.update(cx, |it, cx| {
                                it.problem = Some(crate::problem::explain(&error).into());
                                cx.notify();
                            });
                            false
                        }
                    }
                },
            )
        };
        let focus = form.read(cx).lookup_field().clone();
        let shown = form.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let form = shown.clone();
            let (only, cite, finish) = (add.clone(), add.clone(), add.clone());
            dialog
                .title(tr!("New source"))
                .w(px(640.))
                .child(finishing(form.clone(), move |window, cx| {
                    finish(true, window, cx)
                }))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(Button::new("add-source").label(tr!("Add")).on_click(
                            move |_, window, cx| {
                                if only(false, window, cx) {
                                    window.close_dialog(cx);
                                }
                            },
                        ))
                        .child(
                            Button::new("cite-source")
                                .flex_1()
                                .primary()
                                .label(tr!("Add and cite"))
                                .on_click(move |_, window, cx| {
                                    if cite(true, window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
        // The dialog takes the focus on its first frame.
        window.defer(cx, move |window, cx| {
            window.defer(cx, move |window, cx| {
                focus.update(cx, |it, cx| it.focus(window, cx));
            });
        });
        Some(form)
    }

    /// The YAML bibliography that a Typst document of the project names.
    fn yaml_bibliography(&self, cx: &App) -> Option<PathBuf> {
        let document = self.active_document()?.read(cx);
        if language_of(&document.place()) != "typst" {
            return None;
        }
        self.project_texts(cx)
            .into_iter()
            .filter(|it| it.language == "typst")
            .flat_map(|it| {
                let folder = it.path.parent().map(PathBuf::from).unwrap_or_default();
                bibliography::named(&it.text, "typst")
                    .into_iter()
                    .map(move |name| folder.join(name))
            })
            .find(|it| it.extension().is_some_and(|it| it == "yml" || it == "yaml"))
    }

    /// Adds the source to the project's bibliography, and returns its key
    /// there: that of the same source, if it is there already.
    pub(super) fn add_new_source(
        &mut self,
        source: &NewSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let Some(path) = self.yaml_bibliography(cx) else {
            let entry = bibliography::Entry {
                source: source.source(),
                code: source.to_bibtex(),
            };
            return self.import_source(entry, window, cx);
        };
        let open = self
            .tabs
            .documents
            .iter()
            .find(|it| it.document.read(cx).path() == Some(path.as_path()))
            .map(|it| it.document.clone());
        let target = match open {
            Some(document) => ProjectText {
                text: document.read(cx).text(cx),
                found: Found::Open(document),
                path: path.clone(),
                language: "yaml",
            },
            None => match TextFile::open(&path) {
                Ok((file, text)) => ProjectText {
                    found: Found::Closed(file),
                    path: path.clone(),
                    language: "yaml",
                    text,
                },
                Err(_) => ProjectText {
                    found: Found::Closed(TextFile::missing(path.clone())),
                    path: path.clone(),
                    language: "yaml",
                    text: String::new(),
                },
            },
        };
        if let Some(key) = find_same(&target.text, source) {
            return Ok(key);
        }
        let taken: Vec<_> = yaml_sources(&target.text)
            .into_iter()
            .map(|it| it.key)
            .collect();
        let mut source = source.clone();
        let base = source.key();
        let mut number = 2;
        while taken.contains(&source.key()) {
            source.key = format!("{base}-{number}");
            number += 1;
        }
        let text = target.text.trim_end();
        let text = if text.is_empty() {
            format!("{}\n", source.to_yaml())
        } else {
            format!("{text}\n\n{}\n", source.to_yaml())
        };
        self.change_text(&target, &text, window, cx)?;
        self.scan_folder(cx);
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        self.status = tr!("Added to {file}", file = file).into();
        Ok(source.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asks the real services: `cargo test -p ream online -- --ignored`.
    #[test]
    #[ignore = "goes online"]
    fn sources_are_found_online() {
        for (typed, title) in [
            ("https://doi.org/10.1038/nature14539", "Deep learning"),
            ("arXiv:1706.03762", "Attention Is All You Need"),
            ("978-0-201-03804-0", "The Art of Computer Programming"),
        ] {
            let id = Id::find(typed).unwrap();
            let (address, accept) = id.request();
            let answer = ream_toolchain::lookup::answer(&address, accept).unwrap();
            let source = id.read(&answer).unwrap();
            assert!(source.title.starts_with(title), "{source:?}");
        }
        let missing = Id::Doi("10.1038/no-such-paper-at-all".into()).request();
        let error = ream_toolchain::lookup::answer(&missing.0, missing.1).unwrap_err();
        assert!(error.to_string().contains("Nothing was found"), "{error}");
    }
}
