use std::fs;

use gpui_kit::{AnyWindowHandle, TestAppContext, base::Root};
use ream_agents::{
    FakeAgent,
    tools::{LogKind, Look, Part, Request, Sight},
};
use serde_json::{Value, json};

use super::*;
use crate::workspace::Start;

mod login;

/// A chat whose agent is played by the test.
struct Fixture {
    folder: PathBuf,
    _temporary: tempfile::TempDir,
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
    chat: Entity<Chat>,
    agent: FakeAgent,
}

impl Fixture {
    /// A project with the file `a.txt`, in which a turn has begun.
    fn new(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| crate::init(Settings::default(), cx));
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path().canonicalize().unwrap().join("project");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "one\ntwo\n").unwrap();
        let start = Start::File(folder.join("a.txt"));
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        let (agent, events, fake) = Agent::fake();
        let chat = cx
            .update_window(window.into(), |_, window, cx| {
                let this = workspace.downgrade();
                let chat = cx.new(|cx| Chat::new(folder.clone(), this, window, cx));
                chat.update(cx, |chat, cx| {
                    chat.begin("Fake".into(), agent, events, window, cx);
                });
                chat
            })
            .unwrap();
        let this = Self {
            folder,
            _temporary: temporary,
            window: window.into(),
            workspace,
            chat,
            agent: fake,
        };
        let request = this.receive();
        let can = &request["params"]["clientCapabilities"];
        assert_eq!(can["auth"]["terminal"], true);
        let result = json!({ "protocolVersion": 1 });
        this.send(json!({ "id": request["id"], "result": result }), cx);
        let request = this.receive();
        assert_eq!(request["method"], "session/new");
        let result = json!({ "sessionId": "s" });
        this.send(json!({ "id": request["id"], "result": result }), cx);
        this.update(cx, |chat, window, cx| {
            chat.input
                .update(cx, |input, cx| input.set_value("Fix it", window, cx));
            chat.send(window, cx);
        });
        let prompt = this.receive();
        assert_eq!(prompt["params"]["prompt"][0]["text"], "Fix it");
        assert_eq!(prompt["params"]["prompt"][1]["name"], "a.txt");
        let about = prompt["params"]["prompt"][2]["text"].as_str().unwrap();
        assert!(about.contains("a.txt open in Ream, with the caret on line 1"));
        this
    }

    fn receive(&self) -> Value {
        self.agent.receive().expect("a message to the agent")
    }

    fn send(&self, message: Value, cx: &mut TestAppContext) {
        self.agent.send(message);
        cx.run_until_parked();
    }

    fn questions(&self, cx: &mut TestAppContext) -> usize {
        self.chat.read_with(cx, |chat, _| chat.questions.len())
    }

    fn update(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Chat, &mut Window, &mut Context<Chat>),
    ) {
        cx.update_window(self.window, |_, window, cx| {
            self.chat.update(cx, |chat, cx| f(chat, window, cx));
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        let document = |this: &Workspace, cx: &App| this.active_editor(cx).unwrap();
        cx.update_window(self.window, |_, window, cx| {
            let editor = document(self.workspace.read(cx), cx);
            editor.update(cx, |editor, cx| editor.replace_text(text, window, cx));
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn ask_to_write(&self, path: &Path, text: &str, cx: &mut TestAppContext) {
        let request = json!({ "id": 7, "method": "fs/write_text_file",
            "params": { "sessionId": "s", "path": path, "content": text } });
        self.send(request, cx);
        assert_eq!(self.questions(cx), 1);
    }

    fn disk(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap()
    }
}

#[gpui_kit::test]
fn the_agent_reads_unsaved_text(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.type_text("new\ntwo\n", cx);
    let path = fixture.folder.join("a.txt");
    let request = json!({ "id": 1, "method": "fs/read_text_file",
        "params": { "sessionId": "s", "path": path, "limit": 1 } });
    fixture.send(request, cx);
    assert_eq!(fixture.receive()["result"]["content"], json!("new\n"));
}

#[gpui_kit::test]
fn writing_waits_for_the_user(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let path = fixture.folder.join("a.txt");
    fixture.ask_to_write(&path, "one\nthree\n", cx);
    assert_eq!(fixture.disk("a.txt"), "one\ntwo\n");
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, false, window, cx);
    });
    assert!(fixture.receive()["error"].is_object());
    assert_eq!(fixture.disk("a.txt"), "one\ntwo\n");

    fixture.ask_to_write(&path, "one\nthree\n", cx);
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, true, window, cx);
    });
    assert!(fixture.receive()["error"].is_null());
    assert_eq!(fixture.disk("a.txt"), "one\nthree\n");
    let text = fixture
        .workspace
        .read_with(cx, |this, cx| this.text_for_agent(&path, cx).unwrap());
    assert_eq!(text, "one\nthree\n");
    let is_dirty = |this: &Workspace, cx: &App| this.active_is_dirty(cx);
    assert!(!fixture.workspace.read_with(cx, is_dirty));

    let new = fixture.folder.join("parts").join("b.txt");
    fixture.ask_to_write(&new, "b", cx);
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, true, window, cx);
    });
    fixture.receive();
    assert_eq!(fixture.disk("parts/b.txt"), "b");
}

