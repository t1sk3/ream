//! Versions of a project, kept by the `git` that is installed, so that the
//! user's keys, passwords and settings work as elsewhere.

use std::{
    ffi::OsStr,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use anyhow::{Context as _, Result, bail, ensure};

use crate::on_path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Changed,
    Deleted,
    Renamed,
    /// Changed here and elsewhere, and not put together yet.
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// From the folder of the project, with slashes.
    pub path: String,
    /// Its name before.
    pub from: Option<String>,
    pub kind: Kind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// `None` if no branch is in use.
    pub branch: Option<String>,
    pub has_commits: bool,
    /// Where the branch is pushed to, such as `origin/main`.
    pub upstream: Option<String>,
    /// How many commits are only here, and only there as far as we know.
    pub ahead: usize,
    pub behind: usize,
    pub remotes: Vec<String>,
    /// Pulling was not finished because of conflicts.
    pub is_merging: bool,
    pub changes: Vec<Change>,
}

/// The versions of the folder of a project.
#[derive(Debug, Clone)]
pub struct Git {
    program: PathBuf,
    folder: PathBuf,
    /// Instead of the user's settings, in tests.
    settings: Option<PathBuf>,
}

impl Git {
    pub fn new(folder: &Path) -> Result<Self> {
        let program =
            on_path("git").context(tr!("Git is not installed. Get it from git-scm.com"))?;
        Ok(Self {
            program,
            folder: folder.to_path_buf(),
            settings: None,
        })
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        // A project from elsewhere could have a setting that starts a program.
        command.args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"]);
        command.current_dir(&self.folder);
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
            command.env_remove(name);
        }
        command
            .env("LANGUAGE", "C")
            .env("GIT_LITERAL_PATHSPECS", "1")
            // There is no terminal to ask in, so these fail or open a window.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("GIT_EDITOR", "true");
        if let Some(settings) = &self.settings {
            command.env("GIT_CONFIG_GLOBAL", settings);
            command.env("GIT_CONFIG_NOSYSTEM", "1");
        }
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command
    }

    fn output(&self, command: &mut Command, input: &[u8]) -> Result<Output> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("starting Git")?;
        if let Some(mut stdin) = child.stdin.take() {
            // It may stop before it has read everything.
            stdin.write_all(input).ok();
        }
        Ok(child.wait_with_output()?)
    }

    fn try_run<I: AsRef<OsStr>>(&self, arguments: &[I], input: &[u8]) -> Result<Output> {
        self.output(self.command().args(arguments), input)
    }

    /// Returns what it printed.
    fn run<I: AsRef<OsStr>>(&self, arguments: &[I], input: &[u8]) -> Result<String> {
        let output = self.try_run(arguments, input)?;
        ensure!(output.status.success(), "{}", problem(&output));
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// `None` if the folder has no versions yet.
    pub fn status(&self) -> Result<Option<Status>> {
        let inside = self.try_run(&["rev-parse", "--show-prefix"], b"")?;
        if !inside.status.success() {
            let problem = problem(&inside);
            // Anything else needs the user's attention.
            return if problem.contains("not a git repository") {
                Ok(None)
            } else {
                bail!("{problem}")
            };
        }
        let prefix = String::from_utf8_lossy(&inside.stdout);
        let prefix = prefix.trim_end_matches(['\n', '\r']);
        let mut command = self.command();
        // Looking must not get in the way of other programs.
        command.env("GIT_OPTIONAL_LOCKS", "0");
        command.args(["status", "--porcelain=v2", "-z", "--branch"]);
        command.args(["--untracked-files=all", "--", "."]);
        let output = self.output(&mut command, b"")?;
        ensure!(output.status.success(), "{}", problem(&output));
        let mut status = read(&String::from_utf8_lossy(&output.stdout), prefix);
        status.remotes = self
            .run(&["remote"], b"")?
            .lines()
            .map(str::to_string)
            .collect();
        let merge = ["rev-parse", "--quiet", "--verify", "MERGE_HEAD"];
        status.is_merging = self.try_run(&merge, b"")?.status.success();
        Ok(Some(status))
    }

    /// Starts to keep versions.
    pub fn init(&self) -> Result<()> {
        self.run(&["init"], b"").map(|_| ())
    }

    /// What changed in a file since the last commit, as a patch.
    pub fn diff(&self, change: &Change, has_commits: bool) -> Result<String> {
        if change.kind == Kind::New || !has_commits {
            let text = fs::read(self.folder.join(&change.path))?;
            if text.contains(&0) {
                return Ok(String::new());
            }
            let text = String::from_utf8_lossy(&text);
            return Ok(text.lines().map(|it| format!("+{it}\n")).collect());
        }
        let mut arguments = vec!["diff", "HEAD", "--no-ext-diff", "--no-textconv"];
        arguments.extend(["--no-color", "--find-renames", "--relative", "--"]);
        arguments.extend(change.from.as_deref());
        arguments.push(&change.path);
        let patch = self.run(&arguments, b"")?;
        // Up to the first place, it only repeats the names.
        Ok(patch
            .find("\n@@")
            .map_or(String::new(), |it| patch[it + 1..].to_string()))
    }

    /// Whether commits can say who made them.
    pub fn knows_user(&self) -> bool {
        let has = |name| {
            let value = self.run(&["config", "--get", name], b"");
            value.is_ok_and(|it| !it.trim().is_empty())
        };
        has("user.name") && has("user.email")
    }

    /// For all projects of the user.
    pub fn set_user(&self, name: &str, email: &str) -> Result<()> {
        for (key, value) in [("user.name", name), ("user.email", email)] {
            ensure!(
                !value.trim().is_empty(),
                tr!("Fill in both your name and your email address")
            );
            self.run(&["config", "--global", key, value.trim()], b"")?;
        }
        Ok(())
    }

    /// Keeps these files as they are now. Whatever else was staged stays so.
    pub fn commit(&self, changes: &[Change], message: &str, is_merging: bool) -> Result<()> {
        ensure!(!message.trim().is_empty(), tr!("Say what you changed"));
        ensure!(!changes.is_empty(), tr!("Choose at least one file"));
        for change in changes.iter().filter(|it| it.kind == Kind::Conflict) {
            let text = fs::read(self.folder.join(&change.path)).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let is_open = |it: &str| it.starts_with("<<<<<<< ") || it.starts_with(">>>>>>> ");
            ensure!(
                !text.lines().any(is_open),
                "{} still has both versions between <<<<<<< and >>>>>>>",
                change.path
            );
        }
        let mut paths = Vec::new();
        for path in changes
            .iter()
            .flat_map(|it| it.from.iter().chain([&it.path]))
        {
            paths.extend_from_slice(path.as_bytes());
            paths.push(0);
        }
        let from_input = ["--pathspec-from-file=-", "--pathspec-file-nul"];
        self.run(&[&["add", "--all"], &from_input[..]].concat(), &paths)?;
        let message = message.trim();
        let commit = ["commit", "--quiet", "--message", message];
        if is_merging {
            // Git does not allow parts of these.
            self.run(&commit, b"")?;
        } else {
            self.run(
                &[&commit[..], &["--only"], &from_input[..]].concat(),
                &paths,
            )?;
        }
        Ok(())
    }

    fn add_remote(&self, address: &str) -> Result<()> {
        let address = address.trim();
        ensure!(
            !address.is_empty(),
            tr!("Paste the address of the repository")
        );
        self.run(&["remote", "add", "--", "origin", address], b"")?;
        Ok(())
    }

    /// Pushes for the first time, to `address`.
    pub fn publish(&self, address: &str) -> Result<()> {
        self.add_remote(address)?;
        let status = self.status()?.context(tr!("There are no versions here"))?;
        self.push(&status).inspect_err(|_| {
            // So that another address can be tried.
            self.run(&["remote", "remove", "origin"], b"").ok();
        })
    }

    pub fn push(&self, status: &Status) -> Result<()> {
        if status.upstream.is_some() {
            return self.run(&["push", "--quiet"], b"").map(|_| ());
        }
        let branch = status
            .branch
            .as_deref()
            .context(tr!("No branch is in use"))?;
        let remotes = &status.remotes;
        let origin = remotes
            .iter()
            .find(|it| *it == "origin")
            .or(remotes.first());
        let remote = origin.context(tr!("There is no address to push to"))?;
        let arguments = ["push", "--quiet", "--set-upstream", "--", remote, branch];
        self.run(&arguments, b"").map(|_| ())
    }

    /// Gets what others pushed and puts it together with what is here.
    pub fn pull(&self) -> Result<()> {
        let arguments = ["pull", "--quiet", "--no-rebase", "--no-edit"];
        let output = self.try_run(&arguments, b"")?;
        if output.status.success() {
            return Ok(());
        }
        if self.status()?.is_some_and(|it| it.is_merging) {
            bail!(tr!(
                "Some files changed here and elsewhere. Choose between <<<<<<< and >>>>>>> \
                 in them, and then commit"
            ));
        }
        bail!("{}", problem(&output))
    }
}

