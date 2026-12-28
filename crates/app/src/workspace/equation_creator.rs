//! The equation editor: symbols and templates to click, matrices, cases
//! and aligned steps, with a preview. Equations are written at the caret,
//! not to a file of their own, as formulas belong in the text, and read as
//! if typed by hand.

use std::{
    env, mem,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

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
    div, img,
    prelude::FluentBuilder as _,
    px,
};
use ream_language::{
    Snippet,
    formulas::{Symbol, symbols},
};
use ream_typeset::{pdf::render_pages, typst::Compiler};

use super::Workspace;
use crate::{languages::language_of, preview::to_image};

gpui_kit::actions!(equation, [NextPlace]);

/// Where Tab goes to the next place to fill in.
pub const KEY_CONTEXT: &str = "EquationCode";

/// Renders LaTeX formulas in Typst, for the preview.
const MITEX: &str = "0.2.8";
const PREVIEW_DELAY: Duration = Duration::from_millis(250);

/// Where the equation goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// In the line of text.
    Inline,
    /// On a line of its own.
    Display,
    /// On a line of its own, with a number to refer to.
    Numbered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Templates,
    Greek,
    Relations,
    Arrows,
    Others,
}

const RELATIONS: &str = "=≠<>≤≥≈≡∼≃≅∝⊂⊃⊆⊇∈∉∋∥⊥⊢⊨≪≫";

fn group_of(symbol: &Symbol) -> Group {
    if symbol.code("latex").contains("$1") {
        Group::Templates
    } else if symbol.name.contains("Greek") {
        Group::Greek
    } else if symbol.name.contains("arrow") {
        Group::Arrows
    } else if symbol.sign.chars().any(|it| RELATIONS.contains(it)) {
        Group::Relations
    } else {
        Group::Others
    }
}

pub(super) struct EquationCreator {
    code: Entity<TextareaState>,
    label: Entity<InputState>,
    rows: Entity<InputState>,
    columns: Entity<InputState>,
    place: Place,
    group: Group,
    language: &'static str,
    preview: Option<Arc<RenderImage>>,
    compiler: Arc<Mutex<Option<Compiler>>>,
    previewing: Option<Task<()>>,
    /// The dialog takes the focus when it opens; this gives it to the formula.
    wants_focus: bool,
    _subscriptions: Vec<Subscription>,
}

