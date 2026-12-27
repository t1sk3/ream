//! The headings of the active document, below the files.

use std::{
    collections::HashMap,
    fs,
    ops::Range,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::access::Reachable as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, WeakEntity, Window, component::ActiveTheme as _, div, prelude::FluentBuilder as _, px,
    uniform_list,
};
use ream_language::{
    prose::{Count, Word, words},
    spelling::{Stated, other_languages, stated},
    structure::{Heading, outline},
};
use ream_project::encoding::read_text;
use ream_typeset::Place;

use super::Workspace;
use crate::{
    document::Document,
    languages::language_of,
    settings::Settings,
    shared_editor::{Findings, SharedEditor},
    spelling::{self, Dictionary, Spelling},
};

/// Not for every key.
const PAUSE: Duration = Duration::from_millis(250);

pub(super) struct Outline {
    workspace: WeakEntity<Workspace>,
    document: Option<WeakEntity<Document>>,
    pub headings: Vec<Heading>,
    pub stated: Stated,
    /// Of the whole document, of the active file, and of the selection.
    pub count: Count,
    pub count_here: Count,
    pub count_selected: Option<Count>,
    words: Vec<Word>,
    /// The one above the caret.
    current: Option<usize>,
    reading: Task<()>,
    _caret: Option<Subscription>,
}

impl Outline {
    pub fn new(cx: &mut Context<Workspace>) -> Entity<Self> {
        let workspace = cx.weak_entity();
        cx.new(|_| Self {
            workspace,
            document: None,
            headings: Vec::new(),
            stated: Stated::Nothing,
            count: Count::default(),
            count_here: Count::default(),
            count_selected: None,
            words: Vec::new(),
            current: None,
            reading: Task::ready(()),
            _caret: None,
        })
    }

    /// Looks at another document. Keeps what is shown until that is read.
    fn attach(&mut self, document: Option<&Entity<Document>>, cx: &mut Context<Self>) {
        let new = document.map(Entity::downgrade);
        if self.document == new {
            return;
        }
        self.document = new;
        let editor = document.map(|it| it.read(cx).editor.clone());
        self._caret = editor.map(|it| {
            cx.observe(&it, |this, editor, cx| {
                this.find_current(cx);
                this.count_selection(&editor, cx);
            })
        });
    }

    fn find_current(&mut self, cx: &mut Context<Self>) {
        let document = self.document.as_ref().and_then(WeakEntity::upgrade);
        let current = document.and_then(|document| {
            let document = document.read(cx);
            let caret = document.editor.read(cx).caret(cx).0;
            let file = document.place();
            let is_before = |it: &Heading| it.file == file && it.offset <= caret;
            self.headings.iter().rposition(is_before)
        });
        if self.current != current {
            self.current = current;
            cx.notify();
        }
    }

    fn count_selection(&mut self, editor: &Entity<SharedEditor>, cx: &mut Context<Self>) {
        let (one, other) = editor.read(cx).selection(cx);
        let selection = one.min(other)..one.max(other);
        let selected = (!selection.is_empty()).then(|| Count::of(&self.words, selection));
        if self.count_selected != selected {
            self.count_selected = selected;
            cx.notify();
        }
    }

    fn show(&mut self, report: Report, cx: &mut Context<Self>) {
        self.headings = report.headings;
        self.stated = report.stated;
        self.count = report.count;
        self.count_here = Count::all(&report.words);
        self.words = report.words;
        cx.notify();
        self.find_current(cx);
    }
}

/// What we know about a document after reading it.
#[derive(Default)]
struct Report {
    headings: Vec<Heading>,
    stated: Stated,
    count: Count,
    /// Those of the active file.
    words: Vec<Word>,
}

