//! What checks the spelling and the grammar, and the dialog about it.

use std::{collections::HashMap, env, path::PathBuf, sync::Arc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, Global, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_language::{
    grammar::{Advice, Grammar, Prose, Remark},
    spelling::{Checker, LANGUAGES, Language, Stated, language_for},
};
use ream_toolchain::{dictionaries, languagetool};

use crate::settings::Settings;

#[derive(Clone)]
pub enum Dictionary {
    /// With the reason why getting it failed.
    Missing(Option<String>),
    Downloading,
    Loading,
    Ready(Arc<Checker>),
}

/// Shared by all windows.
pub struct Spelling {
    /// `None` if there is no place for dictionaries.
    root: Option<PathBuf>,
    dictionaries: HashMap<&'static str, Dictionary>,
    grammars: HashMap<&'static str, Option<Arc<Grammar>>>,
}

struct SharedSpelling(Entity<Spelling>);

impl Global for SharedSpelling {}

impl Spelling {
    pub fn init(root: Option<PathBuf>, cx: &mut App) {
        let spelling = cx.new(|_| Self {
            root,
            dictionaries: HashMap::new(),
            grammars: HashMap::new(),
        });
        cx.set_global(SharedSpelling(spelling));
    }

    pub fn shared(cx: &App) -> Entity<Self> {
        cx.global::<SharedSpelling>().0.clone()
    }

    /// Loads it if it is there.
    pub fn dictionary(
        &mut self,
        language: &'static Language,
        cx: &mut Context<Self>,
    ) -> Dictionary {
        let code = language.code;
        if let Some(known) = self.dictionaries.get(code) {
            return known.clone();
        }
        let folder = self
            .root
            .as_ref()
            .and_then(|it| dictionaries::find(it, code));
        let Some(folder) = folder else {
            return Dictionary::Missing(None);
        };
        self.dictionaries.insert(code, Dictionary::Loading);
        let loading = cx.background_spawn(async move { Checker::load(&folder) });
        cx.spawn(async move |this, cx| {
            let result = loading.await;
            this.update(cx, |this, cx| {
                let new = match result {
                    Ok(checker) => Dictionary::Ready(Arc::new(checker)),
                    Err(error) => Dictionary::Missing(Some(format!("{error:#}"))),
                };
                this.dictionaries.insert(code, new);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Dictionary::Loading
    }

    /// `None` if there are no rules for the language.
    pub fn grammar(&mut self, language: &'static Language) -> Option<Arc<Grammar>> {
        let new = || Grammar::for_language(language.code).map(Arc::new);
        self.grammars
            .entry(language.code)
            .or_insert_with(new)
            .clone()
    }

    #[cfg(test)]
    pub fn insert(&mut self, code: &'static str, checker: Checker, cx: &mut Context<Self>) {
        let ready = Dictionary::Ready(Arc::new(checker));
        self.dictionaries.insert(code, ready);
        cx.notify();
    }

    /// What we know without loading anything.
    pub fn state(&self, language: &'static Language) -> Dictionary {
        let known = self.dictionaries.get(language.code).cloned();
        known.unwrap_or_else(|| {
            let root = self.root.as_ref();
            match root.and_then(|it| dictionaries::find(it, language.code)) {
                Some(_) => Dictionary::Loading,
                None => Dictionary::Missing(None),
            }
        })
    }

    pub fn install(&mut self, language: &'static Language, cx: &mut Context<Self>) {
        let code = language.code;
        let Some(root) = self.root.clone() else {
            return;
        };
        if matches!(self.dictionaries.get(code), Some(Dictionary::Downloading)) {
            return;
        }
        self.dictionaries.insert(code, Dictionary::Downloading);
        cx.notify();
        let work = cx.background_spawn(async move { dictionaries::install(&root, code) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.dictionaries.remove(code);
                        this.dictionary(language, cx);
                    }
                    Err(error) => {
                        let problem = Some(format!("{error:#}"));
                        this.dictionaries.insert(code, Dictionary::Missing(problem));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn remove(&mut self, language: &'static Language, cx: &mut Context<Self>) {
        let code = language.code;
        let problem = self.root.as_ref().and_then(|root| {
            let removed = dictionaries::remove(root, code);
            removed.err().map(|it| it.to_string())
        });
        self.dictionaries.insert(code, Dictionary::Missing(problem));
        cx.notify();
    }

    /// Adds a word that the user knows to be right.
    pub fn learn(&mut self, word: &str, cx: &mut Context<Self>) {
        let word = word.to_lowercase();
        Settings::update(cx, |settings| {
            settings.words.insert(word);
        });
        cx.notify();
    }

    /// Never finds a grammar mistake in this text again.
    pub fn accept(&mut self, context: &str, cx: &mut Context<Self>) {
        let context = context.to_string();
        Settings::update(cx, |settings| {
            settings.accepted.insert(context);
        });
        cx.notify();
    }
}

/// What the LaTeX or Typst code `text` has wrong, as far as the LanguageTool
/// server at `address` thinks. Nothing if it cannot tell.
pub fn check_elsewhere(address: &str, code: &str, text: &str, language: &str) -> Vec<Advice> {
    let prose = Prose::of(text, language);
    let plain = prose.text();
    if plain.trim().is_empty() {
        return Vec::new();
    }
    match languagetool::check(address, code, &plain) {
        Ok(found) => {
            let remarks = found.into_iter().map(|it| Remark {
                offset: it.offset,
                length: it.length,
                message: it.message,
                better: it.better,
            });
            prose.advice(text, remarks.collect())
        }
        Err(error) => {
            eprintln!("ream: grammar: {error:#}");
            Vec::new()
        }
    }
}

/// The language of a document, as it says itself or as the user chose.
/// `None` if we know nothing about it.
pub fn language_of(stated: Stated, cx: &App) -> Option<&'static Language> {
    match stated {
        Stated::Known(language) => Some(language),
        Stated::Unknown => None,
        Stated::Nothing => usual_language(cx),
    }
}

/// For documents that do not say theirs.
pub fn usual_language(cx: &App) -> Option<&'static Language> {
    let chosen = language_for(&cx.global::<Settings>().spelling);
    let system = || {
        let names = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let mut values = names.iter().filter_map(|it| env::var(it).ok());
        language_for(&values.find(|it| !it.is_empty())?)
    };
    chosen.or_else(system).or_else(|| language_for("en"))
}

struct SpellingDialog {
    spelling: Entity<Spelling>,
    stated: Stated,
    /// For a LanguageTool server elsewhere.
    address: Entity<InputState>,
    /// What looking for LanguageTool found, while and after it looks.
    looking: Option<Task<()>>,
    problem: Option<String>,
    _subscription: Subscription,
}

/// `stated` is what the active document says.
pub fn open_dialog(stated: Stated, window: &mut Window, cx: &mut App) {
    let spelling = Spelling::shared(cx);
    let address = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
    let view = cx.new(|cx| SpellingDialog {
        _subscription: cx.observe(&spelling, |_, _, cx| cx.notify()),
        spelling,
        stated,
        address,
        looking: None,
        problem: None,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(tr!("Spelling and grammar"))
            .w(px(560.))
            .child(view.clone())
    });
}

impl SpellingDialog {
    fn change(&self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        Settings::update(cx, change);
        // Documents look again.
        self.spelling.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Uses the first LanguageTool server of `addresses` that answers.
    fn find_languagetool(&mut self, addresses: Vec<String>, cx: &mut Context<Self>) {
        self.problem = None;
        let work = cx.background_spawn(async move {
            let mut problem = None;
            for address in addresses {
                match languagetool::languages(&address) {
                    Ok(_) => return Ok(address),
                    Err(error) => problem = Some(format!("{error:#}")),
                }
            }
            Err(problem.unwrap_or_default())
        });
        self.looking = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                this.looking = None;
                match found {
                    Ok(address) => this.change(|it| it.languagetool = address, cx),
                    Err(problem) => this.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn render_languagetool(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let address = cx.global::<Settings>().languagetool.clone();
        let is_looking = self.looking.is_some();
        let row = div().flex().items_center().gap_2();
        let content = if address.is_empty() {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_sm().text_color(muted).child(tr!(
                    "LanguageTool checks the grammar in many more languages. Run it on this \
                     computer and Ream finds it, or give the address of a server that you trust: \
                     your text then goes there."
                )))
                .child(
                    row.child(
                        Button::new("languagetool-here")
                            .small()
                            .label(tr!("Find it on this computer"))
                            .loading(is_looking)
                            .disabled(is_looking)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let here = languagetool::ON_THIS_COMPUTER.map(str::to_string);
                                this.find_languagetool(here.to_vec(), cx);
                            })),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.address)
                                .aria_label(tr!("Address of a LanguageTool server"))
                                .small(),
                        ),
                    )
                    .child(
                        Button::new("languagetool-use")
                            .small()
                            .label(tr!("Use"))
                            .disabled(is_looking)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let address = this.address.read(cx).value().trim().to_string();
                                if !address.is_empty() {
                                    this.find_languagetool(vec![address], cx);
                                }
                            })),
                    ),
                )
        } else {
            let note = if languagetool::is_local(&address) {
                tr!("LanguageTool on this computer checks the grammar, in all languages.")
                    .to_string()
            } else {
                tr!(
                    "LanguageTool at {address} checks the grammar, in all languages. Your text goes there.",
                    address = address
                )
                .to_string()
            };
            div().child(
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(muted)
                        .child(note),
                )
                .child(
                    Button::new("languagetool-stop")
                        .small()
                        .label(tr!("Stop using it"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change(|it| it.languagetool.clear(), cx);
                        })),
                ),
            )
        };
        content.children(
            self.problem
                .clone()
                .map(|it| div().text_xs().text_color(cx.theme().danger).child(it)),
        )
    }

    fn render_language(
        &self,
        index: usize,
        language: &'static Language,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let is_usual = usual_language(cx) == Some(language);
        let state = self.spelling.read(cx).state(language);
        let (note, is_here) = match &state {
            Dictionary::Missing(problem) => (problem.clone(), false),
            Dictionary::Downloading => (Some(tr!("Downloading…").into()), false),
            Dictionary::Loading | Dictionary::Ready(_) => (None, true),
        };
        let is_busy = matches!(state, Dictionary::Downloading);
        let spelling = self.spelling.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ream_i18n::text(language.name))
                    .children(note.map(|it| div().text_xs().text_color(muted).child(it))),
            )
            .child(
                Button::new(("usual", index))
                    .small()
                    .ghost()
                    .selected(is_usual)
                    .label(if is_usual {
                        tr!("Usual language")
                    } else {
                        tr!("Make usual")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(|it| it.spelling = language.code.to_string(), cx);
                    })),
            )
            .child(if is_here {
                Button::new(("remove", index))
                    .small()
                    .label(tr!("Remove"))
                    .on_click(move |_, _, cx| spelling.update(cx, |it, cx| it.remove(language, cx)))
            } else {
                Button::new(("get", index))
                    .small()
                    .label(tr!("Get"))
                    .disabled(is_busy)
                    .on_click(move |_, _, cx| {
                        spelling.update(cx, |it, cx| it.install(language, cx))
                    })
            })
    }
}

