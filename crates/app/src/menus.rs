//! The menu bar. macOS shows it at the top of the screen, we do elsewhere.

use gpui_kit::{
    App, BorrowAppContext as _, Menu, MenuItem, OsAction,
    base::input::{Copy, Cut, Paste, Redo, Replace, Search, SelectAll, Undo},
    component::GlobalState,
};

use crate::{settings::Appearance, shared_editor as ed, workspace as ws};

/// What decides which items are available and checked.
#[derive(Debug, Clone, PartialEq)]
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
    let theme = |item: MenuItem, choice| item.checked(state.appearance == choice);
    let mut menus = Vec::new();
    if cfg!(target_os = "macos") {
        // The first menu always has the name of the program.
        menus.push(Menu::new("Rustex").items([MenuItem::action("Quit Rustex", ws::Quit)]));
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
        preview(MenuItem::action("Export PDF…", ws::ExportPdf)),
        preview(MenuItem::action("Export Pages as PNG…", ws::ExportPng)),
        preview(MenuItem::action("Export Pages as SVG…", ws::ExportSvg)),
        line(),
        document(MenuItem::action("Close Tab", ws::CloseTab)),
    ];
    if !cfg!(target_os = "macos") {
        file.push(MenuItem::action("Quit", ws::Quit));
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
    ]);
    menus
}
