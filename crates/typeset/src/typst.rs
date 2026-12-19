use std::{
    ops::Range,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub is_error: bool,
    pub message: String,
    pub hints: Vec<String>,
    /// File below the project root and byte range, when known.
    pub place: Option<(PathBuf, Range<usize>)>,
}

pub struct Output {
    /// Missing when the document has errors.
    pub pdf: Option<Vec<u8>>,
    pub problems: Vec<Problem>,
}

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
                files: FileStore::new(ProjectFiles(FsRoot::new(root.to_path_buf()))),
                main: Source::new(main, String::new()),
                time: Time::system(),
            },
        })
    }

    /// Compiles with `text` as the main file, whether or not it is saved.
    pub fn compile(&mut self, text: &str) -> Output {
        self.world.files.reset();
        self.world.time.reset();
        self.world.main.replace(text);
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
        }
    }

    fn problem(&self, diagnostic: &SourceDiagnostic) -> Problem {
        let place = diagnostic.span.id().and_then(|id| {
            let range = self.world.range(diagnostic.span)?;
            Some((PathBuf::from(id.vpath().get_without_slash()), range))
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

struct ProjectFiles(FsRoot);

impl FileLoader for ProjectFiles {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        match id.root() {
            VirtualRoot::Project => self.0.load(id.vpath()),
            VirtualRoot::Package(_) => Err(FileError::Package(PackageError::Other(Some(
                "Typst packages are not supported yet".into(),
            )))),
        }
    }
}

struct ProjectWorld {
    library: LazyHash<Library>,
    files: FileStore<ProjectFiles>,
    main: Source,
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
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            self.files.source(id)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main.id() {
            Ok(Bytes::from_string(self.main.text().to_string()))
        } else {
            self.files.file(id)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        font_store().font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}
