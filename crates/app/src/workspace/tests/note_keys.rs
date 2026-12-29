//! The shortcuts for notes behind Ctrl+K, and the blocks that they insert.

use super::*;
use crate::{settings::OwnCode, shortcuts};

const NOTEBOOK: &str = "#let note-block(word, ..parts) = block(parts.pos().last())
#let definition = note-block.with(\"Definition\")
#let example = note-block.with(\"Example\")
";

fn chosen(shortcuts: &[(&str, &str)]) -> Settings {
    let mut settings = Settings::default();
    for (name, keys) in shortcuts {
        settings
            .shortcuts
            .insert(name.to_string(), keys.to_string());
    }
    settings
}

/// Opens a file with this text. `|` is the caret, or both ends of the
/// selection.
fn open_with(settings: Settings, name: &str, marked: &str, cx: &mut TestAppContext) -> Fixture {
    let text = marked.replace('|', "");
    let fixture = Fixture::with_settings(settings, &[(name, &text)], cx);
    fixture.open(name, cx);
    let start = marked.find('|').unwrap();
    let end = marked.rfind('|').unwrap();
    // Without the first mark.
    let end = if end > start { end - 1 } else { end };
    select(&fixture, start..end, cx);
    fixture
}

fn open(name: &str, marked: &str, cx: &mut TestAppContext) -> Fixture {
    open_with(Settings::default(), name, marked, cx)
}

fn select(fixture: &Fixture, range: std::ops::Range<usize>, cx: &mut TestAppContext) {
    fixture.update(cx, |this, _, cx| {
        let editor = this.active_document().unwrap().read(cx).editor.clone();
        editor.update(cx, |it, cx| it.select_bytes(range, cx));
    });
}

fn text(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    fixture.workspace.read_with(cx, |this, cx| {
        this.active_document().unwrap().read(cx).text(cx)
    })
}

fn status(fixture: &Fixture, cx: &mut TestAppContext) -> String {
    fixture
        .workspace
        .read_with(cx, |this, _| this.status.to_string())
}

fn chord(fixture: &Fixture, second: &str, cx: &mut TestAppContext) {
    fixture.press(key!("k"), cx);
    fixture.press(second, cx);
}

#[gpui_kit::test]
fn every_block_has_its_keys(cx: &mut TestAppContext) {
    let fixture = open("a.typ", "é|", cx);
    let mut wanted = String::from("é");
    for (key, held, word) in [
        ("d", key!("d"), "Definition"),
        ("h", key!("h"), "Theorem"),
        ("e", key!("e"), "Example"),
        ("q", key!("q"), "Question"),
        ("t", key!("t"), "To do"),
        ("s", key!("s"), "Summary"),
    ] {
        // Also for who does not let go of Ctrl.
        for second in [key, held] {
            chord(&fixture, second, cx);
            fixture.type_text("x", cx);
            wanted += &format!("\n*{word}.* x");
            assert_eq!(text(&fixture, cx), wanted, "{second}");
        }
    }
    let fixture = open("a.tex", "|", cx);
    chord(&fixture, "t", cx);
    assert_eq!(text(&fixture, cx), "\\textbf{To do.} ");
}

#[gpui_kit::test]
fn a_def_of_the_user_does_not_change_the_block(cx: &mut TestAppContext) {
    let mut settings = Settings::default();
    let own = OwnCode {
        typst: "mine".into(),
        latex: "mine".into(),
        ..OwnCode::default()
    };
    settings.short_codes.insert("def".into(), own);
    let fixture = open_with(settings, "a.typ", "def|", cx);
    fixture.press("tab", cx);
    assert_eq!(text(&fixture, cx), "mine");
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "mine\n*Definition.* ");
}

