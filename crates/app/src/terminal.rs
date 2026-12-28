//! Runs the login of an agent in the terminal of the system.
//!
//! The arguments and variables come from the agent, so they are not trusted:
//! people see the whole command first, and it is passed on as a list. Only
//! macOS takes a text, a small script, in which every part is quoted.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
};

use anyhow::{Context as _, Result, ensure};
use ream_agents::{Command, protocol::AuthMethodTerminal};

/// More than this cannot be looked over before it runs.
const MAX_LENGTH: usize = 4000;

/// Keeps the window open at the end, so that an error can be read. After it
/// come what to say then, and the program with its arguments, as they are.
const THEN_WAIT: &str = r#"good=$0; bad=$1; shift; "$@"; code=$?; echo; if [ "$code" -eq 0 ]; then echo "$good"; else echo "$bad"; fi; read -r _"#;

/// Terminals for Linux, and what stands between them and a program with its
/// arguments. Those that only take one line for a shell are left out.
const TERMINALS: &[(&str, &[&str])] = &[
    // What the user chose, on systems that have this.
    ("xdg-terminal-exec", &[]),
    ("ptyxis", &["--new-window", "--"]),
    ("kgx", &["--"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("mate-terminal", &["-x"]),
    ("ghostty", &["-e"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("wezterm", &["start", "--"]),
    ("foot", &[]),
    ("xterm", &["-e"]),
];

/// The command with which an agent lets people log in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    program: PathBuf,
    arguments: Vec<String>,
    environment: BTreeMap<String, String>,
}

impl Login {
    /// The program is the one that Ream starts for this agent; the agent only
    /// adds arguments and variables.
    pub fn new(command: &Command, method: &AuthMethodTerminal) -> Result<Self> {
        let mut environment = command.environment.clone();
        environment.extend(method.env.clone());
        let login = Self {
            program: command.program.clone(),
            arguments: [&command.arguments[..], &method.args].concat(),
            environment,
        };
        let program = login.program.to_str().context(tr!(
            "the path of the program has characters that cannot be shown"
        ))?;
        let names = login.environment.keys().map(String::as_str);
        let values = login.environment.values().map(String::as_str);
        let arguments = login.arguments.iter().map(String::as_str);
        let mut all = names
            .clone()
            .chain(values)
            .chain(arguments)
            .chain(std::iter::once(program));
        ensure!(
            !all.any(|it| it.chars().any(is_unseen)),
            tr!("the command has characters that cannot be shown")
        );
        let is_name = |name: &str| {
            !name.starts_with(|it: char| it.is_ascii_digit())
                && !name.is_empty()
                && name
                    .bytes()
                    .all(|it| it.is_ascii_alphanumeric() || it == b'_')
        };
        // Windows itself has some with brackets, but none that an agent sets.
        ensure!(
            names.clone().all(is_name),
            tr!("the command sets a variable with a name that is not allowed")
        );
        ensure!(
            login.line().chars().count() <= MAX_LENGTH,
            tr!("the command is too long to look over")
        );
        Ok(login)
    }

    /// The whole command, to look at and to paste: for the shells of Linux
    /// and macOS, or for PowerShell on Windows.
    pub fn line(&self) -> String {
        if cfg!(windows) {
            self.powershell_line()
        } else {
            self.shell_line()
        }
    }

    fn shell_line(&self) -> String {
        let variables = self.environment.iter();
        let variables = variables.map(|(name, value)| format!("{name}={}", quoted(value)));
        let program = quoted(&self.program.to_string_lossy());
        let arguments = self.arguments.iter().map(|it| quoted(it));
        let parts = variables.chain([program]).chain(arguments);
        parts.collect::<Vec<_>>().join(" ")
    }

    fn powershell_line(&self) -> String {
        let variables = self.environment.iter();
        let variables =
            variables.map(|(name, value)| format!("$env:{name}={};", powershell_quoted(value)));
        let program = format!("& {}", powershell_quoted(&self.program.to_string_lossy()));
        let arguments = self.arguments.iter().map(|it| powershell_quoted(it));
        let parts = variables.chain([program]).chain(arguments);
        parts.collect::<Vec<_>>().join(" ")
    }
}

/// Control characters, and those that turn or hide the text around them, so
/// that a command would look like another one.
fn is_unseen(letter: char) -> bool {
    letter.is_control()
        || matches!(
            letter,
            '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{2028}' | '\u{2029}'
                | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}'
        )
}

/// One word for a POSIX shell.
fn quoted(text: &str) -> String {
    let is_plain = |it: u8| it.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&it);
    if !text.is_empty() && text.bytes().all(is_plain) {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// One value for PowerShell, which also ends a text at curly quotes.
fn powershell_quoted(text: &str) -> String {
    let mut quoted = String::from("'");
    for letter in text.chars() {
        quoted.push(letter);
        if matches!(letter, '\'' | '\u{2018}'..='\u{201b}') {
            quoted.push(letter);
        }
    }
    quoted + "'"
}

/// How to open a terminal here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Terminal {
    /// This program, with these arguments before the command.
    Program(PathBuf, Vec<String>),
    /// This program opens a file with a script, as `open` does on macOS.
    Script(PathBuf),
    /// The system gives a program that starts a window of its own.
    Console,
}

impl Terminal {
    /// `None` if there is none that Ream knows.
    pub fn find() -> Option<Self> {
        if cfg!(windows) {
            return Some(Self::Console);
        }
        if cfg!(target_os = "macos") {
            return Some(Self::Script("/usr/bin/open".into()));
        }
        // In these, programs of the system are out of reach.
        let is_closed_in = Path::new("/.flatpak-info").exists() || env::var_os("SNAP").is_some();
        if is_closed_in {
            return None;
        }
        let path = env::var_os("PATH").unwrap_or_default();
        let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self::on_path(env::split_paths(&path), &desktop)
    }

    fn on_path(folders: impl Iterator<Item = PathBuf>, desktop: &str) -> Option<Self> {
        // A relative entry could start a program from the project.
        let folders: Vec<_> = folders.filter(|it| it.is_absolute()).collect();
        let mut terminals: Vec<_> = TERMINALS.iter().collect();
        // The one of the desktop comes before others that are installed.
        let own = match desktop.to_lowercase() {
            it if it.contains("kde") => "konsole",
            it if it.contains("xfce") => "xfce4-terminal",
            it if it.contains("mate") => "mate-terminal",
            _ => "",
        };
        terminals.sort_by_key(|(name, _)| (*name != "xdg-terminal-exec", *name != own));
        terminals.into_iter().find_map(|(name, before)| {
            let programs = folders.iter().map(|it| it.join(name));
            let program = programs.into_iter().find(|it| it.is_file())?;
            let before = before.iter().map(|it| (*it).to_owned()).collect();
            Some(Self::Program(program, before))
        })
    }

    /// Opens a window that runs the command. It starts in the home folder: a
    /// project from others could bring settings for the program.
    pub fn open(&self, login: &Login) -> Result<()> {
        let mut process = match self {
            Self::Program(program, before) => {
                let mut process = Process::new(program);
                process.args(before).args(kept_open(login));
                process
            }
            Self::Script(program) => {
                let mut process = Process::new(program);
                process.arg(write_script(login)?);
                process
            }
            Self::Console => {
                let mut process = Process::new(&login.program);
                process.args(&login.arguments).envs(&login.environment);
                #[cfg(windows)]
                std::os::windows::process::CommandExt::creation_flags(&mut process, 0x10); // a new console
                process
            }
        };
        if let Some(home) = dirs::home_dir().filter(|it| it.is_dir()) {
            process.current_dir(home);
        }
        if !matches!(self, Self::Console) {
            process.stdin(Stdio::null());
        }
        let mut child = process.spawn()?;
        // Nobody else asks how it ended.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

/// The command as a list, in a window that waits at the end. Some terminals
/// run it in a program that was open already, without our variables, so
/// `env` sets them.
fn kept_open(login: &Login) -> Vec<OsString> {
    let mut all: Vec<OsString> = Vec::new();
    if !login.environment.is_empty() {
        all.push("/usr/bin/env".into());
        let variables = login.environment.iter();
        all.extend(variables.map(|(name, value)| format!("{name}={value}").into()));
    }
    all.extend(["/bin/sh".into(), "-c".into(), THEN_WAIT.into()]);
    all.push(tr!("It is finished. Press Enter to close this window.").into());
    all.push(tr!("It ended with an error. Press Enter to close this window.").into());
    all.push(login.program.clone().into());
    all.extend(login.arguments.iter().map(Into::into));
    all
}

/// A script that removes itself, in a folder that only the user can read.
fn write_script(login: &Login) -> Result<PathBuf> {
    let folder = ream_typeset::scratch::new_folder("login-")?.keep();
    let path = folder.join("Log in.command");
    fs::write(&path, script(login))?;
    make_executable(&path)?;
    Ok(path)
}

fn script(login: &Login) -> String {
    let words = kept_open(login);
    let words = words.iter().map(|it| quoted(&it.to_string_lossy()));
    let line = words.collect::<Vec<_>>().join(" ");
    format!("#!/bin/sh\nrm -f -- \"$0\"\ncd || exit\nclear\nexec {line}\n")
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(program: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<Login> {
        let command = Command {
            name: "Agent".into(),
            program: program.into(),
            arguments: vec!["--base".into()],
            environment: BTreeMap::from([("KEPT".into(), "1".into()), ("BOTH".into(), "a".into())]),
        };
        let mut method = AuthMethodTerminal::new("setup", "Log in");
        method.args = args.iter().map(|it| (*it).into()).collect();
        method.env = env
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect();
        Login::new(&command, &method)
    }

    #[test]
    fn the_whole_command_is_shown() {
        let it = login(
            Path::new("/a b/agent"),
            &["--login", "it's; rm $HOME"],
            &[("BOTH", "b")],
        );
        let it = it.unwrap();
        assert_eq!(
            it.shell_line(),
            r"BOTH=b KEPT=1 '/a b/agent' --base --login 'it'\''s; rm $HOME'"
        );
        assert_eq!(
            it.powershell_line(),
            "$env:BOTH='b'; $env:KEPT='1'; & '/a b/agent' '--base' '--login' 'it''s; rm $HOME'"
        );
        assert_eq!(powershell_quoted("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
        assert_eq!(quoted(""), "''");
        assert_eq!(quoted("~"), "'~'");
    }

    #[test]
    fn what_cannot_be_looked_over_is_refused() {
        let agent = Path::new("/agent");
        for bad in [
            "a\nb",
            "\u{1b}[2K",
            "a\0",
            "\u{202e}cba",
            "zero\u{200b}",
            "\u{7f}",
        ] {
            assert!(login(agent, &[bad], &[]).is_err(), "{bad:?}");
            assert!(login(agent, &[], &[("A", bad)]).is_err(), "{bad:?}");
        }
        for bad in ["", "A B", "A;B", "1A", "A=B", "é"] {
            assert!(login(agent, &[], &[(bad, "1")]).is_err(), "{bad:?}");
        }
        let long = "a".repeat(MAX_LENGTH);
        assert!(login(agent, &[&long], &[]).is_err());
        assert!(login(agent, &["é 漢字"], &[("_A1", "ü")]).is_ok());
    }

    #[test]
    fn the_terminal_of_the_desktop_comes_first() {
        let folder = tempfile::tempdir().unwrap();
        let find = |desktop: &str| {
            let folders = [PathBuf::from("bin"), folder.path().into()];
            Terminal::on_path(folders.into_iter(), desktop)
        };
        assert_eq!(find("GNOME"), None);
        for name in ["xterm", "konsole", "gnome-terminal"] {
            fs::write(folder.path().join(name), "").unwrap();
        }
        let name = |found: Option<Terminal>| match found {
            Some(Terminal::Program(path, _)) => {
                path.file_name().unwrap().to_str().unwrap().to_owned()
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(name(find("ubuntu:GNOME")), "gnome-terminal");
        assert_eq!(name(find("KDE")), "konsole");
        fs::write(folder.path().join("xdg-terminal-exec"), "").unwrap();
        assert_eq!(name(find("KDE")), "xdg-terminal-exec");
    }

    /// Stand-ins for the terminal and for the agent, which writes down what
    /// it was given.
    #[cfg(unix)]
    #[test]
    fn the_command_arrives_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let program = |name: &str, text: &str| {
            let path = folder.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
            make_executable(&path).unwrap();
            path
        };
        let out = folder.path().join("out");
        let agent = program(
            "it's = an agent",
            r#"{ printf '%s\n' "$ODD" "$@"; } > "$OUT"; exit 3"#,
        );
        let odd = [
            "a b",
            "",
            "'",
            "\"",
            "$(touch bad)",
            "`id`",
            ";",
            "&&",
            "*",
            "\\",
            "%PATH%",
            "é",
            "-e",
        ];
        let env = [("OUT", out.to_str().unwrap()), ("ODD", "x; $(id) 'y'")];
        let login = login(&agent, &odd, &env).unwrap();
        let expected = format!("x; $(id) 'y'\n--base\n{}\n", odd.join("\n"));

        // One takes a list, another runs a script, as macOS does.
        let list = program("terminal", r#"shift; "$@" < /dev/null > /dev/null"#);
        let opener = program("open", r#""$1" < /dev/null > /dev/null"#);
        for terminal in [
            Terminal::Program(list, vec!["--".into()]),
            Terminal::Script(opener),
        ] {
            fs::remove_file(&out).ok();
            terminal.open(&login).unwrap();
            // It runs apart from us, so this waits for it, however long that takes.
            let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while fs::read_to_string(&out).unwrap_or_default() != expected {
                assert!(
                    std::time::Instant::now() < end,
                    "{:?}",
                    fs::read_to_string(&out)
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_script_removes_itself_and_waits_at_the_end() {
        let login = login(Path::new("/bin/false"), &[], &[]).unwrap();
        let path = write_script(&login).unwrap();
        let output = Process::new(&path).stdin(Stdio::null()).output().unwrap();
        assert!(!path.exists());
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(said.contains("It ended with an error"), "{said}");
    }

    #[test]
    fn a_terminal_that_does_not_start_is_an_error() {
        let login = login(Path::new("/bin/true"), &[], &[]).unwrap();
        let missing = Terminal::Program("/no/such/terminal".into(), Vec::new());
        assert!(missing.open(&login).is_err());
    }
}
