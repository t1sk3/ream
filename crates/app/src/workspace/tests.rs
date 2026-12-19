use std::fs;

use gpui_kit::{
    AnyWindowHandle, TestAppContext, VisualTestContext, base::Root, test::TestWindowExt as _,
};

use super::*;
use crate::{document::Backups, key};
use rustex_project::Recovery;

struct Fixture {
    folder: tempfile::TempDir,
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
}

impl Fixture {
    /// Opens a project with the given files.
    fn new(files: &[(&str, &str)], cx: &mut TestAppContext) -> Self {
        Self::with_settings(Settings::default(), files, cx)
    }

    fn with_settings(settings: Settings, files: &[(&str, &str)], cx: &mut TestAppContext) -> Self {
        cx.update(|cx| crate::init(settings, cx));
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            fs::write(folder.path().join(name), text).unwrap();
        }
        let start = Start::Folder(folder.path().to_path_buf());
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.run_until_parked();
        Self {
            folder,
            window: window.into(),
            workspace: workspace.unwrap(),
        }
    }

    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
    ) -> R {
        let result = cx
            .update_window(self.window, |_, window, cx| {
                self.workspace.update(cx, |this, cx| f(this, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        result
    }

    fn open(&self, name: &str, cx: &mut TestAppContext) {
        let path = self.folder.path().join(name);
        self.update(cx, |this, window, cx| this.open_path(&path, window, cx));
        cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }

    fn finish_build(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| window.input(text, cx))
            .unwrap();
        cx.run_until_parked();
    }

    fn press(&self, keys: &str, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| {
            window.press(keys, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn disk(&self, name: &str) -> String {
        fs::read_to_string(self.folder.path().join(name)).unwrap()
    }

    fn tabs(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.workspace.read_with(cx, |this, cx| {
            this.documents
                .iter()
                .map(|it| it.document.read(cx).title().to_string())
                .collect()
        })
    }
}

#[gpui_kit::test]
fn typing_then_saving_writes_the_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("note.txt", "text")], cx);
    fixture.open("note.txt", cx);
    fixture.type_text("new ", cx);
    assert_eq!(fixture.disk("note.txt"), "text");
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("note.txt"), "new text");
}

#[gpui_kit::test]
fn opening_a_file_twice_reuses_its_tab(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", ""), ("b.txt", "")], cx);
    for name in ["a.txt", "b.txt", "a.txt"] {
        fixture.open(name, cx);
    }
    assert_eq!(fixture.tabs(cx), ["a.txt", "b.txt"]);
    fixture
        .workspace
        .read_with(cx, |this, _| assert_eq!(this.active, 0));
}

#[gpui_kit::test]
fn closing_a_changed_tab_asks_first(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "a"), ("b.txt", "b")], cx);
    fixture.open("a.txt", cx);
    fixture.open("b.txt", cx);
    fixture.type_text("x", cx);

    fixture.press(key!("w"), cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fixture.tabs(cx), ["a.txt", "b.txt"]);

    fixture.press(key!("w"), cx);
    cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    assert_eq!(fixture.tabs(cx), ["a.txt"]);
    assert_eq!(fixture.disk("b.txt"), "xb");

    fixture.press(key!("w"), cx);
    assert!(!cx.has_pending_prompt());
    assert!(fixture.tabs(cx).is_empty());
}

#[gpui_kit::test]
fn closing_the_window_asks_about_changes(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "a")], cx);
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    let mut visual = VisualTestContext::from_window(fixture.window, cx);
    assert!(!visual.simulate_close());
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert_eq!(fixture.disk("a.txt"), "a");
}

#[gpui_kit::test]
fn changes_by_other_programs_are_not_lost(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one\ntwo")], cx);
    fixture.open("a.txt", cx);
    let path = fixture.folder.path().join("a.txt");

    // Without own changes, the new version is shown.
    fs::write(&path, "one\ntwo\nthree").unwrap();
    fixture.update(cx, |this, window, cx| {
        this.look_for_outside_changes(window, cx)
    });
    fixture.workspace.read_with(cx, |this, cx| {
        let document = this.documents[0].document.read(cx);
        assert_eq!(document.text(cx), "one\ntwo\nthree");
        assert!(!document.is_dirty());
    });

    // With own changes, saving asks first.
    fixture.type_text("mine ", cx);
    fs::write(&path, "theirs").unwrap();
    fixture.update(cx, |this, window, cx| {
        this.look_for_outside_changes(window, cx)
    });
    fixture.press(key!("s"), cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fixture.disk("a.txt"), "theirs");
    fixture.press(key!("s"), cx);
    cx.simulate_prompt_answer("Overwrite");
    cx.run_until_parked();
    assert_eq!(fixture.disk("a.txt"), "mine one\ntwo\nthree");
}

