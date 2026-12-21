//! Marks mistakes in spelling and grammar, and suggests something better.

use std::{ops::Range, sync::Arc};

use gpui_kit::{
    Action, Context, Entity, HighlightStyle, UnderlineStyle, Window,
    base::input::{EditorState, TextDecoration, TextDecorationCollection},
    component::{ActiveTheme as _, native_menu::NativeMenu},
    px,
};
use ream_language::{grammar::Advice, prose::words, spelling::Checker};

use super::SharedEditor;
use crate::spelling::Spelling;

/// Writes this in place of the mistake at the caret.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct Correct {
    word: String,
}

/// Never marks the word again.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct Learn {
    word: String,
}

/// Never finds the grammar of this text wrong again.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct Accept {
    context: String,
}

/// What a check of a whole text found.
#[derive(Default)]
pub struct Findings {
    /// Words that are not in the dictionary.
    pub words: Vec<Range<usize>>,
    pub advice: Vec<Advice>,
    pub checker: Option<Arc<Checker>>,
}

#[derive(Clone)]
enum Kind {
    /// With how the word reads.
    Spelling(String),
    Grammar(Advice),
}

#[derive(Clone)]
struct Mistake {
    kind: Kind,
    /// The text has changed if this is no longer there.
    code: String,
}

/// For the menu.
#[derive(Clone)]
pub struct Suggestions {
    kind: Kind,
    better: Vec<String>,
}

pub struct Mistakes {
    /// The editor moves them when the text changes.
    marks: TextDecorationCollection,
    /// What each of the marks is about.
    found: Vec<Mistake>,
    checker: Option<Arc<Checker>>,
    /// Those that are being typed, which get their marks later.
    held: Vec<(Range<usize>, Mistake)>,
    /// About the mistake at the caret.
    pub suggestions: Option<Suggestions>,
}

impl Mistakes {
    pub fn new(state: &Entity<EditorState>, cx: &mut Context<SharedEditor>) -> Self {
        Self {
            marks: state.update(cx, |state, cx| {
                state.create_decorations_collection(Vec::new(), cx)
            }),
            found: Vec::new(),
            checker: None,
            held: Vec::new(),
            suggestions: None,
        }
    }
}

impl SharedEditor {
    /// Marks the mistakes found in `text`, unless it changed meanwhile.
    pub fn show_mistakes(&mut self, text: &str, findings: Findings, cx: &mut Context<Self>) {
        if self.doc.text() != text {
            return;
        }
        let Findings {
            words: wrong,
            mut advice,
            checker,
        } = findings;
        // A wrong word also confuses the grammar.
        let is_free = |it: &Range<usize>| !wrong.iter().any(|word| overlap(word, it));
        advice.retain(|it| is_free(&it.range));
        let mistake = |range: Range<usize>, kind| {
            let code = text[range.clone()].to_string();
            (range, Mistake { kind, code })
        };
        let wrong = wrong.into_iter().map(|range| {
            let word = words(&text[range.clone()], self.language)
                .into_iter()
                .next();
            mistake(
                range,
                Kind::Spelling(word.map_or(String::new(), |it| it.text)),
            )
        });
        let advice = advice.into_iter();
        let advice = advice.map(|it| mistake(it.range.clone(), Kind::Grammar(it)));
        let (caret, _) = self.caret(cx);
        let (held, shown): (Vec<_>, Vec<_>) = wrong.chain(advice).partition(|it| it.0.end == caret);
        let (ranges, found): (Vec<_>, Vec<_>) = shown.into_iter().unzip();
        let marks = ranges.into_iter().zip(&found);
        let marks = marks.map(|(range, it)| mark(range, &it.kind, cx)).collect();
        self.mistakes.checker = checker;
        self.mistakes.held = held;
        self.mistakes.found = found;
        self.mistakes.marks.set(marks, cx);
    }

