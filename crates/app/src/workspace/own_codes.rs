//! Short codes of the user's own: their page in the settings, and the window
//! to add or change one.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    base::input::IndentInline,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        label::Label,
        live_region::LiveRegion,
        setting::{SettingField, SettingGroup, SettingItem, SettingPage},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_language::short_codes::{SIGNS, ShortCode, Where, is_code, shown};

use super::{
    created::{finishing, group},
    preferences,
};
use crate::settings::{OwnCode, Settings};

/// What the page remembers.
#[derive(Default)]
pub(super) struct OwnCodes {
    /// Can be put back, as a text may have taken a while to write.
    removed: Option<(String, OwnCode)>,
}

fn place_name(place: Where) -> &'static str {
    match place {
        Where::Text => tr!("In text"),
        Where::Formula => tr!("In formulas"),
        Where::Anywhere => tr!("Anywhere"),
    }
}

/// The names of Ream's own codes that this one goes before.
fn replaced(short: &ShortCode) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for hidden in ["typst", "latex"]
        .into_iter()
        .flat_map(|it| short.hidden(it))
    {
        let name = ream_i18n::text(&hidden.name);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| {
        tr!(
            "This goes before Ream's own {code}: {names}.",
            code = short.code,
            names = names.join(", ")
        )
    })
}

/// One line of what a text gives.
fn summary(text: &str) -> String {
    const LENGTH: usize = 70;
    let text = shown(text);
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LENGTH {
        return line;
    }
    line.chars().take(LENGTH).chain(['…']).collect()
}

fn describe(code: &str, own: &OwnCode) -> String {
    let mut lines = vec![place_name(own.place).to_string()];
    for (language, text) in [("Typst", &own.typst), ("LaTeX", &own.latex)] {
        if !text.trim().is_empty() {
            lines.push(format!("{language}: {}", summary(text)));
        }
    }
    if is_code(code) {
        lines.extend(replaced(&own.with_code(code)));
    } else {
        lines.push(signs_problem());
    }
    lines.join("\n")
}

fn signs_problem() -> String {
    tr!(
        "A code has only letters, digits and these signs, and no spaces: {signs}",
        signs = SIGNS
            .chars()
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" ")
    )
}

impl OwnCodes {
    /// `view` is what has these, to change them.
    pub(super) fn page<T: AsMut<Self> + 'static>(&self, view: Entity<T>, cx: &App) -> SettingPage {
        let mut codes = cx.global::<Settings>().short_codes.clone();
        let mut removed = self.removed.clone();
        removed.take_if(|(code, _)| codes.contains_key(code));
        if let Some((code, own)) = &removed {
            codes.insert(code.clone(), own.clone());
        }
        let is_removed = |code: &str| removed.as_ref().is_some_and(|it| it.0 == code);
        let rows = codes.into_iter().map(|(code, own)| {
            let title = match own.name.as_str() {
                "" => code.clone(),
                name => format!("{code} — {name}"),
            };
            let is_removed = is_removed(&code);
            let about = if is_removed {
                tr!("Removed.").to_string()
            } else {
                describe(&code, &own)
            };
            let keywords = [own.typst.clone(), own.latex.clone()];
            let id = SharedString::from(format!("own-code-{code}"));
            let view = view.clone();
            let field = SettingField::<SharedString>::render(move |_, _, _| {
                row_buttons(&code, &own, is_removed, view.clone())
            });
            SettingItem::new(title, field)
                .id(id)
                .description(about)
                .keywords(keywords)
        });
        let add = SettingField::<SharedString>::render(|_, _, _| {
            Button::new("add-own-code")
                .small()
                .label(tr!("Add…"))
                .accessibility_label(tr!("Add a short code"))
                .on_click(|_, window, cx| {
                    open(None, window, cx);
                })
        });
        let add = SettingItem::new(tr!("Add a short code"), add).description(tr!(
            "Ream's own codes are under Short Code… in the Insert menu. Yours go before them."
        ));
        SettingPage::new(tr!("Short codes"))
            .description(tr!(
                "Type a short code and press Tab, and your text takes its place. They work in all \
                 your documents and stay on this computer."
            ))
            .group(SettingGroup::new().item(add).items(rows))
    }
}

