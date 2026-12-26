//! The programs that Ream works with: whether they are found, where, and
//! which versions.

use std::{
    collections::HashMap,
    ffi::OsString,
    fmt::Write as _,
    fs,
    io::Read as _,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{LazyLock, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, SystemTime},
};

use ream_toolchain::{Tool, Toolbox, Version, hidden, on_path, path::program_in, with_path};
use regex::Regex;

use super::computer::{Place, search_path};
use crate::{
    settings::Settings,
    tools::{POPULAR, latex_folder},
};

/// A program that says nothing for this long does not say its version.
const PATIENCE: Duration = Duration::from_secs(8);

/// Those of a TeX installation.
const TEX: &[&str] = &["latexmk", "pdflatex", "xelatex", "lualatex", "biber"];

/// What a program said, by its path and when it was changed.
type Said = HashMap<(PathBuf, Option<SystemTime>), Option<String>>;
static SAID: LazyLock<Mutex<Said>> = LazyLock::new(Mutex::default);

struct Program {
    /// Written here, never read from the disk.
    name: &'static str,
    path: PathBuf,
    /// Known without asking.
    version: Option<Version>,
    is_ours: bool,
}

/// Asks the programs for their versions, and remembers what they say. Can
/// take seconds, so not for the thread that draws.
#[allow(dead_code, reason = "for the window that shows a report")]
pub fn look_up_versions() {
    // As saved, because the settings in use belong to the thread that draws.
    let settings = Settings::default_path().and_then(|it| Settings::peek(&it).ok());
    let latex = settings.and_then(|it| chosen_latex(&it.latex_folder));
    let toolbox = toolbox();
    versions(&find(toolbox.as_ref(), latex.as_deref()), toolbox.as_ref());
    super::computer::system();
}

fn toolbox() -> Option<Toolbox> {
    let data = dirs::data_local_dir()?;
    Some(Toolbox::new(data.join("ream").join("tools")))
}

/// The folder from the settings, if LaTeX is there: only then it is used.
fn chosen_latex(typed: &str) -> Option<PathBuf> {
    latex_folder(typed).filter(|it| program_in(it, "latexmk").is_some())
}

/// Finds them in the same order as a build does: first in the folder `latex`
/// that the user chose, and else in the TeX Live that Ream installed.
fn find(toolbox: Option<&Toolbox>, latex: Option<&Path>) -> Vec<Program> {
    let mut programs = Vec::new();
    let texlive = toolbox.and_then(Toolbox::texlive);
    let texlive = texlive.filter(|_| latex.is_none());
    for name in TEX {
        let ours = texlive.as_ref();
        let ours = ours.and_then(|it| program_in(&it.programs, name));
        let is_ours = ours.is_some();
        let chosen = latex.and_then(|it| program_in(it, name));
        if let Some(path) = chosen.or(ours).or_else(|| on_path(name)) {
            programs.push(Program {
                name,
                path,
                version: None,
                is_ours,
            });
        }
    }
    programs.extend(on_path("git").map(|path| Program {
        name: "git",
        path,
        version: None,
        is_ours: false,
    }));
    for tool in Tool::ALL {
        let versions = toolbox.map(|it| it.versions(tool)).unwrap_or_default();
        let ours = versions.into_iter().find(|it| tool.suits(it));
        let ours = ours.and_then(|it| Some((toolbox?.version(tool, &it)?, it)));
        if let Some((path, version)) = ours {
            programs.push(Program {
                name: tool.name(),
                path,
                version: Some(version),
                is_ours: true,
            });
        } else if tool != Tool::Biber
            && let Some(path) = on_path(tool.name())
        {
            programs.push(Program {
                name: tool.name(),
                path,
                version: None,
                is_ours: false,
            });
        }
    }
    programs
}

