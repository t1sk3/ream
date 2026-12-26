//! The programs Ream works with: finding, downloading and removing them.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_agents::Command;
use ream_toolchain::{
    InstalledAgent, Offer, PROJECT_FILE, Progress, Release, Scheme, TexLive, Tool, Toolbox,
    Version, Versions, offers, on_path,
    path::{program_in, searched_folders},
    with_path,
};
use ream_typeset::latex::Engine;

use crate::settings::Settings;

/// A program was installed or removed.
pub struct ToolsChanged;

impl EventEmitter<ToolsChanged> for Tools {}

/// Shared by all windows.
pub struct Tools {
    /// `None` if there is no place for downloads.
    toolbox: Option<Toolbox>,
    has_latexmk: bool,
    /// The folder that the settings name for the LaTeX programs, whatever is
    /// in it, and whether `latexmk` is.
    latex_folder: Option<PathBuf>,
    has_chosen_latex: bool,
    /// The one that Ream installed.
    texlive: Option<TexLive>,
    found: HashMap<Tool, PathBuf>,
    /// Every downloaded version.
    versions: HashMap<(Tool, Version), PathBuf>,
    downloads: HashMap<Item, Progress>,
    problems: HashMap<Item, SharedString>,
    agents: Vec<InstalledAgent>,
    /// What is published, newest first, once asked.
    releases: HashMap<Tool, Vec<Release>>,
    /// Tools whose releases are being looked up.
    looking: HashSet<Tool>,
    /// What the registry has, once asked.
    offers: Vec<Offer>,
    /// Why there are no offers yet.
    offers_state: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Item {
    Tool(Tool),
    /// By its identifier.
    Agent(String),
    TexLive,
    /// The package of TeX Live with this file.
    Package(String),
}

/// Agents that come first in the list, because many people look for them.
pub const POPULAR: &[&str] = &[
    "claude-acp",
    "devin",
    "codex-acp",
    "gemini",
    "github-copilot-cli",
    "cursor",
    "mistral-vibe",
    "opencode",
    "goose",
];

struct SharedTools(Entity<Tools>);

impl Global for SharedTools {}

impl Tools {
    pub fn init(folder: Option<PathBuf>, cx: &mut App) {
        let latex_folder = latex_folder(&cx.global::<Settings>().latex_folder);
        let tools = cx.new(|_| {
            let mut this = Self {
                toolbox: folder.map(Toolbox::new),
                has_latexmk: false,
                latex_folder,
                has_chosen_latex: false,
                texlive: None,
                found: HashMap::new(),
                versions: HashMap::new(),
                downloads: HashMap::new(),
                problems: HashMap::new(),
                agents: Vec::new(),
                releases: HashMap::new(),
                looking: HashSet::new(),
                offers: Vec::new(),
                offers_state: "".into(),
            };
            this.look();
            this
        });
        cx.set_global(SharedTools(tools));
    }

    pub fn shared(cx: &App) -> Entity<Self> {
        cx.global::<SharedTools>().0.clone()
    }

    fn look(&mut self) {
        self.has_latexmk = on_path("latexmk").is_some();
        self.look_for_chosen_latex();
        self.texlive = self.toolbox.as_ref().and_then(Toolbox::texlive);
        self.agents = self
            .toolbox
            .as_ref()
            .map(Toolbox::agents)
            .unwrap_or_default();
        self.versions.clear();
        if let Some(toolbox) = &self.toolbox {
            for tool in Tool::FOR_PROJECTS {
                for version in toolbox.versions(tool) {
                    if let Some(program) = toolbox.version(tool, &version) {
                        self.versions.insert((tool, version), program);
                    }
                }
            }
        }
        self.found = Tool::ALL
            .into_iter()
            .filter_map(|tool| {
                let path = match &self.toolbox {
                    Some(toolbox) => toolbox.find(tool),
                    None => on_path(tool.name()),
                };
                Some((tool, path?))
            })
            .collect();
    }

    pub fn path(&self, tool: Tool) -> Option<&Path> {
        self.found.get(&tool).map(PathBuf::as_path)
    }

    /// Uses the LaTeX programs in the folder that the user typed, before any
    /// others. Empty for none.
    pub fn use_latex_folder(&mut self, typed: &str, cx: &mut Context<Self>) {
        let old = self.chosen_latex().map(Path::to_path_buf);
        self.latex_folder = latex_folder(typed);
        self.look_for_chosen_latex();
        // Not for each letter of a folder that is still being typed.
        if self.chosen_latex() != old.as_deref() {
            cx.emit(ToolsChanged);
        }
        cx.notify();
    }

