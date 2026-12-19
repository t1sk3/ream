//! Builds Typst documents with another version than the one in Rustex.

use std::{
    ffi::OsString,
    fs,
    io::{Read as _, Seek as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

use anyhow::Result;

use crate::{Output, Place, Problem, fonts, latex::Cancel, process::run};

/// Builds one document from the saved files.
pub struct Builder {
    root: PathBuf,
    main: PathBuf,
    /// Also keeps two builds from writing at the same time.
    build_dir: Mutex<tempfile::TempDir>,
}

impl Builder {
    /// `main` must lie inside `root`.
    pub fn new(root: &Path, main: &Path) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            main: main.to_path_buf(),
            build_dir: Mutex::new(tempfile::Builder::new().prefix("rustex-").tempdir()?),
        })
    }

    /// Tells Typst about fonts in the project.
    fn fonts(&self) -> Vec<OsString> {
        let folder = self.root.join(fonts::FOLDER);
        if folder.is_dir() {
            vec!["--font-path".into(), folder.into()]
        } else {
            Vec::new()
        }
    }

    /// Returns `None` if cancelled.
    pub fn build(&self, program: &Path, cancel: &Cancel) -> Result<Option<Output>> {
        let build_dir = self.build_dir.lock().expect("build folder lock");
        let pdf = build_dir.path().join("document.pdf");
        fs::remove_file(&pdf).ok();
        let mut console = tempfile::tempfile()?;
        let main = self.main.strip_prefix(&self.root).unwrap_or(&self.main);
        let mut command = Command::new(program);
        command
            .args(["compile", "--diagnostic-format", "short", "--root"])
            .arg(&self.root)
            .args(self.fonts())
            // A name starting with a dash must not be read as an option.
            .arg(Path::new(".").join(main))
            .arg(&pdf)
            // Problems are reported relative to this.
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(console.try_clone()?)
            .stderr(console.try_clone()?);
        let Some(success) = run(&mut command, "Typst", cancel)? else {
            return Ok(None);
        };
        console.rewind()?;
        let mut text = Vec::new();
        console.read_to_end(&mut text)?;
        let text = String::from_utf8_lossy(&text);
        let mut problems = parse(&text);
        if !success && !problems.iter().any(|it| it.is_error) {
            let last = text.lines().rfind(|line| !line.trim().is_empty());
            problems.push(Problem {
                is_error: true,
                message: last.unwrap_or("Typst failed").trim().to_string(),
                hints: Vec::new(),
                place: None,
            });
        }
        Ok(Some(Output {
            pdf: success.then(|| fs::read(&pdf)).transpose()?,
            problems,
            log: None,
            bibliography: None,
            console: Some(text.into_owned()),
        }))
    }
}

/// `parts/one.typ:3:1: error: unknown variable: oops`
fn parse(console: &str) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    for line in console.lines() {
        let found = [("error: ", true), ("warning: ", false)]
            .into_iter()
            .filter_map(|(kind, is_error)| Some((line.find(kind)?, kind, is_error)))
            .min_by_key(|it| it.0);
        let Some((start, kind, is_error)) = found else {
            continue;
        };
        let before = line[..start].trim_end();
        let place = place(before);
        if place.is_none() && !before.is_empty() {
            continue;
        }
        let problem = Problem {
            is_error,
            message: line[start + kind.len()..].trim().to_string(),
            hints: Vec::new(),
            place,
        };
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }
    problems.sort_by_key(|problem| !problem.is_error);
    problems
}

/// `parts/one.typ:3:1:`, where the path may contain colons.
fn place(text: &str) -> Option<Place> {
    let mut parts = text.strip_suffix(':')?.rsplitn(3, ':');
    let _column: usize = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let file = parts.next()?;
    let file = file.trim_start_matches("./").trim_start_matches(".\\");
    Some(Place {
        file: file.into(),
        line,
        range: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_typst_says() {
        let console = "\
downloading @preview/a:0.1.0
./main.typ:2:0: warning: unknown font family: x
C:/a b/one.typ:3:1: error: unknown variable: oops
error: failed to load file (error: access denied)
";
        let problems = parse(console);
        let summary: Vec<_> = problems
            .iter()
            .map(|it| {
                let place = it.place.as_ref();
                let place = place.map(|it| (it.file.to_str().unwrap(), it.line));
                (it.is_error, place, it.message.as_str())
            })
            .collect();
        assert_eq!(
            summary,
            [
                (true, Some(("C:/a b/one.typ", 3)), "unknown variable: oops"),
                (true, None, "failed to load file (error: access denied)"),
                (false, Some(("main.typ", 2)), "unknown font family: x"),
            ]
        );
    }

    /// `RUSTEX_TYPST` is the path of a Typst program.
    #[test]
    #[ignore = "needs a Typst program"]
    fn builds_with_a_typst_program() {
        let program = PathBuf::from(std::env::var_os("RUSTEX_TYPST").unwrap());
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("a part")).unwrap();
        let main = root.join("a part").join("main.typ");
        let builder = Builder::new(&root, &main).unwrap();
        let build = |text: &str| {
            fs::write(&main, text).unwrap();
            let output = builder.build(&program, &Cancel::default());
            output.unwrap().unwrap()
        };
        let good = build("= Hello #sys.version");
        assert!(good.pdf.unwrap().starts_with(b"%PDF"));
        assert_eq!(good.problems, []);
        let bad = build("Hello\n#oops");
        assert!(bad.pdf.is_none());
        let place = bad.problems[0].place.clone().unwrap();
        assert_eq!(root.join(place.file), main);
        assert_eq!(place.line, 2);
    }
}