#[gpui_kit::test]
fn an_approved_change_never_replaces_newer_text(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let path = fixture.folder.join("a.txt");
    fixture.ask_to_write(&path, "agent", cx);
    fixture.type_text("typed meanwhile", cx);
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, true, window, cx);
    });
    assert!(fixture.receive()["error"].is_object());
    assert_eq!(fixture.disk("a.txt"), "one\ntwo\n");

    // The same for a file that is not open.
    let other = fixture.folder.join("b.txt");
    fs::write(&other, "b").unwrap();
    fixture.ask_to_write(&other, "agent", cx);
    fs::write(&other, "newer").unwrap();
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, true, window, cx);
    });
    assert!(fixture.receive()["error"].is_object());
    assert_eq!(fixture.disk("b.txt"), "newer");
}

#[gpui_kit::test]
fn files_outside_of_the_project_need_permission(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let secret = fixture.folder.join("../secret");
    fs::write(&secret, "secret").unwrap();
    let request = json!({ "id": 1, "method": "fs/read_text_file",
        "params": { "sessionId": "s", "path": secret } });
    fixture.send(request.clone(), cx);
    assert_eq!(fixture.questions(cx), 1);
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, false, window, cx);
    });
    let answer = fixture.receive();
    assert!(answer["error"].is_object() && answer["result"].is_null());

    fixture.send(request.clone(), cx);
    assert_eq!(fixture.questions(cx), 1);
    fixture.update(cx, |chat, window, cx| {
        chat.decide(0, true, window, cx);
    });
    assert_eq!(fixture.receive()["result"]["content"], "secret");
}

#[gpui_kit::test]
fn accepted_edits_do_not_ask(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let write = |path: PathBuf| {
        json!({ "id": 7, "method": "fs/write_text_file",
            "params": { "sessionId": "s", "path": path, "content": "new" } })
    };
    // Turning it on also settles the edit that waits.
    fixture.ask_to_write(&fixture.folder.join("a.txt"), "first", cx);
    fixture.update(cx, |chat, window, cx| chat.accept_edits(true, window, cx));
    assert!(fixture.receive()["error"].is_null());
    assert_eq!(fixture.disk("a.txt"), "first");
    fixture.send(write(fixture.folder.join("b.txt")), cx);
    assert!(fixture.receive()["error"].is_null());
    assert_eq!(fixture.disk("b.txt"), "new");

    let permission = |kind: &str, path: &str| {
        json!({ "id": 8, "method": "session/request_permission", "params": {
            "sessionId": "s",
            "toolCall": { "toolCallId": path, "title": "T", "kind": kind,
                "locations": [{ "path": fixture.folder.join(path) }] },
            "options": [
                { "optionId": "always", "name": "Always", "kind": "allow_always" },
                { "optionId": "once", "name": "Once", "kind": "allow_once" }] } })
    };
    fixture.send(permission("edit", "c.txt"), cx);
    assert_eq!(fixture.receive()["result"]["outcome"]["optionId"], "once");

    for (index, request) in [
        write(fixture.folder.join("../outside.txt")),
        write(fixture.folder.join(".git/hooks/post-commit")),
        permission("execute", "d.txt"),
        permission("edit", "../outside.txt"),
        permission("edit", ".git/config"),
    ]
    .into_iter()
    .enumerate()
    {
        fixture.send(request, cx);
        assert_eq!(fixture.questions(cx), index + 1);
    }
    assert!(fixture.agent.receive().is_none());
}

