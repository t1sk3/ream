//! Changes that other programs make in the project, such as another editor
//! or a script that draws a figure: open files take them over, the files
//! list follows, and previews are built again, LaTeX ones too.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::StreamExt as _;
use gpui_kit::gpui::{Context, Task, Window};
use notify::{EventKind, RecursiveMode, Watcher as _};

use super::Workspace;

/// How long to wait for more changes, as programs often write several files
/// or one file in steps.
const SETTLE: Duration = Duration::from_millis(300);

/// What other programs leave next to the files, and what builds make.
const NOT_SOURCES: &[&str] = &[
    "aux",
    "bbl",
    "bcf",
    "blg",
    "fdb_latexmk",
    "fls",
    "gz",
    "lof",
    "log",
    "lot",
    "nav",
    "out",
    "snm",
    "swp",
    "tmp",
    "toc",
    "xdv",
    "bak",
];

pub(super) struct Watch {
    _watcher: notify::RecommendedWatcher,
    _task: Task<()>,
}

/// One settled batch of changes.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Changes {
    pub paths: Vec<PathBuf>,
    /// Files came or went, so the files list changes.
    pub came_or_went: bool,
    /// Only files that are no sources came or went, such as what a build
    /// makes: the list changes, and nothing else.
    pub others_came_or_went: bool,
    /// Commits or branches changed, perhaps in a terminal.
    pub versions: bool,
}

impl Changes {
    pub(super) fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.others_came_or_went && !self.versions
    }
}

impl Workspace {
    /// Starts watching the project folder. A folder that cannot be watched,
    /// as one with too many subfolders for the system, is looked at again
    /// when Ream comes back to the front, as before.
    pub(super) fn watch_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch = None;
        // Its thread would make tests depend on timing; they hand changes
        // to take_outside_changes themselves.
        if cfg!(test) {
            return;
        }
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let (sender, mut receiver) = futures_channel::mpsc::unbounded();
        let watched = folder.clone();
        let handler = move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event {
                sender.unbounded_send(event).ok();
            }
        };
        let Ok(mut watcher) = notify::recommended_watcher(handler) else {
            return;
        };
        if watcher.watch(&folder, RecursiveMode::Recursive).is_err() {
            return;
        }
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Some(first) = receiver.next().await {
                cx.background_executor().timer(SETTLE).await;
                let mut changes = Changes::default();
                changes.add(&first, &watched);
                while let Ok(event) = receiver.try_recv() {
                    changes.add(&event, &watched);
                }
                if changes.is_empty() {
                    continue;
                }
                let done = this.update_in(cx, |this, window, cx| {
                    this.take_outside_changes(changes, window, cx);
                });
                if done.is_err() {
                    break;
                }
            }
        });
        self.watch = Some(Watch {
            _watcher: watcher,
            _task: task,
        });
    }

    pub(super) fn take_outside_changes(
        &mut self,
        changes: Changes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut outside = false;
        for path in &changes.paths {
            let open = self
                .tabs
                .documents
                .iter()
                .find(|it| it.document.read(cx).path() == Some(path.as_path()));
            match open {
                // Unless it is Ream's own save, which is on disk already.
                Some(open) => {
                    let document = open.document.clone();
                    if document.update(cx, |it, _| it.differs_from_saved()) {
                        document.update(cx, |it, cx| it.reload(window, cx));
                        outside = true;
                    }
                }
                None => outside = true,
            }
        }
        self.follow_linked_tables(&changes.paths, cx);
        if changes.came_or_went {
            self.scan_folder(cx);
        } else {
            if !changes.paths.is_empty() {
                // Others get it at once, not when Ream comes to the front.
                self.compare_session_with_disk(cx);
            }
            if changes.others_came_or_went {
                self.scan_tree(cx);
            }
            if changes.versions {
                self.refresh_git(cx);
            }
        }
        if outside {
            self.use_versions(cx);
            self.refresh_previews(true, |_| true, cx);
        }
    }
}

impl Changes {
    pub(super) fn add(&mut self, event: &notify::Event, folder: &Path) {
        let came_or_went = match event.kind {
            EventKind::Create(_) | EventKind::Remove(_) => true,
            EventKind::Modify(notify::event::ModifyKind::Name(_)) => true,
            EventKind::Modify(notify::event::ModifyKind::Metadata(_)) => return,
            EventKind::Modify(_) | EventKind::Any => false,
            EventKind::Access(_) | EventKind::Other => return,
        };
        for path in &event.paths {
            let Ok(inside) = path.strip_prefix(folder) else {
                continue;
            };
            if is_versions(inside) {
                self.versions = true;
                continue;
            }
            if !is_source(path, folder) {
                self.others_came_or_went |= came_or_went && !is_hidden(inside);
                continue;
            }
            self.came_or_went |= came_or_went;
            if !self.paths.contains(path) {
                self.paths.push(path.clone());
            }
        }
    }
}

fn is_hidden(inside: &Path) -> bool {
    inside.components().any(|it| {
        let name = it.as_os_str().to_string_lossy();
        // Also Emacs's #main.tex# and other editors' files.
        name.starts_with('.') || name.starts_with('#') || name.ends_with('~')
    })
}

