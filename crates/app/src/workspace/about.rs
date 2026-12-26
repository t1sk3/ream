//! Which Ream this is.

use gpui_kit::{
    App, ClipboardItem, ParentElement as _, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
    },
    div, px,
};
use ream_i18n::tr;

/// The version of this Ream.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What someone who helps needs to know, in English whatever the language.
pub(super) fn details() -> String {
    format!(
        "Ream {VERSION} on {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

pub(super) fn open_about(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog, _, _| {
        dialog
            .title(tr!("About Ream"))
            .w(px(400.))
            .child(div().text_sm().child(details()))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("copy-version")
                            .label(tr!("Copy"))
                            .on_click(|_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(details()));
                            }),
                    )
                    .child(
                        DialogClose::new().trigger(|button| button.primary().label(tr!("Close"))),
                    ),
            )
    });
}
