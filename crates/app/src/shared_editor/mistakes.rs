//! Marks words that are not in the dictionary, and suggests others.

use std::{collections::HashMap, ops::Range, sync::Arc};

use gpui_kit::{
    Action, Context, Entity, HighlightStyle, UnderlineStyle, Window,
    base::input::{EditorState, TextDecoration, TextDecorationCollection},
    component::{ActiveTheme as _, native_menu::NativeMenu},
    px,
};
use rustex_language::{prose::words, spelling::Checker};

use super::SharedEditor;
use crate::spelling::Spelling;

/// Writes another word in place of the one at the caret.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = rustex, no_json)]
pub struct Correct {
    word: String,
}

/// Never marks the word again.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = rustex, no_json)]
pub struct Learn {
    word: String,
}

pub struct Mistakes {
    /// The editor moves them when the text changes.
    marks: TextDecorationCollection,
    /// How the marked code reads.
    words: HashMap<String, String>,
    checker: Option<Arc<Checker>>,
    /// The word that is being typed, which gets its mark later.
    held: Option<Range<usize>>,
    /// For the menu: the word at the caret, and better ones.
    pub suggestions: Option<(String, Vec<String>)>,
}

impl Mistakes {
    pub fn new(state: &Entity<EditorState>, cx: &mut Context<SharedEditor>) -> Self {
        Self {
            marks: state.update(cx, |state, cx| {
                state.create_decorations_collection(Vec::new(), cx)
            }),
            words: HashMap::new(),
            checker: None,
            held: None,
            suggestions: None,
        }
    }
}

impl SharedEditor {
    /// Marks the mistakes found in `text`, unless it changed meanwhile.
    pub fn show_mistakes(
        &mut self,
        text: &str,
        mistakes: Vec<Range<usize>>,
        checker: Option<Arc<Checker>>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.text() != text {
            return;
        }
        let (caret, _) = self.caret(cx);
        let (held, shown): (Vec<_>, Vec<_>) = mistakes.into_iter().partition(|it| it.end == caret);
        let read = |range: &Range<usize>| {
            let code = &text[range.clone()];
            let word = words(code, self.language).into_iter().next();
            (code.to_string(), word.map_or(String::new(), |it| it.text))
        };
        self.mistakes.words = held.iter().chain(&shown).map(read).collect();
        self.mistakes.checker = checker;
        self.mistakes.held = held.into_iter().next();
        let marks = shown.into_iter().map(|it| mark(it, cx)).collect();
        self.mistakes.marks.set(marks, cx);
    }

    /// Marks the word that was being typed, once the caret is elsewhere.
    pub(super) fn show_held_mistake(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.mistakes.held.clone() else {
            return;
        };
        if self.caret(cx).0 == held.end {
            return;
        }
        self.mistakes.held = None;
        // After an edit, the next check finds it.
        let text = self.doc.text();
        let is_same = text.get(held.clone());
        if is_same.is_some_and(|it| self.mistakes.words.contains_key(it)) {
            let mark = mark(held, cx);
            // The editor may be in the middle of an update.
            let marks = &self.mistakes.marks;
            marks.append(vec![mark], cx);
        }
    }

    /// The marked word at the caret, and how it reads.
    fn mistake_here(&self, cx: &Context<Self>) -> Option<(Range<usize>, String)> {
        let (caret, _) = self.caret(cx);
        let mut ranges = self.mistakes.marks.get_ranges(cx).into_iter();
        let range = ranges.find(|it| (it.start..=it.end).contains(&caret) && !it.is_empty())?;
        let word = self
            .mistakes
            .words
            .get(self.doc.text().get(range.clone())?)?;
        Some((range, word.clone()))
    }

    /// Looks for better words, before the menu opens.
    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        let found = self.mistake_here(cx).filter(|_| !self.read_only);
        self.mistakes.suggestions = found.map(|(_, word)| {
            let checker = self.mistakes.checker.as_ref();
            let better = checker.map(|it| it.suggestions(&word)).unwrap_or_default();
            (word, better)
        });
        cx.notify();
    }

    pub(super) fn correct(
        &mut self,
        correct: &Correct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((range, _)) = self.mistake_here(cx) {
            self.replace_range(range, &correct.word, window, cx);
        }
    }

    pub(super) fn learn(&mut self, learn: &Learn, cx: &mut Context<Self>) {
        Spelling::shared(cx).update(cx, |it, cx| it.learn(&learn.word, cx));
    }

    /// Selects the next mistake after the caret, or the first. Returns whether
    /// there is one.
    pub fn go_to_mistake(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (caret, _) = self.caret(cx);
        let mut ranges = self.mistakes.marks.get_ranges(cx);
        ranges.sort_by_key(|it| it.start);
        let next = ranges.iter().find(|it| it.start > caret);
        let Some(range) = next.or(ranges.first()).cloned() else {
            return false;
        };
        self.go_to_offset(range.start, window, cx);
        true
    }

    #[cfg(test)]
    pub fn mistakes(&self, cx: &gpui_kit::App) -> Vec<String> {
        let text = self.doc.text();
        let ranges = self.mistakes.marks.get_ranges(cx).into_iter();
        ranges.map(|it| text[it].to_string()).collect()
    }
}

fn mark(range: Range<usize>, cx: &Context<SharedEditor>) -> TextDecoration {
    let style = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(cx.theme().info),
            wavy: true,
        }),
        ..HighlightStyle::default()
    };
    TextDecoration::new(range, style)
}

pub fn add_suggestions(
    mut menu: NativeMenu,
    suggestions: Option<(String, Vec<String>)>,
) -> NativeMenu {
    let Some((word, better)) = suggestions else {
        return menu;
    };
    for word in &better {
        let action = Correct { word: word.clone() };
        menu = menu.menu(word.clone(), Box::new(action));
    }
    if !better.is_empty() {
        menu = menu.separator();
    }
    let label = format!("Add “{word}” to Your Words");
    let learn = Learn { word };
    menu.menu(label, Box::new(learn)).separator()
}
