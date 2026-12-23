//! What a creator can open again where the caret is: a file that a creator
//! made, included on that line, or an equation. Created files say so in
//! their first lines, wherever they are, so moving or renaming them keeps
//! them editable.

use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    App, Context, Entity, EntityId, IntoElement, SharedString, WeakEntity, Window,
    assets::IconName,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};
use ream_creators::{Creator as _, Language, diagram::Diagram, plot::Plot, table::Table};
use ream_language::formulas::formula_at;

use super::{CreatedKind, Workspace, table_creator::creator_language};
use crate::{document::Document, languages::language_of};

/// What the caret is on.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Here {
    Created(CreatedKind, PathBuf),
    Equation(Range<usize>),
}

impl Here {
    pub(super) fn label(&self) -> SharedString {
        match self {
            Self::Created(kind, _) => kind.edit_label().into(),
            Self::Equation(_) => tr!("Edit equation…").into(),
        }
    }
}

/// For the editor's menu: what to call editing at an offset of a text.
pub type Editable = Rc<dyn Fn(&str, usize, &App) -> Option<SharedString>>;

/// The last answer, for the editor and caret it was for.
pub(super) type HereCache = Option<((EntityId, usize), Option<Here>)>;

/// The kind of a file that a creator made, by what the file says.
pub(super) fn kind_of_created(file: &Path) -> Option<CreatedKind> {
    let text = fs::read_to_string(file).ok()?;
    let opened = ream_creators::open(&text).ok()?;
    [
        (Table::KIND, CreatedKind::Table),
        (Diagram::KIND, CreatedKind::Diagram),
        (Plot::KIND, CreatedKind::Plot),
    ]
    .into_iter()
    .find_map(|(name, kind)| (opened.kind == name).then_some(kind))
}

impl Workspace {
    /// The file that a line of `document` includes, where it is.
    pub(super) fn included_file(
        &self,
        document: &Document,
        line: &str,
        cx: &App,
    ) -> Option<PathBuf> {
        let path = document.path()?.to_path_buf();
        let included = ream_creators::included(line)?;
        Some(match creator_language(&path) {
            Some(Language::Latex) => {
                let main = self
                    .main_file_of(document, cx)
                    .unwrap_or_else(|| path.clone());
                let file = main.parent().unwrap_or(&main).join(included);
                if file.extension().is_some() {
                    file
                } else {
                    file.with_extension("tex")
                }
            }
            _ => match included.strip_prefix('/') {
                Some(inside) => self.folder.clone().unwrap_or_default().join(inside),
                None => path.parent().unwrap_or(&path).join(included),
            },
        })
    }

    /// What can be edited again at `caret` of `document`.
    pub(super) fn editable_at(
        &self,
        document: &Document,
        text: &str,
        caret: usize,
        cx: &App,
    ) -> Option<Here> {
        let caret = caret.min(text.len());
        let start = text[..caret].rfind('\n').map_or(0, |it| it + 1);
        let end = text[caret..].find('\n').map_or(text.len(), |it| caret + it);
        if let Some(file) = self.included_file(document, &text[start..end], cx)
            && let Some(kind) = kind_of_created(&file)
        {
            return Some(Here::Created(kind, file));
        }
        let language = language_of(&document.place());
        if !matches!(language, "latex" | "typst") {
            return None;
        }
        formula_at(text, caret, language).map(Here::Equation)
    }

    /// For the menu of a document's editor, which does not know the project.
    pub(super) fn editable_for(
        workspace: WeakEntity<Self>,
        document: WeakEntity<Document>,
    ) -> Editable {
        Rc::new(move |text, caret, cx| {
            let workspace = workspace.upgrade()?;
            let document = document.upgrade()?;
            let here = workspace
                .read(cx)
                .editable_at(document.read(cx), text, caret, cx)?;
            Some(here.label())
        })
    }

    /// Follows the caret, once for each place it goes to.
    pub(super) fn look_here(&mut self, cx: &App) {
        let Some(document) = self.active_document() else {
            self.here = None;
            return;
        };
        let editor = document.read(cx).editor.clone();
        let key = (editor.entity_id(), editor.read(cx).caret(cx).0);
        if self.here.as_ref().is_some_and(|(it, _)| *it == key) {
            return;
        }
        let document = document.read(cx);
        let found = self.editable_at(document, &document.text(cx), key.1, cx);
        self.here = Some((key, found));
    }

    /// Opens what is at the caret in its creator.
    pub(super) fn edit_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.active_document().cloned() else {
            return;
        };
        let (text, caret) = {
            let document = document.read(cx);
            (document.text(cx), document.editor.read(cx).caret(cx).0)
        };
        match self.editable_at(document.read(cx), &text, caret, cx) {
            Some(Here::Created(_, file)) => self.edit_created(file, window, cx),
            Some(Here::Equation(range)) => {
                let editor = document.read(cx).editor.clone();
                editor.update(cx, |it, cx| it.select_bytes(range, cx));
                self.ask_for_equation(window, cx);
            }
            None => {
                self.status = tr!("Nothing here was made with one of Ream's creators").into();
                cx.notify();
            }
        }
    }

    /// A button in the status bar while the caret is on something to edit.
    pub(super) fn render_edit_here(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (_, here) = self.here.as_ref()?;
        let label = here.as_ref()?.label();
        Some(
            Button::new("edit-here")
                .xsmall()
                .ghost()
                .icon(IconName::Pencil)
                .label(label)
                .on_click(cx.listener(|this, _, window, cx| this.edit_here(window, cx))),
        )
    }
}

/// So that the editor's menu can ask.
pub(super) fn attach(workspace: &Entity<Workspace>, document: &Entity<Document>, cx: &mut App) {
    let editable = Workspace::editable_for(workspace.downgrade(), document.downgrade());
    let editor = document.read(cx).editor.clone();
    editor.update(cx, |it, _| it.editable = Some(editable));
}
