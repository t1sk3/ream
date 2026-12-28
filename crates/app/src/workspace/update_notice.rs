//! The part of the notice of a new version that fits a Ream which the
//! system's package manager updates.

use gpui_kit::{
    ClipboardItem, IntoElement, SharedString,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};
use ream_i18n::tr;
use ream_toolchain::repository::PackageManager;

/// Says to update with the system, and gives the command for it. Ream does
/// not start it, because that takes a password.
pub(super) fn with_the_system(manager: PackageManager) -> impl IntoElement {
    let command = manager.command();
    Button::new("update-with-system")
        .ghost()
        .xsmall()
        .label(tr!("Update it with your system"))
        .tooltip(tooltip(manager))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(command.into()));
        })
}

fn tooltip(manager: PackageManager) -> SharedString {
    tr!(
        "It comes with the updates of your system. Click to copy the command for a terminal: {command}",
        command = manager.command()
    )
    .into()
}