#[gpui_kit::test]
fn blocks_of_the_document_get_a_title(cx: &mut TestAppContext) {
    let fixture = open("a.typ", &format!("{NOTEBOOK}|"), cx);
    chord(&fixture, "d", cx);
    fixture.type_text("Set", cx);
    fixture.press("tab", cx);
    fixture.type_text("Things", cx);
    let wanted = format!("{NOTEBOOK}#definition[Set][\n  Things\n]");
    assert_eq!(text(&fixture, cx), wanted);
}

#[gpui_kit::test]
fn a_new_note_has_its_keys(cx: &mut TestAppContext) {
    for second in ["n", key!("n")] {
        let main = "= Algebra\n\n#include \"algebra/2026-09-21.typ\"\n";
        let files = [("main.typ", main), ("algebra/2026-09-21.typ", "text")];
        let fixture = Fixture::new(&files, cx);
        fixture.open("algebra/2026-09-21.typ", cx);
        chord(&fixture, second, cx);
        cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        assert!(fixture.update(cx, |_, window, cx| window.has_active_dialog(cx)));
        // The keys are not for the document behind the dialog.
        chord(&fixture, "d", cx);
        assert_eq!(text(&fixture, cx), "text");
        assert_eq!(fixture.tabs(cx).len(), 1);
    }
}

#[gpui_kit::test]
fn a_selection_goes_into_the_block(cx: &mut TestAppContext) {
    let fixture = open("a.typ", &format!("{NOTEBOOK}|one\n\ntwö| three"), cx);
    let before = text(&fixture, cx);
    comment(&fixture, "Why?", cx);
    let start = NOTEBOOK.len();
    select(&fixture, start..start + "one\n\ntwö".len(), cx);
    chord(&fixture, "d", cx);
    fixture.type_text("T", cx);
    let wanted = format!("{NOTEBOOK}#definition[T][\n  one\n\n  twö\n]\nthree");
    assert_eq!(text(&fixture, cx), wanted);
    // Comments and the carets of others stay in the text.
    assert_eq!(marked(&fixture, cx), ["one\n\n  twö"]);
    fixture.press("tab", cx);
    fixture.type_text("!", cx);
    assert_eq!(text(&fixture, cx), wanted.replace("twö", "twö!"));
    // What was typed is undone first, and then the block in one step.
    fixture.press(key!("z"), cx);
    assert_eq!(text(&fixture, cx), wanted.replace("[T]", "[]"));
    fixture.press(key!("z"), cx);
    assert_eq!(text(&fixture, cx), before);
}

#[gpui_kit::test]
fn several_carets_get_a_block_each(cx: &mut TestAppContext) {
    let fixture = open("a.typ", "|a b\nc", cx);
    let set = |places: &[usize], cx: &mut TestAppContext| {
        fixture.update(cx, |this, _, cx| {
            let editor = this.active_document().unwrap().read(cx).editor.clone();
            editor.update(cx, |it, cx| it.set_carets(places, cx));
        });
    };
    set(&[5, 3], cx);
    chord(&fixture, "e", cx);
    fixture.type_text("x", cx);
    assert_eq!(text(&fixture, cx), "a b\n*Example.* x\nc\n*Example.* x");
    fixture.press(key!("z"), cx);
    fixture.press(key!("z"), cx);
    assert_eq!(text(&fixture, cx), "a b\nc");
    // Two carets with only a space between them share one.
    set(&[1, 2], cx);
    chord(&fixture, "e", cx);
    assert_eq!(text(&fixture, cx), "a\n*Example.* \nb\nc");
}

#[gpui_kit::test]
fn blocks_stay_out_of_formulas_and_code(cx: &mut TestAppContext) {
    let fixture = open("a.typ", "a $x| + 1$", cx);
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "a $x + 1$\n*Definition.* ");
    for marked in ["$ x|\n y $", "#{\n  1|\n}", "// a|", "a |b $c| d$"] {
        let fixture = open("a.typ", marked, cx);
        chord(&fixture, "d", cx);
        assert_eq!(text(&fixture, cx), marked.replace('|', ""));
        assert!(status(&fixture, cx).starts_with("A block for notes does not fit"));
    }
}

