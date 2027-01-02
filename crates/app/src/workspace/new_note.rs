//! A new note in a notebook: a file with the date and a title in the folder
//! of a course, with its line in the main file.

use std::{
    fs,
    path::{Component, Path, PathBuf},
    rc::Rc,
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _,
    PromptButton, PromptLevel, Render, SharedString, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogClose, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_creators::table::escape_latex;
use ream_language::{
    notebook::{Notebook, note_name},
    spelling::{Stated, stated},
};
use ream_project::manage;

use super::{
    Workspace,
    created::group,
    rename::{Found, ProjectText},
};
use crate::{
    dates::{self, Date},
    languages::language_of,
};

/// The files with the blocks, beside the main file.
const STYLES: [&str; 2] = ["notebook.typ", "notebook.sty"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// By title and folder, because the main file may change meanwhile.
    Course {
        title: String,
        folder: Option<String>,
    },
    New,
}

pub(super) struct NoteForm {
    main: PathBuf,
    pub(super) title: Entity<InputState>,
    targets: Vec<Target>,
    pub(super) target: Target,
    /// The title of a new course.
    pub(super) course: Entity<InputState>,
    problem: Option<SharedString>,
    _subscriptions: [Subscription; 2],
}

impl NoteForm {
    pub(super) fn choose(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let field = match target {
            Target::New => &self.course,
            Target::Course { .. } => &self.title,
        };
        field.update(cx, |it, cx| it.focus(window, cx));
        self.target = target;
        self.problem = None;
        cx.notify();
    }
}

impl Render for NoteForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, danger) = (theme.border, theme.danger);
        let label = |text: &'static str| div().text_sm().child(text);
        let targets = self.targets.iter().enumerate().map(|(index, target)| {
            let name: SharedString = match target {
                Target::Course { title, .. } => title.clone().into(),
                Target::New => tr!("New course…").into(),
            };
            let target = target.clone();
            Button::new(("course", index))
                .small()
                .label(name)
                .selected(self.target == target)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose(target.clone(), window, cx);
                }))
        });
        let targets: Vec<_> = targets.collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(label(tr!("Title")))
            .child(Input::new(&self.title).aria_label(tr!("Title")))
            .child(label(tr!("Course")))
            .child(group(border).children(targets))
            .when(self.target == Target::New, |it| {
                it.child(label(tr!("Name of the course")))
                    .child(Input::new(&self.course).aria_label(tr!("Name of the course")))
            })
            .children(
                self.problem
                    .clone()
                    .map(|it| div().text_sm().text_color(danger).child(it)),
            )
    }
}

/// A main file with its courses, as they are now.
struct Main {
    file: ProjectText,
    notebook: Notebook,
}

impl Main {
    /// Where notes are looked for.
    fn folder(&self) -> &Path {
        self.file.path.parent().unwrap_or(Path::new(""))
    }

    /// The course that a file or folder belongs to: one that lists the file,
    /// or else one with its folder.
    fn course_of(&self, path: &Path, project: &Path) -> Option<usize> {
        let ending = format!(".{}", ending_of(self.file.language));
        let courses = self.notebook.courses.iter();
        let lists = |note: &String| {
            let note = note.strip_suffix(&ending).unwrap_or(note);
            let note = place_of(&format!("{note}{ending}"), self.folder(), project);
            note == path
        };
        let listed = courses.clone().position(|it| it.notes.iter().any(lists));
        listed.or_else(|| {
            courses.clone().position(|it| {
                let folder = it.folder.as_deref();
                folder.is_some_and(|it| path.starts_with(place_of(it, self.folder(), project)))
            })
        })
    }
}

pub(super) struct Wanted {
    pub target: Target,
    /// The title of a new course.
    pub course: String,
    /// May be empty.
    pub title: String,
    pub today: Date,
}

/// What came of a new note.
pub(super) struct MadeNote {
    path: PathBuf,
    /// The lines that the user has to add to the main file.
    pub missing: Option<String>,
}

