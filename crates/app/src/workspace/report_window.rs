//! The window that shows what goes into an issue on GitHub, before the
//! browser opens: after a crash, and from *Report a Problem…*.

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        dialog::{DialogClose, DialogFooter},
        input::{InputEvent, Textarea, TextareaState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::Workspace;
use crate::crash;

/// Where people report problems.
const ISSUES: &str = "https://github.com/t1sk3/ream/issues/new";
/// Browsers and GitHub refuse longer addresses.
const MAX_BODY: usize = 5000;
const END: &str = "\n```\n";

/// Before the message of a crash, in the issue.
const MESSAGE: &str = "Message of the last crash: ";

struct ReportWindow {
    /// Offered after a crash, and not asked for from the menu.
    after_crash: bool,
    with_details: bool,
    /// None while the programs are asked for their versions.
    details: Option<Entity<TextareaState>>,
    /// What the last crash said, which can quote a document.
    message: Option<Entity<TextareaState>>,
    with_message: bool,
    /// Where the offered crash happened. The details say this too.
    outline: Option<Entity<TextareaState>>,
    /// The first place in the outline, to name the issue after.
    place: Option<String>,
    /// What was last put on the clipboard.
    copied: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl ReportWindow {
    fn new(crash: Option<&crash::Report>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let outline = crash.and_then(crash::Report::outline);
        let place = outline.as_ref().and_then(|it| {
            let (_, place) = it.lines().next()?.split_once(", at ")?;
            Some(place.to_string())
        });
        let message = match crash {
            Some(crash) => crash.message(),
            None => crate::report::crash_message(),
        };
        let mut this = Self {
            after_crash: crash.is_some(),
            with_details: true,
            details: None,
            message: None,
            with_message: false,
            outline: None,
            place,
            copied: None,
            _subscriptions: Vec::new(),
        };
        this.message = message.map(|it| this.field(format!("{MESSAGE}{it}"), window, cx));
        this.outline = outline.map(|it| this.field(it, window, cx));
        // Asking programs for their versions can take seconds.
        let asked = cx.background_spawn(async { crate::report::look_up_versions() });
        cx.spawn_in(window, async move |this, cx| {
            asked.await;
            this.update_in(cx, |this, window, cx| {
                let text = crate::report::details(cx);
                this.details = Some(this.field(text, window, cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
        this
    }

    fn field(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .default_value(text)
        });
        // What is said about the length follows the text.
        let changed = cx.subscribe(&state, |_, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        self._subscriptions.push(changed);
        state
    }

    /// Whether all that was chosen is there to see.
    fn is_ready(&self) -> bool {
        !self.with_details || self.details.is_some()
    }

    /// Whether there is a message to add: from the menu, only as one of the
    /// details.
    fn offers_message(&self) -> bool {
        self.message.is_some() && (self.after_crash || self.with_details)
    }

    /// The fields whose text goes along, in the order of the issue: the
    /// backtrace is last, as it is long and its end matters least.
    fn fields(&self) -> impl Iterator<Item = &Entity<TextareaState>> {
        let message = self
            .message
            .as_ref()
            .filter(|_| self.with_message && self.offers_message());
        let (details, outline) = if self.with_details {
            (self.details.as_ref(), None)
        } else {
            (None, self.outline.as_ref())
        };
        [message, details, outline].into_iter().flatten()
    }

    /// What goes along, as the user left it.
    fn text(&self, cx: &App) -> String {
        let parts: Vec<String> = self
            .fields()
            .map(|it| it.read(cx).value().trim().to_string())
            .filter(|it| !it.is_empty())
            .collect();
        parts.join("\n\n")
    }

    fn question(&self) -> &'static str {
        if self.after_crash {
            tr!("What were you doing when it happened?\n\n\n\nThe report of Ream:\n\n```\n")
        } else {
            tr!("What went wrong, and what were you doing?\n\n\n\nAbout this Ream:\n\n```\n")
        }
    }

    /// All of the issue, however long. None when nothing goes along.
    fn body(&self, cx: &App) -> Option<String> {
        let text = self.text(cx);
        (!text.is_empty()).then(|| format!("{}{text}{END}", self.question()))
    }

    fn is_too_long(&self, cx: &App) -> bool {
        self.body(cx).is_some_and(|it| it.len() > MAX_BODY)
    }

    /// A new issue on GitHub, with as much filled in as an address holds.
    fn url(&self, cx: &App) -> String {
        let mut url = url::Url::parse(ISSUES).expect("a valid address");
        if self.after_crash {
            // Named after the message only if that goes along.
            let message = self.message.as_ref().filter(|_| self.with_message);
            let message = message.and_then(|it| {
                let value = it.read(cx).value();
                let value = value.strip_prefix(MESSAGE).unwrap_or(&value);
                value.lines().next().map(|it| it.trim().to_string())
            });
            let name = message
                .or_else(|| self.place.as_ref().map(|it| format!("at {it}")))
                .unwrap_or_else(|| tr!("Ream closed").into());
            let name: String = name.chars().take(80).collect();
            url.query_pairs_mut()
                .append_pair("title", &format!("Crash: {name}"));
        }
        if let Some(body) = self.body(cx) {
            url.query_pairs_mut()
                .append_pair("body", &cut(&body, MAX_BODY));
        }
        url.into()
    }
}

/// The body in at most `max` bytes, with its block of code still closed.
fn cut(body: &str, max: usize) -> String {
    if body.len() <= max {
        return body.to_string();
    }
    let mut end = max.saturating_sub(END.len());
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{END}", body[..end].trim_end())
}

impl Render for ReportWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let note = |text: &'static str| div().text_sm().text_color(muted).child(text);
        let body = self.body(cx).filter(|_| self.is_ready());
        let copy = body.map(|body| {
            let label: SharedString = if self.copied.as_ref() == Some(&body) {
                tr!("Copied").into()
            } else {
                tr!("Copy").into()
            };
            Button::new("copy-report")
                .small()
                .outline()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(body.clone()));
                    this.copied = Some(body.clone());
                    cx.notify();
                }))
        });
        let fields: Vec<_> = self.fields().map(Textarea::new).collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().child(tr!(
                "The issue will be public: anyone can read it. Ream sends nothing itself. Your browser opens with the issue filled in, and you send it from there."
            )))
            .child(
                Checkbox::new("report-details")
                    .label(tr!("Add details that help to solve this"))
                    .checked(self.with_details)
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.with_details = *on;
                        cx.notify();
                    })),
            )
            .child(note(tr!(
                "Nobody can see your computer from GitHub, so these often save questions back and forth. Nothing personal is gathered."
            )))
            .when(self.offers_message(), |it| {
                it.child(
                    Checkbox::new("report-message")
                        .label(tr!(
                            "Add the message of the last crash, which can quote your document"
                        ))
                        .checked(self.with_message)
                        .on_change(cx.listener(|this, on: &bool, _, cx| {
                            this.with_message = *on;
                            cx.notify();
                        })),
                )
            })
            .when(!self.is_ready(), |it| {
                it.child(note(tr!("Looking up the versions of programs…")))
            })
            .when(!fields.is_empty(), |it| {
                it.child(note(tr!("This goes along. You can change or shorten it.")))
            })
            .children(fields)
            .when(self.is_too_long(cx), |it| {
                it.child(note(tr!(
                    "This is too long for the address of a new issue, so only the beginning is filled in. Copy takes all of it, to paste over the text of the issue."
                )))
            })
            .children(copy.map(|it| div().flex().child(it)))
    }
}

