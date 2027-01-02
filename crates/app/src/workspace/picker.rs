//! Lists to search and choose from: sources, labels and headings.

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle,
    WeakEntity, Window,
    base::input::{MoveDown, MoveUp},
    component::{
        ActiveTheme as _, WindowExt as _,
        input::{Input, InputEvent, InputState},
        live_region::LiveRegion,
    },
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use ream_language::{
    Builtin,
    bibliography::Entry,
    formulas::Symbol,
    short_codes::ShortCode,
    structure::{Heading, Label, Source},
};

use super::{Workspace, new_project::Start};
use crate::access::Reachable as _;
use crate::{languages::language_of, menus::commands, shortcuts};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Pick {
    Source(String),
    /// One that is not in the project yet.
    New(Entry),
    Label(String),
    Symbol(Symbol),
    ShortCode(ShortCode),
    Template(Start),
    Heading(Heading),
    /// The name of an action.
    Command(&'static str),
}

#[derive(Debug, Clone)]
pub(super) struct Choice {
    title: SharedString,
    detail: SharedString,
    /// In small letters, to search in.
    words: String,
    pick: Pick,
}

impl Choice {
    pub(super) fn new(title: String, detail: String, pick: Pick) -> Self {
        Self {
            words: format!("{title} {detail}").to_lowercase(),
            title: title.into(),
            detail: detail.into(),
            pick,
        }
    }

    pub(super) fn source(source: Source, pick: Pick) -> Self {
        let Source {
            key,
            kind,
            title,
            authors,
            people,
            year,
        } = source;
        let details = [authors, year, kind, key.clone()].into_iter();
        let details: Vec<_> = details.filter(|it| !it.is_empty()).collect();
        let title = if title.is_empty() { key } else { title };
        let mut choice = Self::new(title, details.join(" · "), pick);
        choice.words.push(' ');
        choice.words.push_str(&people.to_lowercase());
        choice
    }

    fn label(label: Label) -> Self {
        let Label { name, context } = label;
        let title = if context.is_empty() {
            name.clone()
        } else {
            context
        };
        Self::new(title, name.clone(), Pick::Label(name))
    }
}

/// Those that have all words.
fn search(choices: &[Choice], words: &str) -> Vec<usize> {
    let words = words.to_lowercase();
    let has_all = |it: &Choice| words.split_whitespace().all(|word| it.words.contains(word));
    let found = choices.iter().enumerate().filter(|it| has_all(it.1));
    found.map(|it| it.0).collect()
}

pub(super) struct PickList {
    workspace: WeakEntity<Workspace>,
    input: Entity<InputState>,
    /// `None` while they are read.
    choices: Option<Vec<Choice>>,
    found: Vec<usize>,
    selected: usize,
    /// What to say if there is nothing to choose from.
    hint: &'static str,
    /// What to say until there is.
    message: SharedString,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl PickList {
    pub(super) fn say(&mut self, message: impl Into<SharedString>) {
        self.message = message.into();
    }

    pub(super) fn fill(&mut self, choices: Vec<Choice>, cx: &mut Context<Self>) {
        self.choices = Some(choices);
        self.search(cx);
    }

    /// Puts more behind those that are there.
    pub(super) fn add(&mut self, choices: Vec<Choice>, cx: &mut Context<Self>) {
        let selected = self.selected;
        self.choices.get_or_insert_default().extend(choices);
        self.search(cx);
        self.select(selected, cx);
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let words = self.input.read(cx).value();
        self.found = search(self.choices.as_deref().unwrap_or_default(), &words);
        self.select(0, cx);
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index.min(self.found.len().saturating_sub(1));
        let strategy = ScrollStrategy::Nearest;
        self.scroll.scroll_to_item(self.selected, strategy);
        cx.notify();
    }

    /// Returns whether there was one.
    pub(super) fn choose(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let index = self.found.get(self.selected);
        let choice = index.and_then(|it| self.choices.as_ref()?.get(*it));
        let Some(pick) = choice.map(|it| it.pick.clone()) else {
            return false;
        };
        let workspace = self.workspace.clone();
        // Closing the dialog gives the focus back first.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |it, cx| it.picked(pick, window, cx))
                .ok();
        });
        true
    }
}

