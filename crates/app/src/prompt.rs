//! Questions in the style of the rest of the window, for Linux, where the
//! system offers no dialogs of its own.

use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, PromptButton, PromptResponse, Render,
    SharedString, Styled as _, Window, black,
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        window_paddings,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

struct Question {
    message: SharedString,
    detail: Option<SharedString>,
    answers: Vec<PromptButton>,
    focus: FocusHandle,
}

pub fn use_own_prompts(cx: &mut App) {
    cx.set_prompt_builder(|_, message, detail, answers, handle, window, cx| {
        let question = cx.new(|cx| Question {
            message: message.to_string().into(),
            detail: detail.map(|it| it.to_string().into()),
            answers: answers.to_vec(),
            focus: cx.focus_handle(),
        });
        handle.with_view(question, window, cx)
    });
}

impl EventEmitter<PromptResponse> for Question {}

impl Focusable for Question {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let answers = self.answers.iter().enumerate().map(|(index, answer)| {
            Button::new(("answer", index))
                .when(index == 0, Button::primary)
                .label(answer.label().clone())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(index))))
        });
        let answers: Vec<_> = answers.collect();
        // Not over the shadow around the window.
        let around = window_paddings(window);
        let theme = cx.theme();
        div()
            .absolute()
            .top(around.top)
            .right(around.right)
            .bottom(around.bottom)
            .left(around.left)
            .occlude()
            .bg(black().opacity(0.4))
            .font_family(theme.font_family.clone())
            .text_color(theme.foreground)
            .flex()
            .items_center()
            .justify_center()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let cancel = this.answers.iter().position(|it| it.label() == "Cancel");
                if let ("escape", Some(cancel)) = (event.keystroke.key.as_str(), cancel) {
                    cx.emit(PromptResponse(cancel));
                }
            }))
            .child(
                div()
                    .w(px(400.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .shadow_lg()
                    .child(self.message.clone())
                    .children(self.detail.clone().map(|detail| {
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(detail)
                    }))
                    .child(div().flex().flex_wrap().gap_2().pt_2().children(answers)),
            )
    }
}
