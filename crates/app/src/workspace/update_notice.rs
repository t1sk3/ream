//! What a new version can be updated with, as the notice in the status bar
//! and the popup show it.

use gpui_kit::{
    AnyElement, ClipboardItem, Context, IntoElement as _, ParentElement as _, Styled as _,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
};
use ream_i18n::tr;
use ream_toolchain::repository::PackageManager;

use super::{Updating, Workspace, quit_all};

impl Workspace {
    /// The button to update with, or how far that is. Nothing where Ream can
    /// only be downloaded.
    pub(super) fn render_update_step(
        &self,
        is_in_popup: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let style = |button: Button| {
            if is_in_popup {
                button.small().primary()
            } else {
                button.xsmall().ghost()
            }
        };
        let step = match &self.updating {
            None if self.updates_itself => style(Button::new("update-ream"))
                .label(tr!("Update and Restart"))
                .tooltip(tr!(
                    "Downloads it, checks that it was signed by Ream, and puts it in place"
                ))
                .on_click(cx.listener(|this, _, _, cx| this.update_ream(cx)))
                .into_any_element(),
            None => style(with_the_system(self.updated_by?)).into_any_element(),
            Some(Updating::Downloading) => div()
                .text_xs()
                .child(tr!("Downloading…"))
                .into_any_element(),
            Some(Updating::Ready) => style(Button::new("restart-ream"))
                .label(tr!("Restart Now"))
                .tooltip(tr!("The new version starts when Ream quits"))
                .on_click(|_, _, cx| quit_all(cx))
                .into_any_element(),
            Some(Updating::Failed(error)) => div()
                .text_xs()
                .child(tr!("Not updated: {error}", error = error))
                .into_any_element(),
        };
        Some(step)
    }
}

/// Says to update with the system, and gives the command for it. Ream does
/// not start it, because that takes a password.
fn with_the_system(manager: PackageManager) -> Button {
    let command = manager.command();
    Button::new("update-with-system")
        .label(tr!("Update it with your system"))
        .tooltip(tr!(
            "It comes with the updates of your system. Click to copy the command for a terminal: {command}",
            command = command
        ))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(command.into()));
        })
}
