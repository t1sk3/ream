//! Runs the login of an agent in the terminal of the system.
//!
//! The arguments and variables come from the agent, so they are not trusted:
//! people see the whole command first. Windows gets it as a list. On Linux and
//! macOS, the terminal runs a small script, in which every part is quoted:
//! everyone on the computer can see the arguments of a program, and a variable
//! can hold a key.

use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
};

use anyhow::{Context as _, Result, ensure};
use ream_agents::{Command, protocol::AuthMethodTerminal};

/// More than this cannot be looked over before it runs.
const MAX_LENGTH: usize = 4000;

/// Between the folders of a `PATH`.
const SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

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
    /// What Ream puts before its own `PATH`, up to and with the separator, if
    /// that is all there is to the `PATH` of the command.
    before_path: Option<String>,
}

impl Login {
    /// The program is the one that Ream starts for this agent; the agent only
    /// adds arguments and variables.
    pub fn new(command: &Command, method: &AuthMethodTerminal) -> Result<Self> {
        // In the form in which the toolbox puts it behind its own folder:
        // Windows allows quotes in it, which then are gone.
        let own = env::var_os("PATH").and_then(|it| {
            let joined = env::join_paths(env::split_paths(&it)).ok()?;
            joined.into_string().ok()
        });
        Self::with_path(command, method, own.as_deref())
    }

