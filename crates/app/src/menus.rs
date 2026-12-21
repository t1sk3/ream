//! The menu bar. macOS shows it at the top of the screen, we do elsewhere.

use gpui_kit::{
    Action, App, BorrowAppContext as _, Menu, MenuItem, OsAction,
    base::input::{Copy, Cut, Paste, Redo, Replace, Search, SelectAll, ShowCompletions, Undo},
    component::GlobalState,
};

use crate::{settings::Appearance, shared_editor as ed, workspace as ws};

/// What decides which items are available and checked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    pub has_document: bool,
    pub has_preview: bool,
    pub has_log: bool,
    pub has_folder: bool,
    pub shows_chat: bool,
    pub has_session: bool,
    pub shows_session_chat: bool,
    pub shows_comments: bool,
    pub shows_git: bool,
    pub shows_log: bool,
    pub shows_outline: bool,
    pub fits: bool,
    pub autosave: bool,
    pub dim_pages: bool,
    pub appearance: Appearance,
}

pub fn set_menus(state: &MenuState, cx: &mut App) {
    cx.set_menus(menus(state));
    let menus = menus(state).into_iter().map(Menu::owned).collect();
    cx.update_global(|global: &mut GlobalState, _| global.set_app_menus(menus));
}

fn menus(state: &MenuState) -> Vec<Menu> {
    let line = MenuItem::separator;
    let document = |item: MenuItem| item.disabled(!state.has_document);
    let preview = |item: MenuItem| item.disabled(!state.has_preview);
    let folder = |item: MenuItem| item.disabled(!state.has_folder);
    let theme = |item: MenuItem, choice| item.checked(state.appearance == choice);
    let mut menus = Vec::new();
    if cfg!(target_os = "macos") {
        // The first menu always has the name of the program.
        menus.push(Menu::new("Rustex").items([
            MenuItem::action("Settings…", ws::ShowSettings),
            line(),
            MenuItem::action("Quit Rustex", ws::Quit),
        ]));
    }
    let mut file = vec![
        MenuItem::action("New", ws::NewDocument),
        MenuItem::action("New from Template…", ws::NewFromTemplate),
        MenuItem::action("Open File…", ws::OpenFile),
        MenuItem::action("Open Folder…", ws::OpenFolder),
        line(),
        document(MenuItem::action("Save", ws::Save)),
        document(MenuItem::action("Save As…", ws::SaveAs)),
        MenuItem::action("Save Automatically", ws::ToggleAutosave).checked(state.autosave),
        line(),
        preview(MenuItem::action("Print…", ws::Print)),
        preview(MenuItem::action("Export PDF…", ws::ExportPdf)),
        preview(MenuItem::action("Export Pages as PNG…", ws::ExportPng)),
        preview(MenuItem::action("Export Pages as SVG…", ws::ExportSvg)),
        folder(MenuItem::action("Export Backup…", ws::ExportBackup)),
        line(),
        folder(MenuItem::action("History…", ws::ShowHistory)),
        line(),
        document(MenuItem::action("Close Tab", ws::CloseTab)),
    ];
    if !cfg!(target_os = "macos") {
        file.extend([
            line(),
            MenuItem::action("Settings…", ws::ShowSettings),
            MenuItem::action("Quit", ws::Quit),
        ]);
    }
    menus.extend([
        Menu::new("File").items(file),
        Menu::new("Edit").items([
            document(MenuItem::os_action("Undo", Undo, OsAction::Undo)),
            document(MenuItem::os_action("Redo", Redo, OsAction::Redo)),
            line(),
            document(MenuItem::os_action("Cut", Cut, OsAction::Cut)),
            document(MenuItem::os_action("Copy", Copy, OsAction::Copy)),
            document(MenuItem::os_action("Paste", Paste, OsAction::Paste)),
            document(MenuItem::os_action(
                "Select All",
                SelectAll,
                OsAction::SelectAll,
            )),
            line(),
            document(MenuItem::action("Find…", Search)),
            document(MenuItem::action("Replace…", Replace)),
            line(),
            document(MenuItem::action(
                "Make a Comment in the Code",
                ed::ToggleLineComment,
            )),
            document(MenuItem::action("Bold", ed::Bold)),
            document(MenuItem::action("Italic", ed::Italic)),
            document(MenuItem::action("Underline", ed::Underline)),
            document(MenuItem::action("Formula", ed::Formula)),
            line(),
            document(MenuItem::action(
                "Select Next Occurrence",
                ed::SelectNextOccurrence,
            )),
            document(MenuItem::action("Select Line", ed::SelectLine)),
            document(MenuItem::action("Move Line Up", ed::MoveLineUp)),
            document(MenuItem::action("Move Line Down", ed::MoveLineDown)),
            document(MenuItem::action("Duplicate Line", ed::DuplicateLineDown)),
            document(MenuItem::action("Delete Line", ed::DeleteLine)),
            line(),
            document(MenuItem::action("Next Mistake", ws::NextMistake)),
            document(MenuItem::action("Format Document", ws::Format)),
            document(MenuItem::action("Rename Label or Source…", ws::Rename)),
            document(MenuItem::action("Comment on Selection", ws::AddComment))
                .disabled(!state.has_document || !state.has_folder),
        ]),
        Menu::new("Insert").items([
            document(MenuItem::action("Symbol or Formula…", ws::InsertSymbol)),
            document(MenuItem::action("Equation", ws::InsertEquation)),
            document(MenuItem::action("Table…", ws::InsertTable)),
            line(),
            document(MenuItem::action("Citation…", ws::InsertCitation)),
            document(MenuItem::action(
                "Citation from Zotero…",
                ws::CiteFromZotero,
            )),
            document(MenuItem::action("Reference…", ws::InsertReference)),
            line(),
            document(MenuItem::action(
                "Import Sources from BibTeX…",
                ws::ImportSources,
            )),
        ]),
        Menu::new("View").items([
            MenuItem::action("All Commands…", ws::ShowCommands),
            line(),
            MenuItem::action("Outline", ws::ToggleOutline)
                .checked(state.shows_outline)
                .disabled(!state.has_folder),
            MenuItem::action("AI Chat", ws::ToggleChat)
                .checked(state.shows_chat)
                .disabled(!state.has_folder),
            MenuItem::action("Session Chat", ws::ToggleSessionChat)
                .checked(state.shows_session_chat)
                .disabled(!state.has_session),
            MenuItem::action("Comments", ws::ToggleComments)
                .checked(state.shows_comments)
                .disabled(!state.has_folder),
            MenuItem::action("Versions with Git", ws::ToggleGit)
                .checked(state.shows_git)
                .disabled(!state.has_folder),
            MenuItem::action("LaTeX Log", ws::ToggleLog)
                .checked(state.shows_log)
                .disabled(!state.has_log),
            line(),
            preview(MenuItem::action("Zoom In", ws::ZoomIn)),
            preview(MenuItem::action("Zoom Out", ws::ZoomOut)),
            preview(MenuItem::action("Fit Width", ws::FitPreview)).checked(state.fits),
            line(),
            theme(
                MenuItem::action("Same as System", ws::FollowSystem),
                Appearance::System,
            ),
            theme(MenuItem::action("Light", ws::LightMode), Appearance::Light),
            theme(MenuItem::action("Dark", ws::DarkMode), Appearance::Dark),
            MenuItem::action("Dim Pages in Dark Mode", ws::ToggleDimPages).checked(state.dim_pages),
        ]),
        Menu::new("Document").items([
            preview(MenuItem::action("Build Now", ws::BuildNow)),
            preview(MenuItem::action("Show in Preview", ws::ShowInPreview)),
            line(),
            document(MenuItem::action("Go to Line…", ws::GoToLine)),
            document(MenuItem::action("Go to Heading…", ws::GoToHeading)),
            preview(MenuItem::action("Next Problem", ws::NextProblem)),
            preview(MenuItem::action("Previous Problem", ws::PreviousProblem)),
            line(),
            MenuItem::action("Next Tab", ws::NextTab),
            MenuItem::action("Previous Tab", ws::PreviousTab),
        ]),
        Menu::new("Tools").items([
            MenuItem::action("Work Together…", ws::ShowSharing),
            line(),
            MenuItem::action("Typst Packages…", ws::ShowPackages),
            MenuItem::action("Fonts…", ws::ShowFonts),
            MenuItem::action("Spelling and Grammar…", ws::ShowSpelling),
            line(),
            MenuItem::action("Programs…", ws::ShowPrograms),
            MenuItem::action("Versions for This Project…", ws::ShowVersions)
                .disabled(!state.has_folder),
            MenuItem::action("AI Agents…", ws::ShowAgents),
        ]),
        Menu::new("Help").items([
            MenuItem::action("User Guide", ws::ShowGuide),
            MenuItem::action("Report a Problem…", ws::ReportProblem),
        ]),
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
        let is_ours = name.starts_with("rustex::") || name.starts_with("editor::");
        is_ours || self.action.partial_eq(&ShowCompletions)
    }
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
                ("Duplicate Line Up", Box::new(ed::DuplicateLineUp)),
                ("New Line Below", Box::new(ed::InsertLineBelow)),
                ("Show Suggestions", Box::new(ShowCompletions)),
            ],
            "View" => vec![
                (
                    "Switch Between Light and Dark",
                    Box::new(ws::ToggleAppearance),
                ),
                ("Next Part of the Window", Box::new(ws::NextPart)),
                ("Previous Part of the Window", Box::new(ws::PreviousPart)),
            ],
            _ => Vec::new(),
        };
        commands.extend(more.into_iter().map(|(title, action)| Command {
            menu: name.clone(),
            title: title.into(),
            action,
            is_on: false,
            is_available: state.has_document || name != "Edit",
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