#[gpui_kit::test]
fn edits_without_asking_can_be_undone_in_closed_files(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fs::write(fixture.folder.join("c.txt"), "old").unwrap();
    fs::write(fixture.folder.join("d.txt"), "old").unwrap();
    fixture.update(cx, |chat, window, cx| chat.accept_edits(true, window, cx));
    for name in ["c.txt", "d.txt"] {
        fixture.send(
            json!({ "id": 7, "method": "fs/write_text_file",
                "params": { "sessionId": "s", "path": fixture.folder.join(name), "content": "new" } }),
            cx,
        );
        let answer = fixture.receive();
        assert!(answer["error"].is_null(), "{answer}");
    }
    let notes = fixture.chat.read_with(cx, |chat, _| {
        let mut notes: Vec<_> = chat.made.keys().copied().collect();
        notes.sort();
        notes
    });
    assert_eq!(notes.len(), 2);
    fixture.update(cx, |chat, window, cx| chat.undo_edit(notes[0], window, cx));
    assert_eq!(fixture.disk("c.txt"), "old");
    // Changed since: left alone.
    fs::write(fixture.folder.join("d.txt"), "mine").unwrap();
    fixture.update(cx, |chat, window, cx| chat.undo_edit(notes[1], window, cx));
    assert_eq!(fixture.disk("d.txt"), "mine");
    let undone = fixture.chat.read_with(cx, |chat, _| {
        (
            chat.made[&notes[0]].is_undone,
            chat.made[&notes[1]].is_undone,
            chat.problem.to_string(),
        )
    });
    assert!(undone.0 && !undone.1, "{undone:?}");
    assert!(!undone.2.is_empty());
}

#[gpui_kit::test]
fn stopping_answers_open_questions(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let request = json!({ "id": 1, "method": "session/request_permission", "params": {
        "sessionId": "s",
        "toolCall": { "toolCallId": "t", "title": "Run make" },
        "options": [{ "optionId": "yes", "name": "Allow", "kind": "allow_once" }] } });
    fixture.send(request.clone(), cx);
    assert_eq!(fixture.questions(cx), 1);
    fixture.update(cx, |chat, _, cx| chat.answer(0, 0, cx));
    assert_eq!(
        fixture.receive()["result"]["outcome"],
        json!({ "outcome": "selected", "optionId": "yes" })
    );

    fixture.send(request.clone(), cx);
    assert_eq!(fixture.questions(cx), 1);
    fixture.update(cx, |chat, _, cx| chat.cancel(cx));
    assert_eq!(fixture.receive()["method"], "session/cancel");
    assert_eq!(
        fixture.receive()["result"]["outcome"]["outcome"],
        "cancelled"
    );
    // Asked before the agent noticed.
    fixture.send(request.clone(), cx);
    assert_eq!(
        fixture.receive()["result"]["outcome"]["outcome"],
        "cancelled"
    );
}

#[gpui_kit::test]
fn a_stopped_agent_leaves_the_conversation(cx: &mut TestAppContext) {
    let Fixture {
        chat,
        agent,
        _temporary,
        ..
    } = Fixture::new(cx);
    agent.stop("no credit");
    cx.run_until_parked();
    chat.read_with(cx, |chat, _| {
        assert!(chat.agent.is_none() && !chat.working);
        assert!(chat.problem.contains("no credit"), "{}", chat.problem);
        let asked = Entry::User("Fix it\n\nWith a.txt, line 1".into());
        assert_eq!(chat.conversation.entries[0], asked);
    });
}

#[test]
fn gives_agents_the_lines_they_ask_for() {
    let text = "1\n2\n3\n4";
    assert_eq!(lines_of(text, None, None), text);
    assert_eq!(lines_of(text, Some(2), Some(2)), "2\n3\n");
    assert_eq!(lines_of(text, Some(4), None), "4");
    assert_eq!(lines_of(text, Some(9), Some(1)), "");
}

