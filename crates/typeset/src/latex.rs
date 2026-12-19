//! Builds LaTeX documents with an installed LaTeX or with Tectonic. Both repeat
//! the compiler and bibliography tools as often as needed.

use std::{
    env, fs,
    io::{self, ErrorKind, Read as _, Seek as _},
    iter,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::{Context as _, Result, bail};

use crate::{Output, Place, Problem, Spot, Target, synctex::Links};

/// What builds the documents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Engine {
    /// An installed LaTeX, such as TeX Live. Its programs are in this folder,
    /// or else on the `PATH`.
    Latexmk(Option<PathBuf>),
    /// The program of this name. It downloads the packages it needs.
    Tectonic(PathBuf),
}

/// Stops the build it was handed to.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Builds one LaTeX document. Intermediate files stay out of the project and
/// are kept between builds, which makes later builds faster.
pub struct Builder {
    main: PathBuf,
    /// Also keeps two builds from using the folder at the same time.
    build_dir: Mutex<tempfile::TempDir>,
    /// The last good PDF with its SyncTeX data. Kept apart, so that jumping
    /// neither waits for a build nor sees half of one.
    shown: Mutex<tempfile::TempDir>,
    has_failed: AtomicBool,
}

impl Builder {
    pub fn new(main: &Path) -> Result<Self> {
        Ok(Self {
            main: main.to_path_buf(),
            build_dir: Mutex::new(tempfile::Builder::new().prefix("rustex-").tempdir()?),
            shown: Mutex::new(tempfile::Builder::new().prefix("rustex-").tempdir()?),
            has_failed: AtomicBool::new(false),
        })
    }

    /// Builds the saved files. Returns `None` if cancelled.
    pub fn build(&self, engine: &Engine, cancel: &Cancel) -> Result<Option<Output>> {
        let build_dir = self.build_dir.lock().expect("build folder lock");
        let folder = self.main.parent().context("the file has no folder")?;
        let name = self.main.file_name().context("the file has no name")?;
        let source = fs::read_to_string(&self.main)?;
        let mut console = tempfile::tempfile()?;

        // A name starting with a dash must not be read as an option.
        let input = Path::new(".").join(name);
        let mut command;
        match engine {
            Engine::Latexmk(programs) => {
                command = match programs {
                    Some(programs) => {
                        // latexmk looks for the others there.
                        let path = env::var_os("PATH").unwrap_or_default();
                        let path = iter::once(programs.clone()).chain(env::split_paths(&path));
                        let mut command = Command::new(programs.join("latexmk"));
                        command.env("PATH", env::join_paths(path)?);
                        command
                    }
                    None => Command::new("latexmk"),
                };
                command
                    // A project's latexmkrc is a Perl program, and shell escape
                    // lets a document run commands. Opening a file must not do
                    // either.
                    .args(["-norc", "-latexoption=-no-shell-escape"])
                    .args(["-interaction=nonstopmode", "-file-line-error", "-synctex=1"])
                    .arg(engine_option(&source))
                    .arg(format!("-outdir={}", build_dir.path().display()))
                    // It would repeat an error as long as the text is the same,
                    // even if the missing package has been installed.
                    .args(self.has_failed.load(Ordering::Relaxed).then_some("-g"))
                    // Do not break log lines after 79 characters.
                    .env("max_print_line", "10000");
            }
            Engine::Tectonic(program) => {
                command = Command::new(program);
                command
                    .args(["-X", "compile", "--untrusted", "--synctex", "--keep-logs"])
                    .arg("--outdir")
                    .arg(build_dir.path());
            }
        }
        command
            .arg(input)
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(console.try_clone()?)
            .stderr(console.try_clone()?);
        let Some(success) = run(&mut command, cancel)? else {
            return Ok(None);
        };
        self.has_failed.store(!success, Ordering::Relaxed);

        let stem = build_dir.path().join(name);
        let log = fs::read(stem.with_extension("log")).unwrap_or_default();
        let mut log = String::from_utf8_lossy(&log).into_owned();
        let mut problems = match engine {
            Engine::Latexmk(_) => parse_log(&log),
            Engine::Tectonic(_) => {
                console.rewind()?;
                let mut text = Vec::new();
                console.read_to_end(&mut text)?;
                let mut problems = parse_tectonic(&String::from_utf8_lossy(&text), &log);
                if engine_option(&source) == "-pdflua" {
                    problems.push(Problem {
                        is_error: false,
                        message: "Tectonic cannot run LuaLaTeX and used XeLaTeX".into(),
                        hints: vec!["install TeX Live to use LuaLaTeX".into()],
                        place: None,
                    });
                }
                problems
            }
        };
        if !success && !problems.iter().any(|problem| problem.is_error) {
            console.rewind()?;
            let mut text = Vec::new();
            console.read_to_end(&mut text)?;
            let text = String::from_utf8_lossy(&text);
            log = format!("{log}\n{text}");
            let last = text.lines().rfind(|line| !line.trim().is_empty());
            problems.insert(
                0,
                Problem {
                    is_error: true,
                    message: last.unwrap_or("LaTeX failed").trim().to_string(),
                    hints: Vec::new(),
                    place: None,
                },
            );
        }
        let pdf = if success {
            let pdf = stem.with_extension("pdf");
            let shown = self.shown.lock().expect("shown folder lock");
            fs::copy(&pdf, shown.path().join(SHOWN)).context("LaTeX produced no PDF")?;
            let synctex = shown.path().join(SHOWN).with_extension("synctex.gz");
            fs::copy(stem.with_extension("synctex.gz"), synctex).ok();
            Some(fs::read(pdf)?)
        } else {
            None
        };
        Ok(Some(Output {
            pdf,
            problems,
            log: Some(log),
        }))
    }
}

