//! Tells a screen reader about problems when they come and go. They are only
//! shown at the bottom of the window, far from where the user writes.

use std::time::Duration;

use gpui_kit::{
    Context, Entity, IntoElement, SharedString, Styled as _, Task,
    component::live_region::LiveRegion,
};
use ream_typeset::Problem;

use super::Workspace;
use crate::preview::Preview;

/// Half a word is often an error, which is gone when the word is there.
const PAUSE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub(super) struct News {
    text: SharedString,
    /// Counts what was said, so that the same text can be said again.
    count: usize,
    /// The messages that were told last. A line more above them is no news.
    told: String,
    /// The messages that are told after a pause, unless they change before.
    waiting: Option<(String, Task<()>)>,
}

impl News {
    fn say(&mut self, text: impl Into<SharedString>) {
        self.text = text.into();
        self.count += 1;
    }

    /// Says the problem that someone went to. Others that wait to be told are
    /// still told.
    pub(super) fn say_one(&mut self, problem: String, all: &[Problem]) {
        self.say(problem);
        if all.len() == 1 {
            self.told = messages(all);
            self.waiting = None;
        }
    }

    #[cfg(test)]
    pub(super) fn last(&self) -> (String, usize) {
        (self.text.to_string(), self.count)
    }
}

impl Workspace {
    pub(super) fn tell_problems(&mut self, preview: &Entity<Preview>, cx: &mut Context<Self>) {
        if self.active_preview(cx).as_ref() != Some(preview) {
            return;
        }
        let new = messages(&preview.read(cx).problems);
        if new == self.news.told {
            // What came in between is gone again.
            self.news.waiting = None;
            return;
        }
        if self.news.waiting.as_ref().is_some_and(|it| it.0 == new) {
            return;
        }
        let preview = preview.downgrade();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                this.news.waiting = None;
                let Some(preview) = preview.upgrade() else {
                    return;
                };
                let problems = &preview.read(cx).problems;
                let new = messages(problems);
                if new == this.news.told {
                    return;
                }
                let text = describe(problems).unwrap_or_else(|| tr!("No problems").into());
                this.news.told = new;
                this.news.say(text);
                cx.notify();
            })
            .ok();
        });
        self.news.waiting = Some((new, task));
    }

    /// Cannot be seen: the problems are in the list already.
    pub(super) fn render_news(&self) -> impl IntoElement + use<> {
        LiveRegion::new(("problem-news", self.news.count), self.news.text.clone())
            .absolute()
            .size_0()
            .overflow_hidden()
    }
}

/// What problems say, without where they are.
fn messages(problems: &[Problem]) -> String {
    let messages: Vec<_> = problems.iter().map(|it| it.message.as_str()).collect();
    messages.join("\n")
}

/// The first error, or else the first warning, and how many there are.
fn describe(problems: &[Problem]) -> Option<String> {
    let error = problems.iter().find(|it| it.is_error);
    let text = label(error.or(problems.first())?);
    Some(match problems.len() {
        1 => text,
        count => trn!(
            count,
            "{n} problem. {first}",
            "{n} problems. {first}",
            first = text
        ),
    })
}

/// A problem in words, with where it is.
pub(super) fn label(problem: &Problem) -> String {
    let kind = if problem.is_error {
        tr!("Error")
    } else {
        tr!("Warning")
    };
    let hints: String = problem.hints.iter().map(|it| format!(" ({it})")).collect();
    let label = format!("{kind}: {}{hints}", problem.message);
    match &problem.place {
        Some(place) => format!("{label}, {}:{}", place.file.display(), place.line),
        None => label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(is_error: bool, message: &str) -> Problem {
        Problem {
            is_error,
            message: message.into(),
            hints: Vec::new(),
            place: None,
        }
    }

    #[test]
    fn errors_come_before_warnings() {
        assert_eq!(describe(&[]), None);
        assert_eq!(describe(&[problem(false, "a")]).unwrap(), "Warning: a");
        let both = [problem(false, "a"), problem(true, "b")];
        assert_eq!(describe(&both).unwrap(), "2 problems. Error: b");
    }
}