impl EquationCreator {
    fn new(
        code: &str,
        language: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = code.to_owned();
        let code = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .placeholder("a^2 + b^2 = c^2")
                .default_value(text)
        });
        let label = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr!("Such as eq:energy"))
                .default_value("")
        });
        let small = |text: &str, window: &mut Window, cx: &mut Context<Self>| {
            let text = text.to_owned();
            cx.new(|cx| InputState::new(window, cx).default_value(text))
        };
        let rows = small("2", window, cx);
        let columns = small("2", window, cx);
        let subscription = cx.subscribe_in(&code, window, |this, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.refresh(cx);
            }
        });
        let mut creator = Self {
            code,
            label,
            rows,
            columns,
            place: Place::Display,
            group: Group::Templates,
            language,
            preview: None,
            compiler: Arc::default(),
            previewing: None,
            wants_focus: true,
            _subscriptions: vec![subscription],
        };
        creator.refresh(cx);
        creator
    }

    fn text(&self, cx: &App) -> String {
        self.code.read(cx).value().to_string()
    }

    /// Puts a template at the caret, with what is selected in its first
    /// place, and the caret in the first place still empty.
    fn put(&mut self, template: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let selected = self.code.read(cx).selected_range();
        let selected = selected.start.min(text.len())..selected.end.min(text.len());
        let (code, caret) = fill(template, &text[selected.clone()]);
        let start = selected.start;
        self.code.update(cx, |it, cx| {
            it.replace(code.clone(), window, cx);
            let at = start + caret;
            it.set_selected_range(at..at, cx);
            it.focus(window, cx);
        });
        self.refresh(cx);
    }

    fn put_matrix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = |input: &Entity<InputState>| {
            input
                .read(cx)
                .value()
                .trim()
                .parse::<usize>()
                .unwrap_or(2)
                .clamp(1, 12)
        };
        let template = matrix(size(&self.rows), size(&self.columns), self.language);
        self.put(&template, window, cx);
    }

    /// The code to put in the document, with its delimiters.
    fn written(&self, cx: &App) -> String {
        equation(
            &self.text(cx),
            self.place,
            self.label.read(cx).value().trim(),
            self.language,
            false,
        )
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let code = self.text(cx);
        let language = self.language;
        let compiler = self.compiler.clone();
        self.previewing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let image = cx
                .background_spawn(async move { preview(&compiler, &code, language) })
                .await;
            this.update(cx, |this, cx| {
                this.preview = image;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

/// A template with `$1`, `$2` and so on filled: the first with `selected`,
/// the rest left empty. Returns the code and where the caret goes in it.
pub(super) fn fill(template: &str, selected: &str) -> (String, usize) {
    let snippet = Snippet::parse(template);
    let mut text = snippet.text;
    // Places are empty in the parsed text; the selection goes in the first.
    let first = snippet.stops.first().and_then(|it| it.first()).cloned();
    let Some(first) = first else {
        let length = text.len();
        return (text, length);
    };
    text.replace_range(first.clone(), selected);
    let caret = if selected.is_empty() {
        first.start
    } else {
        // The next place, moved by what went in.
        let moved = selected.len() - first.len();
        snippet
            .stops
            .get(1)
            .and_then(|it| it.first())
            .map_or(first.start + selected.len(), |it| it.start + moved)
    };
    (text, caret)
}

/// Where the next empty place after `from` is, such as the inside of `{}`
/// or an argument left out in Typst.
pub(super) fn next_place(text: &str, from: usize) -> Option<usize> {
    let rest = text.get(from..)?;
    let patterns = [
        ("{}", 1),
        ("()", 1),
        ("[]", 1),
        (", )", 2),
        (", ,", 2),
        (", ;", 2),
    ];
    patterns
        .iter()
        .filter_map(|(pattern, inside)| rest.find(pattern).map(|at| from + at + inside))
        .min()
}

/// A matrix with numbered places, as people write them.
pub(super) fn matrix(rows: usize, columns: usize, language: &str) -> String {
    let mut place = 0;
    let mut next = || {
        place += 1;
        format!("${place}")
    };
    let rows: Vec<Vec<String>> = (0..rows)
        .map(|_| (0..columns).map(|_| next()).collect())
        .collect();
    if language == "typst" {
        let rows: Vec<_> = rows.iter().map(|it| it.join(", ")).collect();
        format!("mat({})", rows.join("; "))
    } else {
        let rows: Vec<_> = rows.iter().map(|it| it.join(" & ")).collect();
        format!(
            "\\begin{{pmatrix}} {} \\end{{pmatrix}}",
            rows.join(" \\\\ ")
        )
    }
}

/// Steps of a derivation, lined up at their equals signs.
fn steps(language: &str) -> &'static str {
    if language == "typst" {
        "$1 &= $2 \\\n  &= $3"
    } else {
        "\\begin{aligned}\n  $1 &= $2 \\\\\n    &= $3\n\\end{aligned}"
    }
}

/// The equation as it goes into the document. `has_numbering` says that a
/// Typst document numbers its equations itself.
pub(super) fn equation(
    code: &str,
    place: Place,
    label: &str,
    language: &str,
    has_numbering: bool,
) -> String {
    let code = code.trim();
    let is_long = code.contains('\n');
    let indented = code.replace('\n', "\n  ");
    if language == "typst" {
        let label = if label.is_empty() {
            String::new()
        } else {
            format!(" <{label}>")
        };
        let block = if is_long {
            format!("$\n  {indented}\n$")
        } else {
            format!("$ {code} $")
        };
        match place {
            Place::Inline => format!("${code}$"),
            Place::Display => format!("{block}{label}"),
            Place::Numbered if has_numbering => format!("{block}{label}"),
            Place::Numbered => {
                format!("#math.equation(block: true, numbering: \"(1)\", {block}){label}")
            }
        }
    } else {
        match place {
            Place::Inline => format!("${code}$"),
            Place::Display => format!("\\[\n  {indented}\n\\]"),
            Place::Numbered => {
                let label = if label.is_empty() {
                    String::new()
                } else {
                    format!("\n  \\label{{{label}}}")
                };
                format!("\\begin{{equation}}\n  {indented}{label}\n\\end{{equation}}")
            }
        }
    }
}

/// The LaTeX packages that `code` needs, by the symbols it uses.
pub(super) fn packages(code: &str) -> Vec<&'static str> {
    let mut needed = Vec::new();
    for symbol in symbols() {
        let Some(package) = symbol.package else {
            continue;
        };
        let latex = symbol.code("latex");
        let head = latex.split('$').next().unwrap_or_default().trim();
        let head = if head.starts_with("\\begin{") {
            head.split_inclusive('}').next().unwrap_or(head)
        } else {
            head.split(['{', ' ']).next().unwrap_or(head)
        };
        let is_used = if head.starts_with('\\') {
            // A whole command, not the start of a longer one.
            code.match_indices(head).any(|(at, _)| {
                !code[at + head.len()..]
                    .chars()
                    .next()
                    .is_some_and(|it| it.is_ascii_alphabetic() && !head.ends_with('}'))
            })
        } else {
            false
        };
        if is_used && !needed.contains(&package) {
            needed.push(package);
        }
    }
    if code.contains("\\begin{aligned}") && !needed.contains(&"amsmath") {
        needed.push("amsmath");
    }
    needed
}

fn preview(
    compiler: &Mutex<Option<Compiler>>,
    code: &str,
    language: &str,
) -> Option<Arc<RenderImage>> {
    if code.trim().is_empty() {
        return None;
    }
    let mut compiler = compiler.lock().ok()?;
    let main = env::temp_dir().join("ream-equation-preview.typ");
    if compiler.is_none() {
        *compiler = Compiler::new(&env::temp_dir(), &main).ok();
    }
    let page = "#set page(width: auto, height: auto, margin: 8pt)\n#set text(size: 14pt)\n";
    let body = preview_body(code, language);
    let output = compiler
        .as_mut()?
        .compile(&[(main, format!("{page}{body}"))]);
    let page = render_pages(output.pdf?, 2.0).ok()?.into_iter().next()?;
    Some(to_image(page))
}

/// The Typst that shows `code`. LaTeX goes to MiTeX as a string: in raw
/// text with three backticks, what follows them would be read as the name
/// of a language, such as the `a` of `a^2`.
fn preview_body(code: &str, language: &str) -> String {
    if language == "typst" {
        return format!("$ {code} $");
    }
    let mut quoted = String::with_capacity(code.len() + 2);
    for sign in code.chars() {
        match sign {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => {}
            '\t' => quoted.push_str("\\t"),
            _ => quoted.push(sign),
        }
    }
    format!("#import \"@preview/mitex:{MITEX}\": mitex\n#mitex(\"{quoted}\")")
}

impl Render for EquationCreator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if mem::take(&mut self.wants_focus) {
            // Ready to type, at the end of what is there.
            let code = self.code.clone();
            window.defer(cx, move |window, cx| {
                code.update(cx, |it, cx| {
                    let end = it.value().len();
                    it.set_selected_range(end..end, cx);
                    it.focus(window, cx);
                });
            });
        }
        let muted = cx.theme().muted_foreground;
        let language = self.language;
        let groups = [
            (Group::Templates, tr!("Templates")),
            (Group::Greek, tr!("Greek")),
            (Group::Relations, tr!("Relations")),
            (Group::Arrows, tr!("Arrows")),
            (Group::Others, tr!("Operators and more")),
        ];
        let tabs: Vec<_> = groups
            .into_iter()
            .map(|(group, name)| {
                Button::new(SharedString::from(format!("group-{group:?}")))
                    .small()
                    .ghost()
                    .label(name)
                    .selected(self.group == group)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.group = group;
                        cx.notify();
                    }))
            })
            .collect();
        let group = self.group;
        let signs: Vec<_> = symbols()
            .into_iter()
            .filter(|it| group_of(it) == group)
            .enumerate()
            .map(|(at, symbol)| {
                let code = symbol.code(language);
                Button::new(SharedString::from(format!("sign-{at}")))
                    .small()
                    .outline()
                    // All the same size, as keys on a keyboard.
                    .min_w(px(36.))
                    .label(symbol.sign)
                    .tooltip(format!("{}: {}", symbol.name, Snippet::parse(code).text))
                    .on_click(cx.listener(move |this, _, window, cx| this.put(code, window, cx)))
            })
            .collect();
        let structures = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_xs().text_color(muted).child(tr!("Matrix")))
            .child(
                div()
                    .w(px(40.))
                    .child(Input::new(&self.rows).aria_label(tr!("Rows")).small()),
            )
            .child(div().text_xs().text_color(muted).child("×"))
            .child(
                div()
                    .w(px(40.))
                    .child(Input::new(&self.columns).aria_label(tr!("Columns")).small()),
            )
            .child(
                Button::new("put-matrix")
                    .small()
                    .outline()
                    .icon(IconName::Grid3x3)
                    .label(tr!("Put in"))
                    .on_click(cx.listener(|this, _, window, cx| this.put_matrix(window, cx))),
            )
            .child(
                Button::new("put-steps")
                    .small()
                    .outline()
                    .icon(IconName::Equal)
                    .label(tr!("Steps lined up at ="))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.put(steps(language), window, cx)
                    })),
            );
        let places = [
            (Place::Inline, tr!("In the line")),
            (Place::Display, tr!("On its own line")),
            (Place::Numbered, tr!("Numbered")),
        ];
        let places: Vec<_> = places
            .into_iter()
            .map(|(place, name)| {
                Button::new(SharedString::from(format!("place-{place:?}")))
                    .small()
                    .outline()
                    .label(name)
                    .selected(self.place == place)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.place = place;
                        cx.notify();
                    }))
            })
            .collect();
        let code = self.written(cx);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().flex_wrap().gap_1().children(tabs))
            .child(
                div()
                    .id("equation-signs")
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .max_h(px(150.))
                    .overflow_y_scroll()
                    .children(signs),
            )
            .when(group == Group::Templates, |it| it.child(structures))
            .child(
                div()
                    // Tab goes to the next place, not to the next button.
                    .key_context(KEY_CONTEXT)
                    .on_action(cx.listener(|this, _: &NextPlace, window, cx| {
                        let text = this.text(cx);
                        let caret = this.code.read(cx).selected_range().end;
                        if let Some(at) = next_place(&text, caret) {
                            this.code.update(cx, |it, cx| {
                                it.focus(window, cx);
                                it.set_selected_range(at..at, cx);
                            });
                        }
                    }))
                    .child(
                        Textarea::new(&self.code)
                            .aria_label(tr!("Formula"))
                            .font_family(cx.theme().mono_font_family.clone()),
                    ),
            )
            .child(
                div()
                    .h(px(110.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui_kit::white())
                    .rounded_md()
                    .children(self.preview.clone().map(|it| {
                        img(it)
                            .max_w_full()
                            .max_h(px(100.))
                            .object_fit(ObjectFit::Contain)
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .children(places)
                    .when(self.place == Place::Numbered, |it| {
                        it.child(
                            div()
                                .w(px(200.))
                                .child(Input::new(&self.label).aria_label(tr!("Label")).small()),
                        )
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .font_family(cx.theme().mono_font_family.clone())
                    .children(code.lines().map(|it| div().child(it.to_owned()))),
            )
            .child(super::created::bottom(
                "equation-help",
                vec![
                    tr!(
                        "Tab goes to the next empty place. {insert} inserts.",
                        insert = super::diagram_creator::shortcut("enter")
                    )
                    .into(),
                ],
            ))
    }
}

impl Workspace {
    /// Opens the equation editor, with the selected formula if there is one.
    pub(super) fn ask_for_equation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let language = match language_of(&document.place()) {
            "typst" => "typst",
            "latex" => "latex",
            _ => {
                self.status = tr!("Equations can only go into LaTeX and Typst documents").into();
                return cx.notify();
            }
        };
        let text = document.text(cx);
        let (one, other) = document.editor.read(cx).selection(cx);
        let selected = text[one.min(other)..one.max(other)].trim();
        let (selected, place, label) = read_equation(selected);
        let creator = cx.new(|cx| {
            let mut creator = EquationCreator::new(&selected, language, window, cx);
            if let Some(place) = place {
                creator.place = place;
            }
            creator
                .label
                .update(cx, |it, cx| it.set_value(label, window, cx));
            creator
        });
        let workspace = cx.entity();
        let insert = {
            let creator = creator.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let (code, place) = {
                    let it = creator.read(cx);
                    (it.text(cx), it.place)
                };
                if code.trim().is_empty() {
                    return;
                }
                let label = creator.read(cx).label.read(cx).value().trim().to_owned();
                workspace.update(cx, |this, cx| {
                    this.insert_equation_code(&code, place, &label, window, cx)
                });
            })
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let insert = insert.clone();
            let finish = insert.clone();
            dialog
                .title(tr!("Equation"))
                .w(px(760.))
                .child(super::created::finishing(
                    creator.clone(),
                    move |window, cx| {
                        finish(window, cx);
                        true
                    },
                ))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("insert-equation")
                                .flex_1()
                                .primary()
                                .label(tr!("Insert"))
                                .on_click(move |_, window, cx| {
                                    insert(window, cx);
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }

    /// Writes an equation in the place of the selection, and loads the
    /// packages it needs.
    pub(super) fn insert_equation_code(
        &mut self,
        code: &str,
        place: Place,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.active_document() else {
            return;
        };
        let language = match language_of(&document.read(cx).place()) {
            "typst" => "typst",
            _ => "latex",
        };
        let has_numbering = self
            .project_texts(cx)
            .iter()
            .any(|it| it.text.contains("math.equation(numbering"));
        let written = equation(code, place, label, language, has_numbering);
        if place == Place::Inline {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |it, cx| it.insert(&written, window, cx));
        } else {
            self.insert_block(|_| written, window, cx);
        }
        if language == "latex" {
            // Once the equation is in the document, which takes a moment.
            let needed = packages(code);
            cx.defer_in(window, move |this, window, cx| {
                for package in needed {
                    this.add_package(package, window, cx);
                }
            });
        }
    }
}

/// A selected formula without the signs around it.
/// An equation as it is in the document: its code, where it is, if its
/// delimiters say so, and its label. The other way round from `equation`.
fn read_equation(text: &str) -> (String, Option<Place>, String) {
    let text = text.trim();
    let numbered = ["equation", "equation*"].iter().find_map(|name| {
        let inner = text.strip_prefix(&format!("\\begin{{{name}}}"))?;
        inner.strip_suffix(&format!("\\end{{{name}}}"))
    });
    if let Some(inner) = numbered {
        // The label, wherever it is.
        let mut label = String::new();
        let mut code = inner.to_owned();
        if let Some(at) = inner.find("\\label{")
            && let Some(close) = inner[at..].find('}')
        {
            label = inner[at + "\\label{".len()..at + close].trim().to_owned();
            code.replace_range(at..at + close + 1, "");
        }
        let code = code.lines().map(str::trim).filter(|it| !it.is_empty());
        let code = code.collect::<Vec<_>>().join("\n");
        return (code, Some(Place::Numbered), label);
    }
    let pairs = [
        ("\\[", "\\]", Place::Display),
        ("\\(", "\\)", Place::Inline),
        ("$$", "$$", Place::Display),
        ("$", "$", Place::Inline),
    ];
    for (start, end, place) in pairs {
        if let Some(inner) = text.strip_prefix(start).and_then(|it| it.strip_suffix(end)) {
            // In Typst, spaces inside make it a formula on its own line.
            let is_block =
                start == "$" && inner.starts_with([' ', '\n']) && inner.ends_with([' ', '\n']);
            let place = if is_block { Place::Display } else { place };
            let code = inner.lines().map(str::trim).filter(|it| !it.is_empty());
            return (
                code.collect::<Vec<_>>().join("\n"),
                Some(place),
                String::new(),
            );
        }
    }
    (text.to_owned(), None, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicked_equations_read_as_typed_ones() {
        // A fraction clicked, then a and b typed in its places.
        let (code, caret) = fill("\\frac{$1}{$2}", "");
        assert_eq!((code.as_str(), caret), ("\\frac{}{}", 6));
        let (code, caret) = fill("\\frac{$1}{$2}", "a");
        assert_eq!((code.as_str(), caret), ("\\frac{a}{}", 9));
        let (code, _) = fill("frac($1, $2)", "x+1");
        assert_eq!(code, "frac(x+1, )");

        assert_eq!(
            matrix(2, 3, "latex"),
            "\\begin{pmatrix} $1 & $2 & $3 \\\\ $4 & $5 & $6 \\end{pmatrix}"
        );
        assert_eq!(matrix(2, 2, "typst"), "mat($1, $2; $3, $4)");

        assert_eq!(
            equation("E = mc^2", Place::Numbered, "eq:energy", "latex", false),
            "\\begin{equation}\n  E = mc^2\n  \\label{eq:energy}\n\\end{equation}"
        );
        assert_eq!(equation("x", Place::Inline, "", "latex", false), "$x$");
        assert_eq!(
            equation("x", Place::Display, "", "latex", false),
            "\\[\n  x\n\\]"
        );
        assert_eq!(
            equation("E = m c^2", Place::Numbered, "eq:e", "typst", true),
            "$ E = m c^2 $ <eq:e>"
        );
        assert!(equation("x", Place::Numbered, "", "typst", false).starts_with("#math.equation("));
        assert_eq!(
            equation("a &= b \\\n  &= c", Place::Display, "", "typst", false),
            "$\n  a &= b \\\n    &= c\n$"
        );
    }

    #[test]
    fn latex_reaches_the_preview_whole() {
        let body = preview_body("a^2 + x\\frac{a}{b}", "latex");
        assert!(
            body.ends_with("#mitex(\"a^2 + x\\\\frac{a}{b}\")"),
            "{body}"
        );
        let body = preview_body("\\text{\"`x`\"}\n", "latex");
        assert!(
            body.ends_with("#mitex(\"\\\\text{\\\"`x`\\\"}\\n\")"),
            "{body}"
        );
        assert_eq!(preview_body("a^2", "typst"), "$ a^2 $");
    }

    #[test]
    fn tab_goes_to_the_next_empty_place() {
        assert_eq!(next_place("\\frac{a+1}{}", 9), Some(11));
        assert_eq!(next_place("frac(a, )", 6), Some(8));
        assert_eq!(next_place("mat(1, ; , )", 5), Some(7));
        assert_eq!(next_place("x^2", 0), None);
    }

    #[test]
    fn packages_come_with_what_needs_them() {
        assert_eq!(packages("\\mathbb{R} \\to \\mathbb{C}"), ["amssymb"]);
        assert_eq!(packages("\\begin{pmatrix} 1 \\end{pmatrix}"), ["amsmath"]);
        assert!(packages("\\frac{a}{b}").is_empty());
        assert_eq!(
            packages("\\begin{aligned} a &= b \\end{aligned}"),
            ["amsmath"]
        );
    }

    #[test]
    fn selected_formulas_lose_their_signs() {
        let read = |text: &str| read_equation(text);
        assert_eq!(
            read("$x^2$"),
            ("x^2".into(), Some(Place::Inline), String::new())
        );
        assert_eq!(
            read("\\[ a \\]"),
            ("a".into(), Some(Place::Display), String::new())
        );
        assert_eq!(
            read("$ a $"),
            ("a".into(), Some(Place::Display), String::new())
        );
        assert_eq!(read("x"), ("x".into(), None, String::new()));
        // What the editor writes comes back the same.
        for (place, label) in [
            (Place::Inline, ""),
            (Place::Display, ""),
            (Place::Numbered, "eq:e"),
            (Place::Numbered, ""),
        ] {
            let written = equation("E = mc^2", place, label, "latex", false);
            assert_eq!(
                read(&written),
                ("E = mc^2".into(), Some(place), label.into()),
                "{written}"
            );
        }
        let long = equation(
            "a &= b \\\\\n  &= c",
            Place::Numbered,
            "eq:x",
            "latex",
            false,
        );
        assert_eq!(read(&long).0, "a &= b \\\\\n&= c");
    }

    #[test]
    fn every_symbol_has_a_group() {
        let all = symbols();
        let templates = all
            .iter()
            .filter(|it| group_of(it) == Group::Templates)
            .count();
        let greek = all.iter().filter(|it| group_of(it) == Group::Greek).count();
        assert!(templates > 10 && greek > 20, "{templates} {greek}");
    }
}