const SHOWN: &str = "shown.pdf";

impl Builder {
    /// What is at a point of the last good document.
    pub fn target_at(&self, spot: Spot) -> Result<Option<Target>> {
        let links = self.links()?;
        let Some((file, line)) = links.source_at(spot) else {
            return Ok(None);
        };
        Ok(Some(Target::Source(Place {
            file: self.resolve(file)?,
            line,
            range: None,
        })))
    }

    /// Where a line, counted from 1, ended up in the last good document.
    pub fn spot_of(&self, file: &Path, line: usize) -> Result<Option<Spot>> {
        let is_file = |path: &Path| self.resolve(path).is_ok_and(|path| path == file);
        Ok(self.links()?.spot_of(is_file, line))
    }

    /// Files are recorded as `/folder/./main.tex`.
    fn resolve(&self, file: &Path) -> io::Result<PathBuf> {
        let folder = self.main.parent().unwrap_or(Path::new("."));
        folder.join(file).canonicalize()
    }

    fn links(&self) -> Result<Links> {
        let shown = self.shown.lock().expect("shown folder lock");
        Links::read(&shown.path().join(SHOWN).with_extension("synctex.gz"))
    }
}

/// Keeps Windows from opening a console.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// Honours `% !TEX program = xelatex`, as most LaTeX editors do.
fn engine_option(source: &str) -> &'static str {
    let program = magic_comment(source, &["program", "ts-program"]);
    match program.map(str::to_ascii_lowercase).as_deref() {
        Some("xelatex") => "-pdfxe",
        Some("lualatex") => "-pdflua",
        _ => "-pdf",
    }
}

/// The main file named by `% !TEX root = ../thesis.tex`, relative to the file.
pub fn root_comment(source: &str) -> Option<&str> {
    magic_comment(source, &["root"])
}

fn magic_comment<'a>(source: &'a str, keys: &[&str]) -> Option<&'a str> {
    source.lines().take(20).find_map(|line| {
        let comment = line.trim().strip_prefix('%')?.trim();
        let (key, value) = comment.split_once('=')?;
        let key = key.to_ascii_lowercase();
        let mut words = key.split_whitespace();
        (words.next()? == "!tex" && keys.contains(&words.next()?)).then(|| value.trim())
    })
}

