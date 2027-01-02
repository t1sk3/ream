//! The menu bar. macOS shows it at the top of the screen, we do elsewhere.

use gpui_kit::{
    Action, App, BorrowAppContext as _, Menu, MenuItem, OsAction,
    base::input::{Copy, Cut, Paste, Redo, Replace, Search, SelectAll, ShowCompletions, Undo},
    component::GlobalState,
};

use ream_language::blocks::Block;

use crate::{settings::Appearance, shared_editor as ed, shortcuts, workspace as ws};

/// What can be done with the text that has the focus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_cut: bool,
    pub can_copy: bool,
}

/// What decides which items are available and checked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    pub has_document: bool,
    pub edit: EditState,
    pub has_preview: bool,
    /// A built PDF or an open PDF file, to show as slides.
    pub has_pdf: bool,
    pub has_log: bool,
    pub has_folder: bool,
    pub shows_chat: bool,
    pub has_session: bool,
    pub shows_session_chat: bool,
    pub shows_comments: bool,
    pub shows_git: bool,
    pub shows_log: bool,
    pub shows_outline: bool,
    /// A LaTeX document in a project, which may consist of notes.
    pub has_notes: bool,
    pub builds_one_note: bool,
    pub fits: bool,
    pub autosave: bool,
    pub dim_pages: bool,
    pub appearance: Appearance,
    /// The folders under *Open Recent*, the last one first.
    pub recent: Vec<std::path::PathBuf>,
    /// The menus are built again in another language.
    pub language: Option<&'static str>,
}

pub fn set_menus(state: &MenuState, cx: &mut App) {
    cx.set_menus(native(state, cx));
    let menus = with_keys(menus(state), cx);
    let menus = menus.into_iter().map(Menu::owned).collect();
    cx.update_global(|global: &mut GlobalState, _| global.set_app_menus(menus));
}

/// The menus as the system gets them.
pub fn native(state: &MenuState, cx: &App) -> Vec<Menu> {
    let mut menus = with_keys(menus(state), cx);
    if cfg!(target_os = "macos") {
        shut_off(&mut menus);
    }
    menus
}

/// macOS does not look at whether an item is disabled, only at whether its
/// command has a listener where the focus is, and a text field always listens
/// to these. So they get a command that nothing listens to.
fn shut_off(menus: &mut [Menu]) {
    for item in menus.iter_mut().flat_map(|it| &mut it.items) {
        if let MenuItem::Action {
            action,
            disabled: true,
            ..
        } = item
            && let Some(unavailable) = shortcuts::Unavailable::instead_of(action.as_ref())
        {
            *action = Box::new(unavailable);
        }
    }
}

/// Shortcuts of several keys go behind the title.
fn with_keys(mut menus: Vec<Menu>, cx: &App) -> Vec<Menu> {
    menus.iter_mut().for_each(|it| add_keys(it, cx));
    menus
}

fn add_keys(menu: &mut Menu, cx: &App) {
    for item in &mut menu.items {
        match item {
            MenuItem::Action { name, action, .. } => {
                *name = shortcuts::label(name, action.as_ref(), cx).into();
            }
            MenuItem::Submenu(menu) => add_keys(menu, cx),
            _ => {}
        }
    }
}

/// Inserts a block of notes.
fn insert(block: Block) -> Box<dyn Action> {
    match block {
        Block::Definition => Box::new(ws::InsertDefinition),
        Block::Theorem => Box::new(ws::InsertTheorem),
        Block::Example => Box::new(ws::InsertExample),
        Block::Question => Box::new(ws::InsertQuestion),
        Block::Todo => Box::new(ws::InsertTodo),
        Block::Summary => Box::new(ws::InsertSummary),
    }
}

fn insert_blocks(state: &MenuState) -> Menu {
    let item = |block: Block| MenuItem::Action {
        name: block.word().into(),
        action: insert(block),
        os_action: None,
        checked: false,
        disabled: !state.has_document,
    };
    Menu::new(tr!("Block for Notes")).items(Block::ALL.map(item))
}

