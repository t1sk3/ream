//! Shows how a text changes.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, component::ActiveTheme as _, div,
};
use similar::{ChangeTag, TextDiff};

/// More lines than this would make the panel slow.
const MAX_SHOWN: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Same(String),
    Removed(String),
    Added(String),
    /// Unchanged lines that are left out.
    Gap,
}

pub fn compare(old: &str, new: &str) -> Rc<[Line]> {
    let difference = TextDiff::configure()
        // A rough result is better than a window that hangs.
        .timeout(Duration::from_millis(200))
        .diff_lines(old, new);
    let mut lines = Vec::new();
    for group in difference.grouped_ops(3) {
        if !lines.is_empty() {
            lines.push(Line::Gap);
        }
        for change in group.iter().flat_map(|it| difference.iter_changes(it)) {
            let text = change.value().trim_end_matches('\n').to_string();
            lines.push(match change.tag() {
                ChangeTag::Equal => Line::Same(text),
                ChangeTag::Delete => Line::Removed(text),
                ChangeTag::Insert => Line::Added(text),
            });
        }
    }
    lines.into()
}

pub fn render_changes(
    id: (&'static str, usize),
    lines: &[Line],
    height: Pixels,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let rows: Vec<_> = lines
        .iter()
        .take(MAX_SHOWN)
        .map(|line| {
            let row = div().px_2();
            match line {
                Line::Same(text) => row
                    .text_color(theme.muted_foreground)
                    .child(format!("  {text}")),
                Line::Removed(text) => row
                    .bg(theme.danger.opacity(0.15))
                    .child(format!("- {text}")),
                Line::Added(text) => row
                    .bg(theme.success.opacity(0.15))
                    .child(format!("+ {text}")),
                Line::Gap => row.text_color(theme.muted_foreground).child("…"),
            }
        })
        .collect();
    let hidden = lines.len().saturating_sub(MAX_SHOWN);
    let hidden = (hidden > 0).then(|| {
        div().px_2().text_color(theme.danger).child(trn!(
            hidden,
            "{n} more line is not shown",
            "{n} more lines are not shown"
        ))
    });
    div()
        .id(id)
        .max_h(height)
        .overflow_y_scroll()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .font_family(theme.mono_font_family.clone())
        .text_xs()
        .children(rows)
        .children(hidden)
}
