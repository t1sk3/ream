//! Offers to download a font that a document asks for and nobody has.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
};
use ream_toolchain::fonts::{install, similar};
use ream_typeset::{Place, fonts::FOLDER};

use super::Workspace;
use crate::languages::language_of;

/// `None` while it is under way, or else why it failed.
pub(super) type FontDownloads = HashMap<String, Option<String>>;

impl Workspace {
    pub(super) fn render_font_offer(
        &self,
        index: usize,
        font: &str,
        target: Option<&(PathBuf, Place)>,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.is_viewer(cx) {
            return None;
        }
        let file = target.map(|it| it.0.clone());
        // Those that cost money have free ones that look alike.
        let instead = similar(font);
        let wanted = instead.unwrap_or(font).to_string();
        let state = self.fonts.get(&wanted);
        let is_busy = matches!(state, Some(None));
        let label = match (is_busy, instead) {
            (true, _) => tr!("Downloading…").to_string(),
            (false, Some(other)) => tr!("Use {other}, which is free and as wide", other = other),
            (false, None) => tr!("Get the font").to_string(),
        };
        let button = Button::new(("get-font", index))
            .primary()
            .xsmall()
            .label(label)
            .tooltip(tr!(
                "From Google Fonts, into the project's folder \"fonts\""
            ))
            .disabled(is_busy)
            .on_click(cx.listener({
                let (font, wanted) = (font.to_string(), wanted.clone());
                move |this, _, window, cx| {
                    // The row would jump to the line.
                    cx.stop_propagation();
                    let replaces = instead.is_some().then(|| font.clone());
                    this.get_font(wanted.clone(), replaces, file.clone(), window, cx);
                }
            }));
        let problem = state.cloned().flatten();
        let muted = cx.theme().muted_foreground;
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(button)
                .children(problem.map(|it| div().text_color(muted).child(it))),
        )
    }

    /// Downloads a font into the project, and writes its name in `file` where
    /// the one that it `replaces` was.
    fn get_font(
        &mut self,
        font: String,
        replaces: Option<String>,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let beside = || Some(file.as_ref()?.parent()?.to_path_buf());
        let Some(folder) = self.folder.clone().or_else(beside) else {
            self.status = tr!("Save the document first, so that the font has a place").into();
            return cx.notify();
        };
        self.fonts.insert(font.clone(), None);
        cx.notify();
        let folder = folder.join(FOLDER);
        let name = font.clone();
        let download = cx.background_spawn(async move { install(&name, &folder) });
        cx.spawn_in(window, async move |this, cx| {
            let result = download.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok((name, files)) => {
                        this.fonts.remove(&font);
                        this.status = found_message(&name, &files, file.as_deref()).into();
                        if let (Some(old), Some(file)) = (replaces, file) {
                            this.replace_font(&old, &name, &file, window, cx);
                        }
                        this.scan_folder(cx);
                        this.refresh_previews(true, |_| true, cx);
                    }
                    Err(error) => {
                        this.fonts.insert(font, Some(format!("{error:#}")));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn replace_font(
        &mut self,
        old: &str,
        new: &str,
        file: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = self.tabs.documents.iter().map(|it| it.document.clone());
        let mut document = document.filter(|it| it.read(cx).place() == file);
        let text = document.next().map(|it| (it.read(cx).text(cx), it));
        let changed = text
            .and_then(|(text, document)| Some((with_font_replaced(&text, old, new)?, document)));
        let Some((text, document)) = changed else {
            self.status = tr!(
                "Write {new} instead of {old} where you set the font",
                new = new,
                old = old
            )
            .into();
            return;
        };
        let editor = document.read(cx).editor.clone();
        editor.update(cx, |it, cx| it.replace_text(&text, window, cx));
        // LaTeX only sees saved files.
        self.save(document, window, cx).detach();
    }
}

fn found_message(name: &str, files: &[PathBuf], document: Option<&Path>) -> String {
    let is_latex = document.is_some_and(|it| language_of(it) == "latex");
    let first = files.first().and_then(|it| it.file_name());
    match first {
        // XeLaTeX asks the system there, which does not know the folder.
        Some(first) if is_latex && !cfg!(target_os = "linux") => format!(
            "{name} is in the folder \"fonts\". If LaTeX does not find it, build with \
             LuaLaTeX or write \\setmainfont{{{}}}",
            first.display()
        ),
        _ => format!("{name} is now in the project's folder \"fonts\""),
    }
}

/// Replaces a font's name in quotes or braces, whatever its case.
fn with_font_replaced(text: &str, old: &str, new: &str) -> Option<String> {
    let (lower, old) = (text.to_ascii_lowercase(), old.to_ascii_lowercase());
    let mut result = String::new();
    let mut from = 0;
    for (at, _) in lower.match_indices(&old) {
        let end = at + old.len();
        if text[..at].ends_with(['"', '{']) && text[end..].starts_with(['"', '}']) {
            result += &text[from..at];
            result += new;
            from = end;
        }
    }
    (from > 0).then(|| result + &text[from..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_of_fonts_are_replaced() {
        let replaced = |text| with_font_replaced(text, "times new roman", "Tinos");
        assert_eq!(
            replaced("é Times New Roman #set text(font: (\"Times New Roman\", \"X\"))").unwrap(),
            "é Times New Roman #set text(font: (\"Tinos\", \"X\"))"
        );
        assert_eq!(
            replaced("\\setmainfont{Times New Roman}").unwrap(),
            "\\setmainfont{Tinos}"
        );
        assert_eq!(replaced("Times New Roman"), None);
    }
}
