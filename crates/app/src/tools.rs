//! The programs Rustex works with: finding, downloading and removing them.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Global, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
};
use rustex_toolchain::{Progress, Tool, Toolbox, on_path};
use rustex_typeset::latex::Engine;

/// A program was installed or removed.
pub struct ToolsChanged;

impl EventEmitter<ToolsChanged> for Tools {}

/// Shared by all windows.
pub struct Tools {
    /// `None` if there is no place for downloads.
    toolbox: Option<Toolbox>,
    has_latexmk: bool,
    found: HashMap<Tool, PathBuf>,
    downloads: HashMap<Tool, Progress>,
    problems: HashMap<Tool, SharedString>,
}

struct SharedTools(Entity<Tools>);

impl Global for SharedTools {}

impl Tools {
    pub fn init(folder: Option<PathBuf>, cx: &mut App) {
        let tools = cx.new(|_| {
            let mut this = Self {
                toolbox: folder.map(Toolbox::new),
                has_latexmk: false,
                found: HashMap::new(),
                downloads: HashMap::new(),
                problems: HashMap::new(),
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

    /// An installed LaTeX comes first, because it has all its packages at hand.
    /// `None` if nothing can build LaTeX.
    pub fn latex_engine(&self) -> Option<Engine> {
        if self.has_latexmk {
            return Some(Engine::Latexmk);
        }
        let tectonic = self.path(Tool::Tectonic)?;
        Some(Engine::Tectonic(tectonic.to_path_buf()))
    }

    pub fn is_downloading(&self, tool: Tool) -> bool {
        self.downloads.contains_key(&tool)
    }

    pub fn install(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let Some(toolbox) = self.toolbox.clone() else {
            return;
        };
        if self.is_downloading(tool) {
            return;
        }
        self.problems.remove(&tool);
        let progress = Progress::default();
        self.downloads.insert(tool, progress.clone());
        cx.notify();
        let work = cx.background_spawn({
            let progress = progress.clone();
            async move { toolbox.install(tool, &progress) }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.downloads.remove(&tool);
                match result {
                    Ok(_) => {
                        this.look();
                        cx.emit(ToolsChanged);
                    }
                    Err(_) if progress.is_cancelled() => {}
                    Err(error) => {
                        this.problems
                            .insert(tool, format!("Not installed: {error:#}").into());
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
                        this.is_downloading(tool)
                    })
                    .unwrap_or(false);
            }
        })
        .detach();
    }

    fn cancel(&self, tool: Tool) {
        if let Some(progress) = self.downloads.get(&tool) {
            progress.cancel();
        }
    }

    fn remove(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let Some(toolbox) = &self.toolbox else { return };
        self.problems.remove(&tool);
        if let Err(error) = toolbox.remove(tool) {
            self.problems
                .insert(tool, format!("Not removed: {error}").into());
        }
        self.look();
        cx.emit(ToolsChanged);
        cx.notify();
    }
}

/// The list of programs in the dialog.
struct ToolList {
    tools: Entity<Tools>,
    _subscription: Subscription,
}

pub fn open_dialog(window: &mut Window, cx: &mut App) {
    let tools = Tools::shared(cx);
    let list = cx.new(|cx| ToolList {
        _subscription: cx.observe(&tools, |_, _, cx| cx.notify()),
        tools,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title("Programs").child(list.clone())
    });
}

impl ToolList {
    fn render_tool(&self, tool: Tool, cx: &App) -> impl IntoElement + use<> {
        let tools = self.tools.read(cx);
        let is_ours = tools
            .toolbox
            .as_ref()
            .is_some_and(|it| it.downloaded(tool).is_some());
        let size = tool.download_size().filter(|_| tools.toolbox.is_some());
        let megabytes = |bytes: u64| bytes.div_ceil(1_000_000);
        let act = |action: fn(&mut Tools, Tool, &mut Context<Tools>)| {
            let tools = self.tools.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                tools.update(cx, |tools, cx| action(tools, tool, cx));
            }
        };
        let button = |label: String| Button::new(tool.name()).small().label(label);
        let (state, button) = if let Some(progress) = tools.downloads.get(&tool) {
            let state = format!(
                "{} of {} MB",
                megabytes(progress.bytes()),
                megabytes(size.unwrap_or_default())
            );
            let cancel = button("Cancel".into()).on_click(act(|tools, tool, _| tools.cancel(tool)));
            (state, Some(cancel))
        } else if is_ours {
            let remove = button("Remove".into()).on_click(act(Tools::remove));
            (format!("Version {}", tool.version()), Some(remove))
        } else if tools.path(tool).is_some() {
            ("Installed on this system".into(), None)
        } else if let Some(size) = size {
            let download = button(format!("Download ({} MB)", megabytes(size)))
                .primary()
                .on_click(act(Tools::install));
            (String::new(), Some(download))
        } else {
            ("Not available for this computer".into(), None)
        };
        let muted = cx.theme().muted_foreground;
        let is_spare = tool == Tool::Tectonic && tools.has_latexmk;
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
                                .child("Not needed: your installed LaTeX is used"),
                        )
                    })
                    .children(tools.problems.get(&tool).map(|problem| {
                        div()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .child(problem.clone())
                    })),
            )
            .child(div().text_sm().text_color(muted).child(state))
            .children(button)
    }
}

impl Render for ToolList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .children(Tool::ALL.map(|tool| self.render_tool(tool, cx)))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Downloads come from each project's page on GitHub and are checked."),
            )
    }
}
