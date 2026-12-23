//! The previews of a window: one for each main file of an open document,
//! and one more for an agent that looks at a file that is not open.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

use gpui_kit::{App, Entity, Subscription};

use crate::preview::Preview;

struct OpenPreview {
    preview: Entity<Preview>,
    _subscriptions: [Subscription; 2],
}

#[derive(Default)]
pub(super) struct Previews {
    /// By main file. Several documents may share one.
    by_main: HashMap<PathBuf, OpenPreview>,
    /// Of a document that is not open here, for an agent.
    for_agent: Option<Entity<Preview>>,
    /// Where agents get copies of the PDF, until Ream closes.
    agent_files: Option<tempfile::TempDir>,
}

impl Previews {
    /// The preview of the main file `main`, if a document uses it.
    pub fn get(&self, main: &Path) -> Option<&Entity<Preview>> {
        Some(&self.by_main.get(main)?.preview)
    }

    pub fn insert(
        &mut self,
        main: PathBuf,
        preview: Entity<Preview>,
        subscriptions: [Subscription; 2],
    ) {
        let open = OpenPreview {
            preview,
            _subscriptions: subscriptions,
        };
        self.by_main.insert(main, open);
    }

    /// The main files that have a preview for documents.
    #[cfg(test)]
    pub fn mains(&self) -> impl Iterator<Item = &PathBuf> {
        self.by_main.keys()
    }

    /// Every preview, the agent's too.
    pub fn all(&self) -> impl Iterator<Item = &Entity<Preview>> {
        let previews = self.by_main.values().map(|it| &it.preview);
        previews.chain(&self.for_agent)
    }

    /// Keeps only the previews of these main files.
    pub fn keep_only(&mut self, used: &[PathBuf]) {
        self.by_main.retain(|main, _| used.contains(main));
    }

    /// Forgets every preview, for another folder. The copies for agents
    /// stay until Ream closes.
    pub fn clear(&mut self) {
        self.by_main.clear();
        self.for_agent = None;
    }

    /// A preview that an agent can look at: of a document if one uses
    /// `main`, otherwise the agent's own.
    pub fn for_agent(&self, main: &Path, cx: &App) -> Option<Entity<Preview>> {
        if let Some(preview) = self.get(main) {
            return Some(preview.clone());
        }
        let preview = self.for_agent.as_ref()?;
        (preview.read(cx).main() == main).then(|| preview.clone())
    }

    /// One is enough: an agent looks at what it works on.
    pub fn set_for_agent(&mut self, preview: Entity<Preview>) {
        self.for_agent = Some(preview);
    }

    /// The folder for copies of the PDF that agents ask for, made the
    /// first time.
    pub fn agent_folder(&mut self) -> io::Result<PathBuf> {
        let folder = match self.agent_files.take() {
            Some(folder) => folder,
            None => ream_typeset::scratch::new_folder("agent-")?,
        };
        Ok(self.agent_files.insert(folder).path().to_path_buf())
    }
}
