//! Tells a screen reader about problems when they come and go. They are only
//! shown at the bottom of the window, far from where the user writes.

use std::time::Duration;

use gpui_kit::{
    Context, Entity, IntoElement, SharedString, Styled as _, Task, component::live_region::LiveRegion,
};
use ream_typeset::Problem;

use super::Workspace;
use crate::preview::Preview;

/// Half a word is often an error, which is gone when the word is there.
const PAUSE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub(super) struct News {
    /// What was said last.
    said: SharedString,
    /// What is said next, unless something newer comes before that.
    next: SharedString,
    task: Option<Task<()>>,
}

impl Workspace {
    pub(super) fn tell_problems(&mut self, preview: &Entity<Preview>, cx: &mut Context<Self>) {
        if self.active_preview(cx).as_ref() != Some(preview) {
            return;
        }
        let mut news: SharedString = describe(&preview.read(cx).problems).into();
        if news.is_empty() && !self.news.said.is_empty() {
            news = tr!("No problems").into();
        }
        if news == self.news.next {
            return;
        }
        self.news.next = news;
        self.news.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                this.news.said = this.news.next.clone();
                cx.notify();
            })
            .ok();
        }));
    }

    /// Cannot be seen: the problems are in the list already.
    pub(super) fn render_news(&self) -> impl IntoElement + use<> {
        LiveRegion::new("problem-news", self.news.said.clone())
            .absolute()
            .size_0()
            .overflow_hidden()
    }
}

/// The first error, or else the first warning, and how many there are.
fn describe(problems: &[Problem]) -> String {
    let error = problems.iter().find(|it| it.is_error);
    let Some(first) = error.or(problems.first()) else {
        return String::new();
    };
    let text = label(first);
    match problems.len() {
        1 => text,
        count => trn!(count, "{n} problem. {first}", "{n} problems. {first}", first = text),
    }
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
        assert_eq!(describe(&[]), "");
        assert_eq!(describe(&[problem(false, "a")]), "Warning: a");
        let both = [problem(false, "a"), problem(true, "b")];
        assert_eq!(describe(&both), "2 problems. Error: b");
    }
}
