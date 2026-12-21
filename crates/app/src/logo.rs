//! The logo inside the window, which shows how things are going.

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Hsla, IntoElement, ParentElement as _, Pixels,
    Styled as _, Svg, Transformation, component::ActiveTheme as _, div, ease_in_out, hsla,
    percentage, svg,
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
            Self::Calm => tr!("Ream: all is well"),
            Self::Busy => tr!("Ream: working…"),
            Self::Trouble => tr!("Ream: the document has errors"),
        }
    }
}

pub fn logo(mood: Mood, size: Pixels, cx: &App) -> impl IntoElement + use<> {
    turning_logo(mood, size, 0, None, cx)
}

/// The logo, which goes around once more each time `turns` grows, and has its
/// body in `ink` if given.
pub fn turning_logo(
    mood: Mood,
    size: Pixels,
    turns: usize,
    ink: Option<Hsla>,
    cx: &App,
) -> impl IntoElement + use<> {
    let part =
        |path: &'static str, color| svg().path(path).absolute().size_full().text_color(color);
    let turn = |part: Svg, name: &'static str| -> AnyElement {
        if turns == 0 {
            return part.into_any_element();
        }
        let once = Animation::new(Duration::from_millis(900)).with_easing(ease_in_out);
        part.with_animation((name, turns), once, |part, at| {
            part.with_transformation(Transformation::rotate(percentage(at)))
        })
        .into_any_element()
    };
    let body = part(BODY, ink.unwrap_or(cx.theme().foreground));
    let body = turn(body, "turn-body");
    if turns > 0 {
        let leg = turn(part(LEG, mood.color(cx)), "turn-leg");
        return div()
            .relative()
            .flex_none()
            .size(size)
            .child(body)
            .child(leg);
    }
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
        .child(body)
        .child(leg)
}
