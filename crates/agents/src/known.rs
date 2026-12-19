use std::{
    collections::BTreeMap,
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
    /// Variables to set in its environment.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
}

/// Identifier, name, program and arguments, as listed in the ACP registry.
const KNOWN: &[(&str, &str, &str, &[&str])] = &[
    ("claude-acp", "Claude", "claude-agent-acp", &[]),
    ("devin", "Devin", "devin", &["acp"]),
    ("codex-acp", "Codex", "codex-acp", &[]),
    ("gemini", "Gemini", "gemini", &["--acp"]),
    (
        "github-copilot-cli",
        "GitHub Copilot",
        "copilot",
        &["--acp"],
    ),
    ("cursor", "Cursor", "cursor-agent", &["acp"]),
    ("mistral-vibe", "Mistral Vibe", "vibe-acp", &[]),
    ("opencode", "OpenCode", "opencode", &["acp"]),
    ("goose", "goose", "goose", &["acp"]),
];

/// The known agents that are installed on this computer, with their identifiers.
pub fn installed() -> Vec<(&'static str, Command)> {
    let path = env::var_os("PATH").unwrap_or_default();
    // A relative entry could start a program from the project.
    let folders: Vec<_> = env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .collect();
    KNOWN
        .iter()
        .filter_map(|(id, name, program, arguments)| {
            let command = Command {
                name: (*name).to_string(),
                program: find(&folders, program)?,
                arguments: arguments.iter().map(|it| (*it).to_string()).collect(),
                environment: BTreeMap::new(),
            };
            Some((*id, command))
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
