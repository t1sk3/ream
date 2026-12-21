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

/// Where people report problems.
const ISSUES: &str = "https://github.com/t1sk3/ream/issues/new";
/// Browsers and GitHub refuse longer addresses.
const MAX_BODY: usize = 5000;
/// Older reports are let go.
const KEPT: usize = 10;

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
    let time = |path: &PathBuf| {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        name.trim_start_matches("crash-")
            .parse::<u128>()
            .unwrap_or(0)
    };
    reports.sort_by_key(|it| std::cmp::Reverse(time(it)));
    reports
}

impl Report {
    /// It is kept, but not offered again.
    pub fn looked_at(&self) {
        fs::rename(&self.path, self.path.with_extension("seen")).ok();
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
    fn long_reports_are_cut() {
        let text = "é".repeat(MAX_BODY * 2);
        let report = Report {
            path: PathBuf::new(),
            text,
        };
        assert!(report.issue_url().len() < MAX_BODY * 4);
    }
}