impl Workspace {
    /// Reads the headings again, a moment later.
    pub(super) fn refresh_outline(&self, cx: &mut Context<Self>) {
        let document = self
            .tabs
            .documents
            .get(self.tabs.active)
            .map(|it| it.document.clone());
        self.outline
            .update(cx, |outline, cx| outline.attach(document.as_ref(), cx));
        let Some(document) = document else {
            return self.outline.update(cx, |outline, cx| {
                outline.reading = Task::ready(());
                outline.show(Report::default(), cx);
            });
        };
        let main = self.main_file_of(document.read(cx), cx);
        let file = document.read(cx).place();
        let language = language_of(&file);
        // Unsaved text counts.
        let open = self.tabs.documents.iter().map(|it| it.document.read(cx));
        let open = open.filter(|it| language_of(&it.place()) == language);
        let open: HashMap<_, _> = open.map(|it| (it.place(), it.text(cx))).collect();
        let text = document.read(cx).text(cx);
        let editor = document.read(cx).editor.clone();
        self.outline.update(cx, |outline, cx| {
            outline.reading = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                let work = async move { read(main, &file, language, &open) };
                let report = cx.background_spawn(work).await;
                let words = report.words.clone();
                let others = other_languages(&text, language);
                let checks = this.update(cx, |this, cx| {
                    this.show(report, cx);
                    let Some(language) = spelling::language_of(this.stated, cx) else {
                        return (None, None, None, Vec::new());
                    };
                    let settings = cx.global::<Settings>();
                    let (spelling, grammar) = (!settings.no_spelling, !settings.no_grammar);
                    // The user chose it, for all languages.
                    let elsewhere = settings.languagetool.trim().to_string();
                    let elsewhere =
                        (grammar && !elsewhere.is_empty()).then_some((elsewhere, language.code));
                    Spelling::shared(cx).update(cx, |it, cx| {
                        let mut ready =
                            |language| match spelling.then(|| it.dictionary(language, cx)) {
                                Some(Dictionary::Ready(checker)) => Some(checker),
                                // We come back once it is there.
                                _ => None,
                            };
                        let checker = ready(language);
                        // Words in parts in another language go to its
                        // dictionary, or are left alone without one.
                        let others: Vec<_> = others
                            .into_iter()
                            .filter(|it| it.language != Some(language))
                            .map(|it| (it.range, it.language.and_then(&mut ready)))
                            .collect();
                        let grammar = grammar && elsewhere.is_none();
                        (
                            checker,
                            grammar.then(|| it.grammar(language)).flatten(),
                            elsewhere,
                            others,
                        )
                    })
                });
                let Ok((checker, grammar, elsewhere, others)) = checks else {
                    return;
                };
                let (own, accepted) = cx.update(|cx| {
                    let settings = cx.global::<Settings>();
                    (settings.words.clone(), settings.accepted.clone())
                });
                let checked = text.clone();
                let findings = cx.background_spawn(async move {
                    let part_of = |range: &Range<usize>| {
                        others
                            .iter()
                            .position(|(it, _)| it.start <= range.start && range.end <= it.end)
                    };
                    let (main_words, other_words): (Vec<_>, Vec<_>) = words
                        .into_iter()
                        .partition(|it| part_of(&it.range).is_none());
                    let wrong = checker.as_ref();
                    let mut wrong = wrong.map(|it| it.mistakes(&checked, &main_words, &own));
                    for (index, (_, checker)) in others.iter().enumerate() {
                        let Some(checker) = checker else { continue };
                        let here = other_words
                            .iter()
                            .filter(|it| part_of(&it.range) == Some(index));
                        let here: Vec<_> = here.cloned().collect();
                        let found = checker.mistakes(&checked, &here, &own);
                        wrong.get_or_insert_default().extend(found);
                    }
                    if let Some(wrong) = &mut wrong {
                        wrong.sort_by_key(|it| it.start);
                    }
                    let advice = grammar.map(|it| it.check(&checked, language));
                    let advice = match elsewhere {
                        Some((address, code)) => Some(spelling::check_elsewhere(
                            &address, code, &checked, language,
                        )),
                        None => advice,
                    };
                    let mut advice = advice.unwrap_or_default();
                    // It knows only the language of the document.
                    let is_other = |range: &Range<usize>| {
                        others
                            .iter()
                            .any(|(it, _)| it.start < range.end && range.start < it.end)
                    };
                    advice.retain(|it| !accepted.contains(&it.context) && !is_other(&it.range));
                    Findings {
                        words: wrong.unwrap_or_default(),
                        advice,
                        checker,
                    }
                });
                let findings = findings.await;
                editor.update(cx, |editor, cx| editor.show_mistakes(&text, findings, cx));
            });
        });
    }

    pub(super) fn go_to_heading(
        &mut self,
        heading: &Heading,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = Place {
            file: heading.file.clone(),
            line: 1,
            range: Some(heading.offset..heading.offset),
        };
        self.open_place(&heading.file, &place, window, cx);
    }

    pub(super) fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        Settings::update(cx, |it| it.hide_outline = !it.hide_outline);
        cx.notify();
    }
}