impl Workspace {
    /// `folder` is that of a course, if the user chose one.
    pub(super) fn ask_for_new_note(
        &mut self,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<NoteForm>> {
        if self.is_viewer(cx) {
            self.status = tr!("You can only view this project").into();
            cx.notify();
            return None;
        }
        let main = self.find_notebook(folder.as_deref(), cx);
        let Some((main, project)) = main.zip(self.folder.clone()) else {
            self.status = tr!(
                "No notebook here. Start one with File → New from Template…, or open the folder of yours."
            )
            .into();
            cx.notify();
            return None;
        };
        let courses = &main.notebook.courses;
        let mut targets: Vec<_> = courses
            .iter()
            .map(|it| Target::Course {
                title: it.title.clone(),
                folder: it.folder.clone(),
            })
            .collect();
        let here = folder.or_else(|| self.active_path(cx));
        let chosen = here.and_then(|it| main.course_of(&it, &project));
        let chosen = chosen.or_else(|| main.notebook.latest());
        let target = chosen.map_or(Target::New, |it| targets[it].clone());
        targets.push(Target::New);

        let input = |hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let title = input(
            tr!("What the lecture is about, or leave it empty"),
            window,
            cx,
        );
        let course = input("", window, cx);
        let first = match target {
            Target::New => course.clone(),
            Target::Course { .. } => title.clone(),
        };
        let form = cx.new(|cx| {
            let forget =
                |this: &mut NoteForm, _, event: &InputEvent, cx: &mut Context<NoteForm>| {
                    if matches!(event, InputEvent::Change) && this.problem.take().is_some() {
                        cx.notify();
                    }
                };
            NoteForm {
                main: main.file.path.clone(),
                _subscriptions: [cx.subscribe(&title, forget), cx.subscribe(&course, forget)],
                title,
                targets,
                target,
                course,
                problem: None,
            }
        });
        let workspace = cx.entity();
        let shown = form.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let submit = Rc::new({
                let (form, workspace) = (shown.clone(), workspace.clone());
                // Returns whether the dialog is done.
                move |window: &mut Window, cx: &mut App| {
                    let made = workspace.update(cx, |it, cx| it.submit_note(&form, window, cx));
                    let Err(error) = made else { return true };
                    form.update(cx, |form, cx| {
                        form.problem = Some(crate::problem::explain(&error).into());
                        cx.notify();
                    });
                    false
                }
            });
            let on_enter = submit.clone();
            dialog
                .title(tr!("New note"))
                .w(px(460.))
                .child(shown.clone())
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label(tr!("Cancel"))))
                        .child(
                            Button::new("create-note")
                                .flex_1()
                                .primary()
                                .label(tr!("Create"))
                                .on_click(move |_, window, cx| {
                                    if submit(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
                .on_ok(move |_, window, cx| on_enter(window, cx))
        });
        first.update(cx, |it, cx| it.focus(window, cx));
        Some(form)
    }

    fn submit_note(
        &mut self,
        form: &Entity<NoteForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let form = form.read(cx);
        let value = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (title, course) = (value(&form.title), value(&form.course));
        let main = form.main.clone();
        let today = dates::today();
        let wanted = Wanted {
            target: form.target.clone(),
            course,
            title,
            today,
        };
        let note = self.make_note(&main, &wanted, window, cx)?;
        // The dialog gives the focus back first.
        let workspace = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |it, cx| {
                    it.show_new_note(note, &main, today, window, cx)
                })
                .ok();
        });
        Ok(())
    }

    /// Opens it with the caret below its title.
    pub(super) fn show_new_note(
        &mut self,
        note: MadeNote,
        main: &Path,
        today: Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.follow(None, window, cx);
        if !self.open_as_text(&note.path, window, cx) {
            return;
        }
        if let Some(document) = self.active_document().cloned() {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |it, cx| {
                let end = it.text().len();
                it.go_to_offset(end, window, cx);
            });
            // The preview of the main file may be there already.
            self.refresh_preview_of(&document, true, cx);
        }
        let name = |path: &Path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        let Some(lines) = note.missing else {
            self.status = status_of(&name(&note.path), &name(main), today);
            return cx.notify();
        };
        let title = tr!("The note is not in {file} yet", file = name(main));
        let detail = tr!(
            "Ream found no safe place for it there. Add this yourself, where the note belongs:\n\n{lines}",
            lines = lines
        );
        let answer = window.prompt(
            PromptLevel::Info,
            &title,
            Some(&detail),
            &[
                PromptButton::new(tr!("Copy")),
                PromptButton::cancel(tr!("Close")),
            ],
            cx,
        );
        self.status = title.into();
        cx.notify();
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(0) {
                cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
            }
        })
        .detach();
    }

    /// Makes the file and adds it to the main file.
    pub(super) fn make_note(
        &mut self,
        main: &Path,
        wanted: &Wanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<MadeNote> {
        let (course, title) = (wanted.course.as_str(), wanted.title.as_str());
        // Others may have changed that while the dialog was open.
        if self.is_viewer(cx) {
            bail!(tr!("You can only view this project"));
        }
        self.compare_session_with_disk(cx);
        let project = self.folder.clone().context("no folder is open")?;
        let main = self.read_notebook(main, cx)?;
        let courses = &main.notebook.courses;
        let is_taken = |it: &str| place_of(it, main.folder(), &project).exists();
        let same_title = || {
            // As a heading of the main file would read.
            let heading = match main.file.language {
                "typst" => format!("= {}", escaped(course, "typst")),
                language => format!("\\section{{{}}}", escaped(course, language)),
            };
            let read = Notebook::read(&heading, main.file.language);
            let title = read.courses.first()?.title.to_lowercase();
            let mut courses = courses.iter();
            courses.position(|it| it.title.to_lowercase() == title)
        };
        let index = match &wanted.target {
            Target::Course { title, folder } => {
                let mut courses = courses.iter();
                let found = courses.position(|it| it.title == *title && it.folder == *folder);
                Some(found.with_context(|| {
                    tr!(
                        "{course} is no longer in the main file",
                        course = title.as_str()
                    )
                })?)
            }
            Target::New if course.is_empty() => bail!(tr!("Give the course a name")),
            Target::New => same_title(),
        };
        let folder = index.and_then(|it| courses[it].folder.clone());
        let folder = folder.unwrap_or_else(|| {
            let title = index.map_or(course, |it| &courses[it].title);
            main.notebook.folder_for(title, is_taken)
        });

        let language = main.file.language;
        let level = match index {
            Some(index) => courses[index].level.map_or(0, |it| it + 1),
            None => main.notebook.level_of_new() + 1,
        };
        let place = place_of(&folder, main.folder(), &project);
        let text = note_text(&main, &place, level, title, wanted.today);
        fs::create_dir_all(&place)?;
        let name = note_name(&dates::sortable(wanted.today), title);
        let file = place.join(format!("{name}.{}", ending_of(language)));
        let (path, _) = manage::create_free(&file)?;
        // Its encoding and its preview are those of the main file from the
        // start. The next look at the folder checks that.
        self.main_files.add(path.clone(), main.file.path.clone());
        // An older encoding may not have all letters of the title.
        if let Err(error) = self.new_text(path.clone(), cx).save(&text) {
            fs::remove_file(&path).ok();
            self.scan_folder(cx);
            return Err(error.into());
        }

        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let added = match index {
            Some(index) => main.notebook.add_note(index, &folder, &name),
            None => {
                let course = escaped(course, language);
                main.notebook.add_course(&course, &folder, &name)
            }
        };
        let is_listed = added.text.is_some_and(|text| {
            let changed = self.change_text(&main.file, &text, window, cx);
            if let Err(error) = &changed {
                eprintln!("ream: cannot add a note to the main file: {error:#}");
            }
            changed.is_ok()
        });
        self.scan_folder(cx);
        Ok(MadeNote {
            path,
            missing: (!is_listed).then_some(added.lines),
        })
    }

    /// The main file of the notebook in the open folder: that of the open
    /// document, if it has several. `folder` has to be that of a course.
    fn find_notebook(&self, folder: Option<&Path>, cx: &App) -> Option<Main> {
        let project = self.folder.as_deref()?;
        let active = self.active_document().map(|it| it.read(cx));
        let active = active.and_then(|it| self.main_file_of(it, cx));
        let active = active.filter(|it| it.starts_with(project));
        let chosen = self.chosen_main_file(cx).cloned();
        let usual = ["main.typ", "main.tex"].map(|it| project.join(it));
        let mut mains: Vec<PathBuf> = Vec::new();
        let others = self.main_files.mains().into_iter().cloned();
        for path in active.into_iter().chain(chosen).chain(others).chain(usual) {
            if !mains.contains(&path) {
                mains.push(path);
            }
        }
        let mains = mains
            .iter()
            .filter_map(|it| self.read_notebook(it, cx).ok());
        let mains: Vec<_> = mains.collect();
        let is_wanted = |it: &&Main| {
            let has_notes = it.notebook.has_dated_notes();
            has_notes && folder.is_none_or(|folder| it.course_of(folder, project).is_some())
        };
        let found = mains.iter().position(|it| is_wanted(&it)).or_else(|| {
            // One without notes yet, or with other names for them.
            mains.iter().position(|it| {
                let is_main = !STYLES.iter().any(|name| it.file.path.ends_with(name));
                is_main && has_style(it.folder(), it.file.language)
            })
        });
        mains.into_iter().nth(found?)
    }

    /// The text of a main file as it is in its editor, or else on disk.
    fn read_notebook(&self, path: &Path, cx: &App) -> Result<Main> {
        let language = language_of(path);
        if !matches!(language, "typst" | "latex") {
            bail!("not a main file");
        }
        let mut open = self.tabs.documents.iter().map(|it| &it.document);
        let open = open.find(|it| it.read(cx).path() == Some(path));
        let (found, text) = match open {
            Some(document) => (Found::Open(document.clone()), document.read(cx).text(cx)),
            None => {
                let (file, text) = self.open_text(path, cx)?;
                (Found::Closed(file), text)
            }
        };
        Ok(Main {
            notebook: Notebook::read(&text, language),
            file: ProjectText {
                found,
                path: path.to_path_buf(),
                language,
                text,
            },
        })
    }
}