/// Whether Git keeps what changed there about commits and branches. Its
/// other files change while it works, and say nothing new.
fn is_versions(inside: &Path) -> bool {
    let Ok(git) = inside.strip_prefix(".git") else {
        return false;
    };
    let name = git.to_string_lossy();
    name == "HEAD" || name == "index" || name == "MERGE_HEAD" || git.starts_with("refs")
}

/// Whether a change of `path` can change what the project looks like.
fn is_source(path: &Path, folder: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(folder) else {
        return false;
    };
    let hidden = is_hidden(inside);
    let name = inside.file_name().map(|it| it.to_string_lossy());
    // Vim tries whether it may write with a file named 4913.
    let probe = name
        .as_deref()
        .is_some_and(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()));
    let made = inside.extension().is_some_and(|it| {
        NOT_SOURCES.contains(&it.to_string_lossy().to_ascii_lowercase().as_str())
    });
    !hidden && !probe && !made && !is_built_pdf(path)
}

/// A PDF that a build or an export made of a document beside it, such as
/// `main.pdf` next to `main.tex`. Other PDFs are pictures, such as a graph
/// that another program exports, and the document has to follow them.
fn is_built_pdf(path: &Path) -> bool {
    let is_pdf = path
        .extension()
        .is_some_and(|it| it.eq_ignore_ascii_case("pdf"));
    is_pdf
        && ["tex", "typ", "ltx"]
            .iter()
            .any(|it| path.with_extension(it).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_of_sources_count() {
        let project = tempfile::tempdir().unwrap();
        let folder = project.path();
        std::fs::write(folder.join("main.tex"), "").unwrap();
        let counts = |path: &str| is_source(&folder.join(path), folder);
        assert!(counts("main.tex"));
        assert!(counts("chapters/one.tex"));
        assert!(counts("figures/plot.png"));
        assert!(counts("refs.bib"));
        assert!(!counts(".git/index"));
        assert!(!counts("chapters/.one.tex.swp"));
        assert!(!counts("main.tex~"));
        assert!(!counts("#main.tex#"));
        assert!(!counts("4913"));
        assert!(!counts("main.pdf"));
        assert!(!counts("main.PDF"));
        // A graph that another program exports.
        assert!(counts("figures/plot.pdf"));
        assert!(counts("other.pdf"));
        assert!(!counts("main.synctex.gz"));
        assert!(!counts("main.AUX"));
        assert!(!is_source(Path::new("/elsewhere/a.tex"), folder));
    }

    #[test]
    fn only_pdfs_beside_their_document_are_built_ones() {
        let project = tempfile::tempdir().unwrap();
        let folder = project.path();
        for name in ["thesis.tex", "notes.typ"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        assert!(is_built_pdf(&folder.join("thesis.pdf")));
        assert!(is_built_pdf(&folder.join("notes.pdf")));
        assert!(!is_built_pdf(&folder.join("results.pdf")));
        assert!(!is_built_pdf(&folder.join("figures/thesis.pdf")));
        assert!(!is_built_pdf(&folder.join("thesis.png")));
    }

    #[test]
    fn a_batch_says_whether_files_came_or_went() {
        use notify::event::{CreateKind, DataChange, ModifyKind};
        let project = tempfile::tempdir().unwrap();
        let folder = project.path();
        std::fs::write(folder.join("main.tex"), "").unwrap();
        let event = |kind, path: &str| notify::Event::new(kind).add_path(folder.join(path));
        let mut changes = Changes::default();
        changes.add(
            &event(
                EventKind::Modify(ModifyKind::Data(DataChange::Content)),
                "a.tex",
            ),
            folder,
        );
        changes.add(
            &event(
                EventKind::Modify(ModifyKind::Data(DataChange::Content)),
                "a.tex",
            ),
            folder,
        );
        changes.add(
            &event(EventKind::Access(notify::event::AccessKind::Any), "b.tex"),
            folder,
        );
        assert_eq!(
            changes,
            Changes {
                paths: vec![folder.join("a.tex")],
                ..Changes::default()
            }
        );
        changes.add(
            &event(EventKind::Create(CreateKind::File), ".git/x"),
            folder,
        );
        assert!(!changes.came_or_went);
        assert!(!changes.versions && !changes.others_came_or_went);
        changes.add(&event(EventKind::Create(CreateKind::File), "b.tex"), folder);
        assert!(changes.came_or_went);
        // A commit in a terminal.
        changes.add(
            &event(EventKind::Modify(ModifyKind::Any), ".git/refs/heads/main"),
            folder,
        );
        assert!(changes.versions);

        let mut built = Changes::default();
        built.add(
            &event(EventKind::Create(CreateKind::File), "main.pdf"),
            folder,
        );
        built.add(
            &event(EventKind::Create(CreateKind::File), ".hidden.pdf"),
            folder,
        );
        assert!(built.paths.is_empty() && built.others_came_or_went && !built.is_empty());
        let mut written = Changes::default();
        written.add(
            &event(
                EventKind::Modify(ModifyKind::Data(DataChange::Content)),
                "main.pdf",
            ),
            folder,
        );
        written.add(
            &event(EventKind::Create(CreateKind::File), ".git/index.lock"),
            folder,
        );
        assert!(written.is_empty(), "{written:?}");
    }
}
