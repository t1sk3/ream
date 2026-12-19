use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{Context as _, Result};
use typst::{
    Library, LibraryExt as _, World, WorldExt as _,
    diag::{FileError, FileResult, PackageError, Severity, SourceDiagnostic},
    foundations::{Bytes, Datetime, Duration},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_kit::{
    datetime::Time,
    files::{FileLoader, FileStore, FsRoot},
    fonts::{self, FontStore},
};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::{Output, Place, Problem};

/// Compiles Typst documents below one project folder.
///
/// Keep it alive between compilations: unchanged parts are then reused.
pub struct Compiler {
    world: ProjectWorld,
}

impl Compiler {
    /// `main` must lie inside `root`.
    pub fn new(root: &Path, main: &Path) -> Result<Self> {
        let path = VirtualPath::virtualize(root, main)
            .with_context(|| format!("{} is outside the project", main.display()))?;
        let main = RootedPath::new(VirtualRoot::Project, path).intern();
        Ok(Self {
            world: ProjectWorld {
                library: LazyHash::new(Library::default()),
                files: FileStore::new(ProjectFiles {
                    root: FsRoot::new(root.to_path_buf()),
                    open: HashMap::new(),
                }),
                main,
                time: Time::system(),
            },
        })
    }

    /// Compiles the files on disk, except that `open` files have the given
    /// text. They need not exist on disk.
    pub fn compile(&mut self, open: &[(PathBuf, String)]) -> Output {
        self.world.files.reset();
        let files = self.world.files.loader_mut();
        files.open.clear();
        for (path, text) in open {
            // Files elsewhere cannot be part of this document.
            if let Ok(path) = VirtualPath::virtualize(files.root.path(), path) {
                let id = RootedPath::new(VirtualRoot::Project, path).intern();
                files.open.insert(id, Bytes::from_string(text.clone()));
            }
        }
        self.world.time.reset();
        let result = typst::compile::<PagedDocument>(&self.world);
        let mut diagnostics = result.warnings;
        let pdf = match result
            .output
            .and_then(|document| typst_pdf::pdf(&document, &PdfOptions::default()))
        {
            Ok(pdf) => Some(pdf),
            Err(errors) => {
                diagnostics.extend(errors);
                None
            }
        };
        typst::comemo::evict(10);
        Output {
            pdf,
            problems: diagnostics.iter().map(|it| self.problem(it)).collect(),
            log: None,
        }
    }

    fn problem(&self, diagnostic: &SourceDiagnostic) -> Problem {
        let place = diagnostic.span.id().and_then(|id| {
            let range = self.world.range(diagnostic.span)?;
            let before = self
                .world
                .source(id)
                .ok()?
                .text()
                .get(..range.start)?
                .matches('\n')
                .count();
            Some(Place {
                file: PathBuf::from(id.vpath().get_without_slash()),
                line: before + 1,
                range: Some(range),
            })
        });
        Problem {
            is_error: diagnostic.severity == Severity::Error,
            message: diagnostic.message.to_string(),
            hints: diagnostic
                .hints
                .iter()
                .map(|hint| hint.v.to_string())
                .collect(),
            place,
        }
    }
}

/// Scanning system fonts is slow and the result never changes while running.
fn font_store() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        store.extend(fonts::system());
        store.extend(fonts::embedded());
        store
    })
}

struct ProjectFiles {
    root: FsRoot,
    /// Text in the editor, which may not be saved.
    open: HashMap<FileId, Bytes>,
}

impl FileLoader for ProjectFiles {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(text) = self.open.get(&id) {
            return Ok(text.clone());
        }
        match id.root() {
            VirtualRoot::Project => self.root.load(id.vpath()),
            VirtualRoot::Package(_) => Err(FileError::Package(PackageError::Other(Some(
                "Typst packages are not supported yet".into(),
            )))),
        }
    }
}

struct ProjectWorld {
    library: LazyHash<Library>,
    files: FileStore<ProjectFiles>,
    main: FileId,
    time: Time,
}

impl World for ProjectWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        font_store().book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        font_store().font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}