fn menus(state: &MenuState) -> Vec<Menu> {
    let line = MenuItem::separator;
    let edit = state.edit;
    let document = |item: MenuItem| item.disabled(!state.has_document);
    let preview = |item: MenuItem| item.disabled(!state.has_preview);
    let folder = |item: MenuItem| item.disabled(!state.has_folder);
    let theme = |item: MenuItem, choice| item.checked(state.appearance == choice);
    let mut menus = Vec::new();
    if cfg!(target_os = "macos") {
        // The first menu always has the name of the program.
        menus.push(Menu::new("Ream").items([
            MenuItem::action(tr!("About Ream"), ws::ShowAbout),
            line(),
            MenuItem::action(tr!("Settings…"), ws::ShowSettings),
            line(),
            MenuItem::action(tr!("Quit Ream"), ws::Quit),
        ]));
    }
    let mut file = vec![
        MenuItem::action(tr!("New"), ws::NewDocument),
        MenuItem::action(tr!("New Typst Document"), ws::NewTypstDocument),
        MenuItem::action(tr!("New LaTeX Document"), ws::NewLatexDocument),
        MenuItem::action(tr!("New from Template…"), ws::NewFromTemplate),
        folder(MenuItem::action(tr!("New Note…"), ws::NewNote)),
        MenuItem::action(tr!("Open File…"), ws::OpenFile),
        MenuItem::action(tr!("Open Folder…"), ws::OpenFolder),
        MenuItem::submenu(Menu::new(tr!("Open Recent")).items(open_recent(state))),
        line(),
        document(MenuItem::action(tr!("Save"), ws::Save)),
        document(MenuItem::action(tr!("Save As…"), ws::SaveAs)),
        MenuItem::action(tr!("Save Automatically"), ws::ToggleAutosave).checked(state.autosave),
        line(),
        preview(MenuItem::action(tr!("Print…"), ws::Print)),
        preview(MenuItem::action(tr!("Export PDF…"), ws::ExportPdf)),
        preview(MenuItem::action(tr!("Export Pages as PNG…"), ws::ExportPng)),
        preview(MenuItem::action(tr!("Export Pages as SVG…"), ws::ExportSvg)),
        folder(MenuItem::action(tr!("Export Backup…"), ws::ExportBackup)),
        line(),
        folder(MenuItem::action(tr!("History…"), ws::ShowHistory)),
        line(),
        document(MenuItem::action(tr!("Close Tab"), ws::CloseTab)),
    ];
    if !cfg!(target_os = "macos") {
        file.extend([
            line(),
            MenuItem::action(tr!("Settings…"), ws::ShowSettings),
            MenuItem::action(tr!("Quit"), ws::Quit),
        ]);
    }
    let mut help = vec![
        MenuItem::action(tr!("User Guide"), ws::ShowGuide),
        MenuItem::action(tr!("Report a Problem…"), ws::ReportProblem),
    ];
    if !cfg!(target_os = "macos") {
        help.extend([line(), MenuItem::action(tr!("About Ream"), ws::ShowAbout)]);
    }
    menus.extend([
        Menu::new(tr!("File")).items(file),
        Menu::new(tr!("Edit")).items([
            MenuItem::os_action(tr!("Undo"), Undo, OsAction::Undo).disabled(!edit.can_undo),
            MenuItem::os_action(tr!("Redo"), Redo, OsAction::Redo).disabled(!edit.can_redo),
            line(),
            MenuItem::os_action(tr!("Cut"), Cut, OsAction::Cut).disabled(!edit.can_cut),
            MenuItem::os_action(tr!("Copy"), Copy, OsAction::Copy).disabled(!edit.can_copy),
            document(MenuItem::os_action(tr!("Paste"), Paste, OsAction::Paste)),
            document(MenuItem::os_action(
                tr!("Select All"),
                SelectAll,
                OsAction::SelectAll,
            )),
            line(),
            document(MenuItem::action(tr!("Find…"), Search)),
            document(MenuItem::action(tr!("Replace…"), Replace)),
            line(),
            document(MenuItem::action(
                tr!("Make a Comment in the Code"),
                ed::ToggleLineComment,
            )),
            document(MenuItem::action(tr!("Bold"), ed::Bold)),
            document(MenuItem::action(tr!("Italic"), ed::Italic)),
            document(MenuItem::action(tr!("Underline"), ed::Underline)),
            document(MenuItem::action(tr!("Formula"), ed::Formula)),
            line(),
            document(MenuItem::action(
                tr!("Select Next Occurrence"),
                ed::SelectNextOccurrence,
            )),
            document(MenuItem::action(tr!("Select Line"), ed::SelectLine)),
            document(MenuItem::action(tr!("Move Line Up"), ed::MoveLineUp)),
            document(MenuItem::action(tr!("Move Line Down"), ed::MoveLineDown)),
            document(MenuItem::action(
                tr!("Duplicate Line"),
                ed::DuplicateLineDown,
            )),
            document(MenuItem::action(tr!("Delete Line"), ed::DeleteLine)),
            line(),
            document(MenuItem::action(tr!("Next Mistake"), ws::NextMistake)),
            document(MenuItem::action(tr!("Format Document"), ws::Format)),
            document(MenuItem::action(tr!("Rename Label or Source…"), ws::Rename)),
            document(MenuItem::action(
                tr!("Comment on Selection"),
                ws::AddComment,
            ))
            .disabled(!state.has_document || !state.has_folder),
        ]),
        Menu::new(tr!("Insert")).items([
            document(MenuItem::action(
                tr!("Symbol or Formula…"),
                ws::InsertSymbol,
            )),
            document(MenuItem::action(tr!("Equation…"), ws::InsertEquation)),
            document(MenuItem::action(tr!("Short Code…"), ws::InsertShortCode)),
            MenuItem::submenu(insert_blocks(state)),
            document(MenuItem::action(tr!("Table…"), ws::InsertTable)),
            document(MenuItem::action(tr!("Diagram…"), ws::InsertDiagram)),
            document(MenuItem::action(tr!("Plot…"), ws::InsertPlot)),
            document(MenuItem::action(tr!("Figure…"), ws::InsertFigure)),
            document(MenuItem::action(
                tr!("Code or Algorithm…"),
                ws::InsertListing,
            )),
            document(MenuItem::action(tr!("Slides…"), ws::InsertSlides)),
            line(),
            document(MenuItem::action(tr!("Citation…"), ws::InsertCitation)),
            document(MenuItem::action(tr!("New Source…"), ws::NewSource)),
            document(MenuItem::action(
                tr!("Citation from Zotero…"),
                ws::CiteFromZotero,
            )),
            document(MenuItem::action(tr!("Reference…"), ws::InsertReference)),
            line(),
            document(MenuItem::action(
                tr!("Import Sources from BibTeX…"),
                ws::ImportSources,
            )),
        ]),
        Menu::new(tr!("View")).items([
            MenuItem::action(tr!("All Commands…"), ws::ShowCommands),
            line(),
            MenuItem::action(tr!("Outline"), ws::ToggleOutline)
                .checked(state.shows_outline)
                .disabled(!state.has_folder),
            MenuItem::action(tr!("AI Chat"), ws::ToggleChat)
                .checked(state.shows_chat)
                .disabled(!state.has_folder),
            MenuItem::action(tr!("Session Chat"), ws::ToggleSessionChat)
                .checked(state.shows_session_chat)
                .disabled(!state.has_session),
            MenuItem::action(tr!("Comments"), ws::ToggleComments)
                .checked(state.shows_comments)
                .disabled(!state.has_folder),
            MenuItem::action(tr!("Versions with Git"), ws::ToggleGit)
                .checked(state.shows_git)
                .disabled(!state.has_folder),
            MenuItem::action(tr!("LaTeX Log"), ws::ToggleLog)
                .checked(state.shows_log)
                .disabled(!state.has_log),
            line(),
            preview(MenuItem::action(tr!("Zoom In"), ws::ZoomIn)),
            preview(MenuItem::action(tr!("Zoom Out"), ws::ZoomOut)),
            preview(MenuItem::action(tr!("Fit Width"), ws::FitPreview)).checked(state.fits),
            line(),
            theme(
                MenuItem::action(tr!("Same as System"), ws::FollowSystem),
                Appearance::System,
            ),
            theme(
                MenuItem::action(tr!("Light"), ws::LightMode),
                Appearance::Light,
            ),
            theme(
                MenuItem::action(tr!("Dark"), ws::DarkMode),
                Appearance::Dark,
            ),
            MenuItem::action(tr!("Dim Pages in Dark Mode"), ws::ToggleDimPages)
                .checked(state.dim_pages),
        ]),
        Menu::new(tr!("Document")).items([
            preview(MenuItem::action(tr!("Build Now"), ws::BuildNow)),
            MenuItem::action(tr!("Build Only the Open Note"), ws::ToggleOneNote)
                .checked(state.has_notes && state.builds_one_note)
                .disabled(!state.has_notes),
            preview(MenuItem::action(tr!("Show in Preview"), ws::ShowInPreview)),
            MenuItem::action(tr!("Present Slides"), ws::Present).disabled(!state.has_pdf),
            MenuItem::action(tr!("Rehearse Slides"), ws::Rehearse).disabled(!state.has_pdf),
            line(),
            document(MenuItem::action(tr!("Page Design…"), ws::DesignPages)),
            line(),
            document(MenuItem::action(tr!("Go to Line…"), ws::GoToLine)),
            document(MenuItem::action(tr!("Go to Heading…"), ws::GoToHeading)),
            preview(MenuItem::action(tr!("Next Problem"), ws::NextProblem)),
            preview(MenuItem::action(
                tr!("Previous Problem"),
                ws::PreviousProblem,
            )),
            line(),
            MenuItem::action(tr!("Next Tab"), ws::NextTab),
            MenuItem::action(tr!("Previous Tab"), ws::PreviousTab),
        ]),
        Menu::new(tr!("Tools")).items([
            MenuItem::action(tr!("Work Together…"), ws::ShowSharing),
            line(),
            MenuItem::action(tr!("Typst Packages…"), ws::ShowPackages),
            MenuItem::action(tr!("Fonts…"), ws::ShowFonts),
            MenuItem::action(tr!("Spelling and Grammar…"), ws::ShowSpelling),
            line(),
            MenuItem::action(tr!("Programs…"), ws::ShowPrograms),
            MenuItem::action(tr!("Versions for This Project…"), ws::ShowVersions)
                .disabled(!state.has_folder),
            MenuItem::action(tr!("AI Agents…"), ws::ShowAgents),
        ]),
        Menu::new(tr!("Help")).items(help),
    ]);
    menus
}

