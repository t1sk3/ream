//! Logging in with a terminal. Stand-ins play the terminal and the agent:
//! a test never opens a real one.

#[cfg(unix)]
use std::time::{Duration, Instant};

use ream_agents::protocol::AuthMethodTerminal;

use super::*;
use crate::{chat::login::InTerminal, terminal::Terminal};

fn method(argument: &str) -> AuthMethodTerminal {
    let mut method = AuthMethodTerminal::new("setup", "Log in with a browser");
    method.args = vec![argument.into()];
    method
}

/// Lets the agent of the fixture ask for a login.
fn ask_for_login(fixture: &Fixture, program: PathBuf, argument: &str, cx: &mut TestAppContext) {
    let command = Command {
        name: "Stand-in".into(),
        program,
        arguments: vec!["--acp".into()],
        environment: Default::default(),
    };
    let methods = vec![AuthMethod::Terminal(method(argument))];
    fixture.update(cx, |chat, window, cx| {
        assert_eq!(chat.terminal, None);
        chat.choice = Some(Choice::Command(command.clone()));
        chat.command = Some(command);
        chat.login_methods = methods;
        chat.open_session(window, cx);
    });
    let cancel = fixture.receive();
    assert_eq!(cancel["method"], "session/cancel");
    let request = fixture.receive();
    assert_eq!(request["method"], "session/new");
    let error = json!({ "code": -32000, "message": "Authentication required" });
    fixture.send(json!({ "id": request["id"], "error": error }), cx);
    let asks = |chat: &Chat, _: &App| matches!(chat.state, State::Login(_));
    assert!(fixture.chat.read_with(cx, asks));
}

fn shown(fixture: &Fixture, cx: &mut TestAppContext) -> Option<String> {
    let line = |chat: &Chat, _: &App| chat.in_terminal.as_ref().map(InTerminal::line);
    fixture.chat.read_with(cx, line)
}

#[gpui_kit::test]
fn a_command_that_cannot_be_looked_over_is_refused(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    ask_for_login(&fixture, "/agent".into(), "a\u{1b}[2K", cx);
    fixture.update(cx, |chat, _, cx| chat.show_login(&method("a\u{1b}[2K"), cx));
    assert_eq!(shown(&fixture, cx), None);
    let problem = fixture.chat.read_with(cx, |chat, _| chat.problem.clone());
    assert!(
        problem.starts_with("Ream does not run this login"),
        "{problem}"
    );
}

#[gpui_kit::test]
fn without_a_terminal_the_command_can_be_copied(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    ask_for_login(&fixture, "/agent".into(), "--login", cx);
    fixture.update(cx, |chat, _, cx| chat.show_login(&method("--login"), cx));
    let line = shown(&fixture, cx).unwrap();
    assert!(line.contains("--acp") && line.contains("--login"), "{line}");
    fixture.update(cx, |chat, _, cx| chat.copy_login(cx));
    let copied = cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied, Some(line));

    // One that does not start leaves the command to copy as well.
    let missing = Terminal::Program("/no/such/terminal".into(), Vec::new());
    fixture.update(cx, |chat, _, cx| {
        chat.terminal = Some(missing);
        chat.open_terminal(cx);
    });
    assert!(shown(&fixture, cx).is_some());
    fixture.chat.read_with(cx, |chat, _| {
        assert_eq!(chat.terminal, None);
        assert!(chat.problem.contains("terminal"), "{}", chat.problem);
    });
}

/// The agent that waits for a login gets another request, as nothing was run.
#[gpui_kit::test]
fn trying_again_without_a_terminal_asks_the_same_agent(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    ask_for_login(&fixture, "/agent".into(), "--login", cx);
    fixture.update(cx, |chat, window, cx| {
        chat.show_login(&method("--login"), cx);
        chat.try_again(window, cx);
    });
    assert_eq!(shown(&fixture, cx), None);
    assert_eq!(fixture.receive()["method"], "session/new");
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_login_runs_after_a_click_and_the_agent_starts_anew(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;

    let fixture = Fixture::new(cx);
    let folder = fixture.folder.parent().unwrap().to_owned();
    let program = |name: &str, text: &str| {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    // Writes a line each time that it starts.
    let agent = program("agent", "echo \"$*\" >> \"$(dirname \"$0\")/runs\"");
    let terminal = program("terminal", "\"$@\" < /dev/null > /dev/null");
    let runs = || fs::read_to_string(folder.join("runs")).unwrap_or_default();
    // It runs on its own, so this waits as long as it takes.
    let wait_for = |expected: &str| {
        let end = Instant::now() + Duration::from_secs(60);
        while runs() != expected {
            assert!(Instant::now() < end, "{}", runs());
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    ask_for_login(&fixture, agent, "--login", cx);
    fixture.update(cx, |chat, _, cx| {
        chat.terminal = Some(Terminal::Program(terminal, Vec::new()));
        chat.show_login(&method("--login"), cx);
    });
    assert!(
        shown(&fixture, cx)
            .unwrap()
            .ends_with("agent --acp --login")
    );
    assert_eq!(runs(), "");
    fixture.update(cx, |chat, _, cx| chat.open_terminal(cx));
    wait_for("--acp --login\n");

    // It starts the agent, here one that is gone: a real one would answer
    // from a thread, whenever it likes.
    fixture.update(cx, |chat, window, cx| {
        let Some(Choice::Command(command)) = &mut chat.choice else {
            panic!("no command");
        };
        command.program = "/no/such/agent".into();
        chat.try_again(window, cx);
        assert!(chat.agent.is_none());
        assert!(chat.problem.contains("/no/such/agent"), "{}", chat.problem);
    });
    assert_eq!(shown(&fixture, cx), None);
}