impl Workspace {
    /// Shows the report, with that of a crash if there is one to report.
    pub(super) fn open_report(
        &mut self,
        crash: Option<crash::Report>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let report = cx.new(|cx| ReportWindow::new(crash.as_ref(), window, cx));
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let is_ready = report.read(cx).is_ready();
            let (content, report) = (report.clone(), report.clone());
            let (workspace, crash) = (workspace.clone(), crash.clone());
            dialog
                .title(tr!("Report a Problem"))
                .w(px(620.))
                .child(content)
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("send-report")
                                .flex_1()
                                .primary()
                                .label(tr!("Open on GitHub"))
                                .disabled(!is_ready)
                                .on_click(move |_, window, cx| {
                                    cx.open_url(&report.read(cx).url(cx));
                                    // It is offered until it is sent.
                                    if let Some(crash) = &crash {
                                        crash.looked_at();
                                        workspace
                                            .update(cx, |it, cx| {
                                                it.crash = None;
                                                cx.notify();
                                            })
                                            .ok();
                                    }
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_reports_are_cut_and_stay_closed() {
        let body = format!("```\n{}{END}", "é".repeat(MAX_BODY));
        let short = cut(&body, MAX_BODY);
        assert!(short.len() <= MAX_BODY && short.ends_with("é\n```\n"));
        assert_eq!(cut("```\na\n```\n", MAX_BODY), "```\na\n```\n");
    }
}