    fn look_for_chosen_latex(&mut self) {
        let folder = self.latex_folder.as_deref();
        self.has_chosen_latex = folder.is_some_and(|it| program_in(it, "latexmk").is_some());
    }

    /// The folder from the settings, if LaTeX is there.
    pub fn chosen_latex(&self) -> Option<&Path> {
        self.latex_folder
            .as_deref()
            .filter(|_| self.has_chosen_latex)
    }

    /// An installed LaTeX comes first, because it has all its packages at hand.
    /// But if a project asks for a version of Tectonic, it means Tectonic.
    pub fn latex_engine(&self, versions: &Versions) -> Result<Engine> {
        if let Some(version) = versions.get(Tool::Tectonic) {
            return Ok(self.tectonic(self.version(Tool::Tectonic, version)?));
        }
        if let Some(programs) = self.chosen_latex() {
            return Ok(Engine::Latexmk(Some(programs.to_path_buf())));
        }
        if let Some(texlive) = &self.texlive {
            // Someone chose to install it, even if the system has another.
            return Ok(Engine::Latexmk(Some(texlive.programs.clone())));
        }
        if self.has_latexmk {
            return Ok(Engine::Latexmk(None));
        }
        let tectonic = self.path(Tool::Tectonic);
        let tectonic = tectonic.ok_or_else(|| {
            let chosen = self.latex_folder.iter().cloned();
            anyhow!(no_latex(chosen.chain(searched_folders())))
        })?;
        Ok(self.tectonic(tectonic.to_path_buf()))
    }

    fn tectonic(&self, program: PathBuf) -> Engine {
        Engine::Tectonic {
            program,
            biber: self.path(Tool::Biber).map(Path::to_path_buf),
        }
    }

    /// The program of a certain version.
    pub fn version(&self, tool: Tool, version: &Version) -> Result<PathBuf> {
        // Asked for while drawing, so it must not look at the disk each time.
        self.versions
            .get(&(tool, version.clone()))
            .cloned()
            .with_context(|| format!("{} {version} is not installed", tool.name()))
    }

    /// The version to offer to those who do not need a certain one.
    fn newest(&self, tool: Tool) -> Option<Release> {
        let published = self.releases.get(&tool).into_iter().flatten().cloned();
        published
            .filter(|it| tool.suits(&it.version))
            .chain(tool.recommended())
            .max_by(|a, b| a.version.cmp(&b.version))
    }