/// Returns whether the command succeeded, or `None` if it was cancelled.
fn run(command: &mut Command, cancel: &Cancel) -> Result<Option<bool>> {
    // latexmk starts other programs, which have to stop with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, NO_WINDOW);
    if cancel.is_cancelled() {
        return Ok(None);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            bail!("LaTeX is not installed")
        }
        Err(error) => return Err(error).context("starting LaTeX"),
    };
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.success()));
        }
        if cancel.is_cancelled() {
            stop(&mut child);
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn stop(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if let Some(group) = Pid::from_raw(child.id().cast_signed()) {
        kill_process_group(group, Signal::KILL).ok();
    }
}

#[cfg(windows)]
fn stop(child: &mut Child) {
    Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
    child.kill().ok();
}

/// Tectonic stops at the first error and reports it on the console.
fn parse_tectonic(console: &str, log: &str) -> Vec<Problem> {
    let log = join_broken_lines(log);
    let mut problems: Vec<Problem> = Vec::new();
    for line in console.lines() {
        let Some(error) = line.strip_prefix("error: ") else {
            continue;
        };
        let (place, message) = match file_line_error(error) {
            Some((place, message)) => (Some(place), message),
            None => (None, error),
        };
        // General remarks that follow the real reason.
        let is_remark = message.contains("something bad happened inside")
            || message.contains("engine had an unrecoverable error");
        if is_remark && !problems.is_empty() {
            continue;
        }
        let mut message = message.to_string();
        if message == "Undefined control sequence"
            && let Some((_, rest)) = log.split_once("! Undefined control sequence.\n")
            && let Some(command) = undefined_command(rest.lines().next())
        {
            message = format!("Undefined command {command}");
        }
        problems.push(Problem {
            is_error: true,
            message,
            hints: Vec::new(),
            place,
        });
    }
    problems.extend(parse_log(&log).into_iter().filter(|it| !it.is_error));
    problems
}

/// Undoes TeX's habit of breaking lines after 79 characters.
fn join_broken_lines(log: &str) -> String {
    let mut joined = String::with_capacity(log.len());
    for line in log.lines() {
        joined.push_str(line);
        if line.chars().count() != 79 {
            joined.push('\n');
        }
    }
    joined
}

/// TeX breaks the source line at the spot it could not handle.
fn undefined_command(source_line: Option<&str>) -> Option<&str> {
    let line = source_line?.strip_prefix("l.")?;
    Some(line[line.rfind('\\')?..].trim())
}

fn parse_log(log: &str) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut lines = log.lines().peekable();
    while let Some(line) = lines.next() {
        let problem = if let Some((place, message)) = file_line_error(line) {
            let mut message = message.to_string();
            if message == "Undefined control sequence."
                && let Some(command) = undefined_command(lines.peek().copied())
            {
                message = format!("Undefined command {command}");
            }
            Problem {
                is_error: true,
                message,
                hints: Vec::new(),
                place: Some(place),
            }
        } else if let Some(message) = line.strip_prefix("! ") {
            // Follow-up to an error that was already reported.
            if message.starts_with("==>") || message.contains("Emergency stop") {
                continue;
            }
            Problem {
                is_error: true,
                message: message.to_string(),
                hints: Vec::new(),
                place: None,
            }
        } else if let Some(message) = warning(line) {
            Problem {
                is_error: false,
                message: message.to_string(),
                hints: Vec::new(),
                place: None,
            }
        } else {
            continue;
        };
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }
    // Says nothing if the reason was reported.
    let is_stop = |problem: &Problem| problem.message == "Emergency stop.";
    if problems.iter().any(|it| it.is_error && !is_stop(it)) {
        problems.retain(|it| !is_stop(it));
    }
    problems.sort_by_key(|problem| !problem.is_error);
    problems
}

/// The file of a package that is not installed, such as `multirow.sty`, if that
/// is what the message is about.
pub fn missing_file(message: &str) -> Option<&str> {
    let (_, rest) = message.split_once("LaTeX Error: File `")?;
    let (file, _) = rest.split_once("' not found")?;
    let ending = Path::new(file).extension()?.to_str()?;
    // Others are most likely files of the project.
    ["sty", "cls", "def", "ldf", "clo", "fd", "bst"]
        .contains(&ending)
        .then_some(file)
}