fn has_style(folder: &Path, language: &str) -> bool {
    let [typst, latex] = STYLES;
    let style = if language == "typst" { typst } else { latex };
    folder.join(style).is_file()
}

fn ending_of(language: &str) -> &'static str {
    if language == "typst" { "typ" } else { "tex" }
}

/// Where something is that the main file in `folder` names. Typst starts from
/// the project if there is a slash in front.
fn place_of(name: &str, folder: &Path, project: &Path) -> PathBuf {
    let mut place = if name.starts_with('/') {
        project.to_path_buf()
    } else {
        folder.to_path_buf()
    };
    let parts = Path::new(name).components();
    place.extend(parts.filter(|it| matches!(it, Component::Normal(_))));
    place
}

/// A title as text in the language of the document.
fn escaped(title: &str, language: &str) -> String {
    if language != "typst" {
        // Straight quotes make accents in some languages of babel.
        let mut text = String::new();
        for char in title.chars() {
            let opens = text.is_empty() || text.ends_with([' ', '(', '[']);
            match char {
                '"' if opens => text.push_str("``"),
                '"' => text.push_str("''"),
                _ => text.push(char),
            }
        }
        return escape_latex(&text);
    }
    let mut text = String::new();
    let mut chars = title.trim().chars().peekable();
    while let Some(char) = chars.next() {
        let next = chars.peek().copied();
        let is_special = match char {
            '\\' | '#' | '[' | ']' | '*' | '_' | '`' | '$' | '<' | '>' | '@' | '~' => true,
            // Comments, and the marks of lists and headings.
            '/' => text.is_empty() || matches!(next, Some('/' | '*')),
            '=' | '+' => text.is_empty(),
            '-' => text.is_empty() || matches!(next, Some('-' | '?')),
            '.' => text.chars().all(|it| it.is_ascii_digit()),
            _ => false,
        };
        if is_special {
            text.push('\\');
        }
        text.push(char);
    }
    text
}

