use std::{
    collections::HashMap,
    num::NonZeroUsize,
    ops::Range,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{Context as _, Result};
use typst::{
    Library, LibraryExt as _, World, WorldExt as _,
    diag::{FileError, FileResult, Severity, SourceDiagnostic},
    foundations::{Bytes, Datetime, Duration},
    introspection::PagedPosition,
    layout::{Abs, Point},
    syntax::{FileId, LinkedNode, RootedPath, Source, SyntaxKind, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_ide::{IdeWorld, Jump, jump_from_click, jump_from_cursor};
use typst_kit::{
    datetime::Time,
    files::{FileLoader, FileStore, FsRoot},
    fonts::{self, FontStore},
};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::{Output, Place, Problem, Spot, Target, packages::Packages};

/// Compiles Typst documents below one project folder.
///
/// Keep it alive between compilations: unchanged parts are then reused.
pub struct Compiler {
    world: ProjectWorld,
    /// The last one without errors.
    document: Option<PagedDocument>,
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
            document: None,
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
        let pdf = match result.output.and_then(|document| {
            let pdf = typst_pdf::pdf(&document, &PdfOptions::default())?;
            Ok((document, pdf))
        }) {
            Ok((document, pdf)) => {
                self.document = Some(document);
                Some(pdf)
            }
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

    /// `None` inside packages, which are not part of the project.
    fn place(&self, id: FileId, range: Range<usize>) -> Option<Place> {
        if !matches!(id.root(), VirtualRoot::Project) {
            return None;
        }
        let source = self.world.source(id).ok()?;
        let before = source.text().get(..range.start)?.matches('\n').count();
        Some(Place {
            file: PathBuf::from(id.vpath().get_without_slash()),
            line: before + 1,
            range: Some(range),
        })
    }

    /// What is at a point of the last good document.
    pub fn target_at(&self, spot: Spot) -> Option<Target> {
        let position = PagedPosition {
            page: NonZeroUsize::new(spot.page + 1)?,
            point: Point::new(Abs::pt(spot.x.into()), Abs::pt(spot.y.into())),
        };
        match jump_from_click(&self.world, self.document.as_ref()?, &position)? {
            Jump::File(id, offset) => Some(Target::Source(self.place(id, offset..offset)?)),
            Jump::Url(url) => Some(Target::Url(url.as_str().to_string())),
            Jump::Position(position) => Some(Target::Spot(to_spot(&position))),
        }
    }

    /// Where the text nearest to `offset` ended up in the last good document.
    pub fn spot_of(&self, file: &Path, offset: usize) -> Option<Spot> {
        /// Text near the caret may produce nothing, such as an argument.
        const ATTEMPTS: usize = 50;
        let document = self.document.as_ref()?;
        let root = self.world.files.loader().root.path();
        let path = VirtualPath::virtualize(root, file).ok()?;
        let id = RootedPath::new(VirtualRoot::Project, path).intern();
        let source = self.world.source(id).ok()?;
        let mut texts = Vec::new();
        collect_texts(&LinkedNode::new(source.root()), &mut texts);
        texts.sort_by_key(|text| {
            text.start.saturating_sub(offset) + offset.saturating_sub(text.end)
        });
        let spots = texts
            .iter()
            .take(ATTEMPTS)
            .flat_map(|text| jump_from_cursor(document, &source, text.end));
        spots.map(|position| to_spot(&position)).next()
    }

    fn problem(&self, diagnostic: &SourceDiagnostic) -> Problem {
        let place = diagnostic
            .span
            .id()
            .and_then(|id| self.place(id, self.world.range(diagnostic.span)?))
            // For an error inside a package, where the project uses it.
            .or_else(|| {
                diagnostic
                    .trace
                    .iter()
                    .find_map(|point| self.place(point.span.id()?, self.world.range(point.span)?))
            });
        let package = diagnostic.span.id().and_then(|id| match id.root() {
            VirtualRoot::Package(package) => Some(format!("This comes from {package}")),
            VirtualRoot::Project => None,
        });
        Problem {
            is_error: diagnostic.severity == Severity::Error,
            message: diagnostic.message.to_string(),
            hints: diagnostic
                .hints
                .iter()
                .map(|hint| hint.v.to_string())
                .chain(package)
                .collect(),
            place,
        }
    }
}

fn collect_texts(node: &LinkedNode, texts: &mut Vec<Range<usize>>) {
    if matches!(node.kind(), SyntaxKind::Text | SyntaxKind::MathText) {
        texts.push(node.range());
    }
    for child in node.children() {
        collect_texts(&child, texts);
    }
}

fn to_spot(position: &PagedPosition) -> Spot {
    Spot {
        page: position.page.get() - 1,
        x: position.point.x.to_pt() as f32,
        y: position.point.y.to_pt() as f32,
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
            VirtualRoot::Package(package) => Packages::shared()
                .obtain(package)
                .map_err(FileError::Package)?
                .load(id.vpath()),
        }
    }
}

struct ProjectWorld {
    library: LazyHash<Library>,
    files: FileStore<ProjectFiles>,
    main: FileId,
    time: Time,
}

impl IdeWorld for ProjectWorld {
    fn upcast(&self) -> &dyn World {
        self
    }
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
