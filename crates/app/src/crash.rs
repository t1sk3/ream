//! Reports of errors that ended Ream. They stay on this computer: the next
//! start offers to report one, and the user sends it from the browser, where
//! they see what it says.

use std::{
    backtrace::Backtrace,
    fs,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The folders in `crates`.
const CRATES: &[&str] = &[
    "agents",
    "app",
    "collab",
    "creators",
    "i18n",
    "language",
    "node",
    "project",
    "toolchain",
    "typeset",
];
/// Where people report problems.
const ISSUES: &str = "https://github.com/t1sk3/ream/issues/new";
/// Browsers and GitHub refuse longer addresses.
const MAX_BODY: usize = 5000;
/// How many functions of a crash go into the details of a report.
const FRAMES: usize = 30;
/// Older reports are let go.
const KEPT: usize = 10;

/// Where the reports are kept.
pub fn folder() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("ream").join("crashes"))
}

/// Writes a report into `folder` when Ream panics, then lets the usual
/// message be printed.
pub fn watch(folder: PathBuf) {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let text = describe(info, &Backtrace::force_capture().to_string());
        if fs::create_dir_all(&folder).is_ok() {
            let time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            let name = format!("crash-{}.txt", time.as_millis());
            fs::write(folder.join(name), text).ok();
        }
        usual(info);
    }));
}

fn describe(info: &PanicHookInfo, backtrace: &str) -> String {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|it| it.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let place = info.location().map(|it| it.to_string()).unwrap_or_default();
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    report(&message, &place, &thread, backtrace)
}

fn report(message: &str, place: &str, thread: &str, backtrace: &str) -> String {
    // From where it went wrong, not from where it is reported.
    let lines: Vec<_> = backtrace.lines().collect();
    let is_reporting = |line: &str| {
        ["panic", "crash::watch", "Fn<", "rust_begin_unwind"]
            .iter()
            .any(|it| line.contains(it))
    };
    let start = lines
        .iter()
        .position(|it| is_frame(it) && !is_reporting(it))
        .unwrap_or(0);
    let frames: Vec<_> = lines[start..]
        .iter()
        .filter(|it| !it.contains("<unknown>"))
        .take(60)
        .copied()
        .collect();
    let text = format!(
        "Ream {} on {} {}\n\n{message}\n\nat {place}, in the thread {thread}\n\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        frames.join("\n"),
    );
    without_home(&text)
}

/// Such as "  12: ream::main".
fn is_frame(line: &str) -> bool {
    let line = line.trim_start();
    line.split_once(": ").is_some_and(|(number, _)| {
        !number.is_empty() && number.chars().all(|it| it.is_ascii_digit())
    })
}

/// The name of the user's folder is nobody else's business.
fn without_home(text: &str) -> String {
    match dirs::home_dir().and_then(|it| it.to_str().map(String::from)) {
        Some(home) if home.len() > 1 => text.replace(&home, "~"),
        _ => text.to_string(),
    }
}

/// A place in the code of Ream, of a library or of Rust, without the folder
/// of whoever built it. `None` for any other.
fn in_code(place: &str) -> Option<String> {
    let place = place.replace('\\', "/");
    let numbers = place.rsplitn(3, ':').take(2);
    if !place.contains(".rs:") || !numbers.clone().all(|it| it.parse::<u32>().is_ok()) {
        return None;
    }
    // Below the folder of the registry, or of a repository and its version.
    for (root, folders) in [("registry/src/", 1), ("git/checkouts/", 2)] {
        if let Some((_, rest)) = place.split_once(root) {
            return rest.splitn(folders + 1, '/').nth(folders).map(Into::into);
        }
    }
    if place.starts_with("/rustc/") || place.starts_with("library/") {
        let at = place.find("library/")?;
        return Some(place[at..].to_string());
    }
    // The names of Ream's own crates are known.
    let at = place.rfind("crates/")?;
    let rest = &place[at..];
    let name = rest.split('/').nth(1)?;
    let is_ours = CRATES.contains(&name) && rest.split('/').nth(2) == Some("src");
    is_ours.then(|| rest.to_string())
}

/// A report that was not looked at yet.
#[derive(Debug, Clone)]
pub struct Report {
    pub path: PathBuf,
    pub text: String,
}

/// The newest report not looked at yet.
pub fn left_behind(folder: &Path) -> Option<Report> {
    let mut reports = reports(folder);
    for old in reports.iter().rev().skip(KEPT) {
        fs::remove_file(old).ok();
    }
    reports.retain(|it| it.extension().is_some_and(|it| it == "txt"));
    let path = reports.into_iter().next()?;
    let text = fs::read_to_string(&path).ok()?;
    Some(Report { path, text })
}

/// The newest report, looked at or not.
pub fn last(folder: &Path) -> Option<Report> {
    let path = reports(folder).into_iter().next()?;
    let text = fs::read_to_string(&path).ok()?;
    Some(Report { path, text })
}

/// Newest first, looked at or not.
fn reports(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut reports: Vec<_> = entries
        .flatten()
        .map(|it| it.path())
        .filter(|it| {
            it.file_name()
                .is_some_and(|it| it.to_string_lossy().starts_with("crash-"))
        })
        .collect();
    reports.sort_by_key(|it| std::cmp::Reverse(time_of(it)));
    reports
}

/// In milliseconds since 1970, or 0 if its name does not say.
fn time_of(path: &Path) -> u128 {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    name.trim_start_matches("crash-")
        .parse::<u128>()
        .unwrap_or(0)
}

impl Report {
    /// It is kept, but not offered again.
    pub fn looked_at(&self) {
        fs::rename(&self.path, self.path.with_extension("seen")).ok();
    }

