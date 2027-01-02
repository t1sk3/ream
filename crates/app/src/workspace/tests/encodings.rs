//! LaTeX files that are not in UTF-8.

use super::{
    again::{Shared, is_live},
    *,
};

const MAIN: &[u8] = b"\\documentclass{article}\n\\usepackage[latin1]{inputenc}\n\
    \\begin{document}\nCaf\xe9\n\\include{one}\n\\include{two}\n\\end{document}\n";

impl Fixture {
    fn with_bytes(files: &[(&str, &[u8])], cx: &mut TestAppContext) -> Self {
        let fixture = Self::new(&[], cx);
        for (name, bytes) in files {
            fs::write(fixture.folder.path().join(name), bytes).unwrap();
        }
        fixture.update(cx, |this, window, cx| {
            this.look_for_outside_changes(window, cx)
        });
        fixture
    }

    fn bytes(&self, name: &str) -> Vec<u8> {
        fs::read(self.folder.path().join(name)).unwrap()
    }

    fn text(&self, cx: &mut TestAppContext) -> String {
        self.workspace.read_with(cx, |this, cx| {
            this.active_document().unwrap().read(cx).text(cx)
        })
    }

    fn status(&self, cx: &mut TestAppContext) -> String {
        self.workspace
            .read_with(cx, |this, _| this.status.to_string())
    }

    /// The encoding that the status bar names.
    fn encoding(&self, cx: &mut TestAppContext) -> Option<&'static str> {
        self.workspace.read_with(cx, |this, cx| {
            let document = this.active_document().unwrap().read(cx);
            document.encoding().map(|it| it.name())
        })
    }

    fn convert(&self, answer: &str, cx: &mut TestAppContext) -> String {
        self.update(cx, |this, window, cx| this.ask_to_convert(window, cx));
        let (_, detail) = cx.pending_prompt().unwrap();
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
        detail
    }
}

#[gpui_kit::test]
fn an_older_encoding_is_named_and_kept(cx: &mut TestAppContext) {
    let fixture = Fixture::with_bytes(&[("main.tex", MAIN)], cx);
    fixture.open("main.tex", cx);
    assert!(fixture.text(cx).contains("Café"));
    assert_eq!(fixture.encoding(cx), Some("Windows-1252"));
    let status = fixture.status(cx);
    assert!(status.contains("Windows-1252"), "{status}");

    fixture.type_text("% ü\n", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.bytes("main.tex"), [b"% \xfc\n", MAIN].concat());

    // A letter that it lacks is not lost: the text stays open and unsaved.
    fixture.type_text("→", cx);
    fixture.press(key!("s"), cx);
    let status = fixture.status(cx);
    assert!(status.contains('→'), "{status}");
    assert_eq!(fixture.bytes("main.tex"), [b"% \xfc\n", MAIN].concat());
    fixture.workspace.read_with(cx, |this, cx| {
        assert!(this.active_is_dirty(cx));
    });
}

#[gpui_kit::test]
fn a_project_is_converted_when_asked(cx: &mut TestAppContext) {
    let files: [(&str, &[u8]); 6] = [
        ("main.tex", MAIN),
        ("one.tex", b"Na\xefve\r\n"),
        ("two.tex", b"plain\n"),
        ("refs.bib", b"@book{a, title = {\xc9t\xe9}}\n"),
        ("notes.txt", b"\xe9"),
        ("other.typ", b"= Typst"),
    ];
    let fixture = Fixture::with_bytes(&files, cx);
    fixture.open("one.tex", cx);
    let detail = fixture.convert("Cancel", cx);
    assert!(detail.contains("main.tex, one.tex, refs.bib"), "{detail}");
    assert!(detail.contains("instead: main.tex."), "{detail}");
    assert!(!detail.contains("two.tex"), "{detail}");
    for (name, bytes) in files {
        assert_eq!(fixture.bytes(name), bytes, "{name}");
    }

    fixture.type_text("New ", cx);
    let detail = fixture.convert("Convert", cx);
    assert!(detail.contains("not saved yet"), "{detail}");
    assert_eq!(fixture.status(cx), "Converted to UTF-8");
    assert_eq!(fixture.encoding(cx), None);
    assert_eq!(fixture.disk("one.tex"), "New Naïve\r\n");
    let main = fixture.disk("main.tex");
    assert!(main.contains("\\usepackage[utf8]{inputenc}"), "{main}");
    assert!(main.contains("Café"), "{main}");
    assert!(fixture.disk("refs.bib").contains("Été"));
    assert_eq!(fixture.bytes("notes.txt"), b"\xe9");
    // From now on, all letters can be saved.
    fixture.type_text("→", cx);
    fixture.press(key!("s"), cx);
    assert!(fixture.disk("one.tex").contains('→'));
}