#[gpui_kit::test]
async fn agent_sees_the_document(cx: &mut TestAppContext) {
    cx.update(|cx| crate::init(Settings::default(), cx));
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().canonicalize().unwrap().join("main.typ");
    fs::write(&main, "Hello").unwrap();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let start = Start::File(main.clone());
        let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    cx.run_until_parked();
    let mut ask = |file: Option<&str>, look| {
        let file = file.map(Into::into);
        let look = Request { file, look };
        cx.update_window(window.into(), |_, window, cx| {
            workspace.update(cx, |it, cx| it.look_for_agent(look, window, cx))
        })
        .unwrap()
    };

    // Changed behind the back of the editor, as agents with their own tools do.
    fs::write(&main, "One #pagebreak() Two").unwrap();
    let Ok(Sight::Text(report)) = ask(None, Look::Check).await else {
        panic!("no report");
    };
    assert!(report.ends_with("main.typ.\nThe document was built. Number of pages: 2."));
    let Ok(Sight::Png(image)) = ask(None, Look::Page(2)).await else {
        panic!("no picture");
    };
    assert!(image.starts_with(b"\x89PNG"));
    assert!(ask(None, Look::Page(0)).await.is_err());
    assert!(ask(None, Look::Page(3)).await.is_err());

    // Its text, page by page, and the PDF itself.
    let Ok(Sight::Text(text)) = ask(None, Look::Text(1, 10)).await else {
        panic!("no text");
    };
    assert_eq!(
        text,
        "The PDF has 2 pages.\n\n--- Page 1 ---\nOne\n\n--- Page 2 ---\nTwo"
    );
    let Ok(Sight::Text(text)) = ask(None, Look::Text(2, 1)).await else {
        panic!("no text");
    };
    assert!(text.ends_with("--- Page 2 ---\nTwo"), "{text}");
    assert!(ask(None, Look::Text(3, 1)).await.is_err());
    let Ok(Sight::Text(answer)) = ask(None, Look::PdfFile).await else {
        panic!("no file");
    };
    let path = answer
        .strip_prefix("The PDF is at ")
        .and_then(|it| it.split(".pdf.").next())
        .unwrap();
    let copy = fs::read(format!("{path}.pdf")).unwrap();
    assert!(copy.starts_with(b"%PDF"));
    assert!(
        !folder.path().join("main.pdf").exists(),
        "not in the project"
    );
    let Ok(Sight::Text(again)) = ask(None, Look::PdfFile).await else {
        panic!("no file");
    };
    assert!(
        again.starts_with(&format!("The PDF is at {path}.pdf.")),
        "{again}"
    );

    fs::write(&main, "Fine\n#missing").unwrap();
    let Ok(Sight::Text(report)) = ask(None, Look::Check).await else {
        panic!("no report");
    };
    assert!(
        report.contains("main.typ:2: unknown variable: missing"),
        "{report}"
    );
    assert!(report.ends_with("is from before the errors."), "{report}");

    // Documents that are not open can be checked as well.
    let root = main.parent().unwrap();
    fs::write(root.join("other.typ"), "#pagebreak()\n#pagebreak()").unwrap();
    fs::write(root.join("notes.txt"), "Hello").unwrap();
    workspace.update(cx, |it, cx| it.use_folder(root, cx));
    let mut ask = |file: &str, look| {
        let file = Some(file.into());
        cx.update_window(window.into(), |_, window, cx| {
            workspace.update(cx, |it, cx| {
                it.look_for_agent(Request { file, look }, window, cx)
            })
        })
        .unwrap()
    };
    let Ok(Sight::Text(report)) = ask("other.typ", Look::Check).await else {
        panic!("no report");
    };
    assert!(report.ends_with("Number of pages: 3."), "{report}");
    assert!(ask("other.typ", Look::Page(3)).await.is_ok());
    let log = Look::Log(LogKind::Latex, Part::Lines(1, 1));
    let problem = ask("other.typ", log).await.err().unwrap();
    assert!(problem.contains("left no logs"), "{problem}");
    for file in ["notes.txt", "missing.typ", "/etc/passwd", "../x.typ"] {
        assert!(ask(file, Look::Check).await.is_err(), "{file}");
    }
}

