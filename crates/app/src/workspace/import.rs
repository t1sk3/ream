//! Brings sources from Zotero or BibTeX files into the project.

use std::{fs, path::PathBuf};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{AppContext as _, Context, PathPromptOptions, Window};
use ream_language::bibliography::{self, Added, Entry};
use ream_project::TextFile;
use ream_toolchain::zotero;

use super::{
    Workspace,
    picker::{Choice, Pick},
    rename::{Found, ProjectText},
};
use crate::{insert::relative, languages::language_of};

/// The name of a new bibliography.
const NEW_FILE: &str = "references.bib";

impl Workspace {
    pub(super) fn pick_from_zotero(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let hint = tr!("Your Zotero library is empty.");
        let list = self.open_picker(tr!("Insert citation from Zotero"), hint, window, cx);
        // Typst and biblatex know more fields.
        let format = if self.uses_biblatex(cx) {
            "biblatex"
        } else {
            "bibtex"
        };
        let reading = cx.background_spawn(async move {
            let library = zotero::library(format)?;
            let entries = bibliography::entries(&library).into_iter();
            let choices = entries.map(|entry| {
                let pick = Pick::New(entry.clone());
                Choice::source(entry.source, pick)
            });
            anyhow::Ok(choices.collect::<Vec<_>>())
        });
        list.update(cx, |list, cx| {
            list.say(tr!("Asking Zotero…"));
            cx.spawn(async move |this, cx| {
                let choices = reading.await;
                this.update(cx, |this, cx| match choices {
                    Ok(choices) => this.fill(choices, cx),
                    Err(error) => {
                        this.say(format!("{error:#}"));
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        });
    }

    pub(super) fn ask_for_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let files = match answer.await {
                Ok(Ok(Some(files))) => Ok(files),
                Ok(Err(error)) => Err(error),
                _ => return,
            };
            this.update_in(cx, |this, window, cx| {
                let result = files.and_then(|files| this.import_files(&files, window, cx));
                this.status = match result {
                    Ok(message) => message.into(),
                    Err(error) => tr!(
                        "Nothing imported: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into(),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Returns what to tell the user.
    pub(super) fn import_files(
        &mut self,
        files: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let mut text = String::new();
        for file in files {
            let bytes = fs::read(file).with_context(|| file.display().to_string())?;
            // Old files may have one byte for each character.
            let content = String::from_utf8(bytes).unwrap_or_else(|error| {
                let bytes = error.into_bytes().into_iter();
                bytes.map(char::from).collect()
            });
            text.push_str(&content);
            text.push('\n');
        }
        let entries = bibliography::entries(&text);
        if entries.is_empty() {
            bail!("there are no BibTeX entries in it");
        }
        let abbreviations = bibliography::abbreviations(&text);
        let (added, file) = self.add_sources(&abbreviations, &entries, window, cx)?;
        let known = entries.len() - added.count;
        let known = match known {
            0 => String::new(),
            count => trn!(count, ", {n} was there already", ", {n} were there already"),
        };
        Ok(tr!(
            "Sources added to {file}: {count}{known}",
            file = file,
            count = ream_i18n::number(added.count as u64),
            known = known
        ))
    }

    /// Adds a source to the project if necessary, and returns its key there.
    pub(super) fn import_source(
        &mut self,
        entry: Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let (added, file) = self.add_sources(&[], &[entry], window, cx)?;
        if added.count > 0 {
            self.status = tr!("Added to {file}", file = file).into();
        }
        added.keys.into_iter().next().context("no source")
    }

    fn uses_biblatex(&self, cx: &Context<Self>) -> bool {
        let texts = self.project_texts(cx);
        let document = self.active_document().map(|it| it.read(cx).place());
        let is_typst = document.is_some_and(|it| language_of(&it) == "typst");
        is_typst || texts.iter().any(|it| it.text.contains("{biblatex}"))
    }

    /// Also returns the name of the file they are in.
    fn add_sources(
        &mut self,
        abbreviations: &[(String, String)],
        entries: &[Entry],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Added, String)> {
        let document = self.active_document().context("open a document first")?;
        let document = document.read(cx);
        let here = document.path().context("save your document first")?;
        let (here, language) = (here.to_path_buf(), language_of(here));
        let main = self.main_file_of(document, cx).unwrap_or(here.clone());
        let mut texts = self.project_texts(cx);
        // The document itself says best which bibliography it uses.
        texts.sort_by_key(|it| (it.path != here, it.path != main));
        let main_folder = main.parent().unwrap_or(&main).to_path_buf();
        let named = texts.iter().filter(|it| it.language == language);
        let named = named.flat_map(|it| {
            let folder = match language {
                "typst" => it.path.parent().unwrap_or(&main_folder),
                _ => &main_folder,
            };
            let names = bibliography::named(&it.text, language).into_iter();
            names.map(|name| folder.join(name)).collect::<Vec<_>>()
        });
        // A document in the same project may have another one.
        let named: Vec<_> = named.collect();
        let is_bibliography = |it: &&ProjectText| it.language == "bibtex";
        let same = |it: &&ProjectText| {
            let path = it.path.canonicalize();
            let is_same = |named: &PathBuf| {
                named
                    .canonicalize()
                    .is_ok_and(|it| path.as_ref().is_ok_and(|path| *path == it))
            };
            named.iter().any(is_same)
        };
        let target = texts.iter().filter(is_bibliography).find(same);
        let target = match target {
            Some(target) => target.clone(),
            None => {
                let any = texts
                    .iter()
                    .find(is_bibliography)
                    .filter(|_| named.is_empty());
                any.cloned().unwrap_or_else(|| {
                    let new = named.first().cloned();
                    let path = new.unwrap_or_else(|| main_folder.join(NEW_FILE));
                    ProjectText {
                        found: Found::Closed(TextFile::missing(path.clone())),
                        path,
                        language: "bibtex",
                        text: String::new(),
                    }
                })
            }
        };
        let added = bibliography::add(&target.text, abbreviations, entries);
        if added.count > 0 {
            self.change_text(&target, &added.text, window, cx)?;
        }
        if named.is_empty()
            && let Some(main) = texts.iter().find(|it| it.path == main)
        {
            let name = relative(&target.path, &main_folder);
            if let Some(text) = bibliography::with_bibliography(&main.text, language, &name) {
                self.change_text(main, &text, window, cx)?;
            }
        }
        self.scan_folder(cx);
        let name = target.path.file_name().unwrap_or_default();
        Ok((added, name.to_string_lossy().into_owned()))
    }
}