/// Asks all of them at the same time.
fn versions(programs: &[Program], toolbox: Option<&Toolbox>) -> Vec<Option<String>> {
    let texlive = toolbox.and_then(Toolbox::texlive);
    // Programs of our TeX Live start each other.
    let path = texlive.map(|it| with_path(&it.programs));
    thread::scope(|scope| {
        let asked: Vec<_> = programs
            .iter()
            .map(|program| {
                let path = path.as_ref().filter(|_| program.is_ours);
                scope.spawn(move || match &program.version {
                    Some(version) => Some(plain(version)),
                    None => {
                        let arguments: &[&str] = match program.name {
                            // Its settings are programs.
                            "latexmk" => &["-norc", "--version"],
                            _ => &["--version"],
                        };
                        let said = ask(&program.path, arguments, path)?;
                        version_in(program.name, &said)
                    }
                })
            })
            .collect();
        let answers = asked.into_iter().map(|it| it.join().ok().flatten());
        answers.collect()
    })
}

/// Without what someone added to the numbers.
fn plain(version: &Version) -> String {
    format!("{}.{}.{}", version.major, version.minor, version.patch)
}

/// What a program prints, or nothing if it takes too long. Asked once.
pub fn ask(program: &Path, arguments: &[&str], path: Option<&OsString>) -> Option<String> {
    let changed = fs::metadata(program).and_then(|it| it.modified()).ok();
    let key = (program.to_path_buf(), changed);
    let known = |said: &Said| said.get(&key).cloned();
    if let Some(said) = known(&SAID.lock().unwrap_or_else(PoisonError::into_inner)) {
        return said;
    }
    let said = run(program, arguments, path);
    let mut all = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    all.insert(key, said.clone());
    said
}

fn run(program: &Path, arguments: &[&str], path: Option<&OsString>) -> Option<String> {
    // Nothing in the current folder, such as a project, takes part.
    let folder = tempfile::tempdir().ok()?;
    let mut command = hidden(program);
    command
        .args(arguments)
        .current_dir(folder.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command.spawn().ok()?;
    let mut output = child.stdout.take()?;
    let (sender, said) = mpsc::channel();
    // Not waited for, as what the program started may keep its output open.
    thread::spawn(move || {
        let mut bytes = Vec::new();
        (&mut output).take(4096).read_to_end(&mut bytes).ok();
        sender.send(bytes).ok();
    });
    let said = said.recv_timeout(PATIENCE).ok();
    child.kill().ok();
    child.wait().ok();
    let said = String::from_utf8_lossy(&said?).into_owned();
    (!said.trim().is_empty()).then_some(said)
}

/// The first number with a dot in it. Nothing else of the text goes along.
pub fn number(text: &str) -> Option<String> {
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)+(?:-[0-9]+(?:\.[0-9]+)+)*").unwrap());
    let found = NUMBER.find(text)?.as_str();
    (found.len() <= 40).then(|| found.to_string())
}

fn version_in(name: &str, said: &str) -> Option<String> {
    static TINYMIST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[0-9]+\.[0-9]+\.[0-9]+").unwrap());
    static TEX_OF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(TeX Live|MiKTeX) ([0-9]+(?:\.[0-9]+)*)").unwrap());
    if name == "tinymist" {
        // It says times too, which have only one dot.
        return Some(TINYMIST.find(said)?.as_str().to_string());
    }
    let version = number(said)?;
    if !TEX.contains(&name) {
        return Some(version);
    }
    Some(match TEX_OF.captures(said) {
        Some(tex) => format!("{version} ({} {})", &tex[1], &tex[2]),
        None => version,
    })
}