#[gpui_kit::test]
#[ignore = "needs LaTeX"]
async fn agents_read_the_logs_of_latex(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| crate::init(Settings::default(), cx));
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let text = "\\documentclass{article}\\begin{document}\\cite{no}\\typeout{Here I am}\
                \\bibliographystyle{plain}\\bibliography{refs}\\end{document}";
    fs::write(root.join("main.tex"), text).unwrap();
    fs::write(root.join("refs.bib"), "@book{yes, title={A}}").unwrap();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| Workspace::new(Start::Folder(root), Vec::new(), window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    let mut texts = Vec::new();
    for look in [
        Look::Check,
        Look::Log(LogKind::Latex, Part::Search("here i am".into())),
        Look::Log(LogKind::Bibliography, Part::Lines(1, 100)),
        Look::Log(LogKind::Console, Part::Search("latexmk".into())),
    ] {
        let file = Some("main.tex".into());
        let answer = cx.update_window(window.into(), |_, window, cx| {
            workspace.update(cx, |it, cx| {
                it.look_for_agent(Request { file, look }, window, cx)
            })
        });
        match answer.unwrap().await {
            Ok(Sight::Text(text)) => texts.push(text),
            Ok(Sight::Png(_)) => panic!("a picture"),
            Err(problem) => panic!("{problem}"),
        }
    }
    assert!(
        texts[0].contains("Logs of the last build: latex ("),
        "{}",
        texts[0]
    );
    assert!(texts[1].contains(": Here I am"), "{}", texts[1]);
    assert!(
        texts[2].contains("database entry for \"no\""),
        "{}",
        texts[2]
    );
    assert!(texts[3].contains("Latexmk"), "{}", texts[3]);
}

#[gpui_kit::test]
fn continues_an_earlier_conversation(cx: &mut TestAppContext) {
    let this = Fixture::new(cx);
    let chunk = |session: &str, kind: &str, text: &str| {
        json!({ "method": "session/update", "params": { "sessionId": session,
            "update": { "sessionUpdate": kind, "content": { "type": "text", "text": text } } } })
    };
    // An echo of what is in the list already.
    this.send(chunk("s", "user_message_chunk", "Fix it"), cx);
    this.chat
        .read_with(cx, |chat, _| assert_eq!(chat.conversation.entries.len(), 1));

    this.update(cx, |chat, _, cx| chat.toggle_earlier(cx));
    let request = this.receive();
    assert_eq!(request["method"], "session/list");
    let session = |id: &str, folder: &Path, day: &str| json!({ "sessionId": id, "cwd": folder, "title": id, "updatedAt": day });
    let sessions = json!([
        session("old", &this.folder, "2026-01-01T00:00:00Z"),
        session("new", &this.folder, "2026-02-01T00:00:00Z"),
        session("elsewhere", Path::new("/elsewhere"), "2026-03-01T00:00:00Z"),
    ]);
    let result = json!({ "sessions": sessions });
    this.send(json!({ "id": request["id"], "result": result }), cx);
    this.update(cx, |chat, window, cx| {
        let earlier = chat.earlier.as_ref().unwrap();
        let ids: Vec<_> = earlier.iter().map(|it| it.session_id.clone()).collect();
        assert_eq!(ids, ["new".into(), "old".into()]);
        // It opens beside a conversation that has begun.
        chat.load_session("old".into(), window, cx);
        assert_eq!(chat.conversation.entries.len(), 1);
        assert!(chat.is_working());
        chat.clear(cx);
        chat.load_session("old".into(), window, cx);
    });
    assert_eq!(this.receive()["method"], "session/cancel");
    let request = this.receive();
    assert_eq!(request["method"], "session/load");
    this.send(chunk("old", "user_message_chunk", "Hello"), cx);
    this.send(chunk("s", "agent_message_chunk", "Too late"), cx);
    this.send(chunk("old", "agent_message_chunk", "Hi"), cx);
    this.send(json!({ "id": request["id"], "result": null }), cx);
    this.chat.read_with(cx, |chat, _| {
        assert_eq!(
            chat.conversation.entries,
            [Entry::User("Hello".into()), Entry::Agent("Hi".into())]
        );
        assert!(matches!(&chat.state, State::Ready(id) if *id == "old".into()));
        assert!(chat.earlier.is_none());
    });
}