fn row_buttons<T: AsMut<OwnCodes> + 'static>(
    code: &str,
    own: &OwnCode,
    is_removed: bool,
    view: Entity<T>,
) -> AnyElement {
    let change = {
        let code = code.to_string();
        Button::new("change")
            .small()
            .label(tr!("Change…"))
            .accessibility_label(tr!("Change {code}", code = code))
            .on_click(move |_, window, cx| {
                open(Some(&code), window, cx);
            })
    };
    // One button for both, so that the keyboard stays on it.
    let label = if is_removed {
        tr!("Put back")
    } else {
        tr!("Remove")
    };
    let name = if is_removed {
        tr!("Put back {code}", code = code)
    } else {
        tr!("Remove {code}", code = code)
    };
    let (code, own) = (code.to_string(), own.clone());
    let remove = Button::new("remove")
        .small()
        .ghost()
        .label(label)
        .accessibility_label(name)
        .on_click(move |_, _, cx| {
            let (code, own) = (code.clone(), own.clone());
            view.update(cx, |it, cx| {
                it.as_mut().removed = (!is_removed).then(|| (code.clone(), own.clone()));
                cx.notify();
            });
            Settings::update(cx, |it| {
                if is_removed {
                    it.short_codes.insert(code, own);
                } else {
                    it.short_codes.remove(&code);
                }
            });
        });
    div()
        .flex()
        .items_center()
        .gap_1()
        .when(!is_removed, |it| it.child(change))
        .child(remove)
        .into_any_element()
}

/// The fields for one code.
pub(super) struct OwnCodeForm {
    /// What it was, for one that is changed.
    before: Option<String>,
    code: Entity<InputState>,
    name: Entity<InputState>,
    place: Where,
    typst: Entity<TextareaState>,
    latex: Entity<TextareaState>,
    problem: Option<SharedString>,
    /// Counts the problems, so that the same one is read out again.
    problems: usize,
    _subscriptions: Vec<Subscription>,
}

/// Opens the window for the user's own `code`, or for a new one.
pub(super) fn open(code: Option<&str>, window: &mut Window, cx: &mut App) -> Entity<OwnCodeForm> {
    let form = cx.new(|cx| OwnCodeForm::new(code, window, cx));
    let content = form.clone();
    let title = if code.is_some() {
        tr!("Change a short code")
    } else {
        tr!("Add a short code")
    };
    window.open_dialog(cx, move |dialog, _, _| {
        let form = content.clone();
        dialog
            .title(title)
            .w(px(620.))
            .child(finishing(content.clone(), move |_, cx| {
                form.update(cx, OwnCodeForm::save)
            }))
    });
    let first = form.read(cx).code.clone();
    first.update(cx, |it, cx| it.focus(window, cx));
    form
}