/// Reads the whole document, or only `file` if the document does not include
/// it.
fn read(
    main: Option<PathBuf>,
    file: &Path,
    language: &str,
    open: &HashMap<PathBuf, String>,
) -> Report {
    let read = |path: &Path| {
        let text = open.get(path).cloned();
        text.or_else(|| read_text(path).ok())
    };
    let only_file = |path: &Path| (path == file).then(|| read(path)).flatten();
    let whole = main
        .as_ref()
        .map(|it| (it.as_path(), outline(it, language, &read)));
    let whole = whole.filter(|it| it.1.1.contains(file));
    let (main, (headings, files)) =
        whole.unwrap_or_else(|| (file, outline(file, language, &only_file)));
    let mut report = Report {
        headings,
        stated: read(main).map_or(Stated::Nothing, |it| stated(&it, language)),
        ..Report::default()
    };
    for path in files {
        let words = read(&path)
            .map(|it| words(&it, language))
            .unwrap_or_default();
        report.count.add(Count::all(&words));
        if path == file {
            report.words = words;
        }
    }
    report
}

/// `12 of 3,456 words`, with numbers as the language writes them.
pub(super) fn describe(selected: Option<Count>, all: Count) -> String {
    let count = all.words;
    let all = ream_i18n::number(count as u64);
    match selected {
        Some(selected) => trn!(
            count,
            "{selected} of {all} word",
            "{selected} of {all} words",
            selected = ream_i18n::number(selected.words as u64),
            all = all
        ),
        None => trn!(count, "{all} word", "{all} words", all = all),
    }
}

/// How far to indent each heading. Levels that nobody uses take no space.
fn depths(headings: &[Heading]) -> Vec<usize> {
    let mut levels: Vec<_> = headings.iter().map(|it| it.level).collect();
    levels.sort_unstable();
    levels.dedup();
    let depth = |it: &Heading| levels.binary_search(&it.level).unwrap_or(0);
    headings.iter().map(depth).collect()
}

impl Render for Outline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let (hover, active) = (cx.theme().accent, cx.theme().list_active);
        let headings = self.headings.clone();
        let depths = depths(&headings);
        let current = self.current;
        let workspace = self.workspace.clone();
        let rows = uniform_list("headings", headings.len(), move |range, _, cx| {
            let row = |index: usize| {
                let heading = headings[index].clone();
                let workspace = workspace.clone();
                let title = if heading.title.is_empty() {
                    "…".to_string()
                } else {
                    heading.title.clone()
                };
                div()
                    .id(index)
                    .w_full()
                    .pl(px(8. + 12. * depths[index] as f32))
                    .pr_2()
                    .py_0p5()
                    .text_sm()
                    .truncate()
                    .cursor_pointer()
                    .reachable(Role::Link, title.clone(), cx)
                    .aria_level(depths[index] + 1)
                    .hover(|it| it.bg(hover))
                    .when(current == Some(index), |it| it.bg(active))
                    .child(title)
                    .on_click(move |_, window, cx: &mut App| {
                        workspace
                            .update(cx, |it, cx| it.go_to_heading(&heading, window, cx))
                            .ok();
                    })
            };
            range.map(row).collect::<Vec<_>>()
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .text_color(muted)
                    .child(tr!("Outline")),
            )
            .child(if self.headings.is_empty() {
                div()
                    .px_2()
                    .text_sm()
                    .text_color(muted)
                    .child(tr!("No headings yet"))
                    .into_any_element()
            } else {
                rows.flex_1().min_h_0().into_any_element()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_readable() {
        let count = |words| Count {
            words,
            characters: 0,
        };
        assert_eq!(describe(None, count(1)), "1 word");
        assert_eq!(
            describe(Some(count(999)), count(1234567)),
            "999 of 1,234,567 words"
        );
    }

    #[test]
    fn unused_levels_take_no_space() {
        let heading = |level| Heading {
            level,
            title: String::new(),
            file: PathBuf::new(),
            offset: 0,
        };
        assert_eq!(depths(&[2, 4, 2, 6].map(heading)), [0, 1, 0, 2]);
    }
}
