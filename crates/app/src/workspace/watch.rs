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
    "pdf",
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
                if changes.paths.is_empty() {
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
            // Others get it at once, not when Ream comes to the front.
            self.compare_session_with_disk(cx);
        }
        if outside {
            self.use_versions(cx);
            self.refresh_previews(true, |_| true, cx);
        }
    }
}

impl Changes {
    fn add(&mut self, event: &notify::Event, folder: &Path) {
        let came_or_went = match event.kind {
            EventKind::Create(_) | EventKind::Remove(_) => true,
            EventKind::Modify(notify::event::ModifyKind::Name(_)) => true,
            EventKind::Modify(notify::event::ModifyKind::Metadata(_)) => return,
            EventKind::Modify(_) | EventKind::Any => false,
            EventKind::Access(_) | EventKind::Other => return,
        };
        for path in &event.paths {
            if is_source(path, folder) {
                self.came_or_went |= came_or_went;
                if !self.paths.contains(path) {
                    self.paths.push(path.clone());
                }
            }
        }
    }
}

/// Whether a change of `path` can change what the project looks like.
fn is_source(path: &Path, folder: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(folder) else {
        return false;
    };
    let hidden = inside.components().any(|it| {
        let name = it.as_os_str().to_string_lossy();
        // Also Emacs's #main.tex# and other editors' files.
        name.starts_with('.') || name.starts_with('#') || name.ends_with('~')
    });
    let name = inside.file_name().map(|it| it.to_string_lossy());
    // Vim tries whether it may write with a file named 4913.
    let probe = name
        .as_deref()
        .is_some_and(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()));
    let made = inside.extension().is_some_and(|it| {
        NOT_SOURCES.contains(&it.to_string_lossy().to_ascii_lowercase().as_str())
    });
    !hidden && !probe && !made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_of_sources_count() {
        let folder = Path::new("/project");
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
        assert!(!counts("main.synctex.gz"));
        assert!(!counts("main.AUX"));
        assert!(!is_source(Path::new("/elsewhere/a.tex"), folder));
    }

    #[test]
    fn a_batch_says_whether_files_came_or_went() {
        use notify::event::{CreateKind, DataChange, ModifyKind};
        let folder = Path::new("/project");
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
                came_or_went: false
            }
        );
        changes.add(
            &event(EventKind::Create(CreateKind::File), ".git/x"),
            folder,
        );
        assert!(!changes.came_or_went);
        changes.add(&event(EventKind::Create(CreateKind::File), "b.tex"), folder);
        assert!(changes.came_or_went);
    }
}