impl Workspace {
    pub(super) fn builtin(&self, cx: &Context<Self>) -> Option<(Builtin, String)> {
        let document = self.active_document()?.read(cx);
        let file = document.place();
        let language = language_of(&file);
        let project = self.folder.clone().filter(|it| file.starts_with(it));
        let builtin = Builtin {
            project,
            file,
            language,
        };
        Some((builtin, document.text(cx)))
    }

    /// Tells the user if not.
    pub(super) fn may_write(&mut self, cx: &mut Context<Self>) -> bool {
        let language = self.builtin(cx).map(|it| it.0.language);
        let may = matches!(language, Some("latex" | "typst")) && !self.is_viewer(cx);
        if !may {
            self.status =
                tr!("This only works in LaTeX and Typst documents that you can change").into();
            cx.notify();
        }
        may
    }

    pub(super) fn pick_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = tr!("No sources yet. They come from the .bib files in the project.");
        self.pick_reference(tr!("Insert citation"), hint, true, window, cx);
    }

    pub(super) fn pick_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = tr!("No labels yet. Give headings, figures or formulas one to refer to them.");
        self.pick_reference(tr!("Insert reference"), hint, false, window, cx);
    }

    fn pick_reference(
        &mut self,
        title: &'static str,
        hint: &'static str,
        wants_sources: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_write(cx) {
            return;
        }
        let Some((builtin, text)) = self.builtin(cx) else {
            return;
        };
        let list = self.open_picker(title, hint, window, cx);
        let reading = cx.background_spawn(async move {
            if wants_sources {
                let sources = builtin.sources(&text).into_iter();
                let choice = |it: Source| {
                    let pick = Pick::Source(it.key.clone());
                    Choice::source(it, pick)
                };
                sources.map(choice).collect::<Vec<_>>()
            } else {
                let labels = builtin.labels(&text).into_iter();
                labels.map(Choice::label).collect()
            }
        });
        list.update(cx, |_, cx| {
            cx.spawn(async move |this, cx| {
                let choices = reading.await;
                this.update(cx, |this, cx| this.fill(choices, cx)).ok();
            })
            .detach();
        });
    }

    pub(super) fn pick_heading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = tr!("No headings yet.");
        let list = self.open_picker(tr!("Go to heading"), hint, window, cx);
        let headings = self.outline.read(cx).headings.clone().into_iter();
        let choices = headings.map(|it| {
            let file = it.file.file_name().unwrap_or_default();
            let file = file.to_string_lossy().into_owned();
            Choice::new(it.title.clone(), file, Pick::Heading(it))
        });
        let choices = choices.collect();
        list.update(cx, |list, cx| list.fill(choices, cx));
    }

    /// Everything that can be done now.
    pub(super) fn pick_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.menu_state.clone().unwrap_or_default();
        let list = self.open_picker(tr!("All commands"), "", window, cx);
        let choices = commands(&state)
            .into_iter()
            .filter(|it| it.is_available && !it.action.partial_eq(&super::ShowCommands));
        let choices = choices.map(|it| {
            let name = it.action.name();
            let mut details = vec![it.menu];
            details.extend(shortcuts::keys_of(name, cx).into_iter().next());
            if it.is_on {
                details.push("on".into());
            }
            Choice::new(it.title, details.join(" · "), Pick::Command(name))
        });
        let choices = choices.collect();
        list.update(cx, |list, cx| list.fill(choices, cx));
    }

    pub(super) fn open_picker(
        &self,
        title: &'static str,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PickList> {
        let workspace = cx.weak_entity();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Search")));
        let list = cx.new(|cx| PickList {
            workspace,
            _subscription: cx.subscribe(&input, |this: &mut PickList, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search(cx);
                }
            }),
            input: input.clone(),
            choices: None,
            found: Vec::new(),
            selected: 0,
            hint,
            message: tr!("Reading the project…").into(),
            scroll: UniformListScrollHandle::new(),
        });
        let shown = list.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let list = shown.clone();
            dialog
                .title(title)
                .w(px(620.))
                .child(shown.clone())
                .on_ok(move |_, window, cx| list.update(cx, |it, cx| it.choose(window, cx)))
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        list
    }

    pub(super) fn picked(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let (name, is_source) = match pick {
            Pick::Command(name) => {
                // Many commands are for the text.
                let focus = match self.active_document() {
                    Some(it) => it.read(cx).editor.focus_handle(cx),
                    None => self.focus.clone(),
                };
                window.focus(&focus, cx);
                if let Ok(action) = cx.build_action(name, None) {
                    window.dispatch_action(action, cx);
                }
                return;
            }
            Pick::Heading(heading) => return self.go_to_heading(&heading, window, cx),
            Pick::Symbol(symbol) => return self.insert_symbol(&symbol, window, cx),
            Pick::ShortCode(short) => return self.insert_short_code(&short, window, cx),
            Pick::Template(start) => return self.place_project(start, window, cx),
            Pick::Source(key) => (key, true),
            Pick::New(entry) => match self.import_source(entry, window, cx) {
                Ok(key) => (key, true),
                Err(error) => {
                    self.status = tr!(
                        "Not inserted: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                    return cx.notify();
                }
            },
            Pick::Label(name) => (name, false),
        };
        let Some((builtin, text)) = self.builtin(cx) else {
            return;
        };
        let Some(document) = self.active_document() else {
            return;
        };
        let editor = document.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            let caret = editor.caret(cx).0;
            let (range, code) = builtin.reference(&text, caret, &name, is_source);
            editor.replace_range(range, &code, window, cx);
        });
        window.focus(&editor.focus_handle(cx), cx);
    }
}

