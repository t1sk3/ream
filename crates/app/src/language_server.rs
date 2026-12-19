//! Connects the editor to the language servers.

use std::{
    env,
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

/// The server for a language, if it is installed.
pub fn start(language: &str, root: &Path) -> Option<Result<Server>> {
    let (name, arguments): (_, &[&str]) = match language {
        "typst" => ("tinymist", &["lsp"]),
        "latex" | "bibtex" => ("texlab", &[]),
        _ => return None,
    };
    let program = on_path(&format!("{name}{}", env::consts::EXE_SUFFIX))?;
    Some(Server::start(&program, arguments, root))
}

fn on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        // A relative entry could start a program from the project.
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|program| program.is_file())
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