    /// `own` is the `PATH` of Ream.
    fn with_path(
        command: &Command,
        method: &AuthMethodTerminal,
        own: Option<&str>,
    ) -> Result<Self> {
        // One from the agent is shown whole. Windows takes any case.
        let is_ours = !method.env.keys().any(|it| it.eq_ignore_ascii_case("PATH"));
        let before_path = own
            .filter(|own| is_ours && !own.is_empty())
            .and_then(|own| command.environment.get("PATH")?.strip_suffix(own))
            .filter(|it| it.len() > 1 && it.ends_with(SEPARATOR))
            .map(str::to_owned);
        let mut environment = command.environment.clone();
        environment.extend(method.env.clone());
        let login = Self {
            program: command.program.clone(),
            arguments: [&command.arguments[..], &method.args].concat(),
            environment,
            before_path,
        };
        let program = login.program.to_str().context(tr!(
            "the path of the program has characters that cannot be shown"
        ))?;
        let is_seen = |text: &str| !text.chars().any(is_unseen);
        let is_clear = is_seen(program)
            && login.arguments.iter().all(|it| is_seen(it))
            && login.shown().all(|it| is_seen(it.0) && is_seen(it.1));
        ensure!(
            is_clear,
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
            login.environment.keys().all(|it| is_name(it)),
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

    /// The variables with what is shown of them. Of a `PATH` that Ream made
    /// that is the start, as the rest would hide what matters.
    fn shown(&self) -> impl Iterator<Item = (&str, &str)> {
        self.environment.iter().map(|(name, value)| {
            let before = self.before_path.as_deref().filter(|_| name == "PATH");
            (name.as_str(), before.unwrap_or(value))
        })
    }

    fn is_short(&self, name: &str) -> bool {
        name == "PATH" && self.before_path.is_some()
    }

    fn shell_line(&self) -> String {
        let variables = self.shown().map(|(name, value)| {
            if self.is_short(name) {
                let folders = value.trim_end_matches(SEPARATOR);
                return format!("{name}={}:\"$PATH\"", quoted(folders));
            }
            format!("{name}={}", quoted(value))
        });
        let parts = variables.chain([self.program_line()]);
        parts.collect::<Vec<_>>().join(" ")
    }

    /// The program with its arguments, for a POSIX shell.
    fn program_line(&self) -> String {
        let program = quoted(&self.program.to_string_lossy());
        let arguments = self.arguments.iter().map(|it| quoted(it));
        let parts = std::iter::once(program).chain(arguments);
        parts.collect::<Vec<_>>().join(" ")
    }

    fn powershell_line(&self) -> String {
        let variables = self.shown().map(|(name, value)| {
            let rest = if self.is_short(name) {
                "+$env:PATH"
            } else {
                ""
            };
            format!("$env:{name}={}{rest};", powershell_quoted(value))
        });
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
    /// This program, with these arguments before the command that it runs.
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
        let script = match self {
            Self::Console => None,
            _ => Some(write_script(login)?),
        };
        let mut process = match (self, &script) {
            (Self::Program(program, before), Some(script)) => {
                let mut process = Process::new(program);
                process.args(before).arg("/bin/sh").arg(script);
                process
            }
            (Self::Script(program), Some(script)) => {
                let mut process = Process::new(program);
                process.arg(script);
                process
            }
            _ => {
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
        let mut child = process.spawn().inspect_err(|_| {
            // Nobody else removes it, and it may hold a key.
            if let Some(folder) = script.as_deref().and_then(Path::parent) {
                fs::remove_dir_all(folder).ok();
            }
        })?;
        // Nobody else asks how it ended.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

/// A script that removes itself, in a folder that only the user can read.
fn write_script(login: &Login) -> Result<PathBuf> {
    let folder = ream_typeset::scratch::new_folder("login-")?.keep();
    let path = folder.join("Log in.command");
    fs::write(&path, script(login))?;
    make_executable(&path)?;
    Ok(path)
}

/// Runs the command, and keeps the window open at the end, so that an error
/// can be read. The variables are set last, as they can change which programs
/// the script itself would find.
fn script(login: &Login) -> String {
    let variables = login.environment.iter();
    let variables: String = variables
        .map(|(name, value)| format!("export {name}={}\n", quoted(value)))
        .collect();
    let command = login.program_line();
    let good = quoted(tr!("It is finished. Press Enter to close this window."));
    let bad = quoted(tr!(
        "It ended with an error. Press Enter to close this window."
    ));
    format!(
        "#!/bin/sh\n\
         rm -f -- \"$0\"\n\
         rmdir -- \"${{0%/*}}\"\n\
         cd || exit\n\
         clear 2> /dev/null\n\
         {variables}\
         {command}\n\
         if [ $? -eq 0 ]; then echo; echo {good}; else echo; echo {bad}; fi\n\
         read -r _\n"
    )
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

    /// With a `PATH` as Ream makes it for its own Node, and one of the agent.
    fn login_with_path(program: &Path, own: &str, agents: Option<&str>) -> Result<Login> {
        let command = Command {
            name: "Agent".into(),
            program: program.into(),
            arguments: Vec::new(),
            environment: BTreeMap::from([("PATH".into(), format!("/my node/bin{SEPARATOR}{own}"))]),
        };
        let mut method = AuthMethodTerminal::new("setup", "Log in");
        method.env = agents
            .iter()
            .map(|it| ("PATH".into(), (*it).into()))
            .collect();
        Login::with_path(&command, &method, Some(own))
    }

    #[test]
    fn only_a_path_that_ream_made_is_shown_short() {
        let agent = Path::new("/agent");
        let own = format!("/{}", "long/".repeat(1000));
        let login = login_with_path(agent, &own, None).unwrap();
        assert_eq!(login.shell_line(), "PATH='/my node/bin':\"$PATH\" /agent");
        assert_eq!(
            login.powershell_line(),
            format!("$env:PATH='/my node/bin{SEPARATOR}'+$env:PATH; & '/agent'")
        );
        // What runs has all of it.
        assert!(login.environment["PATH"].ends_with(&own));

        // One from the agent counts whole, also if it looks like ours.
        let theirs = format!("/bad{SEPARATOR}/usr/bin");
        let login = login_with_path(agent, "/usr/bin", Some(&theirs)).unwrap();
        assert!(login.shell_line().contains(&quoted(&theirs)));
        assert!(login.powershell_line().contains(&theirs));
        let theirs = format!("/bad{SEPARATOR}{own}");
        assert!(login_with_path(agent, &own, Some(&theirs)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_pasted_command_puts_its_folder_before_the_path_there() {
        let folder = tempfile::tempdir().unwrap();
        let agent = folder.path().join("agent");
        fs::write(&agent, "printf %s \"$PATH\"\n").unwrap();
        let mut login = login_with_path(Path::new("/bin/sh"), "/of/ream", None).unwrap();
        login.arguments.push(agent.to_str().unwrap().into());
        let mut shell = Process::new("/bin/sh");
        shell.arg("-c").arg(login.shell_line());
        let output = shell.env("PATH", "/usr/bin:/bin").output().unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        assert_eq!(said, "/my node/bin:/usr/bin:/bin");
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

        // One gets a program to run, another opens the script, as on macOS.
        // They write down what everyone on the computer can see of them.
        let seen = folder.path().join("seen");
        let note = r#"printf '%s\n' "$@" > "$(dirname "$0")/seen""#;
        let list = program(
            "terminal",
            &format!("{note}\nshift; \"$@\" < /dev/null > /dev/null"),
        );
        let opener = program("open", &format!("{note}\n\"$1\" < /dev/null > /dev/null"));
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
            let seen = fs::read_to_string(&seen).unwrap();
            assert!(!seen.contains("$(id)") && !seen.contains("ODD"), "{seen}");
            // The script was gone before the agent ran.
            let script = Path::new(seen.lines().last().unwrap());
            assert!(script.is_absolute() && !script.parent().unwrap().exists());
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