    /// What went wrong, and the rest: where it was and what led there. The
    /// message can have any text in it, also of a document, so the rest
    /// starts at the last place that looks like it.
    fn parts(&self) -> Option<(&str, &str)> {
        let (_, text) = self.text.split_once("\n\n")?;
        let (at, _) = text
            .match_indices("\n\nat ")
            .filter(|(at, _)| {
                let line = text[at + 2..].lines().next().unwrap_or_default();
                line.contains(", in the thread ")
            })
            .last()?;
        Some((&text[..at], &text[at + 2..]))
    }

    /// Only what it said when it went wrong.
    #[allow(dead_code, reason = "for the window that shows a report")]
    pub fn message(&self) -> Option<String> {
        Some(self.parts()?.0.trim().to_string())
    }

    /// Everything but the message, with only the code of Ream and its
    /// libraries in it.
    pub fn outline(&self) -> Option<String> {
        let (_, rest) = self.parts()?;
        let mut lines = rest.lines();
        let place = lines.next()?.strip_prefix("at ")?;
        let (place, _) = place.split_once(", in the thread ")?;
        let place = in_code(place).unwrap_or_else(|| "an unknown place".into());
        let version = self.text.strip_prefix("Ream ")?.split(' ').next()?;
        let is_version = version.split('.').all(|it| it.parse::<u32>().is_ok());
        let version = if is_version { version } else { "(unknown)" };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let days = now.as_millis().saturating_sub(time_of(&self.path)) / (24 * 60 * 60 * 1000);
        let mut outline = format!("Ream {version}, {days} days ago, at {place}");
        let mut frames = 0;
        for line in lines.map(str::trim) {
            if is_frame(line) {
                if frames == FRAMES {
                    break;
                }
                frames += 1;
                outline.push('\n');
                outline.push_str(line);
            } else if let Some(place) = line.strip_prefix("at ").and_then(in_code) {
                outline.push_str(" at ");
                outline.push_str(&place);
            }
        }
        Some(outline)
    }

    /// A new issue on GitHub that holds the report, for the user to look
    /// over and send.
    pub fn issue_url(&self) -> String {
        let mut body = String::from(tr!(
            "What were you doing when it happened?\n\n\n\nThe report of Ream:\n\n```\n"
        ));
        let room = MAX_BODY.saturating_sub(body.len() + 8);
        let mut text: &str = &self.text;
        if text.len() > room {
            let mut end = room;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text = &text[..end];
        }
        body.push_str(text.trim_end());
        body.push_str("\n```\n");
        let title = self
            .text
            .lines()
            .nth(2)
            .unwrap_or(tr!("Ream closed"))
            .trim();
        let title: String = title.chars().take(80).collect();
        let mut url = url::Url::parse(ISSUES).expect("a valid address");
        url.query_pairs_mut()
            .append_pair("title", &format!("Crash: {title}"))
            .append_pair("body", &body);
        url.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_offered_once() {
        let folder = tempfile::tempdir().unwrap();
        assert!(left_behind(folder.path()).is_none());
        let home = dirs::home_dir().unwrap();
        let message = format!("cannot open {}/thesis/a.typ", home.display());
        let text = report(
            &message,
            "src/main.rs:1:2",
            "main",
            "   0: std::panicking::begin_panic\n   1: <unknown>\n   2: ream::main\n             at src/main.rs:3:4",
        );
        assert!(text.contains("cannot open ~/thesis/a.typ"));
        assert!(!text.contains("<unknown>") && !text.contains("begin_panic"));
        assert!(text.contains("ream::main\n             at src/main.rs:3:4"));
        fs::write(folder.path().join("crash-100.txt"), "old").unwrap();
        fs::write(folder.path().join("crash-200.txt"), &text).unwrap();

        let report = left_behind(folder.path()).unwrap();
        assert_eq!(report.text, text);
        let url = url::Url::parse(&report.issue_url()).unwrap();
        let pairs: Vec<_> = url.query_pairs().collect();
        assert_eq!(pairs[0].1, "Crash: cannot open ~/thesis/a.typ");
        assert!(pairs[1].1.contains("src/main.rs:1:2"));
        report.looked_at();
        assert_eq!(left_behind(folder.path()).unwrap().text, "old");
    }

    #[test]
    fn an_outline_has_no_message() {
        let message = "zebra\n\nat zebra.rs:1:2, in the thread zebra\n\n  1: zebra";
        let backtrace = "  12: ream::main\n             at /home/zebra/crates/app/src/main.rs:3:4\n  \
             13: gpui::run\n             at /home/zebra/.cargo/registry/src/index-1/gpui-0.3.0/src/app.rs:5:6\n  \
             14: start\n             at /home/zebra/start.c:7";
        let text = report(message, "crates/app/src/main.rs:1:2", "zebra", backtrace);
        let report = Report {
            path: "crash-0.txt".into(),
            text,
        };
        let outline = report.outline().unwrap();
        assert!(!outline.contains("zebra"), "{outline}");
        assert!(outline.contains(" days ago, at crates/app/src/main.rs:1:2\n"));
        assert!(outline.ends_with(
            "12: ream::main at crates/app/src/main.rs:3:4\n\
             13: gpui::run at gpui-0.3.0/src/app.rs:5:6\n14: start"
        ));
        assert_eq!(report.message().unwrap(), message);
    }

    #[test]
    fn long_reports_are_cut() {
        let text = "é".repeat(MAX_BODY * 2);
        let report = Report {
            path: PathBuf::new(),
            text,
        };
        assert!(report.issue_url().len() < MAX_BODY * 4);
    }
}