/// `typed` is the folder for LaTeX in the settings. It never goes in itself.
pub fn describe(text: &mut String, typed: &str) {
    let toolbox = toolbox();
    let latex = chosen_latex(typed);
    let programs = find(toolbox.as_ref(), latex.as_deref());
    let versions = versions(&programs, toolbox.as_ref());
    text.push_str("Programs:\n");
    for (program, version) in programs.iter().zip(versions) {
        let version = version.unwrap_or_else(|| "does not say its version".into());
        let place = if program.is_ours {
            "downloaded by Ream".to_string()
        } else {
            match program.path.parent().map(Place::of) {
                Some(Place::Known(name)) => name,
                Some(Place::InHome) => "in the home folder".into(),
                Some(Place::Elsewhere) | None => "elsewhere".into(),
            }
        };
        writeln!(text, "- {}: {version}, {place}", program.name).ok();
    }
    let is_found = |name: &str| programs.iter().any(|it| it.name == name);
    let names = TEX.iter().copied().chain(["git"]);
    let mut missing: Vec<_> = names
        .chain(Tool::ALL.map(Tool::name))
        .filter(|it| !is_found(it))
        .collect();
    // TeX Live and Tectonic both have one.
    missing.sort_unstable();
    missing.dedup();
    if !missing.is_empty() {
        writeln!(text, "- not found: {}", missing.join(", ")).ok();
    }
    writeln!(text, "PATH: {}", search_path()).ok();
    if !typed.trim().is_empty() {
        let is_there = if latex.is_some() { "is" } else { "is not" };
        writeln!(text, "Folder for LaTeX: chosen, latexmk {is_there} in it").ok();
    }
    describe_agents(text, toolbox.as_ref());
}

fn describe_agents(text: &mut String, toolbox: Option<&Toolbox>) {
    let known = |id: &str| POPULAR.iter().find(|it| **it == id).copied();
    let mut agents = Vec::new();
    for agent in toolbox.map(Toolbox::agents).unwrap_or_default() {
        let name = known(&agent.id).unwrap_or("another one");
        let version = Version::parse(&agent.version).map(|it| plain(&it));
        let version = version.unwrap_or_else(|_| "unknown version".into());
        agents.push(format!("{name} {version}, downloaded by Ream"));
    }
    for (id, _) in ream_agents::installed() {
        agents.push(format!("{id}, on the PATH"));
    }
    if agents.is_empty() {
        agents.push("none".into());
    }
    writeln!(text, "Agents: {}", agents.join("; ")).ok();
}

/// How many agents the user added. Their names and commands stay out.
pub fn describe_own_agents(text: &mut String, settings: &Settings) {
    if !settings.agents.is_empty() {
        writeln!(
            text,
            "Agents that the user added: {}",
            settings.agents.len()
        )
        .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_of_what_programs_say_go_in() {
        let version = |name, said| version_in(name, said).unwrap_or_default();
        assert_eq!(
            version(
                "latexmk",
                "Latexmk, John Collins, 25 November 2026. Version 4.90"
            ),
            "4.90"
        );
        assert_eq!(
            version(
                "pdflatex",
                "pdfTeX 3.141592653-2.6-1.40.29 (TeX Live 2026/Zebra)"
            ),
            "3.141592653-2.6-1.40.29 (TeX Live 2026)"
        );
        assert_eq!(
            version("pdflatex", "MiKTeX-pdfTeX 4.19 (MiKTeX 24.4)"),
            "4.19 (MiKTeX 24.4)"
        );
        assert_eq!(
            version("git", "git version 2.50.1 (Apple Git-155)"),
            "2.50.1"
        );
        assert_eq!(
            version(
                "tinymist",
                "Build Timestamp: 10:20:30.55\nDescribe: v0.15.14"
            ),
            "0.15.14"
        );
        assert_eq!(version("git", "zebra at /home/zebra"), "");
    }

    #[test]
    fn the_chosen_latex_comes_first() {
        let folder = tempfile::tempdir().unwrap();
        let typed = folder.path().to_str().unwrap();
        assert_eq!(chosen_latex(typed), None);
        let file = format!("latexmk{}", std::env::consts::EXE_SUFFIX);
        let latexmk = folder.path().join(file);
        fs::write(&latexmk, "").unwrap();
        let latex = chosen_latex(typed);
        assert_eq!(latex.as_deref(), Some(folder.path()));
        let programs = find(None, latex.as_deref());
        let found = programs.iter().find(|it| it.name == "latexmk").unwrap();
        assert_eq!(found.path, latexmk);
    }

    #[cfg(unix)]
    #[test]
    fn programs_are_asked_in_an_empty_folder() {
        let shell = Path::new("/bin/sh");
        assert_eq!(
            run(shell, &["-c", "ls -A; echo 1.2"], None).unwrap(),
            "1.2\n"
        );
        assert_eq!(run(shell, &["-c", "exit 1"], None), None);
    }
}