#[gpui_kit::test]
fn an_open_main_file_names_utf8_on_disk_too(cx: &mut TestAppContext) {
    let fixture = Fixture::with_bytes(&[("main.tex", MAIN)], cx);
    fixture.open("main.tex", cx);
    fixture.type_text("% ü\n", cx);
    fixture.convert("Convert", cx);
    let main = fixture.disk("main.tex");
    assert!(main.starts_with("% ü\n"), "{main}");
    assert!(main.contains("\\usepackage[utf8]{inputenc}"), "{main}");
    assert!(main.contains("Café"), "{main}");
    assert_eq!(fixture.text(cx), main);
    fixture.workspace.read_with(cx, |this, cx| {
        assert!(!this.active_is_dirty(cx));
        // The preview is built from the same text.
        let preview = this.active_preview(cx).unwrap().read(cx);
        assert_eq!(preview.built_from[0].1, main);
    });
}

#[gpui_kit::test]
fn an_unknown_encoding_is_not_converted(cx: &mut TestAppContext) {
    let main = b"\\documentclass{article}\\usepackage[cp850]{inputenc} \x82";
    let fixture = Fixture::with_bytes(&[("main.tex", main)], cx);
    fixture.open("main.tex", cx);
    fixture.update(cx, |this, window, cx| this.ask_to_convert(window, cx));
    assert!(!cx.has_pending_prompt());
    let status = fixture.status(cx);
    assert!(status.contains("cp850"), "{status}");
    assert_eq!(fixture.bytes("main.tex"), main);
}

#[gpui_kit::test]
fn parts_and_new_files_get_the_encoding_of_the_main_file(cx: &mut TestAppContext) {
    use ream_creators::table::Table;

    let files: [(&str, &[u8]); 2] = [("main.tex", MAIN), ("one.tex", b"plain\n")];
    let fixture = Fixture::with_bytes(&files, cx);
    fixture.open("one.tex", cx);
    assert_eq!(fixture.encoding(cx), Some("Windows-1252"));
    fixture.type_text("é", cx);
    fixture.press(key!("s"), cx);
    assert_eq!(fixture.bytes("one.tex"), b"\xe9plain\n");

    let mut table = Table::new(1, 1);
    table.rows = vec![vec!["Olé".into()]];
    table.label = "tab:first".into();
    fixture
        .update(cx, |this, window, cx| this.save_table(&table, window, cx))
        .unwrap();
    let created = fixture.bytes("created/tables/first.tex");
    assert!(created.windows(3).any(|it| it == b"Ol\xe9"));
    // It opens again, and can be renamed in.
    let path = fixture.folder.path().canonicalize().unwrap();
    let path = path.join("created/tables/first.tex");
    let kind = editable::kind_of_created(&path);
    assert_eq!(kind, Some(CreatedKind::Table));
}

