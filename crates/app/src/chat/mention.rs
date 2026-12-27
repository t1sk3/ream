//! Typing `@` in the chat input lists project files to send with the
//! message, as dropping them on the chat does.

use std::path::{Path, PathBuf};

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Window, component::ActiveTheme as _, div,
    prelude::FluentBuilder as _,
};

use super::Chat;
use crate::access::Reachable as _;

/// More would not fit above the input.
const SHOWN: usize = 8;

pub(super) struct Picking {
    /// Where the `@` is in the input, in bytes.
    at: usize,
    /// Paths inside the project.
    matches: Vec<PathBuf>,
    selected: usize,
}

impl Picking {
    #[cfg(test)]
    pub(super) fn matches(&self) -> &[PathBuf] {
        &self.matches
    }
}

impl Chat {
    /// Follows the input: an `@` with what is typed after it opens the list.
    pub(super) fn look_for_mention(&mut self, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let text = input.value();
        let found = mention_at(&text, input.cursor());
        let Some((at, query)) = found.filter(|(at, _)| self.dismissed != Some(*at)) else {
            if found.is_none() {
                self.dismissed = None;
                self.project_files = None;
            }
            self.picking = None;
            return;
        };
        let root = self.root.clone();
        let files = self
            .project_files
            .get_or_insert_with(|| project_files(&root));
        let matches = matching(files, query, SHOWN);
        let selected = match &self.picking {
            Some(it) if it.at == at => it.selected.min(matches.len().saturating_sub(1)),
            _ => 0,
        };
        self.picking = (!matches.is_empty()).then_some(Picking {
            at,
            matches,
            selected,
        });
        cx.notify();
    }

    /// Moves the choice up or down; false if no list is open.
    pub(super) fn move_pick(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let Some(picking) = &mut self.picking else {
            return false;
        };
        let count = picking.matches.len() as isize;
        picking.selected = (picking.selected as isize + by).rem_euclid(count) as usize;
        cx.notify();
        true
    }

    /// Closes the list until another `@` is typed.
    pub(super) fn dismiss_pick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(picking) = self.picking.take() else {
            return false;
        };
        self.dismissed = Some(picking.at);
        cx.notify();
        true
    }

    /// Replaces the `@` and what follows it with the chosen file.
    pub(super) fn pick(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(picking) = self.picking.take() else {
            return false;
        };
        let Some(path) = picking.matches.get(index.unwrap_or(picking.selected)) else {
            return false;
        };
        let path = self.root.join(path);
        self.input.update(cx, |input, cx| {
            let end = input.cursor();
            input.set_selected_range(picking.at..end, cx);
            input.replace("", window, cx);
        });
        self.attach(&[path], cx);
        true
    }

    pub(super) fn render_picker(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let picking = self.picking.as_ref()?;
        let rows = picking.matches.iter().enumerate().map(|(index, path)| {
            let name = path.file_name().map(|it| it.to_string_lossy().into_owned());
            let folder = path.parent().map(|it| it.to_string_lossy().into_owned());
            let selected = index == picking.selected;
            div()
                .id(("mention", index))
                .role(Role::ListBoxOption)
                .aria_selected(selected)
                .flex()
                .gap_2()
                .px_2()
                .py_0p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .cursor_pointer()
                .when(selected, |row| row.bg(cx.theme().accent))
                .hover(|row| row.bg(cx.theme().muted))
                .child(name.unwrap_or_default())
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(folder.unwrap_or_default()),
                )
                .on_press(cx.listener(move |this, _, window, cx| {
                    this.pick(Some(index), window, cx);
                }))
        });
        Some(
            div()
                .id("mentions")
                .role(Role::ListBox)
                .flex()
                .flex_col()
                .p_1()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .children(rows),
        )
    }
}

/// An `@` at the start or after a space, with no space between it and the
/// caret: where it is, and what follows it.
fn mention_at(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    let starts_word = before[..at]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    (starts_word && !query.contains(char::is_whitespace)).then_some((at, query))
}

/// Files whose name starts with `query` first, then whose name has it, then
/// whose path has it; all in small letters.
fn matching(files: &[PathBuf], query: &str, limit: usize) -> Vec<PathBuf> {
    let query = query.to_lowercase();
    let mut ranked: Vec<(u8, &PathBuf)> = files
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().to_lowercase();
            let rank = if name.starts_with(&query) {
                0
            } else if name.contains(&query) {
                1
            } else if path.to_string_lossy().to_lowercase().contains(&query) {
                2
            } else {
                return None;
            };
            Some((rank, path))
        })
        .collect();
    ranked.sort_by_key(|(rank, path)| (*rank, path.components().count(), *path));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, path)| path.clone())
        .collect()
}

/// The files of the project, as paths inside it.
fn project_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut entries = ream_project::scan(root);
    while let Some(entry) = entries.pop() {
        match entry.children {
            Some(children) => entries.extend(children),
            None => {
                if let Ok(inside) = entry.path.strip_prefix(root) {
                    files.push(inside.to_path_buf());
                }
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_at_starts_a_mention_only_at_a_word_start() {
        assert_eq!(mention_at("@", 1), Some((0, "")));
        assert_eq!(mention_at("see @chap", 9), Some((4, "chap")));
        assert_eq!(mention_at("see @chap", 6), Some((4, "c")));
        assert_eq!(mention_at("mail me@home", 12), None);
        assert_eq!(mention_at("@one two", 8), None);
        assert_eq!(mention_at("no at", 5), None);
        assert_eq!(mention_at("é @x", 5), Some((3, "x")));
    }

    #[test]
    fn names_that_start_with_it_come_first() {
        let files: Vec<PathBuf> = [
            "chapters/intro.tex",
            "figures/chart.png",
            "main.tex",
            "chapters/one.tex",
            "notes/chapters.txt",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let found = |query: &str| -> Vec<String> {
            matching(&files, query, 8)
                .iter()
                .map(|it| it.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            found("CHA"),
            [
                "figures/chart.png",
                "notes/chapters.txt",
                "chapters/intro.tex",
                "chapters/one.tex"
            ]
        );
        assert_eq!(found("one"), ["chapters/one.tex"]);
        assert_eq!(found("").len(), 5);
        assert_eq!(found("").first().unwrap(), "main.tex");
        assert!(found("zzz").is_empty());
    }
}