/// What is in a new note in the folder `place`. Its caret goes to the end.
fn note_text(main: &Main, place: &Path, level: u8, title: &str, today: Date) -> String {
    let language = main.file.language;
    let code = match stated(&main.file.text, language) {
        Stated::Known(it) => it.code,
        _ => "en",
    };
    let date = dates::in_words(today, code);
    let date = escaped(&date, language);
    let title = escaped(title, language);
    let mut text = String::new();
    // A note without a title has the date for it.
    let (heading, below) = match title.as_str() {
        "" => (&date, None),
        _ => (&title, Some(&date)),
    };
    if language == "typst" {
        let up = place.strip_prefix(main.folder()).ok();
        if let Some(up) = up.filter(|_| has_style(main.folder(), language)) {
            let up = "../".repeat(up.components().count());
            text += &format!("#import \"{up}{}\": *\n\n", STYLES[0]);
        }
        text += &format!("{} {heading}\n\n", "=".repeat(level.max(1).into()));
        if let Some(date) = below {
            text += &format!("_{date}_\n\n");
        }
    } else {
        let command = match level {
            1 => "chapter",
            0 | 2 => "section",
            3 => "subsection",
            _ => "subsubsection",
        };
        text += &format!("\\{command}{{{heading}}}\n\n");
        if let Some(date) = below {
            text += &format!("\\emph{{{date}}}\n\n");
        }
    }
    text
}

fn status_of(note: &str, main: &str, (_, month, day): Date) -> SharedString {
    if (month, day) == (3, 14) {
        return tr!(
            "Added {note} to {main}. Happy Pi Day!",
            note = note,
            main = main
        )
        .into();
    }
    tr!("Added {note} to {main}", note = note, main = main).into()
}