#[gpui_kit::test]
fn appearance_is_toggled_and_remembered(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "")], cx);
    fixture.open("a.txt", cx);
    let dark = |cx: &mut TestAppContext| cx.update(|cx| cx.theme().is_dark());
    let before = dark(cx);
    fixture.press(key!("shift-d"), cx);
    assert_eq!(dark(cx), !before);
    fixture.press(key!("shift-d"), cx);
    assert_eq!(dark(cx), before);
    cx.update(|cx| assert_ne!(cx.global::<Settings>().appearance, Appearance::System));
}

#[gpui_kit::test]
fn parts_are_built_through_their_main_file(cx: &mut TestAppContext) {
    let files = [
        ("main.typ", "#include \"part.typ\""),
        ("part.typ", "text"),
        ("thesis.tex", ""),
        ("chapter.tex", "% !TEX root = thesis.tex\n"),
        ("notes.txt", ""),
    ];
    let fixture = Fixture::new(&files, cx);
    let folder = fixture.folder.path().canonicalize().unwrap();
    let main_of = |name: &str, cx: &mut TestAppContext| {
        let (file, text) = TextFile::open(&folder.join(name)).unwrap();
        fixture.update(cx, |this, window, cx| {
            let document = cx.new(|cx| Document::open(file, text, window, cx));
            this.main_file_of(document.read(cx), cx)
        })
    };
    assert_eq!(main_of("part.typ", cx), Some(folder.join("part.typ")));
    assert_eq!(main_of("chapter.tex", cx), Some(folder.join("thesis.tex")));
    assert_eq!(main_of("notes.txt", cx), None);
    fixture.update(cx, |this, window, cx| {
        this.choose_main_file(Some(folder.join("main.typ")), window, cx);
    });
    assert_eq!(main_of("part.typ", cx), Some(folder.join("main.typ")));
    assert_eq!(main_of("chapter.tex", cx), Some(folder.join("thesis.tex")));
}

#[gpui_kit::test]
fn autosave_waits_for_a_pause_and_never_overwrites_others(cx: &mut TestAppContext) {
    let mut settings = Settings::default();
    settings.autosave = true;
    let fixture = Fixture::with_settings(settings, &[("a.txt", "a")], cx);
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    assert_eq!(fixture.disk("a.txt"), "a");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(fixture.disk("a.txt"), "xa");

    fs::write(fixture.folder.path().join("a.txt"), "theirs").unwrap();
    fixture.type_text("y", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(fixture.disk("a.txt"), "theirs");
    assert!(!cx.has_pending_prompt());
}

#[gpui_kit::test]
fn unsaved_text_survives_a_crash_until_saved(cx: &mut TestAppContext) {
    let backups = tempfile::tempdir().unwrap();
    let fixture = Fixture::new(&[("a.txt", "a")], cx);
    let (recovery, _) = Recovery::start(backups.path()).unwrap();
    cx.update(|cx| cx.set_global(Backups(Some(recovery))));
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();

    // "Crash", then start again in the same process.
    cx.update(|cx| cx.set_global(Backups(None)));
    let (recovery, mut unsaved) = Recovery::start(backups.path()).unwrap();
    cx.update(|cx| cx.set_global(Backups(Some(recovery))));
    assert_eq!(unsaved.len(), 1);
    let (id, unsaved) = unsaved.remove(0);
    let restored = fixture.update(cx, |_, window, cx| {
        cx.new(|cx| Document::restore(id, unsaved, window, cx))
    });
    restored.read_with(cx, |document, cx| {
        assert_eq!(document.text(cx), "xa");
        assert!(document.is_dirty());
    });
    restored.update(cx, |document, cx| {
        assert!(!document.conflicts_with_disk(cx));
        document.save(cx).unwrap();
    });
    assert_eq!(fixture.disk("a.txt"), "xa");

    cx.update(|cx| cx.set_global(Backups(None)));
    let (_recovery, unsaved) = Recovery::start(backups.path()).unwrap();
    assert!(unsaved.is_empty());
}

#[gpui_kit::test]
fn discarded_text_does_not_come_back(cx: &mut TestAppContext) {
    let backups = tempfile::tempdir().unwrap();
    let fixture = Fixture::new(&[("a.txt", "a")], cx);
    let (recovery, _) = Recovery::start(backups.path()).unwrap();
    cx.update(|cx| cx.set_global(Backups(Some(recovery))));
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    fixture.press(key!("w"), cx);
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    cx.update(|cx| cx.set_global(Backups(None)));
    let (_recovery, unsaved) = Recovery::start(backups.path()).unwrap();
    assert!(unsaved.is_empty());
}

#[gpui_kit::test]
fn find_opens_in_the_editor(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "some text")], cx);
    fixture.open("a.txt", cx);
    fixture.press(key!("f"), cx);
    fixture.workspace.read_with(cx, |this, cx| {
        let editor = this.documents[0].document.read(cx).editor.clone();
        assert!(editor.read(cx).is_searching(cx));
    });
}

