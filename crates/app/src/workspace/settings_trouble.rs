//! Says in the window that something is wrong with the settings file.

use gpui_kit::{
    Context, IntoElement, ParentElement as _, Styled as _,
    component::{
        IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
};

use super::Workspace;
use crate::settings::{Trouble, Troubles};

impl Workspace {
    /// In the status bar, until the user closes it or it is over.
    pub(super) fn render_settings_trouble(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let trouble = cx.try_global::<Troubles>()?.0.clone()?;
        let button = Button::new("settings-trouble").ghost().xsmall();
        let button = match trouble {
            Trouble::Damaged(old) => button
                .label(tr!("The settings file was damaged. Show the old one"))
                .tooltip(tr!(
                    "Ream went on without it. The old one is {file}",
                    file = old.display()
                ))
                .on_click(move |_, _, cx| cx.reveal_path(&old)),
            Trouble::Unreadable(error) => button
                .label(tr!("The settings cannot be read"))
                .tooltip(error),
            Trouble::NotSaved(error) => {
                button.label(tr!("The settings are not saved")).tooltip(tr!(
                    "{error}. Ream tries again when you change a setting",
                    error = error
                ))
            }
        };
        let hide = Button::new("no-settings-trouble")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip(tr!("Close"))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.set_global(Troubles(None));
                cx.notify();
            }));
        Some(div().flex().items_center().child(button).child(hide))
    }
}