/// Why it failed, in few words.
fn problem(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout)
    } else {
        text
    };
    let needs_password = ["terminal prompts disabled", "could not read Username"];
    if needs_password.iter().any(|it| text.contains(it)) {
        return tr!(
            "Git needs to sign in there. Do that once in a terminal, or use an address \
                that works with your SSH key"
        )
        .into();
    }
    if text.contains("[rejected]") {
        return tr!("Others pushed something that is not here yet. Pull first").into();
    }
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|it| !it.is_empty() && !it.starts_with("hint:"));
    let lines: Vec<_> = lines.take(6).collect();
    match lines[..] {
        [] => tr!("Git failed and did not say why").into(),
        _ => lines.join(" "),
    }
}

/// Reads `git status --porcelain=v2 -z --branch`.
fn read(text: &str, prefix: &str) -> Status {
    let mut status = Status {
        has_commits: true,
        ..Status::default()
    };
    let inside = |path: &str| path.strip_prefix(prefix).unwrap_or(path).to_string();
    let mut parts = text.split('\0');
    while let Some(part) = parts.next() {
        let Some((kind, rest)) = part.split_once(' ') else {
            continue;
        };
        let field = |count: usize| rest.splitn(count, ' ').last().map(inside);
        let code = rest.get(..2).unwrap_or_default();
        let (path, from, kind) = match kind {
            "#" => {
                match rest.split_once(' ') {
                    Some(("branch.oid", "(initial)")) => status.has_commits = false,
                    Some(("branch.head", head)) if head != "(detached)" => {
                        status.branch = Some(head.to_string());
                    }
                    Some(("branch.upstream", name)) => status.upstream = Some(name.to_string()),
                    Some(("branch.ab", counts)) => {
                        let count = |sign| {
                            let mut counts = counts.split(' ');
                            let count = counts.find_map(|it| it.strip_prefix(sign));
                            count.and_then(|it| it.parse().ok()).unwrap_or(0)
                        };
                        (status.ahead, status.behind) = (count('+'), count('-'));
                    }
                    _ => {}
                }
                continue;
            }
            "1" => {
                let kind = match code {
                    _ if code.contains('D') => Kind::Deleted,
                    _ if code.contains('A') => Kind::New,
                    _ => Kind::Changed,
                };
                (field(8), None, kind)
            }
            "2" => (field(9), parts.next().map(inside), Kind::Renamed),
            "u" => (field(10), None, Kind::Conflict),
            "?" => (Some(inside(rest)), None, Kind::New),
            _ => continue,
        };
        if let Some(path) = path {
            status.changes.push(Change { path, from, kind });
        }
    }
    status.changes.sort_by(|a, b| a.path.cmp(&b.path));
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project of its own, without the settings of this computer.
    fn project(folder: &Path, name: &str) -> Git {
        let settings = folder.join("settings");
        if !settings.exists() {
            fs::write(&settings, "[init]\n\tdefaultBranch = main\n").unwrap();
        }
        let folder = folder.join(name);
        fs::create_dir_all(&folder).unwrap();
        Git {
            settings: Some(settings),
            ..Git::new(&folder).unwrap()
        }
    }

    fn kinds(git: &Git) -> Vec<(String, Kind)> {
        let changes = git.status().unwrap().unwrap().changes.into_iter();
        changes.map(|it| (it.path, it.kind)).collect()
    }

    fn commit_all(git: &Git, message: &str) -> Result<()> {
        let status = git.status()?.unwrap();
        git.commit(&status.changes, message, status.is_merging)
    }

    #[test]
    fn keeps_versions() {
        let folder = tempfile::tempdir().unwrap();
        let git = project(folder.path(), "a");
        let write = |name: &str, text: &str| fs::write(git.folder.join(name), text).unwrap();
        assert_eq!(git.status().unwrap(), None);
        git.init().unwrap();
        assert!(!git.knows_user());
        assert!(git.set_user("Ada", " ").is_err());
        git.set_user("Ada", "ada@example.com").unwrap();
        assert!(git.knows_user());

        write("main.tex", "one\ntwo\n");
        // Signs that Git takes as patterns; Windows allows no `*` in names.
        write(
            if cfg!(windows) {
                "ü -x[1].tex"
            } else {
                "ü -x*.tex"
            },
            "odd name\n",
        );
        write("other.tex", "later\n");
        let status = git.status().unwrap().unwrap();
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert!(!status.has_commits);
        assert_eq!(status.changes.len(), 3);
        assert_eq!(git.diff(&status.changes[0], false).unwrap(), "+one\n+two\n");
        let chosen: Vec<_> = status
            .changes
            .into_iter()
            .filter(|it| it.path != "other.tex")
            .collect();
        assert!(git.commit(&chosen, " ", false).is_err());
        // A message that looks like an option is still a message.
        git.commit(&chosen, "--amend", false).unwrap();
        assert_eq!(kinds(&git), [("other.tex".to_string(), Kind::New)]);
        commit_all(&git, "The rest").unwrap();

        write("main.tex", "one\n2\n");
        fs::remove_file(git.folder.join("other.tex")).unwrap();
        let found = kinds(&git);
        assert_eq!(
            found,
            [
                ("main.tex".into(), Kind::Changed),
                ("other.tex".into(), Kind::Deleted)
            ]
        );
        let status = git.status().unwrap().unwrap();
        let patch = git.diff(&status.changes[0], true).unwrap();
        assert!(
            patch.starts_with("@@") && patch.contains("-two\n+2\n"),
            "{patch}"
        );
        commit_all(&git, "Change").unwrap();
        assert!(kinds(&git).is_empty());
    }

    #[test]
    fn looks_only_at_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let all = project(folder.path(), "all");
        all.init().unwrap();
        all.set_user("Ada", "ada@example.com").unwrap();
        let part = project(folder.path(), "all/my part");
        fs::write(all.folder.join("outside"), "x").unwrap();
        fs::write(part.folder.join("a.tex"), "x\n").unwrap();
        assert_eq!(kinds(&part), [("a.tex".to_string(), Kind::New)]);
        commit_all(&part, "Part").unwrap();
        assert_eq!(kinds(&all), [("outside".to_string(), Kind::New)]);
        fs::write(part.folder.join("a.tex"), "y\n").unwrap();
        let status = part.status().unwrap().unwrap();
        let patch = part.diff(&status.changes[0], true).unwrap();
        assert!(patch.contains("-x\n+y\n"), "{patch}");
    }

    #[test]
    fn pushes_and_pulls() {
        let folder = tempfile::tempdir().unwrap();
        let server = project(folder.path(), "server");
        server.run(&["init", "--bare"], b"").unwrap();
        let address = server.folder.to_str().unwrap();
        let [ada, bob] = ["ada", "bob"].map(|it| project(folder.path(), it));
        let write = |git: &Git, text: &str| fs::write(git.folder.join("a.tex"), text).unwrap();
        let status = |git: &Git| git.status().unwrap().unwrap();
        ada.init().unwrap();
        ada.set_user("Ada", "ada@example.com").unwrap();
        write(&ada, "one\n");
        commit_all(&ada, "One").unwrap();
        assert!(ada.push(&status(&ada)).is_err());
        assert!(ada.publish("/no/such/place").is_err());
        assert!(status(&ada).remotes.is_empty());
        ada.publish(address).unwrap();
        assert_eq!(status(&ada).upstream.as_deref(), Some("origin/main"));
        bob.run(&["clone", "--quiet", address, "."], b"").unwrap();

        write(&ada, "ada\n");
        commit_all(&ada, "Ada").unwrap();
        assert_eq!(status(&ada).ahead, 1);
        ada.push(&status(&ada)).unwrap();
        assert_eq!(status(&ada).ahead, 0);
        write(&bob, "bob\n");
        commit_all(&bob, "Bob").unwrap();
        let problem = bob.push(&status(&bob)).unwrap_err().to_string();
        assert!(problem.contains("Pull first"), "{problem}");
        assert!(bob.pull().unwrap_err().to_string().contains("<<<<<<<"));
        assert_eq!(kinds(&bob), [("a.tex".to_string(), Kind::Conflict)]);
        assert!(commit_all(&bob, "Both").is_err());
        write(&bob, "both\n");
        commit_all(&bob, "Both").unwrap();
        bob.push(&status(&bob)).unwrap();
        ada.pull().unwrap();
        assert_eq!(
            fs::read_to_string(ada.folder.join("a.tex")).unwrap().trim(),
            "both"
        );
    }
}
