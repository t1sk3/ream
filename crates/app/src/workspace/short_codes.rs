//! The list of short codes, and the blocks for notes that they write in a
//! document.

use std::{collections::HashMap, fs, path::Path, rc::Rc};

use gpui_kit::{App, Context, Entity, Window};
use ream_language::{
    blocks::{Block, Blocks, Origin, place},
    short_codes::{Kind, ShortCode, Where},
};
use ream_project::encoding::read_text;

use super::{
    Workspace,
    picker::{Choice, Pick},
};
use crate::{document::Document, languages::language_of, settings::Settings};

/// Files with definitions are much smaller.
const MAX_FILE: u64 = 1_000_000;

/// So that the editor can ask when Tab needs it.
pub(super) fn attach(workspace: &Entity<Workspace>, document: &Entity<Document>, cx: &mut App) {
    let editor = document.read(cx).editor.clone();
    let (workspace, document) = (workspace.downgrade(), document.downgrade());
    let find = move |text: &str, caret: usize, cx: &App| {
        let found = workspace.upgrade().zip(document.upgrade());
        found.map_or_else(Blocks::default, |(workspace, document)| {
            let workspace = workspace.read(cx);
            workspace.blocks_at(document.read(cx), text, caret, cx)
        })
    };
    editor.update(cx, |it, _| it.blocks = Some(Rc::new(find)));
}

impl Workspace {
    /// The blocks that `document`, whose text is `text`, has at `caret`.
    fn blocks_at(&self, document: &Document, text: &str, caret: usize, cx: &App) -> Blocks {
        let file = document.place();
        // Not from the editor, which may be asking.
        let path = document.path();
        let main = path.and_then(|it| self.main_file_for(it, text, cx));
        // Unsaved text counts.
        let open = self.tabs.documents.iter().map(|it| it.document.read(cx));
        let mut open: HashMap<_, _> = open.map(|it| (it.place(), it)).collect();
        open.remove(&file);
        let read = |path: &Path| {
            if path == file {
                return Some(text.to_string());
            }
            if let Some(open) = open.get(path) {
                return Some(open.text(cx));
            }
            // The user waits, and a document can name any file.
            let is_small = fs::metadata(path).is_ok_and(|it| it.is_file() && it.len() < MAX_FILE);
            is_small.then(|| read_text(path).ok()).flatten()
        };
        Blocks::find(&Origin {
            language: language_of(&file),
            file: &file,
            caret,
            main: main.as_deref().unwrap_or(&file),
            project: self.folder.as_deref(),
            read: &read,
        })
    }

    pub(super) fn pick_short_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let language = language_of(&document.place());
        let caret = document.editor.read(cx).caret(cx).0;
        let blocks = self.blocks_at(document, &document.text(cx), caret, cx);
        let list = self.open_picker(tr!("Short codes"), "", window, cx);
        // Without what the document's language has no text for, and without
        // those of Ream that typing them would not give.
        let codes = Settings::all_short_codes(cx);
        let hidden = codes.iter().flat_map(|it| it.hidden(language));
        let hidden: Vec<_> = hidden.collect();
        let (mut own, built_in): (Vec<_>, Vec<_>) = codes
            .iter()
            .filter(|it| it.is_for(language) && !hidden.contains(it))
            .partition(|it| matches!(it.kind, Kind::Own { .. }));
        own.sort_by_key(|it| &it.code);
        let choices = own.into_iter().chain(built_in).map(|short| {
            let name = match short.kind {
                Kind::Own { .. } => &short.name,
                _ => ream_i18n::lookup(&short.name),
            };
            let title = format!("{}   {name}", short.code);
            let example = short.shown(language, &blocks);
            let lines: Vec<_> = example.split_whitespace().collect();
            let place = match short.kind {
                Kind::Block(_) => tr!("on a line of its own"),
                Kind::Formula { .. } => tr!("in a formula"),
                Kind::Script { .. } => tr!("in a formula, right behind a letter or bracket"),
                Kind::Own { place, .. } => match place {
                    Where::Text => tr!("in text"),
                    Where::Formula => tr!("in a formula"),
                    Where::Anywhere => tr!("anywhere"),
                },
            };
            let detail = format!("{} · {place}", lines.join(" "));
            Choice::new(title, detail, Pick::ShortCode(short.clone()))
        });
        let choices = choices.collect();
        list.update(cx, |list, cx| list.fill(choices, cx));
    }

    /// Puts what a short code stands for at the caret, wherever that is, with
    /// its places to fill in.
    pub(super) fn insert_short_code(
        &mut self,
        short: &ShortCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Kind::Block(block) = short.kind {
            self.insert_note_block(block, window, cx);
            return;
        }
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let (text, editor) = (document.text(cx), document.editor.clone());
        let (one, other) = editor.read(cx).selection(cx);
        let start = one.min(other);
        let blocks = self.blocks_at(document, &text, start, cx);
        let language = language_of(&document.place());
        let code = short.insertion(&text, start, language, &blocks);
        editor.update(cx, |it, cx| it.insert_form(&code, window, cx));
    }

    /// Puts a block of notes at each caret, or around what is selected.
    pub(super) fn insert_note_block(
        &mut self,
        block: Block,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_write(cx) {
            return;
        }
        let Some(document) = self.active_document() else {
            return;
        };
        let document = document.read(cx);
        let (text, editor) = (document.text(cx), document.editor.clone());
        let language = language_of(&document.place());
        let places = editor.read(cx).places_for_blocks(cx).into_iter();
        let places = places.map(|it| {
            let blocks = self.blocks_at(document, &text, it.start, cx);
            place(&text, it, language, &blocks.code(block, language))
        });
        let Some(mut placed) = places.collect::<Option<Vec<_>>>() else {
            self.status = tr!("A block for notes does not fit in a formula or in code").into();
            cx.notify();
            return;
        };
        // Carets that are close to each other get one block together.
        let mut last_end = None;
        placed.retain(|it| {
            let start = it.edits.first().map(|it| it.range.start);
            let is_free = start > last_end;
            if is_free {
                last_end = it.edits.last().map(|it| it.range.end);
            }
            is_free
        });
        editor.update(cx, |it, cx| it.insert_blocks(placed, window, cx));
    }
}
