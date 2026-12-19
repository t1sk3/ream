use std::{io, path::Path};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Window,
};
use rustex_collab::SharedText;
use rustex_project::TextFile;

use crate::{
    languages::language_of,
    shared_editor::{Changed, SharedEditor},
};

/// An open text and the file it belongs to.
pub struct Document {
    file: Option<TextFile>,
    /// What the file held when we last read or wrote it.
    saved: String,
    dirty: bool,
    pub editor: Entity<SharedEditor>,
    _subscription: Subscription,
}

impl EventEmitter<Changed> for Document {}

impl Document {
    pub fn open(file: TextFile, text: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = language_of(file.path());
        Self::new(Some(file), text, language, window, cx)
    }

    /// A Typst text without a file.
    pub fn untitled(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(None, text.to_string(), "typst", window, cx)
    }

    fn new(
        file: Option<TextFile>,
        text: String,
        language: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shared = SharedText::new(&text).expect("a new document accepts any text");
        let editor = cx.new(|cx| SharedEditor::new(shared, language, window, cx));
        let subscription = cx.subscribe(&editor, |this, editor, _: &Changed, cx| {
            this.dirty = editor.read(cx).text() != this.saved;
            cx.emit(Changed);
            cx.notify();
        });
        Self {
            file,
            saved: text,
            dirty: false,
            editor,
            _subscription: subscription,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(TextFile::path)
    }

    pub fn title(&self) -> SharedString {
        self.path()
            .and_then(Path::file_name)
            .map_or("Untitled".into(), |name| {
                name.to_string_lossy().into_owned().into()
            })
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text()
    }

    pub fn set_file(&mut self, file: TextFile, cx: &mut Context<Self>) {
        let language = language_of(file.path());
        self.file = Some(file);
        self.saved = String::new();
        self.dirty = true;
        self.editor
            .update(cx, |editor, cx| editor.set_language(language, cx));
        cx.notify();
    }

    /// Whether saving would overwrite a change made by another program.
    pub fn conflicts_with_disk(&mut self, cx: &App) -> bool {
        let Some(Ok(disk)) = self.file.as_mut().map(TextFile::read) else {
            return false;
        };
        disk != self.saved && disk != self.text(cx)
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        let text = self.text(cx);
        let Some(file) = &self.file else {
            return Err(io::Error::other("the document has no file yet"));
        };
        file.save(&text)?;
        self.saved = text;
        self.dirty = false;
        cx.notify();
        Ok(())
    }

    /// Takes over a change made by another program, unless that would lose
    /// edits made here. The change can be undone.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dirty {
            return;
        }
        let Some(Ok(disk)) = self.file.as_mut().map(TextFile::read) else {
            return;
        };
        if disk != self.saved {
            self.editor
                .update(cx, |editor, cx| editor.replace_text(&disk, window, cx));
            self.saved = disk;
        }
    }
}
