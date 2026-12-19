//! The logo inside the window, which shows how things are going.

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, App, Hsla, IntoElement, ParentElement as _, Pixels, Styled as _,
    component::ActiveTheme as _, div, ease_in_out, hsla, svg,
};

/// The two parts of the letter, embedded by [`crate::assets`].
pub const BODY: &str = "logo/body.svg";
pub const LEG: &str = "logo/leg.svg";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Calm,
    /// A document is being built, or an agent works.
    Busy,
    /// The document has errors.
    Trouble,
}

impl Mood {
    fn color(self, cx: &App) -> Hsla {
        match self {
            Self::Calm => hsla(0.745, 0.9, 0.62, 1.),
            Self::Busy => hsla(0.6, 0.9, 0.58, 1.),
            Self::Trouble => cx.theme().danger,
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Calm => "Rustex: all is well",
            Self::Busy => "Rustex: working…",
            Self::Trouble => "Rustex: the document has errors",
        }
    }
}

pub fn logo(mood: Mood, size: Pixels, cx: &App) -> impl IntoElement + use<> {
    let part =
        |path: &'static str, color| svg().path(path).absolute().size_full().text_color(color);
    let leg = part(LEG, mood.color(cx));
    let leg = if mood == Mood::Busy {
        let pulse = Animation::new(Duration::from_millis(1400)).repeat();
        leg.with_animation("pulse", pulse.with_easing(ease_in_out), |leg, at| {
            // Down and up again, so that it does not jump.
            leg.opacity(0.5 + 0.5 * (2. * at - 1.).abs())
        })
        .into_any_element()
    } else {
        leg.into_any_element()
    };
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(part(BODY, cx.theme().foreground))
        .child(leg)
}