impl Render for PickList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let active = cx.theme().list_active;
        let choices = self.choices.as_deref().unwrap_or_default();
        let found: Vec<_> = self.found.iter().map(|it| choices[*it].clone()).collect();
        let message = match &self.choices {
            None => Some(self.message.clone()),
            Some(all) if all.is_empty() => Some(self.hint.into()),
            Some(_) if found.is_empty() => Some(tr!("Nothing has these words.").into()),
            Some(_) => None,
        };
        let selected = self.selected;
        // The focus stays in the input.
        let count = found.len();
        let spoken = match (&message, found.get(selected)) {
            (None, Some(it)) => {
                format!("{}, {}, {} of {count}", it.title, it.detail, selected + 1).into()
            }
            (message, _) => message.clone().unwrap_or_default(),
        };
        let spoken = LiveRegion::new("chosen", spoken);
        let this = cx.weak_entity();
        let rows = uniform_list("choices", found.len(), move |range, _, _| {
            let row = |index: usize| {
                let choice = found[index].clone();
                let this = this.clone();
                div()
                    .id(index)
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{}, {}", choice.title, choice.detail))
                    .aria_selected(index == selected)
                    .w_full()
                    .h(px(44.))
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .when(index == selected, |it| it.bg(active))
                    .child(div().truncate().text_sm().child(choice.title))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(muted)
                            .child(choice.detail),
                    )
                    .on_press(move |_, window, cx| {
                        let is_done = this.update(cx, |this, cx| {
                            this.selected = index;
                            this.choose(window, cx)
                        });
                        if is_done.unwrap_or(true) {
                            window.close_dialog(cx);
                        }
                    })
            };
            range.map(row).collect::<Vec<_>>()
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            // The input would move its caret.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                this.select(this.selected.saturating_sub(1), cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                this.select(this.selected + 1, cx);
            }))
            .child(Input::new(&self.input))
            .child(spoken.absolute().size_0().overflow_hidden())
            .child(
                div()
                    .h(px(400.))
                    .flex()
                    .flex_col()
                    .when_some(message, |list, message| {
                        list.child(div().text_sm().text_color(muted).child(message))
                    })
                    .child(rows.track_scroll(&self.scroll).flex_1().min_h_0()),
            )
    }
}