    /// Marks what was being typed, once the caret is elsewhere.
    pub(super) fn show_held_mistake(&mut self, cx: &mut Context<Self>) {
        let (caret, _) = self.caret(cx);
        let held = &mut self.mistakes.held;
        if held.is_empty() || held.iter().any(|it| it.0.end == caret) {
            return;
        }
        let mut held = std::mem::take(held);
        // After an edit, the next check finds it.
        let text = self.doc.text();
        held.retain(|(range, it)| text.get(range.clone()) == Some(it.code.as_str()));
        if held.is_empty() {
            return;
        }
        let marks = held
            .iter()
            .map(|(range, it)| mark(range.clone(), &it.kind, cx));
        let marks = marks.collect();
        self.mistakes.found.extend(held.into_iter().map(|it| it.1));
        // The editor may be in the middle of an update.
        self.mistakes.marks.append(marks, cx);
    }

    fn mistake_at(&self, offset: usize, cx: &Context<Self>) -> Option<(Range<usize>, &Mistake)> {
        let ranges = self.mistakes.marks.get_ranges(cx).into_iter();
        let mut marks = ranges.zip(&self.mistakes.found);
        let found = marks.find(|it| (it.0.start..=it.0.end).contains(&offset) && !it.0.is_empty());
        found.filter(|it| self.doc.text().get(it.0.clone()) == Some(it.1.code.as_str()))
    }

    /// What the mouse should say about the grammar there.
    pub(super) fn remark_at(&self, offset: usize, cx: &Context<Self>) -> Option<String> {
        match &self.mistake_at(offset, cx)?.1.kind {
            Kind::Grammar(advice) => Some(advice.message.clone()),
            Kind::Spelling(_) => None,
        }
    }

    /// Looks for something better, before the menu opens.
    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        let found = self.mistake_at(self.caret(cx).0, cx);
        let kind = found
            .map(|it| it.1.kind.clone())
            .filter(|_| !self.read_only);
        self.mistakes.suggestions = kind.map(|kind| {
            let better = match &kind {
                Kind::Spelling(word) => {
                    let checker = self.mistakes.checker.as_ref();
                    checker.map(|it| it.suggestions(word)).unwrap_or_default()
                }
                Kind::Grammar(advice) => advice.better.clone(),
            };
            Suggestions { kind, better }
        });
        cx.notify();
    }

    pub(super) fn correct(
        &mut self,
        correct: &Correct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = self.mistake_at(self.caret(cx).0, cx).map(|it| it.0);
        if let Some(range) = found {
            self.replace_range(range, &correct.word, window, cx);
        }
    }

    pub(super) fn learn(&mut self, learn: &Learn, cx: &mut Context<Self>) {
        Spelling::shared(cx).update(cx, |it, cx| it.learn(&learn.word, cx));
    }

    pub(super) fn accept(&mut self, accept: &Accept, cx: &mut Context<Self>) {
        Spelling::shared(cx).update(cx, |it, cx| it.accept(&accept.context, cx));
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
        let mut ranges = self.mistakes.marks.get_ranges(cx);
        ranges.sort_by_key(|it| it.start);
        ranges.into_iter().map(|it| text[it].to_string()).collect()
    }
}

fn overlap(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

fn mark(range: Range<usize>, kind: &Kind, cx: &Context<SharedEditor>) -> TextDecoration {
    let color = match kind {
        Kind::Spelling(_) => cx.theme().info,
        Kind::Grammar(_) => cx.theme().success,
    };
    let style = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(color),
            wavy: true,
        }),
        ..HighlightStyle::default()
    };
    TextDecoration::new(range, style)
}

pub fn add_suggestions(mut menu: NativeMenu, suggestions: Option<Suggestions>) -> NativeMenu {
    let Some(Suggestions { kind, better }) = suggestions else {
        return menu;
    };
    for word in &better {
        let label = match word.trim() {
            "" => tr!("Remove It").to_string(),
            word => word.to_string(),
        };
        menu = menu.menu(label, Box::new(Correct { word: word.clone() }));
    }
    if !better.is_empty() {
        menu = menu.separator();
    }
    let menu = match kind {
        Kind::Spelling(word) => {
            let label = tr!("Add “{word}” to Your Words", word = word);
            menu.menu(label, Box::new(Learn { word }))
        }
        Kind::Grammar(Advice { context, .. }) => {
            menu.menu(tr!("This Is Right"), Box::new(Accept { context }))
        }
    };
    menu.separator()
}