#[gpui_kit::test]
fn other_files_stay_as_they_are(cx: &mut TestAppContext) {
    let fixture = open("a.txt", "a|", cx);
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "a");
    assert!(status(&fixture, cx).starts_with("This only works in LaTeX"));
    let fixture = open("a.typ", "a|", cx);
    fixture.update(cx, |this, _, cx| {
        let editor = this.active_document().unwrap().read(cx).editor.clone();
        editor.update(cx, |it, cx| it.set_read_only(true, cx));
    });
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "a");
    // Without any document.
    let fixture = Fixture::new(&[], cx);
    chord(&fixture, "d", cx);
}

#[gpui_kit::test]
fn files_keep_their_line_ends(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "one\r\ntwo\r\n")], cx);
    fixture.open("a.typ", cx);
    select(&fixture, 0..text(&fixture, cx).len(), cx);
    chord(&fixture, "e", cx);
    fixture.type_text("!", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("a.typ"), "*Example.* one\r\ntwo!\r\n");
}

#[gpui_kit::test]
fn the_search_bar_does_not_write_blocks(cx: &mut TestAppContext) {
    let fixture = open("a.typ", "a|", cx);
    fixture.press(key!("f"), cx);
    cx.update_window(fixture.window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "a");
}

const DUPLICATE: &str = "editor::DuplicateLineDown";

fn shown(name: &str, cx: &mut TestAppContext) -> usize {
    cx.update(|cx| shortcuts::keys_of(&format!("ream::{name}"), cx).len())
}

#[gpui_kit::test]
fn the_same_keys_from_before_stay_with_the_user(cx: &mut TestAppContext) {
    let settings = chosen(&[(DUPLICATE, key!("k d"))]);
    let fixture = open_with(settings, "a.typ", "a|", cx);
    for second in ["d", key!("d")] {
        chord(&fixture, second, cx);
    }
    assert_eq!(text(&fixture, cx), "a\na\na");
    assert_eq!(shown("InsertDefinition", cx), 0);
    // The other blocks keep theirs.
    assert_eq!(shown("InsertTodo", cx), 1);
    chord(&fixture, "t", cx);
    assert_eq!(text(&fixture, cx), "a\na\na\n*To do.* ");
}

#[gpui_kit::test]
fn longer_keys_from_before_stay_with_the_user(cx: &mut TestAppContext) {
    let settings = chosen(&[(DUPLICATE, key!("k d x"))]);
    let fixture = open_with(settings, "a.typ", "a|", cx);
    chord(&fixture, "d", cx);
    fixture.press("x", cx);
    assert_eq!(text(&fixture, cx), "a\na");
    assert_eq!(shown("InsertDefinition", cx), 0);
}

#[gpui_kit::test]
fn the_first_key_from_before_stays_with_the_user(cx: &mut TestAppContext) {
    let settings = chosen(&[(DUPLICATE, key!("k"))]);
    let fixture = open_with(settings, "a.typ", "a|", cx);
    fixture.press(key!("k"), cx);
    assert_eq!(text(&fixture, cx), "a\na");
    for name in ["InsertDefinition", "InsertTodo", "NewNote"] {
        assert_eq!(shown(name, cx), 0);
    }
}

#[gpui_kit::test]
fn keys_with_ctrl_held_can_be_chosen(cx: &mut TestAppContext) {
    let settings = chosen(&[(DUPLICATE, key!("k ctrl-d"))]);
    let fixture = open_with(settings, "a.typ", "a|", cx);
    chord(&fixture, "ctrl-d", cx);
    chord(&fixture, "d", cx);
    assert_eq!(text(&fixture, cx), "a\na\n*Definition.* ");
    assert_eq!(shown("InsertDefinition", cx), 1);
}