/// Something that the user can ask for.
pub struct Command {
    /// The menu that it is in.
    pub menu: String,
    pub title: String,
    pub action: Box<dyn Action>,
    pub is_on: bool,
    pub is_available: bool,
}

impl Command {
    /// The rest has keys that everyone knows, from the interface library.
    pub fn is_ours(&self) -> bool {
        let name = self.action.name();
        let is_ours = name.starts_with("ream::") || name.starts_with("editor::");
        is_ours || self.action.partial_eq(&ShowCompletions)
    }
}

fn open_recent(state: &MenuState) -> Vec<MenuItem> {
    let mut items: Vec<_> = state
        .recent
        .iter()
        .map(|folder| {
            MenuItem::action(
                ws::recent::label_of(folder),
                ws::recent::OpenRecent {
                    folder: folder.clone(),
                },
            )
        })
        .collect();
    if items.is_empty() {
        items.push(
            MenuItem::action(tr!("No Recent Folders"), ws::recent::ClearRecent).disabled(true),
        );
    } else {
        items.push(MenuItem::separator());
        items.push(MenuItem::action(
            tr!("Clear Recent"),
            ws::recent::ClearRecent,
        ));
    }
    items
}

/// Everything in the menus, and what has only keys.
pub fn commands(state: &MenuState) -> Vec<Command> {
    let mut commands = Vec::new();
    for menu in menus(state) {
        let name = menu.name.to_string();
        for item in menu.items {
            if let MenuItem::Action {
                name: title,
                action,
                checked,
                disabled,
                ..
            } = item
            {
                commands.push(Command {
                    menu: name.clone(),
                    title: title.trim_end_matches('…').to_string(),
                    action,
                    is_on: checked,
                    is_available: !disabled,
                });
            }
        }
        let more: Vec<(&str, Box<dyn Action>)> = match name.as_str() {
            "Edit" => vec![
                (tr!("Duplicate Line Up"), Box::new(ed::DuplicateLineUp)),
                (tr!("New Line Below"), Box::new(ed::InsertLineBelow)),
                (tr!("Show Suggestions"), Box::new(ShowCompletions)),
            ],
            // From the submenu.
            "Insert" => {
                let blocks = Block::ALL.into_iter();
                blocks.map(|it| (it.word(), insert(it))).collect()
            }
            "View" => vec![
                (
                    tr!("Switch Between Light and Dark"),
                    Box::new(ws::ToggleAppearance),
                ),
                (tr!("Next Part of the Window"), Box::new(ws::NextPart)),
                (
                    tr!("Previous Part of the Window"),
                    Box::new(ws::PreviousPart),
                ),
            ],
            _ => Vec::new(),
        };
        commands.extend(more.into_iter().map(|(title, action)| Command {
            menu: name.clone(),
            title: title.into(),
            action,
            is_on: false,
            is_available: state.has_document || name == "View",
        }));
    }
    commands
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_command_has_a_title_of_its_own() {
        let commands = commands(&MenuState::default());
        let names: HashSet<_> = commands.iter().map(|it| it.action.name()).collect();
        assert_eq!(names.len(), commands.len());
        // With the menu, as the list of commands shows them.
        let titles: HashSet<_> = commands.iter().map(|it| (&it.menu, &it.title)).collect();
        assert_eq!(titles.len(), commands.len());
    }
}