impl Render for SpellingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let settings = cx.global::<Settings>();
        let is_on = !settings.no_spelling;
        let has_grammar = !settings.no_grammar;
        let words = settings.words.clone();
        let accepted = settings.accepted.clone();
        let usual = usual_language(cx).map_or("", |it| ream_i18n::text(it.name));
        let about = match self.stated {
            Stated::Known(language) => {
                tr!(
                    "This document says that it is in {name}.",
                    name = ream_i18n::text(language.name)
                )
            }
            Stated::Unknown => {
                tr!("This document is in a language without a dictionary here.").into()
            }
            Stated::Nothing => tr!(
                "Documents that do not say their language are checked as {usual}. To say it, use \
                 {typst} in Typst or {latex} in LaTeX.",
                usual = usual,
                typst = "#set text(lang: \"nl\")",
                latex = "\\usepackage[dutch]{babel}"
            ),
        };
        let mut languages: Vec<_> = LANGUAGES.iter().collect();
        let spelling = self.spelling.read(cx);
        // Those that are in use come first.
        languages.sort_by_key(|it| matches!(spelling.state(it), Dictionary::Missing(None)));
        let languages: Vec<_> = languages
            .into_iter()
            .enumerate()
            .map(|(index, language)| self.render_language(index, language, cx))
            .collect();
        let words = words.into_iter().enumerate().map(|(index, word)| {
            let label = format!("{word} ×");
            Button::new(("word", index))
                .xsmall()
                .label(label)
                .tooltip(tr!("Remove from your words"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(
                        |it| {
                            it.words.remove(&word);
                        },
                        cx,
                    );
                }))
        });
        let accepted = accepted.into_iter().enumerate().map(|(index, context)| {
            Button::new(("accepted", index))
                .xsmall()
                .label(format!("{context} ×"))
                .tooltip(tr!("Check the grammar of this text again"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(
                        |it| {
                            it.accepted.remove(&context);
                        },
                        cx,
                    );
                }))
        });
        let words: Vec<_> = words.chain(accepted).collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(muted)
                            .child(about),
                    )
                    .child(
                        Button::new("spelling-on")
                            .small()
                            .selected(is_on)
                            .label(if is_on {
                                tr!("Spelling is on")
                            } else {
                                tr!("Spelling is off")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.change(|it| it.no_spelling = !it.no_spelling, cx);
                            })),
                    )
                    .child(
                        Button::new("grammar-on")
                            .small()
                            .selected(has_grammar)
                            .tooltip(tr!(
                                "For English, on this computer. Other languages need LanguageTool"
                            ))
                            .label(if has_grammar {
                                tr!("Grammar is on")
                            } else {
                                tr!("Grammar is off")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.change(|it| it.no_grammar = !it.no_grammar, cx);
                            })),
                    ),
            )
            .when(has_grammar, |dialog| {
                dialog.child(self.render_languagetool(cx))
            })
            .child(
                div()
                    .id("languages")
                    .h(px(300.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pr_3()
                    .children(languages),
            )
            .when(!words.is_empty(), |dialog| {
                dialog
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(tr!("Your words, and text to leave alone")),
                    )
                    .child(
                        div()
                            .id("words")
                            .max_h(px(100.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(words),
                    )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_server_that_is_gone_finds_nothing() {
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let address = format!("http://{free}");
        assert_eq!(
            check_elsewhere(&address, "nl", "Dit zijn een zin.", "typst"),
            []
        );
        // Nothing to send.
        assert_eq!(check_elsewhere(&address, "nl", "$x^2$", "typst"), []);
    }
}