#[gpui_kit::test]
fn keys_with_ctrl_held_are_in_nobodys_way(cx: &mut TestAppContext) {
    let _fixture = open("a.typ", "|", cx);
    cx.update(|cx| {
        let os = cx.platform_info().os;
        let keys = [key!("k"), key!("d")];
        let keys = keys.map(|it| gpui_kit::Keystroke::parse_with_os(it, os).unwrap());
        assert!(shortcuts::clashes(&keys, DUPLICATE, cx).is_empty());
        // The menu shows what we chose.
        let label = shortcuts::label("Definition", &InsertDefinition, cx);
        assert!(label.ends_with("K D]"), "{label}");
        assert_eq!(shortcuts::keys_of("ream::InsertDefinition", cx).len(), 1);
    });
}

fn with_vim(marked: &str, cx: &mut TestAppContext) -> Fixture {
    let mut settings = Settings::default();
    settings.vim = true;
    open_with(settings, "a.typ", marked, cx)
}

#[gpui_kit::test]
fn blocks_with_vim_keys(cx: &mut TestAppContext) {
    // Normal mode: below the line, and on in insert mode.
    let fixture = with_vim("w|ord\nmore", cx);
    // What was started ends.
    fixture.press("d", cx);
    chord(&fixture, "d", cx);
    fixture.type_text("dd", cx);
    assert_eq!(text(&fixture, cx), "word\n*Definition.* dd\nmore");
    fixture.press("escape", cx);
    fixture.type_text("u", cx);
    assert_eq!(text(&fixture, cx), "word\n*Definition.* \nmore");
    fixture.type_text("u", cx);
    assert_eq!(text(&fixture, cx), "word\nmore");

    // Insert mode stays.
    fixture.type_text("ggA", cx);
    chord(&fixture, key!("d"), cx);
    fixture.type_text("x", cx);
    assert_eq!(text(&fixture, cx), "word\n*Definition.* x\nmore");

    // A selection goes into the block.
    for keys in ["ve", "V"] {
        let fixture = with_vim(&format!("{NOTEBOOK}|one"), cx);
        fixture.type_text(keys, cx);
        chord(&fixture, "e", cx);
        fixture.type_text("!", cx);
        let wanted = format!("{NOTEBOOK}#example[\n  one!\n]");
        assert_eq!(text(&fixture, cx), wanted);
    }

    // Replace mode would write over the block.
    let fixture = with_vim(&format!("{NOTEBOOK}|one"), cx);
    fixture.type_text("Rx", cx);
    chord(&fixture, "e", cx);
    fixture.type_text("abc", cx);
    let wanted = format!("{NOTEBOOK}xne\n#example[\n  abc\n]");
    assert_eq!(text(&fixture, cx), wanted);
}

#[gpui_kit::test]
fn a_macro_types_what_was_typed_in_a_block(cx: &mut TestAppContext) {
    let fixture = with_vim("|a\nb", cx);
    fixture.type_text("qa", cx);
    chord(&fixture, "t", cx);
    fixture.type_text("dd", cx);
    fixture.press("escape", cx);
    fixture.type_text("q", cx);
    assert_eq!(text(&fixture, cx), "a\n*To do.* dd\nb");
    // Without the block, and not as commands.
    fixture.type_text("G0@a", cx);
    assert_eq!(text(&fixture, cx), "a\n*To do.* dd\nddb");
    fixture.type_text(".", cx);
    assert_eq!(text(&fixture, cx), "a\n*To do.* dd\nddddb");
}

#[gpui_kit::test]
fn a_vimrc_does_not_change_how_a_block_starts(cx: &mut TestAppContext) {
    let fixture = with_vim("|a\nb", cx);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("vimrc");
    fs::write(&path, "nnoremap i k").unwrap();
    cx.update(|cx| crate::vimrc::init(Some(path), cx));
    chord(&fixture, "t", cx);
    fixture.type_text("dd", cx);
    assert_eq!(text(&fixture, cx), "a\n*To do.* dd\nb");
}
