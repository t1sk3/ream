//! Logging in to an agent: through the agent itself, or with its own program
//! in a terminal.

use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_agents::protocol::{AuthMethod, AuthMethodTerminal};

use super::Chat;
use crate::terminal::{Login, Terminal};

/// A login that needs a terminal, once the user asked for it.
pub(super) struct InTerminal {
    login: Login,
    /// It was opened or copied, so the agent may know the user by now.
    is_used: bool,
}

impl Chat {
    /// Shows the command. Nothing runs yet.
    pub(super) fn show_login(&mut self, method: &AuthMethodTerminal, cx: &mut Context<Self>) {
        self.problem = "".into();
        let Some(command) = &self.command else { return };
        match Login::new(command, method) {
            Ok(login) => {
                self.in_terminal = Some(InTerminal {
                    login,
                    is_used: false,
                });
            }
            Err(error) => {
                self.problem = tr!(
                    "Ream does not run this login: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
            }
        }
        cx.notify();
    }

    pub(super) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        let (Some(terminal), Some(shown)) = (&self.terminal, &mut self.in_terminal) else {
            return;
        };
        self.problem = "".into();
        match terminal.open(&shown.login) {
            Ok(()) => shown.is_used = true,
            Err(error) => {
                // The command can still be copied.
                self.terminal = None;
                self.problem = tr!(
                    "Ream could not open a terminal: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
            }
        }
        cx.notify();
    }

    pub(super) fn copy_login(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.in_terminal else {
            return;
        };
        shown.is_used = true;
        cx.write_to_clipboard(ClipboardItem::new_string(shown.login.line()));
        cx.notify();
    }

    /// Goes on after a login elsewhere. A running agent may not look again
    /// who the user is, so it starts anew.
    pub(super) fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_used = self.in_terminal.take().is_some_and(|it| it.is_used);
        match self.choice.clone().filter(|_| was_used) {
            Some(choice) => self.start(&choice, super::Opening::Empty, window, cx),
            None => self.open_session(window, cx),
        }
    }

    pub(super) fn render_login(
        &self,
        methods: &[AuthMethod],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = match &self.in_terminal {
            Some(shown) => self.render_in_terminal(shown, cx),
            None => self.render_ways(methods, cx),
        };
        let again = Button::new("try-again")
            .label(tr!("Try again"))
            .on_click(cx.listener(|this, _, window, cx| this.try_again(window, cx)));
        div()
            .id("login")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .text_sm()
            .children(content)
            .child(again)
            .into_any_element()
    }

    fn render_ways(&self, methods: &[AuthMethod], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hint = tr!(
            "{agent} needs you to log in. If no button here works, log in with its own program in a terminal, then try again.",
            agent = self.name
        );
        let buttons = methods.iter().enumerate().map(|(index, method)| {
            let button = Button::new(("login", index)).label(method.name().to_owned());
            match method.clone() {
                AuthMethod::Terminal(method) => button
                    .tooltip(tr!("Shows the command first, and then opens a terminal."))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_login(&method, cx))),
                method => {
                    let id = method.id().clone();
                    button.on_click(cx.listener(move |this, _, window, cx| {
                        this.log_in(id.clone(), window, cx);
                    }))
                }
            }
            .into_any_element()
        });
        let hint = div().child(hint).into_any_element();
        std::iter::once(hint).chain(buttons).collect()
    }

    fn render_in_terminal(&self, shown: &InTerminal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let line = shown.login.line();
        let hint = if shown.is_used {
            tr!("Log in there. When that is done, choose \"Try again\".")
        } else if self.terminal.is_some() {
            tr!(
                "This login needs a terminal. Ream opens one with the command below, which comes in part from the agent. Run it only if you trust the agent."
            )
        } else {
            tr!(
                "This login needs a terminal, and Ream knows none here. Open one yourself and paste the command below, which comes in part from the agent. Run it only if you trust the agent."
            )
        };
        let command = div()
            .id("login-command")
            .p_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .font_family(theme.mono_font_family.clone())
            .text_size(px(12.))
            .child(line);
        let open = Button::new("open-terminal")
            .primary()
            .label(tr!("Run in a terminal"))
            .on_click(cx.listener(|this, _, _, cx| this.open_terminal(cx)));
        let copy = Button::new("copy-command")
            .label(tr!("Copy command"))
            .on_click(cx.listener(|this, _, _, cx| this.copy_login(cx)));
        let back = Button::new("other-login")
            .ghost()
            .label(tr!("Back"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.in_terminal = None;
                this.problem = "".into();
                cx.notify();
            }));
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .when(self.terminal.is_some(), |row| row.child(open))
            .child(copy)
            .child(back);
        vec![
            div().child(hint).into_any_element(),
            command.into_any_element(),
            buttons.into_any_element(),
        ]
    }

    /// Ends what the login showed, when another agent starts.
    pub(super) fn forget_login(&mut self) {
        self.in_terminal = None;
    }
}

impl InTerminal {
    #[cfg(test)]
    pub(super) fn line(&self) -> String {
        self.login.line()
    }
}

/// Never a real one in tests, which would open windows.
pub(super) fn terminal() -> Option<Terminal> {
    if cfg!(test) { None } else { Terminal::find() }
}
