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
    /// The problems that were told or will be, without their places: a line
    /// more above them is no news.
    known: String,
    task: Option<Task<()>>,
}

impl News {
    pub(super) fn say(&mut self, text: impl Into<SharedString>) {
        self.text = text.into();
        self.count += 1;
        self.task = None;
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
        let problems = &preview.read(cx).problems;
        let known = problems.iter().map(|it| it.message.as_str());
        let known = known.collect::<Vec<_>>().join("\n");
        if known == self.news.known {
            return;
        }
        self.news.known = known;
        let preview = preview.downgrade();
        self.news.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                let Some(preview) = preview.upgrade() else {
                    return;
                };
                let news = describe(&preview.read(cx).problems);
                // Gone before it was told.
                if news.is_some() || !this.news.text.is_empty() {
                    this.news
                        .say(news.unwrap_or_else(|| tr!("No problems").into()));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Cannot be seen: the problems are in the list already.
    pub(super) fn render_news(&self) -> impl IntoElement + use<> {
        LiveRegion::new(("problem-news", self.news.count), self.news.text.clone())
            .absolute()
            .size_0()
            .overflow_hidden()
    }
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