#[gpui_kit::test]
fn files_opened_after_a_build_show_their_errors(cx: &mut TestAppContext) {
    let files = [("main.typ", "#include \"part.typ\""), ("part.typ", "#nope")];
    let fixture = Fixture::new(&files, cx);
    let main = fixture
        .folder
        .path()
        .canonicalize()
        .unwrap()
        .join("main.typ");
    fixture.update(cx, |this, window, cx| {
        this.choose_main_file(Some(main), window, cx);
    });
    fixture.open("main.typ", cx);
    fixture.finish_build(cx);
    fixture.open("part.typ", cx);
    fixture.workspace.read_with(cx, |this, cx| {
        let editor = this.documents[1].document.read(cx).editor.clone();
        assert_eq!(editor.read(cx).marks(cx), 1);
    });
}

#[gpui_kit::test]
fn the_preview_is_exported_as_pdf(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.typ", "Hello")], cx);
    let target = fixture.folder.path().join("out.pdf");
    fixture.open("a.typ", cx);
    fixture.finish_build(cx);
    fixture.press(key!("e"), cx);
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    cx.run_until_parked();
    assert!(fs::read(&target).unwrap().starts_with(b"%PDF"));
}

#[gpui_kit::test]
fn jumping_to_a_place_opens_its_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "a"), ("b.txt", "one\ntwo\nthree")], cx);
    fixture.open("a.txt", cx);
    let path = fixture.folder.path().canonicalize().unwrap().join("b.txt");
    for (range, caret) in [(None, (4, 2)), (Some(9..9), (9, 3))] {
        let place = Place {
            file: path.clone(),
            line: 2,
            range,
        };
        fixture.update(cx, |this, window, cx| {
            this.open_place(&path, &place, window, cx);
            let editor = this.documents[1].document.read(cx).editor.clone();
            assert_eq!(editor.read(cx).caret(cx), caret);
        });
    }
}

#[gpui_kit::test]
fn renaming_keeps_open_documents_and_the_main_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("main.typ", "a")], cx);
    let folder = fixture.folder.path().canonicalize().unwrap();
    fixture.open("main.typ", cx);
    fixture.type_text("x", cx);
    fixture.update(cx, |this, window, cx| {
        this.choose_main_file(Some(folder.join("main.typ")), window, cx);
        let naming = Naming::Rename(folder.join("main.typ"));
        assert!(this.apply_name(&naming, "../up.typ", window, cx).is_err());
        this.apply_name(&naming, "book.typ", window, cx).unwrap();
        assert_eq!(this.chosen_main_file(cx), Some(&folder.join("book.typ")));
        assert!(this.active_preview(cx).is_some());
    });
    assert_eq!(fixture.tabs(cx), ["book.typ"]);
    fixture.press(key!("s"), cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(fixture.disk("book.typ"), "xa");
    assert!(!folder.join("main.typ").exists());
}

#[gpui_kit::test]
fn deleting_keeps_documents_with_changes(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "a"), ("b.txt", "b")], cx);
    let folder = fixture.folder.path().canonicalize().unwrap();
    fixture.open("a.txt", cx);
    fixture.open("b.txt", cx);
    fixture.type_text("x", cx);
    fixture.update(cx, |this, window, cx| {
        for name in ["a.txt", "b.txt"] {
            fs::remove_file(folder.join(name)).unwrap();
            this.forget_deleted(&folder.join(name), window, cx);
        }
    });
    assert_eq!(fixture.tabs(cx), ["b.txt"]);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("b.txt"), "xb");
}