#[gpui_kit::test]
fn a_shared_project_has_older_files_as_a_whole(cx: &mut TestAppContext) {
    let files: [(&str, &[u8]); 3] = [
        ("main.tex", MAIN),
        ("one.tex", b"plain\n"),
        ("two.tex", b"\xe9\n"),
    ];
    let fixture = Fixture::with_bytes(&files, cx);
    fixture.open("one.tex", cx);
    fixture.open("main.tex", cx);
    let session = fixture.update(cx, |this, window, cx| {
        this.prefer_utf8(cx);
        let root = this.folder.clone().unwrap();
        let session = cx.new(|_| Session::offline(&root, &[]));
        this.use_session(session.clone(), window, cx);
        session
    });
    let is_text = |name: &str, cx: &mut TestAppContext| {
        let file = fixture.folder.path().canonicalize().unwrap().join(name);
        session.read_with(cx, |it, _| {
            let project = it.project();
            project.text(project.id_of(&file).unwrap()).is_some()
        })
    };
    assert!(!is_text("main.tex", cx));
    assert!(!is_text("two.tex", cx));
    // The others get this one as UTF-8, so here it has to be that too.
    assert!(is_text("one.tex", cx));
    fixture.open("one.tex", cx);
    assert_eq!(fixture.encoding(cx), None);

    // Saving sends the older ones, byte for byte.
    fixture.open("main.tex", cx);
    session.update(cx, |it, _| it.sent());
    fixture.type_text("% ü\n", cx);
    fixture.press(key!("s"), cx);
    session.update(cx, Session::read_files);
    let sent = session.update(cx, |it, _| it.sent());
    let expected = [b"% \xfc\n", MAIN].concat();
    assert!(sent.iter().any(|it| matches!(
        it,
        Message::Binary { content, .. } if *content == expected
    )));

    // Once converted, everyone can type in them.
    fixture.convert("Convert", cx);
    for name in ["main.tex", "one.tex", "two.tex"] {
        assert!(is_text(name, cx), "{name}");
    }
    assert_eq!(fixture.disk("two.tex"), "é\n");
    let main = fixture.disk("main.tex");
    assert_eq!(main.matches("[utf8]{inputenc}").count(), 1, "{main}");
    assert_eq!(fixture.text(cx), main);
    let file = fixture.folder.path().canonicalize().unwrap();
    let file = file.join("main.tex");
    let shared = session.read_with(cx, |it, _| {
        let project = it.project();
        let text = project.text(project.id_of(&file).unwrap());
        text.unwrap().text()
    });
    assert_eq!(shared, main);
    session.update(cx, |it, _| it.sent());
    fixture.type_text("x", cx);
    let sent = session.update(cx, |it, _| it.sent());
    let is_update = |it: &Message| matches!(it, Message::Update { .. });
    assert!(sent.iter().any(is_update));
}

#[gpui_kit::test]
fn older_files_do_well_when_a_project_is_shared_again(cx: &mut TestAppContext) {
    let shared = Shared::new(cx);
    let write = |name: &str, bytes: &[u8]| fs::write(shared.root.join(name), bytes).unwrap();
    write("main.tex", MAIN);
    write("one.tex", b"plain\n");
    write("two.tex", b"\xe9\n");
    shared.share(cx);
    shared.close(cx);
    write("two.tex", "\u{e9}\n".as_bytes());
    shared.open(cx);
    shared.wait(cx, "session", is_live);
    let texts = shared.fixture.workspace.read_with(cx, |this, cx| {
        let session = &this.sharing.session.as_ref().unwrap().session;
        let project = session.read(cx).project();
        ["main.tex", "one.tex", "two.tex"].map(|name| {
            let id = project.id_of(&shared.root.join(name)).unwrap();
            project.text(id).map(|it| it.text())
        })
    });
    // The converted one is a text now, and the older one goes as it is.
    assert_eq!(
        texts,
        [None, Some("plain\n".into()), Some("\u{e9}\n".into())]
    );
    shared.fixture.open("main.tex", cx);
    assert_eq!(shared.fixture.encoding(cx), Some("Windows-1252"));
    // The others have this one as UTF-8.
    shared.fixture.open("one.tex", cx);
    assert_eq!(shared.fixture.encoding(cx), None);
    assert_eq!(shared.fixture.bytes("main.tex"), MAIN);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_opened_at_the_start_is_explained(cx: &mut TestAppContext) {
    cx.update(|cx| crate::init(Settings::default(), cx));
    let folder = tempfile::tempdir().unwrap();
    let start = |name: &str, cx: &mut TestAppContext| {
        let start = Start::File(folder.path().join(name));
        let mut workspace = None;
        cx.add_window(|window, cx| {
            let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.run_until_parked();
        workspace.unwrap()
    };
    start("gone.tex", cx);
    let (message, _) = cx.pending_prompt().unwrap();
    assert!(message.contains("gone.tex"), "{message}");
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();

    // Not text, but there is something to show.
    fs::write(folder.path().join("a.bin"), b"\xff\0").unwrap();
    fs::write(folder.path().join("a.tex"), b"\xe9").unwrap();
    let workspace = start("a.bin", cx);
    assert!(!cx.has_pending_prompt());
    workspace.read_with(cx, |this, _| assert!(this.shown_viewer().is_some()));
    let workspace = start("a.tex", cx);
    assert!(!cx.has_pending_prompt());
    workspace.read_with(cx, |this, cx| {
        assert_eq!(this.active_document().unwrap().read(cx).text(cx), "é");
    });
}
