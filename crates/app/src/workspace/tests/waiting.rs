//! A guest whose copy goes on with the host's whenever both have it open.
//! Host and guest are two windows here, with a store each, and meet over the
//! network of this computer.

use std::{fs, path::PathBuf, time::Duration};

use gpui_kit::{AppContext as _, Entity, TestAppContext, test::TestWindowExt as _};
use ream_collab::{Event, Message, Role};

use super::{
    Fixture, Root, Start, Workspace,
    again::{Shared, is_live},
};
use crate::{
    session::{Door, Session, membership_of},
    settings::Settings,
};

struct Pair {
    host: Shared,
    guest: Fixture,
    /// Of the guest's Ream.
    data: tempfile::TempDir,
    /// The guest's copy.
    copy: PathBuf,
}

fn session(fixture: &Fixture, cx: &TestAppContext) -> Option<Entity<Session>> {
    fixture.workspace.read_with(cx, |this, _| {
        this.sharing.session.as_ref().map(|it| it.session.clone())
    })
}

fn wait(cx: &mut TestAppContext, what: &str, done: impl Fn(&TestAppContext) -> bool) {
    for _ in 0..3000 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no {what}");
}

impl Pair {
    /// Someone shares a project, and someone else has joined it.
    fn new(files: &[(&str, &str)], cx: &mut TestAppContext) -> Self {
        let host = Shared::new(cx);
        for (name, text) in files {
            let file = host.root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let data = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let start = Start::Folder(folder.path().to_path_buf());
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Workspace::new(start, Vec::new(), window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        let guest = Fixture {
            folder,
            window: window.into(),
            workspace: workspace.unwrap(),
        };
        guest.update(cx, |this, _, _| {
            this.sharing.store = data.path().join("sessions");
        });
        host.share(cx);
        let mut this = Self {
            host,
            guest,
            data,
            copy: PathBuf::new(),
        };
        this.join(cx);
        this.host_admits(cx);
        this.wait_until_together(cx);
        let folder = |it: &Workspace| it.folder.clone().unwrap();
        this.copy = this.guest.workspace.read_with(cx, |it, _| folder(it));
        this
    }

    /// By hand, with the invite that the host has now.
    fn join(&self, cx: &mut TestAppContext) {
        let at_host = session(&self.host.fixture, cx).unwrap();
        let invite = at_host.read_with(cx, |it, _| it.invite().unwrap().to_string());
        self.guest.update(cx, |this, window, cx| {
            this.join_project(&Door::Invite(invite), "Bob", window, cx)
                .unwrap();
        });
    }

    fn asking(&self, cx: &TestAppContext) -> Option<u64> {
        let session = session(&self.host.fixture, cx)?;
        session.read_with(cx, |it, _| it.asking().first().map(|it| it.id))
    }

    fn host_admits(&self, cx: &mut TestAppContext) {
        wait(cx, "question", |cx| self.asking(cx).is_some());
        let peer = self.asking(cx).unwrap();
        let session = session(&self.host.fixture, cx).unwrap();
        session.update(cx, |it, cx| it.admit(peer, Role::Editor, cx));
    }

    fn is_guest_live(&self, cx: &TestAppContext) -> bool {
        self.guest.workspace.read_with(cx, is_live)
    }

    fn wait_until_together(&self, cx: &mut TestAppContext) {
        wait(cx, "meeting", |cx| {
            let host = session(&self.host.fixture, cx);
            let people = host.map_or(0, |it| it.read_with(cx, |it, _| it.people().len()));
            people == 2 && self.is_guest_live(cx)
        });
    }

    fn wait_until_apart(&self, cx: &mut TestAppContext) {
        wait(cx, "end", |cx| session(&self.guest, cx).is_none());
    }

    fn guest_opens(&self, folder: PathBuf, cx: &mut TestAppContext) {
        self.guest
            .update(cx, |this, window, cx| this.open_folder(folder, window, cx));
    }

    fn guest_leaves_folder(&self, cx: &mut TestAppContext) {
        self.guest_opens(self.guest.folder.path().to_path_buf(), cx);
        assert!(session(&self.guest, cx).is_none());
    }

    fn look_now(&self, cx: &mut TestAppContext) {
        self.guest
            .update(cx, |this, window, cx| this.look_now(window, cx));
    }

    /// Whether Ream looks for the host by itself, now or after a pause.
    fn is_guest_waiting(&self, cx: &TestAppContext) -> bool {
        self.guest
            .workspace
            .read_with(cx, |this, _| this.sharing.returning.is_some())
    }

    fn remembers_host(&self) -> bool {
        membership_of(&self.data.path().join("sessions"), &self.copy).is_some()
    }

    fn status(&self, cx: &TestAppContext) -> String {
        self.guest
            .workspace
            .read_with(cx, |this, _| this.status.to_string())
    }

    fn wait_for_file(&self, at_host: bool, name: &str, text: &str, cx: &mut TestAppContext) {
        let root = if at_host { &self.host.root } else { &self.copy };
        let file = root.join(name);
        for _ in 0..3000 {
            // Files are written after a short pause.
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            if fs::read_to_string(&file).is_ok_and(|it| it == text) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{name} is {:?}", fs::read_to_string(&file));
    }
}

#[gpui_kit::test]
fn both_come_back_in_either_order(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    assert!(pair.remembers_host());

    // The host goes and comes back, and the guest stays.
    pair.host.close(cx);
    pair.wait_until_apart(cx);
    assert!(pair.is_guest_waiting(cx));
    pair.host.open(cx);
    pair.host.wait(cx, "session", is_live);
    pair.look_now(cx);
    pair.wait_until_together(cx);

    // Both go, and the guest is first to return.
    pair.host.close(cx);
    pair.wait_until_apart(cx);
    pair.guest_leaves_folder(cx);
    fs::write(pair.host.root.join("a.txt"), "one, and more").unwrap();
    pair.guest_opens(pair.copy.clone(), cx);
    assert!(session(&pair.guest, cx).is_some());
    assert!(!pair.is_guest_live(cx));
    pair.host.open(cx);
    pair.wait_until_together(cx);
    pair.wait_for_file(false, "a.txt", "one, and more", cx);

    // Now the host is first. Nobody was asked again.
    pair.guest_leaves_folder(cx);
    fs::write(pair.copy.join("a.txt"), "one, and much more").unwrap();
    pair.guest_opens(pair.copy.clone(), cx);
    pair.wait_until_together(cx);
    pair.wait_for_file(true, "a.txt", "one, and much more", cx);
}

#[gpui_kit::test]
fn coming_back_leaves_the_guest_at_work(cx: &mut TestAppContext) {
    let pair = Pair::new(&[("b.txt", "first\nsecond\n"), ("c.txt", "c")], cx);
    let open = |name: &str, cx: &mut TestAppContext| {
        let path = pair.copy.join(name);
        pair.guest
            .update(cx, |this, window, cx| this.open_path(&path, window, cx));
    };
    open("c.txt", cx);
    open("b.txt", cx);
    pair.host.close(cx);
    pair.wait_until_apart(cx);

    let editor = pair.guest.workspace.read_with(cx, |this, cx| {
        this.active_document().unwrap().read(cx).editor.clone()
    });
    pair.guest.update(cx, |_, window, cx| {
        editor.update(cx, |it, cx| it.go_to_offset("first\nsec".len(), window, cx));
    });
    pair.guest.type_text("X", cx);
    fs::write(pair.host.root.join("b.txt"), "new\nfirst\nsecond\n").unwrap();
    pair.host.open(cx);
    pair.host.wait(cx, "session", is_live);
    // Letting LaTeX run programs is asked for again once others are back, and
    // not before.
    let trusts = |cx: &gpui_kit::App| cx.global::<Settings>().shared_shell_escape;
    pair.guest.update(cx, |this, window, cx| {
        Settings::update(cx, |it| it.shared_shell_escape = true);
        this.open_sharing(window, cx);
        this.look_now(window, cx);
        assert!(trusts(cx));
    });
    pair.wait_until_together(cx);
    pair.wait_for_file(true, "b.txt", "new\nfirst\nsecXond\n", cx);
    let (text, caret) = editor.read_with(cx, |it, cx| (it.text(), it.caret(cx).0));
    assert_eq!(text, "new\nfirst\nsecXond\n");
    assert_eq!(caret, "new\nfirst\nsecX".len());
    assert_eq!(pair.guest.tabs(cx), ["c.txt", "b.txt"]);
    pair.guest.update(cx, |this, window, cx| {
        assert_eq!(this.tabs.active, 1);
        assert_eq!(this.folder.as_ref(), Some(&pair.copy));
        assert!(gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ));
    });
    assert!(!cx.update(|cx| trusts(cx)));
}

#[gpui_kit::test]
fn what_both_did_apart_is_merged(cx: &mut TestAppContext) {
    let files = [
        ("parts/one.txt", "1"),
        ("figures/two.txt", "2"),
        ("kept.txt", "old"),
    ];
    let pair = Pair::new(&files, cx);
    let path = pair.copy.join("parts/one.txt");
    pair.guest
        .update(cx, |this, window, cx| this.open_path(&path, window, cx));
    pair.guest_leaves_folder(cx);
    pair.host.close(cx);

    // Each renames a folder, and one deletes what the other changes.
    fs::rename(
        pair.host.root.join("parts"),
        pair.host.root.join("chapters"),
    )
    .unwrap();
    fs::rename(pair.copy.join("figures"), pair.copy.join("images")).unwrap();
    fs::remove_file(pair.host.root.join("kept.txt")).unwrap();
    fs::write(pair.copy.join("kept.txt"), "old, but changed").unwrap();

    pair.host.open(cx);
    pair.guest_opens(pair.copy.clone(), cx);
    pair.wait_until_together(cx);
    for at_host in [true, false] {
        pair.wait_for_file(at_host, "chapters/one.txt", "1", cx);
        pair.wait_for_file(at_host, "images/two.txt", "2", cx);
        pair.wait_for_file(at_host, "kept.txt", "old, but changed", cx);
    }
    for root in [&pair.host.root, &pair.copy] {
        assert!(!root.join("parts/one.txt").exists());
        assert!(!root.join("figures/two.txt").exists());
    }
}

/// The guest does not look for the host any more, also when the project is
/// opened again, and says so.
fn assert_over(pair: &Pair, reason: &str, cx: &mut TestAppContext) {
    pair.wait_until_apart(cx);
    assert!(pair.status(cx).contains(reason), "{}", pair.status(cx));
    assert!(!pair.is_guest_waiting(cx) && !pair.remembers_host());
    cx.executor().advance_clock(Duration::from_secs(1000));
    cx.run_until_parked();
    assert!(session(&pair.guest, cx).is_none());
    pair.guest_leaves_folder(cx);
    pair.guest_opens(pair.copy.clone(), cx);
    assert!(session(&pair.guest, cx).is_none());
}

#[gpui_kit::test]
fn a_removed_guest_stops_looking(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    let at_host = session(&pair.host.fixture, cx).unwrap();
    at_host.update(cx, |it, cx| {
        let guest = it.people().iter().find(|it| it.id != 0).unwrap().id;
        it.remove(guest, cx);
    });
    assert_over(&pair, "removed you", cx);
}

#[gpui_kit::test]
fn a_guest_removed_while_away_stops_looking(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.guest_leaves_folder(cx);
    let at_host = session(&pair.host.fixture, cx).unwrap();
    wait(cx, "absence", |cx| {
        at_host.read_with(cx, |it, _| it.people().len() == 1)
    });
    at_host.update(cx, |it, cx| {
        let key = it.away().first().unwrap().key;
        it.remove_known(key, cx);
    });
    pair.guest_opens(pair.copy.clone(), cx);
    // The answer may be there already, and says that Ream did look.
    assert_over(&pair, "does not look for the host", cx);
}

#[gpui_kit::test]
fn a_new_invite_ends_looking_with_the_old_one(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.guest_leaves_folder(cx);
    let at_host = session(&pair.host.fixture, cx).unwrap();
    at_host.update(cx, |it, cx| it.renew_invite(cx)).unwrap();
    cx.run_until_parked();
    pair.guest_opens(pair.copy.clone(), cx);
    assert_over(&pair, "no longer valid", cx);

    // The new one brings them back.
    pair.join(cx);
    wait(cx, "return", |cx| {
        pair.asking(cx).is_some() || pair.is_guest_live(cx)
    });
    if pair.asking(cx).is_some() {
        pair.host_admits(cx);
    }
    pair.wait_until_together(cx);
    assert!(pair.remembers_host());
}

#[gpui_kit::test]
fn a_guest_hears_that_sharing_stopped(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.host
        .fixture
        .update(cx, |this, _, cx| this.stop_sharing(cx));
    assert_over(&pair, "stopped sharing", cx);
}

#[gpui_kit::test]
fn a_host_that_never_returns_is_looked_for_less_and_less(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.host.close(cx);
    pair.wait_until_apart(cx);
    assert!(pair.status(cx).starts_with("Waiting for the host."));
    let label = pair
        .guest
        .workspace
        .read_with(cx, |it, _| it.waiting_label());
    assert!(label.contains("just now"), "{label}");

    // The window with the choices can be drawn while nobody is there.
    pair.guest.update(cx, |this, window, cx| {
        assert!(this.render_look_now(cx).is_some());
        this.open_sharing(window, cx);
    });
    cx.update_window(pair.guest.window, |_, window, cx| window.render_frame(cx))
        .unwrap();

    // The guest's own work goes on meanwhile, and its messages stay.
    pair.guest
        .update(cx, |this, _, _| this.status = "Saved".into());
    let fail = |cx: &mut TestAppContext| {
        let looking = session(&pair.guest, cx).expect("nobody looks");
        pair.guest.update(cx, |_, _, cx| {
            looking.update(cx, |it, cx| it.end("no host".into(), cx));
        });
    };
    let mut pauses = Vec::new();
    for _ in 0..12 {
        let mut seconds = 0;
        while session(&pair.guest, cx).is_none() {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            seconds += 1;
            assert!(seconds < 400);
        }
        pauses.push(seconds);
        fail(cx);
        if pauses.len() == 1 {
            // That was another reason than before.
            assert!(pair.status(cx).contains("no host"));
            pair.guest
                .update(cx, |this, _, _| this.status = "Saved".into());
        } else {
            assert_eq!(pair.status(cx), "Saved");
        }
    }
    assert!(pauses[0] <= 8, "{pauses:?}");
    assert!(pauses[11] >= 225, "{pauses:?}");
    assert!(pair.remembers_host());

    // One click looks at once.
    pair.look_now(cx);
    assert!(session(&pair.guest, cx).is_some());
}

#[gpui_kit::test]
fn a_guest_can_go_on_by_hand_only(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    let at_guest = session(&pair.guest, cx).unwrap();
    assert_eq!(at_guest.read_with(cx, |it, _| it.is_going_on()), Some(true));
    at_guest.update(cx, |it, cx| it.set_going_on(false, cx));
    pair.guest_leaves_folder(cx);
    pair.guest_opens(pair.copy.clone(), cx);
    assert!(session(&pair.guest, cx).is_none() && !pair.is_guest_waiting(cx));

    // One time, which does not turn it on.
    pair.look_now(cx);
    pair.wait_until_together(cx);
    pair.host.close(cx);
    pair.wait_until_apart(cx);
    assert!(!pair.is_guest_waiting(cx));

    // Leaving ends it for good.
    pair.guest.update(cx, |this, window, cx| {
        this.set_going_on(true, window, cx);
        assert!(this.sharing.session.is_some());
        this.stop_sharing(cx);
    });
    assert!(!pair.remembers_host() && !pair.is_guest_waiting(cx));
}

#[gpui_kit::test]
fn another_project_of_the_host_is_not_for_this_folder(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.guest_leaves_folder(cx);
    // It has an invite of its own.
    pair.host.close(cx);
    pair.host.share(cx);
    pair.guest_opens(pair.copy.clone(), cx);
    pair.wait_until_apart(cx);
    assert!(
        pair.status(cx).contains("another project"),
        "{}",
        pair.status(cx)
    );
    // They may come back to this one.
    assert!(pair.is_guest_waiting(cx) && pair.remembers_host());
    assert_eq!(pair.asking(cx), None);
    // And do, once the host has it open.
    pair.host.open(cx);
    pair.host.wait(cx, "session", is_live);
    pair.look_now(cx);
    pair.wait_until_together(cx);
}

#[gpui_kit::test]
fn a_guest_who_shares_the_copy_waits_for_nobody(cx: &mut TestAppContext) {
    let pair = Pair::new(&[], cx);
    pair.guest_leaves_folder(cx);
    pair.host.close(cx);
    pair.guest_opens(pair.copy.clone(), cx);
    pair.guest.update(cx, |this, window, cx| {
        this.end_session(cx);
        let setup = this.setup("Bob", false);
        this.share_with(setup, ream_collab::Reach::LocalNetwork, window, cx)
            .unwrap();
    });
    assert!(!pair.remembers_host());
}

/// A latexmk that writes down how it was called.
fn latexmk_that_notes_calls() -> tempfile::TempDir {
    const SOURCE: &str = r#"
        use std::{env, fs::OpenOptions, io::Write};
        fn main() {
            let call: Vec<_> = env::args().skip(1).collect();
            let mut calls = OpenOptions::new().create(true).append(true).open("calls").unwrap();
            writeln!(calls, "{}", call.join(" ")).unwrap();
        }
    "#;
    compiled("latexmk", SOURCE)
}

/// A folder with a program of this name. A real one, as Windows starts no
/// scripts under such a name.
pub(super) fn compiled(name: &str, code: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join(format!("{name}.rs"));
    fs::write(&source, code).unwrap();
    let program = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = std::process::Command::new(compiler)
        .arg(&source)
        .arg("-o")
        .arg(folder.path().join(program))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    folder
}

/// Before the first of the others' files, and also for a build that started
/// while the user was alone.
#[gpui_kit::test]
fn nothing_of_others_is_built_with_what_was_allowed_alone(cx: &mut TestAppContext) {
    let programs = latexmk_that_notes_calls();
    let guest = Fixture::new(&[("main.tex", "\\documentclass{article}")], cx);
    let root = guest.folder.path().canonicalize().unwrap();
    let tools = cx.update(|cx| crate::tools::Tools::shared(cx));
    tools.update(cx, |it, cx| {
        it.use_latex_folder(programs.path().to_str().unwrap(), cx);
    });
    cx.update(|cx| {
        Settings::update(cx, |it| it.shared_shell_escape = true);
        Workspace::mark_shared(&root, cx);
    });
    let is_allowed =
        |cx: &mut TestAppContext| cx.update(|cx| cx.global::<Settings>().shared_shell_escape);
    let calls = || fs::read_to_string(root.join("calls")).unwrap_or_default();
    guest.open("main.tex", cx);
    guest.update(cx, |this, window, cx| this.build_now(window, cx));
    guest.finish_build(cx);
    assert!(calls().contains("=-shell-escape"), "{}", calls());
    fs::remove_file(root.join("calls")).unwrap();

    // Looking for the host changes nothing.
    let place = tempfile::tempdir().unwrap();
    let session = guest.update(cx, |this, window, cx| {
        let session = cx.new(|_| Session::offline_guest(place.path()).by_itself());
        this.use_session(session.clone(), window, cx);
        session
    });
    assert!(is_allowed(cx));

    // A build is about to run when the host lets us in.
    guest.update(cx, |this, window, cx| {
        this.build_now(window, cx);
        let welcome = Message::Welcome {
            project: "Thesis".into(),
            id: [7; 16],
            you: 3,
            main: None,
            role: Role::Editor,
            is_server: false,
        };
        let event = Event::Message {
            from: 0,
            message: welcome,
        };
        session.update(cx, |it, cx| it.deliver(event, window, cx));
    });
    assert!(!is_allowed(cx));
    guest.finish_build(cx);
    assert!(!calls().contains("=-shell-escape"), "{}", calls());
    // It started over without, and is not left waiting.
    guest.workspace.read_with(cx, |this, cx| {
        let previews: Vec<_> = this.previews.all().collect();
        assert!(!previews.is_empty());
        assert!(previews.iter().all(|it| !it.read(cx).is_busy));
    });
}