#[gpui_kit::test]
fn shortcuts_always_work(cx: &mut TestAppContext) {
    cx.update(|cx| crate::init(Settings::default(), cx));
    let folder = tempfile::tempdir().unwrap();
    let mut workspace = None;
    // No document is open, and later the chat shows no input.
    let window = cx.add_window(|window, cx| {
        let start = Start::Folder(folder.path().to_path_buf());
        let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    cx.run_until_parked();
    for shown in [true, false, true, false] {
        cx.simulate_keystrokes(window.into(), "secondary-shift-a");
        workspace.read_with(cx, |it, _| assert_eq!(it.shows_chat(), shown));
    }
}

#[gpui_kit::test]
fn conversations_go_on_next_to_each_other(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let in_window = |cx: &mut TestAppContext, f: &mut dyn FnMut(&mut Window, &mut App)| {
        cx.update_window(fixture.window, |_, window, cx| f(window, cx))
            .unwrap();
        cx.run_until_parked();
    };
    let toggle = |cx: &mut TestAppContext| {
        in_window(cx, &mut |window, cx| {
            fixture
                .workspace
                .update(cx, |it, cx| it.toggle_chat(window, cx));
        });
    };
    fixture
        .workspace
        .update(cx, |it, cx| it.use_folder(&fixture.folder, cx));
    toggle(cx);
    let chats = fixture.workspace.read_with(cx, |it, _| it.chats().unwrap());
    let first = chats.read_with(cx, |it, _| it.active().clone());
    first.update(cx, |_, cx| cx.emit(ChatEvent::Open(Opening::Empty)));
    cx.run_until_parked();
    let all = chats.read_with(cx, |it, _| it.all());
    assert_eq!(all.len(), 2);
    let second = all[1].clone();
    assert!(chats.read_with(cx, |it, _| it.active() == &second));

    // Both work at the same time.
    let mut agents = Vec::new();
    for chat in &all {
        let (agent, events, fake) = Agent::fake();
        let mut start = Some((agent, events));
        in_window(cx, &mut |window, cx| {
            let (agent, events) = start.take().unwrap();
            chat.update(cx, |it, cx| {
                it.begin("Fake".into(), agent, events, window, cx)
            });
        });
        for result in [json!({ "protocolVersion": 1 }), json!({ "sessionId": "s" })] {
            let request = fake.receive().unwrap();
            fake.send(json!({ "id": request["id"], "result": result }));
            cx.run_until_parked();
        }
        in_window(cx, &mut |window, cx| {
            chat.update(cx, |it, cx| {
                it.input
                    .update(cx, |input, cx| input.set_value("Go\non", window, cx));
                it.send(window, cx);
            });
        });
        agents.push(fake);
    }
    for chat in &all {
        chat.read_with(cx, |it, _| {
            assert!(it.is_working());
            assert_eq!(it.title(), "Go");
        });
    }

    // A question in the other conversation does not take the user away, unless
    // none was visible.
    let ask = |number: u32, cx: &mut TestAppContext| {
        let path = fixture.folder.join(format!("{number}.txt"));
        agents[0].send(json!({ "id": number, "method": "fs/write_text_file",
            "params": { "sessionId": "s", "path": path, "content": "new" } }));
        cx.run_until_parked();
    };
    ask(7, cx);
    assert!(first.read_with(cx, |it, _| it.needs_answer()));
    assert!(chats.read_with(cx, |it, _| it.active() == &second));
    toggle(cx);
    ask(8, cx);
    assert!(fixture.workspace.read_with(cx, |it, _| it.shows_chat()));
    assert!(chats.read_with(cx, |it, _| it.active() == &first));

    first.update(cx, |_, cx| cx.emit(ChatEvent::Close));
    cx.run_until_parked();
    assert_eq!(chats.read_with(cx, |it, _| it.all()), [second]);
}

#[gpui_kit::test]
fn the_open_file_and_dropped_files_go_with_a_message(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.send(
        json!({ "id": 2, "result": { "stopReason": "end_turn" } }),
        cx,
    );
    let outside = fixture
        ._temporary
        .path()
        .canonicalize()
        .unwrap()
        .join("figure.png");
    fs::write(&outside, "png").unwrap();
    // Selected text goes along; dropped files become links.
    cx.update_window(fixture.window, |_, _, cx| {
        let editor = fixture.workspace.read(cx).active_editor(cx).unwrap();
        editor.update(cx, |editor, cx| editor.select_bytes(4..8, cx));
    })
    .unwrap();
    let ask = |text: &str, cx: &mut TestAppContext| {
        fixture.update(cx, |chat, window, cx| {
            chat.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
            chat.send(window, cx);
        });
        fixture.receive()["params"]["prompt"].clone()
    };
    fixture.update(cx, |chat, _, cx| {
        chat.attach(
            &[outside.clone(), outside.clone(), fixture.folder.clone()],
            cx,
        );
        assert_eq!(chat.attached, std::slice::from_ref(&outside));
    });
    let prompt = ask("Explain", cx);
    let about = prompt[2]["text"].as_str().unwrap();
    assert!(
        about.contains("selected lines 2 to 2:\n```\ntwo\n```"),
        "{about}"
    );
    assert_eq!(
        prompt[3]["uri"],
        url::Url::from_file_path(&outside).unwrap().as_str()
    );
    fixture.chat.read_with(cx, |chat, _| {
        assert!(chat.attached.is_empty());
        let shown = chat
            .conversation
            .entries
            .iter()
            .rev()
            .find_map(|it| match it {
                Entry::User(text) => Some(text.clone()),
                _ => None,
            });
        let wanted = format!("Explain\n\nWith a.txt, line 2, {}", outside.display());
        assert_eq!(shown.unwrap(), wanted);
    });

    // Taken away, the open file stays away until another file is open.
    fixture.send(
        json!({ "id": 3, "result": { "stopReason": "end_turn" } }),
        cx,
    );
    fixture.update(cx, |chat, _, cx| {
        chat.hidden_focus = Some(fixture.folder.join("a.txt"));
        cx.notify();
    });
    let prompt = ask("Again", cx);
    assert_eq!(prompt.as_array().unwrap().len(), 1, "{prompt}");
}

#[gpui_kit::test]
fn an_at_picks_a_project_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.send(
        json!({ "id": 2, "result": { "stopReason": "end_turn" } }),
        cx,
    );
    fs::create_dir(fixture.folder.join("chapters")).unwrap();
    fs::write(fixture.folder.join("chapters/one.tex"), "one").unwrap();
    fs::write(fixture.folder.join("chapters/two.tex"), "two").unwrap();
    // Typing: the input changes and the caret is at its end.
    let write = |text: &str, cx: &mut TestAppContext| {
        fixture.update(cx, |chat, window, cx| {
            chat.input.update(cx, |input, cx| {
                input.set_value(text, window, cx);
                input.set_selected_range(text.len()..text.len(), cx);
            });
            chat.look_for_mention(cx);
        });
    };
    let listed = |cx: &mut TestAppContext| {
        fixture.chat.read_with(cx, |chat, _| {
            chat.picking.as_ref().map(|it| it.matches().len())
        })
    };

    // A mail address lists nothing; an `@` that starts a word does.
    write("Mail me@", cx);
    assert_eq!(listed(cx), None);
    write("Mail me@home, then compare @", cx);
    assert_eq!(listed(cx), Some(3));
    write("Mail me@home, then compare @tex", cx);
    assert_eq!(listed(cx), Some(2));

    // Escape closes the list for this `@`, until another one.
    fixture.update(cx, |chat, _, cx| assert!(chat.dismiss_pick(cx)));
    write("Mail me@home, then compare @tex,", cx);
    assert_eq!(listed(cx), None);
    write("Mail me@home, then compare @tex, @t", cx);
    assert_eq!(listed(cx), Some(3));

    // Up from the first is the last; Enter picks it, which leaves the input
    // as a chip.
    fixture.update(cx, |chat, window, cx| {
        assert!(chat.move_pick(-1, cx));
        assert!(chat.pick(None, window, cx));
    });
    fixture.chat.read_with(cx, |chat, cx| {
        assert_eq!(chat.attached, [fixture.folder.join("chapters/one.tex")]);
        assert_eq!(
            chat.input.read(cx).value(),
            "Mail me@home, then compare @tex, "
        );
        assert!(chat.picking.is_none());
    });
    // Without a list, picking does nothing, so Enter sends.
    fixture.update(cx, |chat, window, cx| {
        assert!(!chat.move_pick(1, cx));
        assert!(!chat.pick(None, window, cx));
        chat.send(window, cx);
    });
    let prompt = fixture.receive()["params"]["prompt"].clone();
    let names: Vec<_> = prompt
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|it| it["name"].as_str())
        .collect();
    // Named as the system writes paths.
    let chapter = Path::new("chapters").join("one.tex");
    assert_eq!(names, ["a.txt", chapter.to_str().unwrap()]);
}

