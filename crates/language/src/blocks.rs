//! The blocks of notes, such as a definition, and how a document writes them.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

use typst_syntax::{
    SyntaxNode,
    ast::{self, AstNode as _},
};

mod around;

pub use around::{Placed, place};

use crate::structure::{argument, group, only_code};

/// Enough for any real document, and the end of files that include each other.
const MAX_FILES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Block {
    Definition,
    Theorem,
    Example,
    Question,
    Todo,
    Summary,
}

impl Block {
    pub const ALL: [Self; 6] = [
        Self::Definition,
        Self::Theorem,
        Self::Example,
        Self::Question,
        Self::Todo,
        Self::Summary,
    ];

    /// Its name in the style files of the notebooks, in both languages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Definition => "definition",
            Self::Theorem => "theorem",
            Self::Example => "example",
            Self::Question => "question",
            Self::Todo => "todo",
            Self::Summary => "summary",
        }
    }

    /// For people.
    pub fn word(self) -> &'static str {
        match self {
            Self::Definition => tr!("Definition"),
            Self::Theorem => tr!("Theorem"),
            Self::Example => tr!("Example"),
            Self::Question => tr!("Question"),
            Self::Todo => tr!("To do"),
            Self::Summary => tr!("Summary"),
        }
    }

    /// Whether it mostly has a title. The others only cost a Tab with one.
    fn has_title(self) -> bool {
        matches!(self, Self::Definition | Self::Theorem)
    }
}

/// How a name is defined in a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// As in a notebook of Ream, with an optional title.
    Notebook,
    /// By the document itself or a package, so nothing is known of a title.
    Own,
}

/// Which blocks a document has at one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blocks(BTreeMap<String, Form>);

/// Where to look for them.
pub struct Origin<'a> {
    pub language: &'a str,
    /// The file with the caret, and where in it the caret is.
    pub file: &'a Path,
    pub caret: usize,
    /// The one that is built, which may be the same.
    pub main: &'a Path,
    pub project: Option<&'a Path>,
    /// The text of a file, if it is there.
    pub read: &'a dyn Fn(&Path) -> Option<String>,
}

impl Blocks {
    pub fn find(origin: &Origin) -> Self {
        match origin.language {
            "typst" => Self(in_typst(origin, origin.file, Some(origin.caret), 0)),
            "latex" => {
                let mut found = BTreeMap::new();
                in_latex(origin, origin.main, &mut BTreeSet::new(), &mut found);
                Self(found)
            }
            _ => Self::default(),
        }
    }

    /// The code of a block with places to fill in, as the source of a
    /// [`Snippet`](crate::Snippet). Without a definition for it, this is plain
    /// code that needs nothing else.
    pub fn code(&self, block: Block, language: &str) -> String {
        let name = block.name();
        let form = self.0.get(name);
        let has_title = form == Some(&Form::Notebook) && block.has_title();
        let title = if has_title { "[$1]" } else { "" };
        match (language, form) {
            ("typst", Some(_)) => format!("#{name}{title}[\n  $0\n]"),
            ("typst", None) => format!("*{}.* $0", block.word()),
            (_, Some(_)) => format!("\\begin{{{name}}}{title}\n  $0\n\\end{{{name}}}"),
            (_, None) => format!("\\textbf{{{}.}} $0", block.word()),
        }
    }
}

/// `folder/path` without `..`, so that it is the name of an open document.
fn join(folder: &Path, path: &str) -> PathBuf {
    let mut joined = folder.to_path_buf();
    for part in Path::new(path).components() {
        match part {
            Component::ParentDir => {
                joined.pop();
            }
            Component::Normal(name) => joined.push(name),
            _ => {}
        }
    }
    joined
}

