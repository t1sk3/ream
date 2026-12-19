use std::{
    env,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// How to start an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    /// What people call it.
    pub name: String,
    pub program: PathBuf,
    #[serde(default)]
    pub arguments: Vec<String>,
}

/// Name, program and arguments, as listed in the ACP registry.
const KNOWN: &[(&str, &str, &[&str])] = &[
    ("Claude", "claude-agent-acp", &[]),
    ("Devin", "devin", &["acp"]),
    ("Codex", "codex-acp", &[]),
    ("Gemini", "gemini", &["--acp"]),
    ("GitHub Copilot", "copilot", &["--acp"]),
    ("Cursor", "cursor-agent", &["acp"]),
    ("Mistral Vibe", "vibe-acp", &[]),
    ("OpenCode", "opencode", &["acp"]),
    ("goose", "goose", &["acp"]),
];

/// The known agents that are installed on this computer.
pub fn installed() -> Vec<Command> {
    let path = env::var_os("PATH").unwrap_or_default();
    // A relative entry could start a program from the project.
    let folders: Vec<_> = env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .collect();
    KNOWN
        .iter()
        .filter_map(|(name, program, arguments)| {
            Some(Command {
                name: (*name).to_string(),
                program: find(&folders, program)?,
                arguments: arguments.iter().map(|it| (*it).to_string()).collect(),
            })
        })
        .collect()
}

fn find(folders: &[PathBuf], program: &str) -> Option<PathBuf> {
    // npm installs scripts with this ending on Windows.
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd"]
    } else {
        &[""]
    };
    folders
        .iter()
        .flat_map(|folder| {
            endings
                .iter()
                .map(move |end| folder.join(format!("{program}{end}")))
        })
        .find(|path: &PathBuf| Path::is_file(path))
}