#[gpui_kit::test]
fn pictures_are_shown_to_agents_that_see(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let picture = fixture.folder.join("plot.png");
    fs::write(&picture, [137, 80, 78, 71]).unwrap();
    let large = fixture.folder.join("scan.jpg");
    fs::write(&large, vec![0; (5 << 20) + 1]).unwrap();
    let mut turn = 2;
    let mut ask = |takes_images: bool, cx: &mut TestAppContext| {
        fixture.send(
            json!({ "id": turn, "result": { "stopReason": "end_turn" } }),
            cx,
        );
        turn += 1;
        fixture.update(cx, |chat, window, cx| {
            chat.takes_images = takes_images;
            chat.attach(&[picture.clone(), large.clone()], cx);
            chat.input
                .update(cx, |input, cx| input.set_value("Look", window, cx));
            chat.send(window, cx);
        });
        let prompt = fixture.receive()["params"]["prompt"].clone();
        let kinds: Vec<_> = prompt
            .as_array()
            .unwrap()
            .iter()
            .map(|it| it["type"].as_str().unwrap().to_string())
            .collect();
        (kinds, prompt)
    };

    let (kinds, prompt) = ask(true, cx);
    assert_eq!(
        kinds,
        ["text", "resource_link", "text", "image", "resource_link"]
    );
    assert_eq!(prompt[3]["mimeType"], "image/png");
    assert_eq!(prompt[3]["data"], "iVBORw==");
    let address = url::Url::from_file_path(&picture).unwrap();
    assert_eq!(prompt[3]["uri"], address.as_str());

    // Agents that cannot see get the file, as for any other.
    let (kinds, _) = ask(false, cx);
    assert_eq!(
        kinds,
        [
            "text",
            "resource_link",
            "text",
            "resource_link",
            "resource_link"
        ]
    );
}