impl OwnCodeForm {
    fn new(code: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.global::<Settings>();
        let own = code.and_then(|it| settings.short_codes.get(it)).cloned();
        let own = own.unwrap_or_default();
        let mut subscriptions = Vec::new();
        let mut line = |text: &str, hint: &'static str, cx: &mut Context<Self>| {
            let text = text.to_string();
            let field = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(text)
            });
            subscriptions.push(cx.subscribe_in(&field, window, Self::on_input));
            field
        };
        let typed = line(code.unwrap_or_default(), tr!("Such as eg"), cx);
        let name = line(&own.name, tr!("Such as “For example”"), cx);
        let mut area = |text: &str, cx: &mut Context<Self>| {
            let text = text.to_string();
            let field = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(3, 6)
                    .default_value(text)
            });
            subscriptions.push(cx.subscribe_in(&field, window, Self::on_input));
            field
        };
        let (typst, latex) = (area(&own.typst, cx), area(&own.latex, cx));
        Self {
            before: code.map(ToString::to_string),
            code: typed,
            name,
            place: own.place,
            typst,
            latex,
            problem: None,
            problems: 0,
            _subscriptions: subscriptions,
        }
    }

    fn on_input<T: 'static>(
        &mut self,
        field: &Entity<T>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.problem = None;
                cx.notify();
            }
            // In a text, that is a new line.
            InputEvent::PressEnter { .. }
                if [self.code.entity_id(), self.name.entity_id()].contains(&field.entity_id())
                    && self.save(cx) =>
            {
                window.close_dialog(cx);
            }
            _ => {}
        }
    }

    fn typed(&self, cx: &App) -> (String, OwnCode) {
        // Nothing but spaces and empty lines is no text.
        let text = |it: &Entity<TextareaState>| {
            let text = it.read(cx).value().replace("\r\n", "\n");
            if text.trim().is_empty() {
                String::new()
            } else {
                text
            }
        };
        let own = OwnCode {
            name: self.name.read(cx).value().trim().to_string(),
            place: self.place,
            typst: text(&self.typst),
            latex: text(&self.latex),
        };
        (self.code.read(cx).value().trim().to_string(), own)
    }

    /// What is wrong with it.
    fn check(&self, code: &str, own: &OwnCode, cx: &App) -> Option<String> {
        let settings = cx.global::<Settings>();
        if code.is_empty() {
            Some(tr!("Type a code first").into())
        } else if !is_code(code) {
            Some(signs_problem())
        } else if self.before.as_deref() != Some(code) && settings.short_codes.contains_key(code) {
            Some(tr!(
                "You already have the code {code}. Change that one, or choose another code.",
                code = code
            ))
        } else if own.typst.is_empty() && own.latex.is_empty() {
            Some(tr!("Type a text for Typst, for LaTeX, or for both").into())
        } else {
            None
        }
    }

    /// Returns whether it could.
    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let (code, own) = self.typed(cx);
        self.problem = self.check(&code, &own, cx).map(Into::into);
        cx.notify();
        if self.problem.is_some() {
            self.problems += 1;
            return false;
        }
        let before = self.before.clone();
        Settings::update(cx, |it| {
            if let Some(before) = before {
                it.short_codes.remove(&before);
            }
            it.short_codes.insert(code, own);
        });
        true
    }

    fn text_field(
        &self,
        language: &'static str,
        field: &Entity<TextareaState>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let text = field.read(cx).value().to_string();
        let gives = (!text.trim().is_empty()).then(|| shown(&text));
        let mono = cx.theme().mono_font_family.clone();
        let muted = cx.theme().muted_foreground;
        // The texts in it get their identity from what is around them.
        div()
            .id(language)
            .flex()
            .flex_col()
            .gap_1()
            .child(Label::new(language).text_sm())
            .child(
                Textarea::new(field)
                    .aria_label(tr!("Text for {language}", language = language))
                    .font_family(mono.clone()),
            )
            .children(gives.map(|it| {
                div()
                    .flex()
                    .gap_2()
                    .max_h(px(80.))
                    .overflow_hidden()
                    .text_xs()
                    .text_color(muted)
                    .child(div().flex_none().child(Label::new(tr!("Gives"))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(mono)
                            .child(Label::new(it)),
                    )
            }))
    }
}

impl Render for OwnCodeForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger, border) = (theme.muted_foreground, theme.danger, theme.border);
        let line = |name: &'static str, field: &Entity<InputState>| {
            div()
                .id(name)
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .child(Label::new(name).text_sm())
                .child(Input::new(field).aria_label(name))
        };
        let mut places = group(border);
        for (id, place) in [
            ("place-text", Where::Text),
            ("place-formula", Where::Formula),
            ("place-anywhere", Where::Anywhere),
        ] {
            let is_chosen = self.place == place;
            places = places.child(
                Button::new(id)
                    .small()
                    .outline()
                    .label(place_name(place))
                    .selected(is_chosen)
                    .aria_selected(is_chosen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.place = place;
                        cx.notify();
                    })),
            );
        }
        let (code, own) = self.typed(cx);
        let note = is_code(&code).then(|| replaced(&own.with_code(&code)));
        let small = |label: Label| label.text_xs().text_color(muted);
        let buttons = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("cancel-own-code")
                    .label(tr!("Cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("save-own-code")
                    .primary()
                    .label(tr!("Save"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.save(cx) {
                            window.close_dialog(cx);
                        }
                    })),
            );
        div()
            // Enter presses the button that has the focus.
            .key_context(preferences::KEY_CONTEXT)
            // Tab goes on, also from a text of several lines.
            .capture_action(|_: &IndentInline, window, cx| {
                cx.stop_propagation();
                window.focus_next(cx);
            })
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(line(tr!("Code"), &self.code))
                    .child(line(tr!("Name, if you like"), &self.name)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Label::new(tr!("Where it works")).text_sm())
                    .child(places),
            )
            .child(self.text_field("Typst", &self.typst, cx))
            .child(self.text_field("LaTeX", &self.latex, cx))
            .child(small(Label::new(tr!(
                "$1, $2 and so on are places to fill in, from one to the next with Tab. \
                 {example} has a text to type over, and $0 is where the caret ends. Write \\$1 for \
                 a real dollar before a number. Leave a text empty if you do not need the code in \
                 that language.",
                example = "${1:a}"
            ))))
            .children(note.flatten().map(|it| small(Label::new(it))))
            .children(self.problem.clone().map(|it| {
                LiveRegion::new(("own-code-problem", self.problems), it)
                    .text_sm()
                    .text_color(danger)
            }))
            .child(buttons)
    }
}
