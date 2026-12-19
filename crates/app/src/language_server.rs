//! Connects the editor to the language servers.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Task, Window,
    base::input::{CompletionProvider, HoverProvider, Rope},
};
use lsp_types::{CompletionContext, CompletionResponse, Hover};
use rustex_language::Server;
use rustex_toolchain::{Tool, Versions};

use crate::tools::Tools;

/// The server for a language, if it is installed. Another version than the
/// project asks for is better than none.
pub fn start(language: &str, root: &Path, versions: &Versions, cx: &App) -> Option<Result<Server>> {
    let (tool, arguments): (_, &[&str]) = match language {
        "typst" => (Tool::Tinymist, &["lsp"]),
        "latex" | "bibtex" => (Tool::Texlab, &[]),
        _ => return None,
    };
    let tools = Tools::shared(cx);
    let tools = tools.read(cx);
    // texlab asks LaTeX which packages there are.
    let path = tools.path_with_texlive();
    let wanted = versions.get(tool);
    let wanted = wanted.and_then(|it| tools.version(tool, it).ok());
    let program = wanted.or_else(|| tools.path(tool).map(Path::to_path_buf))?;
    Some(Server::start(&program, arguments, root, path.as_deref()))
}

/// What a server offers for one file.
#[derive(Clone)]
pub struct LanguageFeatures {
    pub server: Arc<Server>,
    pub file: PathBuf,
    pub language: &'static str,
}

impl LanguageFeatures {
    fn sync(&self, text: &str) -> Result<()> {
        self.server.sync(&self.file, self.language, text)
    }

    pub fn providers(self) -> (Rc<dyn CompletionProvider>, Rc<dyn HoverProvider>) {
        let this = Rc::new(self);
        (this.clone(), this)
    }
}

impl CompletionProvider for LanguageFeatures {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let text = text.to_string();
        if let Err(error) = self.sync(&text) {
            return Task::ready(Err(error));
        }
        let items = self.server.completions(&self.file, &text, offset);
        cx.background_spawn(async move { Ok(CompletionResponse::Array(items.await?)) })
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        let mut typed = new_text.chars();
        let (Some(char), None) = (typed.next(), typed.next()) else {
            return false; // pasted or deleted
        };
        let special = match self.language {
            "typst" => "#.@:/<",
            _ => "\\{,@",
        };
        char.is_alphanumeric() || special.contains(char)
    }
}

impl HoverProvider for LanguageFeatures {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let text = text.to_string();
        if let Err(error) = self.sync(&text) {
            return Task::ready(Err(error));
        }
        cx.background_spawn(self.server.hover(&self.file, &text, offset))
    }
}