#[gpui_kit::test]
fn a_pasted_picture_goes_with_the_next_message(cx: &mut TestAppContext) {
    use gpui_kit::{ClipboardItem, Image, ImageFormat};

    let fixture = Fixture::new(cx);
    fixture.send(
        json!({ "id": 2, "result": { "stopReason": "end_turn" } }),
        cx,
    );
    let png = vec![137, 80, 78, 71, 1, 2, 3];
    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
        ImageFormat::Png,
        png.clone(),
    )));
    fixture.update(cx, |chat, _, cx| {
        chat.takes_images = true;
        assert!(chat.paste_files(cx));
    });
    let attached = fixture.chat.read_with(cx, |chat, cx| {
        assert_eq!(chat.input.read(cx).value(), "", "no text pasted");
        chat.attached.clone()
    });
    assert_eq!(attached.len(), 1);
    assert_eq!(fs::read(&attached[0]).unwrap(), png);

    // Text is left to the input.
    cx.write_to_clipboard(ClipboardItem::new_string("words".into()));
    fixture.update(cx, |chat, window, cx| {
        assert!(!chat.paste_files(cx));
        assert_eq!(chat.attached.len(), 1);
        chat.input
            .update(cx, |input, cx| input.set_value("Look at this", window, cx));
        chat.send(window, cx);
    });
    let prompt = fixture.receive()["params"]["prompt"].clone();
    let image = prompt
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["type"] == "image")
        .cloned()
        .unwrap();
    assert_eq!(image["mimeType"], "image/png");
}