/// What the main file and the files that it loads before the text define.
fn in_latex(
    origin: &Origin,
    file: &Path,
    seen: &mut BTreeSet<PathBuf>,
    found: &mut BTreeMap<String, Form>,
) {
    if seen.len() >= MAX_FILES || !seen.insert(file.to_path_buf()) {
        return;
    }
    let Some(text) = (origin.read)(file) else {
        return;
    };
    let code = only_code(&text, "latex");
    let code = code.split("\\begin{document}").next().unwrap_or_default();
    // LaTeX looks from the folder of the main file.
    let folder = origin.main.parent().unwrap_or(origin.main);
    for (at, _) in code.match_indices('\\') {
        let rest = &code[at + 1..];
        let length = rest.find(|it: char| !it.is_ascii_alphabetic());
        let command = &rest[..length.unwrap_or(rest.len())];
        let Some(open) = argument(code, at + 1 + command.len()) else {
            continue;
        };
        let Some(inside) = group(code, open) else {
            continue;
        };
        let after = &code[open + inside.len() + 2..];
        match command {
            "notebookblock" => {
                found.insert(inside.to_string(), Form::Notebook);
            }
            "newtheorem" | "declaretheorem" => {
                found.insert(inside.to_string(), Form::Own);
            }
            // Not if it needs arguments: `[1][]` is one that it can do without.
            "newenvironment" if !after.starts_with('[') || after.starts_with("[1][") => {
                found.insert(inside.to_string(), Form::Own);
            }
            "documentclass" if inside.trim() == "beamer" => {
                for name in ["definition", "theorem", "example"] {
                    found.insert(name.into(), Form::Own);
                }
            }
            "usepackage" | "RequirePackage" => {
                for name in inside.split(',') {
                    let path = join(folder, &format!("{}.sty", name.trim()));
                    in_latex(origin, &path, seen, found);
                }
            }
            "input" | "include" => {
                let name = inside.trim();
                let ending = if name.ends_with(".tex") { "" } else { ".tex" };
                let path = join(folder, &format!("{name}{ending}"));
                in_latex(origin, &path, seen, found);
            }
            _ => {}
        }
    }
}

/// What a file defines or imports itself, outside of any braces. Only up to
/// `end`, because the rest does not count there yet.
fn in_typst(
    origin: &Origin,
    file: &Path,
    end: Option<usize>,
    depth: usize,
) -> BTreeMap<String, Form> {
    let mut found = BTreeMap::new();
    let text = (depth < 5).then(|| (origin.read)(file)).flatten();
    let Some(text) = text else {
        return found;
    };
    let root = typst_syntax::parse(&text);
    let mut at = 0;
    for node in root.children() {
        at += node.len();
        if end.is_some_and(|it| at > it) {
            break;
        }
        if let Some(binding) = node.cast::<ast::LetBinding>() {
            for name in binding.kind().bindings() {
                // Also takes away one of the same name that came before.
                found.remove(name.as_str());
            }
            if let Some((name, form)) = defined(binding) {
                found.insert(name, form);
            }
        } else if let Some(import) = node.cast::<ast::ModuleImport>() {
            let ast::Expr::Str(path) = import.source() else {
                continue;
            };
            let path = path.get();
            // Such as `@preview/…`.
            if path.starts_with('@') {
                continue;
            }
            let folder = match origin.project.filter(|_| path.starts_with('/')) {
                Some(project) => project,
                None => file.parent().unwrap_or(file),
            };
            let module = || in_typst(origin, &join(folder, &path), None, depth + 1);
            match import.imports() {
                Some(ast::Imports::Wildcard) => found.extend(module()),
                Some(ast::Imports::Items(items)) => {
                    let module = module();
                    for item in items.iter() {
                        if let Some(form) = module.get(item.original_name().as_str()) {
                            found.insert(item.bound_name().to_string(), *form);
                        }
                    }
                }
                None => {}
            }
        }
    }
    found
}

/// A function that takes a text and needs nothing else, as far as can be seen.
fn defined(binding: ast::LetBinding) -> Option<(String, Form)> {
    match binding.kind() {
        ast::LetBindingKind::Closure(name) => {
            let ast::Expr::Closure(closure) = binding.init()? else {
                return None;
            };
            let count = |fits: fn(&ast::Param) -> bool| {
                let parameters = closure.params().children();
                parameters.filter(fits).count()
            };
            let texts = count(|it| matches!(it, ast::Param::Pos(_)));
            let has_more = count(|it| matches!(it, ast::Param::Spread(_))) > 0;
            let fits = texts == 1 || texts == 0 && has_more;
            fits.then(|| (name.to_string(), Form::Own))
        }
        ast::LetBindingKind::Normal(ast::Pattern::Normal(ast::Expr::Ident(name))) => {
            // `block.with(…)`, as in the notebook.
            let ast::Expr::FuncCall(call) = binding.init()? else {
                return None;
            };
            let ast::Expr::FieldAccess(access) = call.callee() else {
                return None;
            };
            let target: &SyntaxNode = access.target().to_untyped();
            let form = match target.leaf_text().as_str() {
                "note-block" => Form::Notebook,
                _ => Form::Own,
            };
            (access.field().as_str() == "with").then(|| (name.to_string(), form))
        }
        ast::LetBindingKind::Normal(_) => None,
    }
}

#[cfg(test)]
mod tests;