/// `./chapters/one.tex:12: Undefined control sequence.`
fn file_line_error(line: &str) -> Option<(Place, &str)> {
    let mut from = 0;
    // The path itself may contain colons, as in `C:/thesis.tex`.
    loop {
        let colon = from + line[from..].find(':')?;
        let rest = &line[colon + 1..];
        if let Some((number, message)) = rest.split_once(": ")
            && let Ok(number) = number.parse()
            && Path::new(&line[..colon]).extension().is_some()
        {
            let file = line[..colon].trim_start_matches("./");
            let place = Place {
                file: PathBuf::from(file),
                line: number,
                range: None,
            };
            return (!message.contains("==>")).then_some((place, message.trim()));
        }
        from = colon + 1;
    }
}

fn warning(line: &str) -> Option<&str> {
    let (source, message) = line.split_once(" Warning: ")?;
    let known = source == "LaTeX" || source.starts_with("Package ") || source.starts_with("Class ");
    // We switch it off on purpose; packages that only prefer it still work.
    let ours = message.starts_with("Shell escape feature is not enabled");
    (known && !ours).then(|| message.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_engine_comment() {
        assert_eq!(engine_option("\\documentclass{article}"), "-pdf");
        assert_eq!(engine_option("% !TEX program = xelatex\n"), "-pdfxe");
        assert_eq!(engine_option("%!TeX TS-program = LuaLaTeX\n"), "-pdflua");
        assert_eq!(
            root_comment("% !TEX root = ../a b.tex\n"),
            Some("../a b.tex")
        );
    }

    #[test]
    fn notices_missing_packages() {
        let file = |name| format!("LaTeX Error: File `{name}' not found.");
        assert_eq!(missing_file(&file("a-b.sty")), Some("a-b.sty"));
        assert_eq!(missing_file(&file("plot.png")), None);
        assert_eq!(missing_file("Undefined command \\a"), None);
    }

    #[test]
    fn reads_what_tectonic_says() {
        let console = "\
note: Running TeX ...
error: parts/one.tex:2: Undefined control sequence
error: something bad happened inside XeTeX; its output follows:
error: the XeTeX engine had an unrecoverable error
";
        let warning = "LaTeX Warning: Citation `a-name-that-is-long-enough-to-break' on page 1 undefined on input line 4.";
        let log = format!(
            "{}\n{}\n! Undefined control sequence.\nl.2 Text \\wrong\n",
            &warning[..79],
            &warning[79..]
        );
        let problems = parse_tectonic(console, &log);
        let summary: Vec<_> = problems.iter().map(|it| it.message.as_str()).collect();
        assert_eq!(summary, ["Undefined command \\wrong", &warning[15..]]);
        assert_eq!(problems[0].place.as_ref().unwrap().line, 2);

        let offline = parse_tectonic("error: failed to fetch\n", "");
        assert_eq!(offline[0].message, "failed to fetch");
    }

    #[test]
    fn reads_problems_from_a_log() {
        let log = "\
LaTeX Warning: Reference `a' on page 1 undefined on input line 4.
./parts/one.tex:12: Undefined control sequence.
l.12 Some text \\wrong
                      more text
C:/work/b.tex:3: LaTeX Error: Missing \\begin{document}.
! Emergency stop.
./a.tex:9: Emergency stop.
./a.tex:9:  ==> Fatal error occurred, no output PDF file produced!
(/usr/share/x.sty Package: x 2020: something)
";
        let problems = parse_log(log);
        let summary: Vec<_> = problems
            .iter()
            .map(|problem| {
                let place = problem.place.as_ref();
                (
                    place.map(|it| (it.file.to_str().unwrap(), it.line)),
                    problem.message.as_str(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (Some(("parts/one.tex", 12)), "Undefined command \\wrong"),
                (
                    Some(("C:/work/b.tex", 3)),
                    "LaTeX Error: Missing \\begin{document}."
                ),
                (None, "Reference `a' on page 1 undefined on input line 4."),
            ]
        );
    }
}
