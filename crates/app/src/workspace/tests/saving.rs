//! What saving does to the files on disk.

use super::*;

impl Fixture {
    fn save_as(&self, name: &str, cx: &mut TestAppContext) {
        let target = self.folder.path().canonicalize().unwrap().join(name);
        cx.simulate_keystrokes(self.window, "secondary-shift-s");
        cx.simulate_new_path_selection(|_| Some(target));
        cx.run_until_parked();
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(self.folder.path()).unwrap();
        let mut names: Vec<_> = entries
            .map(|it| it.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

#[gpui_kit::test]
fn save_as_replaces_another_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one\r\ntwo\r\n"), ("b.txt", "old")], cx);
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    fixture.save_as("b.txt", cx);
    assert_eq!(fixture.disk("a.txt"), "one\r\ntwo\r\n");
    assert_eq!(fixture.disk("b.txt"), "xone\r\ntwo\r\n");
    fixture.workspace.read_with(cx, |this, cx| {
        let document = this.active_document().unwrap().read(cx);
        assert_eq!(document.path().unwrap().file_name().unwrap(), "b.txt");
        assert!(!document.is_dirty());
        assert_eq!(this.status.as_ref(), "Saved");
    });
    fixture.type_text("y", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("b.txt"), "xyone\r\ntwo\r\n");
}

#[gpui_kit::test]
fn a_save_as_that_fails_changes_nothing(cx: &mut TestAppContext) {
    use ream_creators::diagram::Start;

    let fixture = Fixture::new(&[("a.txt", "one"), ("folder/b.txt", "old")], cx);
    fixture.open("a.txt", cx);
    fixture.type_text("x", cx);
    // Text cannot be saved in place of a folder.
    fixture.save_as("folder", cx);
    fixture.workspace.read_with(cx, |this, cx| {
        let document = this.active_document().unwrap().read(cx);
        assert_eq!(document.path().unwrap().file_name().unwrap(), "a.txt");
        assert!(document.is_dirty());
        assert!(this.status.contains("Could not save"), "{}", this.status);
    });
    assert_eq!(fixture.disk("a.txt"), "one");
    assert_eq!(fixture.disk("folder/b.txt"), "old");

    // Neither are there files for what the creators put into a new document.
    fixture.update(cx, |this, window, cx| {
        this.new_document_in(NewDocuments::Typst, window, cx)
    });
    let diagram = Start::Flowchart.diagram();
    fixture
        .update(cx, |this, window, cx| {
            this.save_diagram(&diagram, window, cx)
        })
        .unwrap();
    cx.run_until_parked();
    fixture.save_as("folder", cx);
    fixture.workspace.read_with(cx, |this, cx| {
        let document = this.active_document().unwrap().read(cx);
        assert_eq!(document.path(), None);
        assert!(document.is_dirty());
        assert!(document.text(cx).contains("fletcher.diagram("));
    });
    assert_eq!(fixture.names(), ["a.txt", "folder"]);
}

#[gpui_kit::test]
fn lines_that_did_not_change_keep_their_ending(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("a.txt", "one\r\ntwo\nthree\nfour\n")], cx);
    fixture.open("a.txt", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("a.txt"), "one\r\ntwo\nthree\nfour\n");
    fixture.type_text("new\n", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.disk("a.txt"), "new\none\r\ntwo\nthree\nfour\n");
}
