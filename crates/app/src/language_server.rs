//! Connects the editor to the language servers.

use std::{cell::RefCell, path::Path, rc::Rc, sync::Arc};

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Task, Window,
    base::input::{CompletionProvider, HoverProvider, Rope},
};
use lsp_types::{CompletionContext, CompletionResponse, Hover};
use ream_language::{Builtin, Server, Snippet};
use ream_toolchain::{Tool, Versions};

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
    /// Without one, only common commands and names in the project are known.
    pub server: Option<Arc<Server>>,
    pub builtin: Builtin,
    pub offered: Offered,
}

/// The suggestions on screen that have places to fill in. The editor only says
/// which text it put in.
#[derive(Clone, Default)]
pub struct Offered(Rc<RefCell<Vec<Snippet>>>);

impl Offered {
    #[cfg(test)]
    pub fn offer(&self, snippet: Snippet) {
        self.0.borrow_mut().push(snippet);
    }

    pub fn take(&self, text: &str) -> Option<Snippet> {
        let mut offered = self.0.borrow_mut();
        let index = offered.iter().position(|it| it.text == text)?;
        Some(offered.swap_remove(index))
    }
}

impl LanguageFeatures {
    /// The server, once it knows the text.
    fn synced(&self, text: &str) -> Result<Option<&Server>> {
        let Some(server) = self.server.as_deref() else {
            return Ok(None);
        };
        server.sync(&self.builtin.file, self.builtin.language, text)?;
        Ok(Some(server))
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
        let answer = self.synced(&text).ok().flatten();
        let answer = answer.map(|it| it.completions(&self.builtin.file, &text, offset));
        let builtin = self.builtin.clone();
        let offered = self.offered.clone();
        let items = cx.background_spawn(async move {
            let mut items = match answer {
                Some(answer) => answer.await.unwrap_or_default(),
                None => Vec::new(),
            };
            if items.is_empty() {
                items = builtin.completions(&text, offset);
            } else {
                builtin.improve(&mut items, &text, offset);
            }
            items
        });
        cx.spawn(async move |_| {
            let items = items.await;
            *offered.0.borrow_mut() = items.iter().filter_map(Snippet::of).collect();
            Ok(CompletionResponse::Array(items))
        })
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        let mut typed = new_text.chars();
        let (Some(char), None) = (typed.next(), typed.next()) else {
            return false; // pasted or deleted
        };
        let special = match self.builtin.language {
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
        match self.synced(&text) {
            Ok(Some(server)) => {
                cx.background_spawn(server.hover(&self.builtin.file, &text, offset))
            }
            Ok(None) => Task::ready(Ok(None)),
            Err(error) => Task::ready(Err(error)),
        }
    }
}