    /// Asks for the published versions, unless that has been done.
    fn look_for_releases(&mut self, tools: &[Tool], cx: &mut Context<Self>) {
        for &tool in tools {
            if self.releases.contains_key(&tool) || !self.looking.insert(tool) {
                continue;
            }
            self.problems.remove(&Item::Tool(tool));
            let releases = cx.background_spawn(async move { tool.releases() });
            cx.spawn(async move |this, cx| {
                let releases = releases.await;
                this.update(cx, |this, cx| {
                    this.looking.remove(&tool);
                    match releases {
                        Ok(releases) => {
                            this.releases.insert(tool, releases);
                        }
                        Err(error) => {
                            let problem = tr!(
                                "No list of versions: {error}",
                                error = crate::problem::explain(&error)
                            );
                            this.problems.insert(Item::Tool(tool), problem.into());
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// Why the last download of a tool failed.
    pub fn problem(&self, tool: Tool) -> Option<SharedString> {
        self.problems.get(&Item::Tool(tool)).cloned()
    }

    /// Downloads a certain version beside others.
    pub fn install_version(&mut self, tool: Tool, version: Version, cx: &mut Context<Self>) {
        self.run(
            Item::Tool(tool),
            move |toolbox, progress| {
                let release = tool.release(&version)?;
                toolbox.install_release(&release, progress).map(drop)
            },
            cx,
        );
    }

    /// Installs a newer Node for Ream's own when a security release came
    /// out after it; does nothing without one.
    pub fn follow_node(&mut self, cx: &mut Context<Self>) {
        let has_own = (self.toolbox.as_ref()).is_some_and(|it| it.downloaded(Tool::Node).is_some());
        if !has_own || self.is_downloading(Tool::Node) {
            return;
        }
        self.run(
            Item::Tool(Tool::Node),
            // Offline, nothing is said: the next start asks again.
            |toolbox, progress| match toolbox.node_security_update() {
                Ok(Some(release)) => toolbox.install_release(&release, progress).map(drop),
                _ => Ok(()),
            },
            cx,
        );
    }

    pub fn is_downloading(&self, tool: Tool) -> bool {
        self.downloads.contains_key(&Item::Tool(tool))
    }

    /// Installs or updates a tool.
    pub fn install(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let Some(release) = self.newest(tool) else {
            return;
        };
        self.run(
            Item::Tool(tool),
            move |toolbox, progress| toolbox.install_release(&release, progress).map(drop),
            cx,
        );
    }

    /// Removes the versions that only projects can use.
    fn remove_spare(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let Some(toolbox) = &self.toolbox else { return };
        if let Err(error) = toolbox.remove_spare(tool) {
            let problem = tr!(
                "Not removed: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
            self.problems.insert(Item::Tool(tool), problem);
        }
        self.look();
        cx.emit(ToolsChanged);
        cx.notify();
    }

    /// Installs TeX Live or extends it.
    fn install_texlive(&mut self, scheme: Scheme, cx: &mut Context<Self>) {
        if !self.is_changing_texlive() {
            self.run(
                Item::TexLive,
                move |toolbox, progress| toolbox.install_texlive(scheme, progress),
                cx,
            );
        }
    }

    /// Installs the package with a file that LaTeX did not find.
    pub fn install_package(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(texlive) = self.texlive.clone() else {
            return;
        };
        if !self.is_changing_texlive() {
            let file = file.to_string();
            self.run(
                Item::Package(file.clone()),
                move |_, progress| texlive.install_file(&file, progress).map(drop),
                cx,
            );
        }
    }

    /// Whether Ream can install packages for the LaTeX it uses.
    pub fn has_packages(&self) -> bool {
        self.texlive.is_some() && self.chosen_latex().is_none()
    }

    /// Whether a complete LaTeX is used, so that Tectonic is not needed.
    fn has_latex(&self) -> bool {
        self.has_latexmk || self.texlive.is_some() || self.chosen_latex().is_some()
    }

    /// The `PATH` for programs that work with LaTeX, if it has to change.
    pub fn path_with_latex(&self) -> Option<OsString> {
        let own = self.texlive.as_ref().map(|it| it.programs.as_path());
        Some(with_path(self.chosen_latex().or(own)?))
    }

    /// Its package manager does one thing at a time.
    pub fn is_changing_texlive(&self) -> bool {
        let mut running = self.downloads.keys();
        running.any(|it| matches!(it, Item::TexLive | Item::Package(_)))
    }

    /// Why the package with this file could not be installed.
    pub fn package_problem(&self, file: &str) -> Option<SharedString> {
        let item = Item::Package(file.to_string());
        self.problems.get(&item).cloned()
    }

    fn install_agent(&mut self, offer: Offer, cx: &mut Context<Self>) {
        self.run(
            Item::Agent(offer.id.clone()),
            move |toolbox, progress| toolbox.install_agent(&offer, progress),
            cx,
        );
    }

    /// The downloaded agents.
    pub fn agents(&self) -> &[InstalledAgent] {
        &self.agents
    }

    pub fn command_of(&self, agent: &InstalledAgent) -> Result<Command> {
        let toolbox = self.toolbox.as_ref().context("there are no downloads")?;
        let launch = toolbox.launch(agent)?;
        Ok(Command {
            name: agent.name.clone(),
            program: launch.program,
            arguments: launch.arguments,
            environment: launch.environment,
        })
    }

    /// Asks the registry for agents, unless that has been done.
    fn look_for_offers(&mut self, cx: &mut Context<Self>) {
        if !self.offers.is_empty() {
            return;
        }
        self.offers_state = tr!("Asking the registry…").into();
        cx.notify();
        let offers = cx.background_spawn(async { offers() });
        cx.spawn(async move |this, cx| {
            let offers = offers.await;
            this.update(cx, |this, cx| {
                match offers {
                    Ok(mut offers) => {
                        offers.sort_by_key(|offer| {
                            let popular = POPULAR.iter().position(|it| *it == offer.id);
                            let name = offer.name.to_lowercase();
                            (popular.unwrap_or(POPULAR.len()), name)
                        });
                        this.offers = offers;
                        this.offers_state = "".into();
                    }
                    Err(error) => {
                        this.offers_state = tr!(
                            "No list of agents: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn run(
        &mut self,
        item: Item,
        work: impl FnOnce(&Toolbox, &Progress) -> Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(toolbox) = self.toolbox.clone() else {
            return;
        };
        if self.downloads.contains_key(&item) {
            return;
        }
        self.problems.remove(&item);
        let progress = Progress::default();
        self.downloads.insert(item.clone(), progress.clone());
        cx.notify();
        let work = cx.background_spawn({
            let progress = progress.clone();
            async move { work(&toolbox, &progress) }
        });
        let running = item.clone();
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.downloads.remove(&item);
                match result {
                    Ok(()) => {
                        this.look();
                        cx.emit(ToolsChanged);
                    }
                    Err(_) if progress.is_cancelled() => {}
                    Err(error) => {
                        this.problems.insert(
                            item,
                            tr!(
                                "Not installed: {error}",
                                error = crate::problem::explain(&error)
                            )
                            .into(),
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        // Shows how far it is.
        cx.spawn(async move |this, cx| {
            let mut goes_on = true;
            while goes_on {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                goes_on = this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.downloads.contains_key(&running)
                    })
                    .unwrap_or(false);
            }
        })
        .detach();
    }

    fn cancel(&self, item: &Item) {
        if let Some(progress) = self.downloads.get(item) {
            progress.cancel();
        }
    }

    fn remove(&mut self, item: Item, cx: &mut Context<Self>) {
        let Some(toolbox) = &self.toolbox else { return };
        self.problems.remove(&item);
        let removed = match &item {
            Item::Tool(tool) => toolbox.remove(*tool),
            Item::Agent(id) => toolbox.remove_agent(id),
            Item::TexLive => toolbox.remove_texlive(),
            Item::Package(_) => return,
        };
        if let Err(error) = removed {
            self.problems.insert(
                item,
                tr!(
                    "Not removed: {error}",
                    error = crate::problem::explain(&error)
                )
                .into(),
            );
        }
        self.look();
        cx.emit(ToolsChanged);
        cx.notify();
    }
}

/// The folder that the user typed, if it is a whole path. `~` is the home
/// folder, as in a terminal. A relative one could lead into the project.
pub fn latex_folder(typed: &str) -> Option<PathBuf> {
    let typed = Path::new(typed.trim());
    let folder = match typed.strip_prefix("~") {
        Ok(rest) => dirs::home_dir()?.join(rest),
        Err(_) => typed.to_path_buf(),
    };
    folder.is_absolute().then_some(folder)
}

/// Says that there is no LaTeX, and where Ream looked for it.
fn no_latex(folders: impl Iterator<Item = PathBuf>) -> String {
    let folders: Vec<_> = folders.map(|it| it.display().to_string()).collect();
    tr!(
        "LaTeX was not found. If you have it, name its folder in Settings → Running programs. \
         Ream looked for latexmk in: {folders}",
        folders = folders.join(", ")
    )
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

fn describe(progress: &Progress) -> String {
    if let Some((done, total)) = progress.packages() {
        return tr!(
            "{done} of {total} packages",
            done = ream_i18n::number(done),
            total = ream_i18n::number(total)
        );
    }
    match (progress.bytes(), progress.total()) {
        (0, _) => tr!("Installing…").into(),
        (bytes, 0) => tr!("{size} MB", size = ream_i18n::number(megabytes(bytes))),
        (bytes, total) if bytes >= total => tr!("Installing…").into(),
        (bytes, total) => tr!(
            "{done} of {total} MB",
            done = ream_i18n::number(megabytes(bytes)),
            total = ream_i18n::number(megabytes(total))
        ),
    }
}

/// The list of programs in the dialog.
struct ToolList {
    tools: Entity<Tools>,
    /// Shows the versions for this project instead of all programs.
    folder: Option<PathBuf>,
    versions: Versions,
    /// Why the project file cannot be used.
    problem: Option<SharedString>,
    /// The tool whose versions are shown to choose from.
    choosing: Option<Tool>,
    _subscription: Subscription,
}

pub fn open_dialog(window: &mut Window, cx: &mut App) {
    open_list(tr!("Programs"), None, window, cx);
}

/// Lets people bind a project to certain versions.
pub fn open_versions(folder: PathBuf, window: &mut Window, cx: &mut App) {
    open_list(tr!("Versions for this project"), Some(folder), window, cx);
}

fn open_list(title: &'static str, folder: Option<PathBuf>, window: &mut Window, cx: &mut App) {
    let tools = Tools::shared(cx);
    let list = cx.new(|cx| {
        let mut list = ToolList {
            _subscription: cx.observe(&tools, |_, _, cx| cx.notify()),
            tools,
            folder,
            versions: Versions::default(),
            problem: None,
            choosing: None,
        };
        list.read_versions();
        list
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title(title).w(px(620.)).child(list.clone())
    });
}

impl ToolList {
    fn render_tool(&self, tool: Tool, cx: &App) -> impl IntoElement + use<> {
        let tools = self.tools.read(cx);
        let toolbox = tools.toolbox.as_ref();
        let ours = toolbox.and_then(|it| {
            let mut versions = it.versions(tool).into_iter();
            versions.find(|it| tool.suits(it))
        });
        let spare = toolbox.map(|it| it.spare(tool)).unwrap_or_default();
        let newest = tools.newest(tool).filter(|_| toolbox.is_some());
        let item = Item::Tool(tool);
        let act = |action: fn(&mut Tools, Tool, &mut Context<Tools>)| {
            let tools = self.tools.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                tools.update(cx, |tools, cx| action(tools, tool, cx));
            }
        };
        let button = |label: String| Button::new(tool.name()).small().label(label);
        let mut update = None;
        let (state, button) = if tool == Tool::Typst {
            (tr!("Version {version}", version = tool.version()), None)
        } else if let Some(progress) = tools.downloads.get(&item) {
            let cancel = button(tr!("Cancel").into())
                .on_click(act(|tools, tool, _| tools.cancel(&Item::Tool(tool))));
            (describe(progress), Some(cancel))
        } else if let Some(ours) = ours {
            if let Some(newest) = newest.filter(|it| it.version > ours) {
                let label = tr!("Update to {version}", version = newest.version);
                let button = Button::new(SharedString::from(format!("update-{}", tool.name())));
                let button = button.small().primary().label(label);
                update = Some(button.on_click(act(Tools::install)));
            }
            let remove = button(tr!("Remove").into())
                .on_click(act(|tools, tool, cx| tools.remove(Item::Tool(tool), cx)));
            (tr!("Version {ours}", ours = ours), Some(remove))
        } else if tools.path(tool).is_some() {
            (tr!("Installed on this system").into(), None)
        } else if let Some(newest) = newest {
            let download = button(tr!(
                "Download ({size} MB)",
                size = ream_i18n::number(megabytes(newest.size))
            ))
            .primary()
            .on_click(act(Tools::install));
            (String::new(), Some(download))
        } else {
            (tr!("Not available for this computer").into(), None)
        };
        let muted = cx.theme().muted_foreground;
        let is_spare = tool == Tool::Tectonic && tools.has_latex();
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(tool.name())
                    .child(div().text_sm().text_color(muted).child(tool.purpose()))
                    .when(is_spare, |row| {
                        row.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(tr!("Not needed: your installed LaTeX is used")),
                        )
                    })
                    .when(!spare.is_empty(), |row| {
                        let spare: Vec<_> = spare.iter().map(Version::to_string).collect();
                        let label = tr!("For projects: {versions}", versions = spare.join(", "));
                        let id = SharedString::from(format!("spare-{}", tool.name()));
                        let remove = Button::new(id).xsmall().ghost().label(tr!("Remove"));
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_sm()
                                .text_color(muted)
                                .child(label)
                                .child(remove.on_click(act(Tools::remove_spare))),
                        )
                    })
                    .children(tools.problems.get(&item).map(|problem| {
                        div()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .child(problem.clone())
                    })),
            )
            .child(div().text_sm().text_color(muted).child(state))
            .children(update)
            .children(button)
    }

    fn read_versions(&mut self) {
        match self.folder.as_deref().map(Versions::read) {
            Some(Ok(versions)) => {
                self.versions = versions;
                self.problem = None;
            }
            Some(Err(error)) => {
                self.problem =
                    Some(tr!("Problem {error}", error = crate::problem::explain(&error)).into())
            }
            None => {}
        }
    }

    /// Writes the choice to the project file and gets what is missing.
    fn choose(&mut self, tool: Tool, version: Option<Version>, cx: &mut Context<Self>) {
        let Some(folder) = &self.folder else { return };
        self.choosing = None;
        if let Err(error) = Versions::set(folder, tool, version.as_ref()) {
            self.problem = Some(
                tr!(
                    "Not changed: {error}",
                    error = crate::problem::explain(&error)
                )
                .into(),
            );
            cx.notify();
            return;
        }
        self.read_versions();
        self.tools.update(cx, |tools, cx| {
            cx.emit(ToolsChanged);
            if let Some(version) = version
                && tools.version(tool, &version).is_err()
                && !(tool == Tool::Typst && version.to_string() == tool.version())
            {
                tools.install_version(tool, version, cx);
            }
        });
        cx.notify();
    }

    /// Which versions the open project is bound to.
    fn render_project(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let hint = tr!(
            "They are kept in {file}, so that everyone who \
             works on it gets the same result.",
            file = PROJECT_FILE
        );
        let rows = Tool::FOR_PROJECTS.map(|tool| {
            let chosen = self.versions.get(tool).cloned();
            let is_open = self.choosing == Some(tool);
            let state = match &chosen {
                Some(version) => tr!("Always {version}", version = version),
                None => tr!("Any").into(),
            };
            let id = SharedString::from(format!("choose-{}", tool.name()));
            let toggle = Button::new(id)
                .small()
                .label(if is_open {
                    tr!("Close")
                } else {
                    tr!("Choose…")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.choosing = (!is_open).then_some(tool);
                    if !is_open {
                        this.tools
                            .update(cx, |tools, cx| tools.look_for_releases(&[tool], cx));
                    }
                    cx.notify();
                }));
            let row = div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().flex_1().child(tool.name()))
                .child(div().text_sm().text_color(muted).child(state))
                .child(toggle);
            let choices = is_open.then(|| self.render_choices(tool, chosen, cx));
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pl_3()
                .child(row)
                .children(choices)
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(muted).child(hint))
            .children(
                self.problem
                    .clone()
                    .map(|problem| div().text_sm().text_color(cx.theme().danger).child(problem)),
            )
            .children(rows)
    }

    fn render_choices(
        &self,
        tool: Tool,
        chosen: Option<Version>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        const SHOWN: usize = 12;
        let tools = self.tools.read(cx);
        let releases = tools.releases.get(&tool).cloned().unwrap_or_default();
        let state = tools
            .looking
            .contains(&tool)
            .then_some(tr!("Asking GitHub…"));
        let problem = tools.problem(tool);
        let is_unchecked = releases.iter().take(SHOWN).any(|it| !it.is_checked());
        let any = Button::new("any-version")
            .small()
            .label(tr!("Any"))
            .selected(chosen.is_none())
            .on_click(cx.listener(move |this, _, _, cx| this.choose(tool, None, cx)));
        let versions: Vec<_> = releases
            .into_iter()
            .take(SHOWN)
            .map(|release| {
                let mark = if release.is_checked() { "" } else { "*" };
                let version = release.version;
                Button::new(SharedString::from(format!("version-{version}")))
                    .small()
                    .label(format!("{version}{mark}"))
                    .selected(chosen.as_ref() == Some(&version))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose(tool, Some(version.clone()), cx);
                    }))
            })
            .collect();
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(any)
                    .children(versions),
            )
            .children(state.map(|it| div().text_sm().text_color(muted).child(it)))
            .children(problem.map(|it| div().text_sm().text_color(cx.theme().danger).child(it)))
            .when(is_unchecked, |list| {
                let hint = tr!("* published without a checksum");
                list.child(div().text_xs().text_color(muted).child(hint))
            })
    }

    fn render_texlive(&self, cx: &App) -> impl IntoElement + use<> {
        let tools = self.tools.read(cx);
        let muted = cx.theme().muted_foreground;
        let is_busy = tools.is_changing_texlive();
        let installed = tools.texlive.as_ref().map(|it| it.scheme);
        let is_other_used = tools.chosen_latex().is_some() || tools.has_latexmk;
        let hint = match (installed, is_other_used) {
            (Some(_), _) if tools.chosen_latex().is_none() => {
                tr!("Builds your LaTeX documents. Missing packages can be added.")
            }
            (_, true) => tr!("Not needed: your installed LaTeX is used"),
            (_, false) => tr!("The complete LaTeX. Stays inside Ream, without special rights"),
        };
        let rows = Scheme::ALL.map(|scheme| {
            let (download, disk) = scheme.megabytes();
            let has_it = installed.is_some_and(|it| it >= scheme);
            let button = if installed == Some(scheme) {
                Some(remove_button(self.tools.clone(), Item::TexLive).disabled(is_busy))
            } else if has_it {
                None
            } else {
                let tools = self.tools.clone();
                let size = if download < 1000 {
                    tr!("{size} MB", size = ream_i18n::number(download))
                } else {
                    tr!(
                        "{size} GB",
                        size = ream_i18n::decimal(f64::from(download) / 1000., 1)
                    )
                };
                // The size of an extension depends on what is there.
                let label = match installed {
                    Some(_) => tr!("Extend").to_string(),
                    None => tr!("Download ({size})", size = size),
                };
                let button = Button::new(scheme.name()).small().label(label);
                Some(button.disabled(is_busy).on_click(move |_, _, cx| {
                    tools.update(cx, |tools, cx| tools.install_texlive(scheme, cx));
                }))
            };
            let disk = tr!(
                "{size} GB on the disk",
                size = ream_i18n::decimal(f64::from(disk) / 1000., 1)
            );
            let purpose = format!("{} · {disk}", scheme.purpose());
            div()
                .flex()
                .items_center()
                .gap_3()
                .pl_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(match scheme {
                            Scheme::Small => tr!("Small"),
                            Scheme::Medium => tr!("Medium"),
                            Scheme::Full => tr!("Full"),
                        })
                        .child(div().text_sm().text_color(muted).child(purpose)),
                )
                .children(button)
        });
        let progress = tools.downloads.get(&Item::TexLive).map(|progress| {
            let tools = self.tools.clone();
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().text_sm().text_color(muted).child(describe(progress)))
                .child(
                    Button::new("cancel-texlive")
                        .small()
                        .label(tr!("Cancel"))
                        .on_click(move |_, _, cx| tools.read(cx).cancel(&Item::TexLive)),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(tr!("TeX Live"))
                            .child(div().text_sm().text_color(muted).child(hint)),
                    )
                    .children(progress),
            )
            .children(tools.problems.get(&Item::TexLive).map(|problem| {
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(problem.clone())
            }))
            .children(rows)
    }
}

impl Render for ToolList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.folder.is_some() {
            return self.render_project(cx).into_any_element();
        }
        let tools = self.tools.read(cx);
        let has_place = tools.toolbox.is_some();
        let updatable = [Tool::Tinymist, Tool::Texlab, Tool::Tectonic];
        let is_looking = updatable.iter().any(|it| tools.looking.contains(it));
        let has_looked = updatable.iter().all(|it| tools.releases.contains_key(it));
        let look = Button::new("look-for-updates")
            .small()
            .label(match (is_looking, has_looked) {
                (true, _) => tr!("Looking for updates…"),
                (_, true) => tr!("Looked for updates"),
                _ => tr!("Look for updates"),
            })
            .disabled(is_looking || has_looked)
            .on_click({
                let tools = self.tools.clone();
                move |_, _, cx| {
                    tools.update(cx, |tools, cx| tools.look_for_releases(&updatable, cx));
                }
            });
        div()
            .id("programs")
            .max_h(px(520.))
            .overflow_y_scroll()
            .pr_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_tool(Tool::Typst, cx))
            .children(Tool::ALL.map(|tool| self.render_tool(tool, cx)))
            .when(has_place, |list| list.child(div().flex().child(look)))
            .when(has_place, |list| list.child(self.render_texlive(cx)))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!(
                        "Downloads come from each project's own page and are checked."
                    )),
            )
            .into_any_element()
    }
}

/// The list of agents in the dialog.
struct AgentList {
    tools: Entity<Tools>,
    _subscription: Subscription,
}

pub fn open_agents(window: &mut Window, cx: &mut App) {
    let tools = Tools::shared(cx);
    tools.update(cx, Tools::look_for_offers);
    let list = cx.new(|cx| AgentList {
        _subscription: cx.observe(&tools, |_, _, cx| cx.notify()),
        tools,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(tr!("AI agents"))
            .w(px(620.))
            .child(list.clone())
    });
}

fn remove_button(tools: Entity<Tools>, item: Item) -> Button {
    let id = match &item {
        Item::Tool(tool) => tool.name(),
        Item::Agent(id) => id,
        Item::TexLive => "texlive",
        Item::Package(file) => file,
    };
    Button::new(SharedString::from(format!("remove-{id}")))
        .small()
        .label(tr!("Remove"))
        .on_click(move |_, _, cx| {
            tools.update(cx, |tools, cx| tools.remove(item.clone(), cx));
        })
}

impl AgentList {
    /// An installed agent that the registry does not have, or that cannot be
    /// looked up now.
    fn render_unlisted(&self, agent: &InstalledAgent, cx: &App) -> impl IntoElement + use<> {
        let item = Item::Agent(agent.id.clone());
        let problem = self.tools.read(cx).problems.get(&item).cloned();
        let version = tr!("Version {version}", version = agent.version);
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(agent.name.clone())
                    .child(div().text_xs().text_color(muted).child(version))
                    .children(problem.map(|problem| {
                        div().text_sm().text_color(cx.theme().danger).child(problem)
                    })),
            )
            .child(remove_button(self.tools.clone(), item))
    }

    fn render_agent(&self, offer: &Offer, cx: &App) -> impl IntoElement + use<> {
        let tools = self.tools.read(cx);
        let item = Item::Agent(offer.id.clone());
        let installed = tools.agents.iter().find(|it| it.id == offer.id);
        let id = |action: &str| SharedString::from(format!("{action}-{}", offer.id));
        let install = || {
            let (tools, offer) = (self.tools.clone(), offer.clone());
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                tools.update(cx, |tools, cx| tools.install_agent(offer.clone(), cx));
            }
        };
        let mut buttons = Vec::new();
        let mut state = String::new();
        if let Some(progress) = tools.downloads.get(&item) {
            state = describe(progress);
            let (tools, item) = (self.tools.clone(), item.clone());
            buttons.push(
                Button::new(id("cancel"))
                    .small()
                    .label(tr!("Cancel"))
                    .on_click(move |_, _, cx| tools.read(cx).cancel(&item)),
            );
        } else if let Some(installed) = installed {
            if installed.version != offer.version {
                let update = Button::new(id("update")).small().primary();
                buttons.push(update.label(tr!("Update")).on_click(install()));
            }
            let (tools, item) = (self.tools.clone(), item.clone());
            buttons.push(remove_button(tools, item));
        } else {
            let button = Button::new(id("install")).small();
            buttons.push(button.label(tr!("Install")).on_click(install()));
        }
        let version = installed.map_or(&offer.version, |it| &it.version);
        let mut details = vec![tr!("Version {version}", version = version)];
        if !offer.license.is_empty() {
            details.push(format!("licence: {}", offer.license));
        }
        if offer.needs_node() {
            details.push(tr!("uses Node").into());
        }
        if offer.needs_uv() {
            details.push(tr!("uses Python, through uv").into());
        }
        if !offer.is_checked() {
            details.push(tr!("its maker publishes no checksum").into());
        }
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(offer.name.clone())
                    .child(div().text_sm().child(offer.description.clone()))
                    .child(div().text_xs().text_color(muted).child(details.join(" · ")))
                    .children(tools.problems.get(&item).map(|problem| {
                        div()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .child(problem.clone())
                    })),
            )
            .child(div().text_sm().text_color(muted).child(state))
            .children(buttons)
    }
}

impl Render for AgentList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tools = self.tools.read(cx);
        let muted = cx.theme().muted_foreground;
        let state = tools.offers_state.clone();
        let hint = tr!(
            "From the public registry of the Agent Client Protocol. Agents are made by \
            others, run with your rights, and mostly need an account with their maker."
        );
        let rows: Vec<_> = tools
            .offers
            .iter()
            .map(|offer| self.render_agent(offer, cx))
            .collect();
        let unlisted: Vec<_> = tools
            .agents
            .iter()
            .filter(|agent| tools.offers.iter().all(|it| it.id != agent.id))
            .map(|agent| self.render_unlisted(agent, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().text_color(muted).child(hint))
            .when(!state.is_empty(), |list| {
                list.child(div().text_sm().child(state))
            })
            .child(
                div()
                    .id("agents")
                    .max_h(px(440.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .pr_3()
                    .children(unlisted)
                    .children(rows),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::{env, time::Instant};

    use futures_util::{FutureExt as _, pin_mut};
    use ream_agents::Agent;

    use super::*;

    /// Says hello to real agents. Their home folder is empty, so no account is
    /// used. `REAM_TEST_AGENTS` may name others.
    #[test]
    #[ignore = "downloads hundreds of megabytes"]
    fn downloaded_agents_answer() {
        let root = tempfile::tempdir().unwrap();
        let toolbox = Toolbox::new(root.path().join("tools"));
        let home = root.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let offers = offers().unwrap();
        let names = env::var("REAM_TEST_AGENTS").unwrap_or("claude-acp,devin,codex-acp".into());
        for name in names.split(',') {
            let start = Instant::now();
            let offer = offers.iter().find(|it| it.id == name).unwrap();
            toolbox.install_agent(offer, &Progress::default()).unwrap();
            let agents = toolbox.agents();
            let installed = agents.iter().find(|it| it.id == name).unwrap();
            let launch = toolbox.launch(installed).unwrap();
            let mut command = Command {
                name: name.into(),
                program: launch.program,
                arguments: launch.arguments,
                environment: launch.environment,
            };
            let home = home.to_string_lossy().into_owned();
            command.environment.insert("HOME".into(), home);
            let (agent, _events) = Agent::start(&command, root.path()).unwrap();
            let hello = agent.initialize();
            pin_mut!(hello);
            let hello = loop {
                if let Some(hello) = hello.as_mut().now_or_never() {
                    break hello.unwrap();
                }
                assert!(start.elapsed() < Duration::from_secs(600), "no answer");
                std::thread::sleep(Duration::from_millis(50));
            };
            println!(
                "{name} {} after {:?}: {:?}",
                offer.version,
                start.elapsed(),
                hello.agent_capabilities
            );
        }
    }

    #[test]
    fn the_folder_for_latex_is_a_whole_path() {
        let whole = std::env::temp_dir();
        let typed = format!(" {} ", whole.display());
        assert_eq!(latex_folder(&typed), Some(whole));
        assert_eq!(latex_folder(""), None);
        assert_eq!(latex_folder("texlive/bin"), None);
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            latex_folder("~/texlive/bin"),
            Some(home.join("texlive/bin"))
        );
    }

    #[test]
    fn without_latex_the_folders_are_listed() {
        let folders = ["/usr/bin", "/Library/TeX/texbin"].map(PathBuf::from);
        let message = no_latex(folders.into_iter());
        assert!(message.starts_with("LaTeX was not found."), "{message}");
        assert!(
            message.ends_with(": /usr/bin, /Library/TeX/texbin"),
            "{message}"
        );
    }
}
