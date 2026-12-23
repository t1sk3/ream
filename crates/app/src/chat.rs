//! The panel for talking to an AI agent.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use crate::access::Reachable as _;
use anyhow::Result;
use futures_util::StreamExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardEntry, Context, Entity, EventEmitter, ExternalPaths,
    FocusHandle, Focusable, Image, ImageFormat, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled as _, Subscription, Task, WeakEntity, Window,
    assets::IconName,
    base::input::{Escape, IndentInline, MoveDown, MoveUp, Paste},
    component::{
        ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{InputEvent, Textarea, TextareaState},
        live_region::LiveRegion,
        message_scroller::{MessageScroller, MessageScrollerState},
        text::TextView,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ream_agents::{
    Access, Agent, Command, Conversation, Entry, Event, Events, Refusal, Reply, access, installed,
    is_hidden,
    protocol::{
        AuthMethod, AuthMethodId, ContentBlock, ImageContent, McpServer, PermissionOptionKind,
        PlanEntryStatus, ReadTextFileRequest, ReadTextFileResponse, RequestPermissionOutcome,
        RequestPermissionRequest, RequestPermissionResponse, ResourceLink,
        SelectedPermissionOutcome, SessionId, SessionInfo, SessionUpdate, StopReason, ToolCall,
        ToolCallContent, ToolCallId, ToolCallStatus, ToolKind, WriteTextFileRequest,
        WriteTextFileResponse,
    },
    tools::ToolServer,
};

use ream_toolchain::InstalledAgent;

use crate::{
    settings::Settings,
    shared_editor::DraggedFile,
    tools::{Tools, ToolsChanged, open_agents},
    workspace::{ChatFocus, Workspace},
};

pub mod changes;
mod mention;

use changes::{Line, compare, render_changes};

/// An agent that the user can start.
#[derive(Clone)]
pub enum Choice {
    Command(Command),
    /// Found out how to start only when needed.
    Downloaded(InstalledAgent),
}

impl Choice {
    fn name(&self) -> &str {
        match self {
            Self::Command(command) => &command.name,
            Self::Downloaded(agent) => &agent.name,
        }
    }
}

/// From the settings, then downloaded, then found on the system.
fn choices(cx: &App) -> Vec<Choice> {
    let downloaded = Tools::shared(cx).read(cx).agents().to_vec();
    let system: Vec<_> = installed()
        .into_iter()
        .filter(|(id, _)| downloaded.iter().all(|it| it.id != *id))
        .map(|(_, command)| Choice::Command(command))
        .collect();
    let settings = cx.global::<Settings>().agents.iter().cloned();
    let mut choices: Vec<_> = settings.map(Choice::Command).collect();
    choices.extend(downloaded.into_iter().map(Choice::Downloaded));
    choices.extend(system);
    choices
}

/// What a conversation begins with.
#[derive(Clone)]
pub enum Opening {
    Empty,
    Earlier(SessionId),
}

/// What the user wants to do with conversations.
pub enum ChatEvent {
    /// Another one with the same agent.
    Open(Opening),
    /// Another one, with an agent that is still to be chosen.
    Choose,
    Close,
}

impl EventEmitter<ChatEvent> for Chat {}

enum State {
    /// No agent is chosen.
    Choosing,
    Starting,
    /// The agent repeats an earlier conversation.
    Loading(SessionId),
    /// The user has to log in to the agent first.
    Login(Vec<AuthMethod>),
    Ready(SessionId),
}

/// Something the agent may only do if the user agrees.
/// What an edit without asking changed in a file.
#[derive(Clone)]
struct MadeEdit {
    path: PathBuf,
    /// `None` if the agent made the file.
    before: Option<String>,
    made: String,
    is_undone: bool,
}

enum Question {
    Permission {
        request: Box<RequestPermissionRequest>,
        changes: Vec<(PathBuf, Rc<[Line]>)>,
        reply: Reply<RequestPermissionResponse>,
    },
    /// Reading outside of the project.
    Read {
        path: PathBuf,
        request: ReadTextFileRequest,
        reply: Reply<ReadTextFileResponse>,
    },
    Write {
        path: PathBuf,
        outside: bool,
        /// The text that the shown changes start from. `None` for a new file.
        old: Option<String>,
        new: String,
        changes: Rc<[Line]>,
        reply: Reply<WriteTextFileResponse>,
    },
}

pub struct Chat {
    workspace: WeakEntity<Workspace>,
    /// The project folder, with symlinks resolved.
    root: PathBuf,
    choices: Vec<Choice>,
    /// The agent that the user chose.
    choice: Option<Choice>,
    /// What to open once the agent has started.
    opening: Opening,
    name: SharedString,
    agent: Option<Agent>,
    login_methods: Vec<AuthMethod>,
    can_load: bool,
    /// The agent can look at pictures sent with a message.
    takes_images: bool,
    /// Earlier conversations, while the user chooses one.
    earlier: Option<Vec<SessionInfo>>,
    listing: Task<()>,
    /// Lets the agent see the finished document.
    tools: Option<ToolServer>,
    state: State,
    conversation: Conversation,
    questions: Vec<Question>,
    /// Edits that were made without asking, by the note about them, so that
    /// they can be taken back.
    made: HashMap<usize, MadeEdit>,
    /// The agent works on an answer.
    working: bool,
    /// The user wants the agent to stop.
    cancelling: bool,
    problem: SharedString,
    /// Tool calls whose changes are shown.
    expanded: HashMap<ToolCallId, Rc<[Line]>>,
    scroller: Entity<MessageScrollerState>,
    input: Entity<TextareaState>,
    /// Has the focus while there is no input.
    focus: FocusHandle,
    /// Starting, logging in or waiting for the end of a turn.
    task: Task<()>,
    listening: Task<()>,
    answering: Task<()>,
    /// The open file that the user took away from the message; it comes back
    /// with another file.
    hidden_focus: Option<PathBuf>,
    /// Files dragged onto the chat, for the next message.
    attached: Vec<PathBuf>,
    /// Where pasted pictures are kept, while the chat is open: an agent may
    /// read them again later in the conversation.
    pasted: Option<tempfile::TempDir>,
    /// The files listed after an `@`.
    picking: Option<mention::Picking>,
    /// The `@` whose list the user closed.
    dismissed: Option<usize>,
    /// Read once per `@`.
    project_files: Option<Vec<PathBuf>>,
    _subscriptions: [Subscription; 3],
}

/// Longer selections are cut, so that one message cannot fill the agent.
const MAX_SELECTED: usize = 20_000;

/// Larger pictures go as a file to read; agents refuse or shrink them.
const MAX_PICTURE: u64 = 5 << 20;

/// A picture file as an image for the agent, with its address.
fn picture(path: &Path) -> Option<ContentBlock> {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    if std::fs::metadata(path).ok()?.len() > MAX_PICTURE {
        return None;
    }
    let data = BASE64_STANDARD.encode(std::fs::read(path).ok()?);
    let address = url::Url::from_file_path(path).ok()?.to_string();
    let image = ImageContent::new(data, mime).uri(address);
    Some(ContentBlock::Image(image))
}

impl Chat {
    pub fn new(
        root: PathBuf,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .submit_on_enter(true)
                .placeholder(tr!("Ask or describe a change"))
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            match event {
                // Enter takes a file from the list that `@` opened.
                InputEvent::PressEnter { shift: false, .. } => {
                    if !this.pick(None, window, cx) {
                        this.send(window, cx);
                    }
                }
                InputEvent::Change => this.look_for_mention(cx),
                _ => {}
            }
        });
        // The open file and the selection show above the input.
        let workspace_changed = match workspace.upgrade() {
            Some(it) => cx.observe(&it, |_, _, cx| cx.notify()),
            None => Subscription::new(|| {}),
        };
        let tools = Tools::shared(cx);
        let tools_changed = cx.subscribe(&tools, |this, _, _: &ToolsChanged, cx| {
            this.choices = choices(cx);
            cx.notify();
        });
        Self {
            workspace,
            root,
            choices: choices(cx),
            choice: None,
            opening: Opening::Empty,
            name: "".into(),
            agent: None,
            login_methods: Vec::new(),
            can_load: false,
            takes_images: false,
            earlier: None,
            listing: Task::ready(()),
            tools: None,
            state: State::Choosing,
            conversation: Conversation::default(),
            questions: Vec::new(),
            made: HashMap::new(),
            working: false,
            cancelling: false,
            problem: "".into(),
            expanded: HashMap::new(),
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            input,
            focus: cx.focus_handle(),
            task: Task::ready(()),
            listening: Task::ready(()),
            answering: Task::ready(()),
            hidden_focus: None,
            attached: Vec::new(),
            pasted: None,
            picking: None,
            dismissed: None,
            project_files: None,
            _subscriptions: [subscription, tools_changed, workspace_changed],
        }
    }

    pub fn choice(&self) -> Option<Choice> {
        self.choice.clone()
    }

    pub fn is_working(&self) -> bool {
        self.working
    }

    pub fn needs_answer(&self) -> bool {
        !self.questions.is_empty()
    }

    /// What the user asked first, or else who answers.
    pub fn title(&self) -> SharedString {
        let mut entries = self.conversation.entries.iter();
        let asked = entries.find_map(|it| match it {
            Entry::User(text) => text.trim().lines().next(),
            _ => None,
        });
        match asked {
            Some(asked) => asked.to_string().into(),
            None if matches!(self.state, State::Choosing) => tr!("New").into(),
            None => self.name.clone(),
        }
    }

    pub fn start(
        &mut self,
        choice: &Choice,
        opening: Opening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(cx);
        self.choice = Some(choice.clone());
        self.opening = opening;
        let command = match choice {
            Choice::Command(command) => Ok(command.clone()),
            Choice::Downloaded(agent) => Tools::shared(cx).read(cx).command_of(agent),
        };
        let started = command.and_then(|it| Ok((Agent::start(&it, &self.root)?, it)));
        match started {
            Ok(((agent, events), command)) => {
                self.offer_tools(window, cx);
                self.begin(command.name.clone().into(), agent, events, window, cx);
            }
            Err(error) => self.problem = format!("{error:#}").into(),
        }
        cx.notify();
    }

    fn offer_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok((server, mut looks)) = ToolServer::start() else {
            // The agent can still work, only with less insight.
            return;
        };
        self.tools = Some(server);
        self.answering = cx.spawn_in(window, async move |this, cx| {
            while let Some((look, reply)) = looks.next().await {
                let answer = this.update_in(cx, |this, window, cx| {
                    this.workspace
                        .update(cx, |it, cx| it.look_for_agent(look, window, cx))
                });
                let Ok(Ok(answer)) = answer else { return };
                // Another request may come in meanwhile.
                cx.background_spawn(async move { reply.send(answer.await).ok() })
                    .detach();
            }
        });
    }

    fn begin(
        &mut self,
        name: SharedString,
        agent: Agent,
        mut events: Events,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.name = name;
        self.state = State::Starting;
        let hello = agent.initialize();
        self.agent = Some(agent);
        self.listening = cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                let handled = this.update_in(cx, |this, window, cx| this.handle(event, window, cx));
                if handled.is_err() {
                    return;
                }
            }
        });
        self.task = cx.spawn_in(window, async move |this, cx| {
            let hello = hello.await;
            this.update_in(cx, |this, window, cx| match hello {
                Ok(hello) => {
                    this.login_methods = hello.auth_methods;
                    let can = hello.agent_capabilities;
                    this.can_load = can.load_session && can.session_capabilities.list.is_some();
                    this.takes_images = can.prompt_capabilities.image;
                    match std::mem::replace(&mut this.opening, Opening::Empty) {
                        Opening::Empty => this.open_session(window, cx),
                        Opening::Earlier(session) => this.load_session(session, window, cx),
                    }
                }
                Err(error) => this.fail(&error, cx),
            })
            .ok();
        });
        window.focus(&self.focus, cx);
    }

    /// Keeps the focus in this panel when the input is about to disappear.
    fn leave_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
    }

    /// Lets the user type if they are still in this panel.
    fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.contains_focused(window, cx) {
            window.focus(&self.input.focus_handle(cx), cx);
        }
    }

    fn has_input(&self) -> bool {
        matches!(self.state, State::Ready(_)) && self.agent.is_some() && self.earlier.is_none()
    }

    /// Starts an empty conversation with the running agent.
    fn open_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = &self.agent else { return };
        if let State::Ready(session) = &self.state {
            agent.cancel(session.clone());
        }
        let session = agent.new_session(&self.root, self.describe_tools());
        self.leave_input(window, cx);
        self.clear(cx);
        self.state = State::Starting;
        self.task = cx.spawn_in(window, async move |this, cx| {
            let session = session.await;
            this.update_in(cx, |this, window, cx| {
                match session {
                    Ok(session) => {
                        this.state = State::Ready(session.session_id);
                        this.focus_input(window, cx);
                    }
                    Err(error) if needs_login(&error) => {
                        this.state = State::Login(this.login_methods.clone());
                    }
                    Err(error) => this.fail(&error, cx),
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn describe_tools(&self) -> Vec<McpServer> {
        let program = std::env::current_exe().ok();
        let tools = self.tools.as_ref().zip(program);
        let tools = tools.map(|(tools, program)| tools.describe(&program));
        tools.into_iter().collect()
    }

    /// Shows or hides the list of earlier conversations.
    fn toggle_earlier(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = &self.agent else { return };
        self.problem = "".into();
        if self.earlier.take().is_none() {
            let sessions = agent.sessions(&self.root);
            self.listing = cx.spawn(async move |this, cx| {
                let sessions = sessions.await;
                this.update(cx, |this, cx| {
                    match sessions {
                        Ok(sessions) => this.earlier = Some(sessions),
                        Err(error) => {
                            this.problem = tr!(
                                "No earlier conversations: {error}",
                                error = crate::problem::explain(&error)
                            )
                            .into();
                        }
                    }
                    cx.notify();
                })
                .ok();
            });
        }
        cx.notify();
    }

    fn is_current(&self, session: &SessionId) -> bool {
        matches!(&self.state, State::Ready(current) if current == session)
    }

    fn load_session(&mut self, session: SessionId, window: &mut Window, cx: &mut Context<Self>) {
        // What is being said now goes on beside it.
        if !self.conversation.entries.is_empty() && !self.is_current(&session) {
            self.earlier = None;
            cx.emit(ChatEvent::Open(Opening::Earlier(session)));
            return cx.notify();
        }
        let Some(agent) = &self.agent else { return };
        if let State::Ready(current) = &self.state {
            if *current == session {
                self.earlier = None;
                return cx.notify();
            }
            agent.cancel(current.clone());
        }
        let loaded = agent.load_session(session.clone(), &self.root, self.describe_tools());
        self.leave_input(window, cx);
        self.clear(cx);
        self.state = State::Loading(session.clone());
        self.task = cx.spawn_in(window, async move |this, cx| {
            let loaded = loaded.await;
            this.update_in(cx, |this, window, cx| match loaded {
                Ok(_) => {
                    this.state = State::Ready(session);
                    this.conversation.finish();
                    this.entries_changed(cx);
                    this.scroller.update(cx, |it, cx| it.scroll_to_end(cx));
                    this.focus_input(window, cx);
                }
                Err(error) if needs_login(&error) => {
                    this.state = State::Login(this.login_methods.clone());
                    cx.notify();
                }
                Err(error) => {
                    this.open_session(window, cx);
                    this.problem = tr!(
                        "Could not open the conversation: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                }
            })
            .ok();
        });
        cx.notify();
    }

    fn log_in(&mut self, method: AuthMethodId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = &self.agent else { return };
        let answer = agent.authenticate(method);
        self.state = State::Starting;
        self.task = cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| match answer {
                Ok(_) => this.open_session(window, cx),
                Err(error) => {
                    this.problem = tr!(
                        "Could not log in: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                    this.state = State::Login(this.login_methods.clone());
                    cx.notify();
                }
            })
            .ok();
        });
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.conversation = Conversation::default();
        self.made.clear();
        self.earlier = None;
        self.listing = Task::ready(());
        self.questions.clear();
        self.expanded.clear();
        self.working = false;
        self.cancelling = false;
        self.problem = "".into();
        self.scroller.update(cx, |it, cx| it.reset(0, cx));
    }

    /// Stops the agent and goes back to the choice of agents.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.clear(cx);
        self.listening = Task::ready(());
        self.task = Task::ready(());
        self.answering = Task::ready(());
        self.agent = None;
        self.tools = None;
        self.state = State::Choosing;
        cx.notify();
    }

    /// The open file and its lines, unless the user took it away.
    fn focus_shown(&self, cx: &App) -> Option<ChatFocus> {
        let focus = self.workspace.upgrade()?.read(cx).chat_focus(cx)?;
        (self.hidden_focus.as_ref() != Some(&focus.path)).then_some(focus)
    }

    /// A project file by its path in the project, anything else in full.
    fn name_of(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    fn focus_label(&self, focus: &ChatFocus) -> String {
        let name = self.name_of(&focus.path);
        match focus.lines {
            (first, last) if focus.selected.is_some() && first != last => {
                tr!(
                    "{name}, lines {first}–{last}",
                    name = name,
                    first = first,
                    last = last
                )
            }
            (line, _) => tr!("{name}, line {line}", name = name, line = line),
        }
    }

    /// The message, with links to the files and the selected text.
    fn prompt(
        &self,
        text: &str,
        focus: Option<&ChatFocus>,
        attached: &[PathBuf],
    ) -> Vec<ContentBlock> {
        let mut prompt = vec![ContentBlock::from(text)];
        let link = |path: &Path| {
            let address = url::Url::from_file_path(path).ok()?;
            let link = ResourceLink::new(self.name_of(path), address);
            Some(ContentBlock::ResourceLink(link))
        };
        if let Some(focus) = focus {
            prompt.extend(link(&focus.path));
            // Agents read this; it stays English, as their instructions do.
            let name = self.name_of(&focus.path);
            let (first, last) = focus.lines;
            let about = match &focus.selected {
                Some(selected) => {
                    let mut selected = selected.clone();
                    if selected.len() > MAX_SELECTED {
                        let mut end = MAX_SELECTED;
                        while !selected.is_char_boundary(end) {
                            end -= 1;
                        }
                        selected.truncate(end);
                        selected.push_str("\n[… cut]");
                    }
                    format!(
                        "The user has {name} open in Ream and selected lines {first} to {last}:\n```\n{selected}\n```"
                    )
                }
                None => {
                    format!("The user has {name} open in Ream, with the caret on line {first}.")
                }
            };
            prompt.push(ContentBlock::from(about.as_str()));
        }
        // Pictures are shown to agents that can see them; others get the
        // file to read, as for any file.
        prompt.extend(attached.iter().filter_map(|path| {
            let picture = self.takes_images.then(|| picture(path)).flatten();
            match picture {
                Some(picture) => Some(picture),
                None => link(path),
            }
        }));
        prompt
    }

    /// Pictures and files from the clipboard go with the next message, as if
    /// dropped. Returns whether there were any; text is for the input.
    fn paste_files(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = cx.read_from_clipboard() else {
            return false;
        };
        let entries = item.into_entries().collect::<Vec<_>>();
        // File managers also give the names as text.
        let files = entries.iter().find_map(|it| match it {
            ClipboardEntry::ExternalPaths(files) => Some(files.paths().to_vec()),
            _ => None,
        });
        if let Some(files) = files.filter(|it| !it.is_empty()) {
            self.attach(&files, cx);
            return true;
        }
        let has_text = |it: &ClipboardEntry| match it {
            ClipboardEntry::String(text) => !text.text().is_empty(),
            _ => false,
        };
        if entries.iter().any(has_text) {
            return false;
        }
        let Some(image) = entries.into_iter().find_map(|it| match it {
            ClipboardEntry::Image(image) => Some(image),
            _ => None,
        }) else {
            return false;
        };
        let ending = match image.format() {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Svg => "svg",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tiff => "tiff",
            _ => "png",
        };
        let folder = match &self.pasted {
            Some(folder) => Ok(folder.path().to_path_buf()),
            None => tempfile::Builder::new()
                .prefix("ream-pasted-")
                .tempdir()
                .map(|it| self.pasted.insert(it).path().to_path_buf()),
        };
        let file = folder.and_then(|folder| {
            let count = std::fs::read_dir(&folder)?.count();
            let file = folder.join(format!("picture-{}.{ending}", count + 1));
            std::fs::write(&file, image.bytes())?;
            Ok(file)
        });
        match file {
            Ok(file) => self.attach(&[file], cx),
            Err(error) => {
                self.problem = tr!(
                    "Cannot paste the picture: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
                cx.notify();
            }
        }
        true
    }

    /// Files dropped on the chat go with the next message.
    fn attach(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for path in paths {
            let path = path.canonicalize().unwrap_or_else(|_| path.clone());
            if path.is_file() && !self.attached.contains(&path) {
                self.attached.push(path);
            }
        }
        cx.notify();
    }

    fn render_context(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let focus = self.focus_shown(cx);
        if focus.is_none() && self.attached.is_empty() {
            return None;
        }
        let chip = |id: (&'static str, usize), label: String, tooltip: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .rounded(cx.theme().radius)
                .bg(cx.theme().muted)
                .text_xs()
                .child(Icon::new(IconName::File).xsmall())
                .child(label)
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
        };
        let mut row = div().flex().flex_wrap().gap_1();
        if let Some(focus) = focus {
            let path = focus.path.clone();
            row = row.child(
                chip(
                    ("focus", 0),
                    self.focus_label(&focus),
                    tr!("The open file goes with the message, and what is selected in it"),
                )
                .child(
                    Button::new("hide-focus")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip(tr!("Not with this message"))
                        .accessibility_label(tr!("Not with this message"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.hidden_focus = Some(path.clone());
                            cx.notify();
                        })),
                ),
            );
        }
        for (index, path) in self.attached.iter().enumerate() {
            row = row.child(
                chip(
                    ("attached", index),
                    self.name_of(path),
                    tr!("Goes with the next message"),
                )
                .child(
                    Button::new(("unattach", index))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip(tr!("Remove"))
                        .accessibility_label(tr!("Remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.attached.remove(index);
                            cx.notify();
                        })),
                ),
            );
        }
        Some(row)
    }

    fn fail(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        // What the agent printed says more than that it stopped.
        if !matches!(self.state, State::Choosing) {
            self.leave(cx);
            self.problem = format!("{} does not work: {error:#}", self.name).into();
        }
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(agent), State::Ready(session)) = (&self.agent, &self.state) else {
            return;
        };
        let text = self.input.read(cx).value().trim().to_string();
        if text.is_empty() || self.working {
            return;
        }
        let focus = self.focus_shown(cx);
        let attached = std::mem::take(&mut self.attached);
        let prompt = self.prompt(&text, focus.as_ref(), &attached);
        let turn = agent.prompt(session.clone(), prompt);
        let mut names: Vec<String> = focus.iter().map(|it| self.focus_label(it)).collect();
        names.extend(attached.iter().map(|it| self.name_of(it)));
        let shown = if names.is_empty() {
            text
        } else {
            format!(
                "{text}\n\n{}",
                tr!("With {files}", files = names.join(", "))
            )
        };
        self.conversation.entries.push(Entry::User(shown));
        self.working = true;
        self.problem = "".into();
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.task = cx.spawn_in(window, async move |this, cx| {
            let result = turn.await;
            this.update_in(cx, |this, window, cx| {
                this.end_turn(result.map(|it| it.stop_reason), window, cx);
            })
            .ok();
        });
        self.entries_changed(cx);
        self.scroller.update(cx, |it, cx| it.scroll_to_end(cx));
    }

    fn end_turn(
        &mut self,
        result: Result<StopReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.working = false;
        self.cancelling = false;
        self.questions.clear();
        self.conversation.finish();
        let note = match result {
            Ok(StopReason::EndTurn) => None,
            Ok(StopReason::Cancelled) => Some("Stopped.".to_string()),
            Ok(StopReason::Refusal) => Some(tr!("The agent declined to continue.").to_string()),
            Ok(_) => Some(tr!("The agent reached a limit and stopped early.").to_string()),
            Err(error) if needs_login(&error) => {
                self.state = State::Login(self.login_methods.clone());
                None
            }
            Err(error) => Some(tr!(
                "Something went wrong: {error}",
                error = crate::problem::explain(&error)
            )),
        };
        self.conversation.entries.extend(note.map(Entry::Note));
        self.entries_changed(cx);
        self.files_may_have_changed(window, cx);
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let (Some(agent), State::Ready(session)) = (&self.agent, &self.state) {
            agent.cancel(session.clone());
        }
        self.cancelling = true;
        for question in self.questions.drain(..) {
            // Dropping the others refuses them.
            if let Question::Permission { reply, .. } = question {
                reply.send(&cancelled());
            }
        }
        cx.notify();
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        let (current, event) = match (&self.state, event) {
            (State::Ready(current), event) => (current, event),
            (State::Loading(current), Event::Update(update)) => {
                if &update.session_id == current {
                    self.conversation.apply(update.update);
                    self.entries_changed(cx);
                }
                return;
            }
            (_, Event::Stopped(reason)) => return self.stopped(&reason, cx),
            _ => return,
        };
        match event {
            Event::Update(update) if &update.session_id == current => {
                // We have put what the user just wrote in the list already.
                let is_echo = matches!(&update.update, SessionUpdate::UserMessageChunk(_));
                if is_echo && self.working {
                    return;
                }
                let is_done = matches!(
                    &update.update,
                    SessionUpdate::ToolCallUpdate(it)
                        if it.fields.status == Some(ToolCallStatus::Completed)
                );
                self.conversation.apply(update.update);
                self.entries_changed(cx);
                if is_done {
                    // Agents also change files without telling us.
                    self.files_may_have_changed(window, cx);
                }
            }
            Event::Permission(request, reply) if &request.session_id == current => {
                if self.cancelling {
                    return reply.send(&cancelled());
                }
                self.conversation.update_tool(request.tool_call.clone());
                self.entries_changed(cx);
                let content = request.tool_call.fields.content.iter().flatten();
                let changes = content.filter_map(changes_in).collect();
                self.ask(
                    Question::Permission {
                        request,
                        changes,
                        reply,
                    },
                    window,
                    cx,
                );
            }
            Event::Read(request, reply) if &request.session_id == current => {
                match access(&self.root, &request.path) {
                    Some(Access::Project(path)) => self.read(&path, &request, reply, cx),
                    Some(Access::Outside(_)) if self.cancelling => {}
                    Some(Access::Outside(path)) => {
                        let question = Question::Read {
                            path,
                            request,
                            reply,
                        };
                        self.ask(question, window, cx);
                    }
                    None => reply.refuse("this path cannot be resolved"),
                }
            }
            Event::Write(request, reply) if &request.session_id == current => {
                if !self.cancelling {
                    self.offer_write(request, reply, window, cx);
                }
            }
            Event::Stopped(reason) => self.stopped(&reason, cx),
            // From an earlier conversation. Dropping a question refuses it.
            _ => {}
        }
    }

    fn stopped(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.agent = None;
        self.questions.clear();
        self.working = false;
        let problem = if reason.is_empty() {
            format!("{} stopped.", self.name)
        } else {
            format!("{} stopped: {reason}", self.name)
        };
        if self.conversation.entries.is_empty() {
            self.leave(cx);
        } else {
            // Keep what was said readable.
            self.task = Task::ready(());
            self.conversation.finish();
            self.entries_changed(cx);
        }
        self.problem = problem.into();
        cx.notify();
    }

    fn accepts_edits(&self, cx: &App) -> bool {
        cx.global::<Settings>().accept_edits.contains(&self.root)
    }

    fn accept_edits(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root.clone();
        Settings::update(cx, |settings| {
            if accept {
                settings.accept_edits.insert(root);
            } else {
                settings.accept_edits.remove(&root);
            }
        });
        if accept {
            for question in std::mem::take(&mut self.questions) {
                self.ask(question, window, cx);
            }
        }
        cx.notify();
    }

    /// Whether a question is only about editing ordinary project files.
    fn is_project_edit(&self, question: &Question) -> bool {
        let is_ordinary = |path: &Path| {
            matches!(access(&self.root, path), Some(Access::Project(path))
                if !is_hidden(&self.root, &path))
        };
        match question {
            Question::Read { .. } => false,
            Question::Write { path, .. } => is_ordinary(path),
            Question::Permission {
                request, changes, ..
            } => {
                let id = &request.tool_call.tool_call_id;
                let Some(call) = self.conversation.tool(id) else {
                    return false;
                };
                let locations = call.locations.iter().map(|it| &it.path);
                let paths: Vec<_> = locations
                    .chain(changes.iter().map(|(path, _)| path))
                    .collect();
                call.kind == ToolKind::Edit
                    && !paths.is_empty()
                    && paths.iter().all(|path| is_ordinary(path))
            }
        }
    }

    /// Agrees without asking. Gives the question back if that is not possible.
    fn accept_silently(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Question> {
        if !self.accepts_edits(cx) || !self.is_project_edit(&question) {
            return Some(question);
        }
        let index = self.questions.len();
        match &question {
            Question::Permission { request, .. } => {
                let once = request
                    .options
                    .iter()
                    .position(|it| it.kind == PermissionOptionKind::AllowOnce);
                let Some(once) = once else {
                    return Some(question);
                };
                self.questions.push(question);
                self.answer(index, once, cx);
            }
            Question::Write { path, old, new, .. } => {
                let name = path.strip_prefix(&self.root).unwrap_or(path);
                let note = tr!("Edited {name}", name = name.display());
                let made = MadeEdit {
                    path: path.clone(),
                    before: old.clone(),
                    made: new.clone(),
                    is_undone: false,
                };
                self.questions.push(question);
                if self.decide(index, true, window, cx) {
                    self.made.insert(self.conversation.entries.len(), made);
                    self.conversation.entries.push(Entry::Note(note));
                    self.entries_changed(cx);
                }
            }
            Question::Read { .. } => return Some(question),
        }
        None
    }

    /// Takes back the edit that the note at `index` is about.
    fn undo_edit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(made) = self.made.get(&index).filter(|it| !it.is_undone).cloned() else {
            return;
        };
        let result = self.workspace.update(cx, |workspace, cx| {
            workspace.undo_agent_edit(&made.path, made.before.as_deref(), &made.made, window, cx)
        });
        match result {
            Ok(Ok(())) => {
                if let Some(it) = self.made.get_mut(&index) {
                    it.is_undone = true;
                }
                self.problem = SharedString::default();
            }
            Ok(Err(error)) => {
                self.problem = tr!(
                    "Not undone: {error}",
                    error = crate::problem::explain(&error)
                )
                .into();
            }
            Err(_) => {}
        }
        cx.notify();
    }

    fn ask(&mut self, question: Question, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.accept_silently(question, window, cx) else {
            return;
        };
        self.questions.push(question);
        // The agent waits, so the question must not stay hidden.
        let this = cx.entity();
        self.workspace
            .update(cx, |workspace, cx| workspace.show_chat(&this, cx))
            .ok();
        cx.notify();
    }

    fn read(
        &self,
        path: &Path,
        request: &ReadTextFileRequest,
        reply: Reply<ReadTextFileResponse>,
        cx: &App,
    ) {
        let text = self
            .workspace
            .read_with(cx, |workspace, cx| workspace.text_for_agent(path, cx));
        match text {
            Ok(Ok(text)) => {
                let text = lines_of(&text, request.line, request.limit);
                reply.send(&ReadTextFileResponse::new(text));
            }
            Ok(Err(error)) => reply.refuse(&error.to_string()),
            Err(_) => {}
        }
    }

    fn offer_write(
        &mut self,
        request: WriteTextFileRequest,
        reply: Reply<WriteTextFileResponse>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, outside) = match access(&self.root, &request.path) {
            Some(Access::Project(path)) => (path, false),
            Some(Access::Outside(path)) => (path, true),
            None => return reply.refuse("this path cannot be resolved"),
        };
        let old = if path.exists() {
            let text = self
                .workspace
                .read_with(cx, |workspace, cx| workspace.text_for_agent(&path, cx));
            match text {
                Ok(Ok(text)) => Some(text),
                // Never replace something that cannot be shown.
                Ok(Err(error)) => return reply.refuse(&error.to_string()),
                Err(_) => return,
            }
        } else {
            None
        };
        let new = request.content.replace("\r\n", "\n");
        if old.as_ref() == Some(&new) {
            return reply.send(&WriteTextFileResponse::new());
        }
        let changes = compare(old.as_deref().unwrap_or_default(), &new);
        let question = Question::Write {
            path,
            outside,
            old,
            new,
            changes,
            reply,
        };
        self.ask(question, window, cx);
    }

    /// Carries out what the user decided about a question that is not a
    /// permission request. Returns whether a file was written.
    fn decide(
        &mut self,
        index: usize,
        agreed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if index >= self.questions.len() {
            return false;
        }
        cx.notify();
        match self.questions.remove(index) {
            Question::Read {
                path,
                request,
                reply,
            } => {
                if agreed {
                    self.read(&path, &request, reply, cx);
                } else {
                    reply.refuse("the user does not allow this");
                }
                false
            }
            Question::Write {
                path,
                old,
                new,
                reply,
                ..
            } => {
                if !agreed {
                    reply.refuse("the user rejected this change");
                    return false;
                }
                // A link may have been put there since.
                let result = if matches!(access(&self.root, &path),
                    Some(Access::Project(now) | Access::Outside(now)) if now == path)
                {
                    self.workspace.update(cx, |workspace, cx| {
                        workspace.write_for_agent(&path, old.as_deref(), &new, window, cx)
                    })
                } else {
                    Ok(Err(std::io::Error::other("the path leads elsewhere now")))
                };
                match result {
                    Ok(Ok(())) => {
                        reply.send(&WriteTextFileResponse::new());
                        true
                    }
                    Ok(Err(error)) => {
                        self.problem = tr!(
                            "Not changed: {error}",
                            error = crate::problem::explain(&error)
                        )
                        .into();
                        reply.refuse(&error.to_string());
                        false
                    }
                    Err(_) => false,
                }
            }
            question @ Question::Permission { .. } => {
                self.questions.insert(index, question);
                false
            }
        }
    }

    fn answer(&mut self, index: usize, option: usize, cx: &mut Context<Self>) {
        if !matches!(
            self.questions.get(index),
            Some(Question::Permission { request, .. }) if option < request.options.len()
        ) {
            return;
        }
        if let Question::Permission { request, reply, .. } = self.questions.remove(index) {
            let choice = request.options[option].option_id.clone();
            reply.send(&RequestPermissionResponse::new(
                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(choice)),
            ));
        }
        cx.notify();
    }

    fn files_may_have_changed(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |it, cx| it.agent_changed_files(window, cx))
            .ok();
    }

    fn entries_changed(&self, cx: &mut Context<Self>) {
        let count = self.conversation.entries.len();
        self.scroller.update(cx, |scroller, cx| {
            let known = scroller.item_count();
            scroller.append(count.saturating_sub(known), cx);
            // An update may belong to any earlier entry.
            scroller.remeasure(cx);
        });
        cx.notify();
    }

    fn toggle_changes(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(Entry::Tool(call)) = self.conversation.entries.get(index) else {
            return;
        };
        if self.expanded.remove(&call.tool_call_id).is_none() {
            let changes: Vec<_> = call
                .content
                .iter()
                .filter_map(changes_in)
                .flat_map(|(_, changes)| changes.to_vec())
                .collect();
            self.expanded
                .insert(call.tool_call_id.clone(), changes.into());
        }
        self.entries_changed(cx);
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_agent = !matches!(self.state, State::Choosing);
        let title = if has_agent {
            self.name.clone()
        } else {
            tr!("AI chat").into()
        };
        let button = |id, icon, label: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::new(icon))
                .tooltip(label)
                .accessibility_label(label)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().flex_1().min_w_0().truncate().child(title))
            .when(
                self.can_load && matches!(self.state, State::Ready(_)) && self.agent.is_some(),
                |row| {
                    row.child(
                        button(
                            "earlier",
                            IconName::ClockArrowLeft,
                            tr!("Earlier conversations"),
                        )
                        .selected(self.earlier.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_earlier(cx))),
                    )
                },
            )
            .when(has_agent, |row| {
                row.child(
                    button("new-chat", IconName::Plus, tr!("New conversation")).on_click(
                        cx.listener(|_, _, _, cx| {
                            cx.emit(ChatEvent::Open(Opening::Empty));
                        }),
                    ),
                )
            })
            .when(has_agent, |row| {
                row.child(
                    button("other-agent", IconName::Bot, tr!("Ask another agent"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Choose))),
                )
            })
            .child(
                button("close-chat", IconName::X, tr!("Close this conversation"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Close))),
            )
    }

    fn render_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let hint = if self.choices.is_empty() {
            tr!(
                "Get an agent to start, such as Claude or Devin. Most need an account with their maker."
            )
        } else {
            tr!(
                "Choose an agent. It can read this project, and asks before it changes files \
             through Ream. It runs with your own rights and login."
            )
        };
        let buttons = self.choices.iter().enumerate().map(|(index, choice)| {
            Button::new(("agent", index))
                .label(choice.name().to_string())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(choice) = this.choices.get(index).cloned() {
                        this.start(&choice, Opening::Empty, window, cx);
                    }
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .text_sm()
            .child(div().text_color(cx.theme().muted_foreground).child(hint))
            .children(buttons)
            .child(
                Button::new("get-agents")
                    .when(self.choices.is_empty(), Button::primary)
                    .when(!self.choices.is_empty(), Button::ghost)
                    .label(tr!("Get agents…"))
                    .on_click(|_, window, cx| open_agents(window, cx)),
            )
            .into_any_element()
    }

    fn render_earlier(&self, sessions: &[SessionInfo], cx: &mut Context<Self>) -> AnyElement {
        let hint = if sessions.is_empty() {
            tr!("There are no earlier conversations about this project.")
        } else {
            tr!("Choose a conversation to continue.")
        };
        let theme = cx.theme();
        let (muted, hover, radius) = (theme.muted_foreground, theme.accent, theme.radius);
        let rows = sessions.iter().enumerate().map(|(index, session)| {
            let title = session.title.as_deref().unwrap_or_default().trim();
            let title = title.lines().next().unwrap_or(tr!("Untitled")).to_string();
            // Such as 2026-12-19T10:00:00Z.
            let day = session.updated_at.as_deref().and_then(|it| it.get(..10));
            let id = session.session_id.clone();
            div()
                .id(("earlier", index))
                .flex()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(radius)
                .cursor_pointer()
                .reachable(Role::Button, title.clone(), cx)
                .hover(|row| row.bg(hover))
                .child(div().flex_1().min_w_0().truncate().child(title))
                .children(day.map(|day| div().text_color(muted).child(day.to_string())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.load_session(id.clone(), window, cx);
                }))
        });
        div()
            .id("earlier-list")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p_2()
            .text_sm()
            .child(div().px_2().pb_2().text_color(muted).child(hint))
            .children(rows)
            .into_any_element()
    }

    fn render_login(&self, methods: &[AuthMethod], cx: &mut Context<Self>) -> AnyElement {
        let buttons = methods.iter().enumerate().filter_map(|(index, method)| {
            // Others need a terminal, which we do not offer to agents.
            let AuthMethod::Agent(method) = method else {
                return None;
            };
            let id = method.id.clone();
            Some(
                Button::new(("login", index))
                    .label(method.name.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.log_in(id.clone(), window, cx);
                    })),
            )
        });
        let hint = format!(
            "{} needs you to log in. If no button here works, log in with its own \
             program in a terminal, then try again.",
            self.name
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .text_sm()
            .child(hint)
            .children(buttons)
            .child(
                Button::new("try-again")
                    .label(tr!("Try again"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_session(window, cx))),
            )
            .into_any_element()
    }

    fn render_entry(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match self.conversation.entries.get(index) {
            Some(Entry::User(text)) => div()
                .rounded(theme.radius)
                .bg(theme.muted)
                .px_3()
                .py_2()
                .child(text.clone())
                .into_any_element(),
            Some(Entry::Agent(text)) => markdown(("message", index), text).into_any_element(),
            Some(Entry::Thought(text)) => div()
                .text_color(theme.muted_foreground)
                .child(markdown(("thought", index), text))
                .into_any_element(),
            Some(Entry::Note(text)) => {
                let note = div().text_color(theme.muted_foreground).child(text.clone());
                match self.made.get(&index) {
                    Some(made) => div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(note)
                        .child(if made.is_undone {
                            Button::new(("undone", index))
                                .xsmall()
                                .ghost()
                                .label(tr!("Undone"))
                                .disabled(true)
                        } else {
                            Button::new(("undo", index))
                                .xsmall()
                                .ghost()
                                .label(tr!("Undo"))
                                .tooltip(tr!("Take this change back, also if the file is not open"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.undo_edit(index, window, cx);
                                }))
                        })
                        .into_any_element(),
                    None => note.into_any_element(),
                }
            }
            Some(Entry::Tool(call)) => self.render_tool(index, call, cx),
            None => div().into_any_element(),
        }
    }

    fn render_tool(&self, index: usize, call: &ToolCall, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (icon, color) = match call.status {
            ToolCallStatus::Completed => (IconName::Check, theme.success),
            ToolCallStatus::Failed => (IconName::CircleX, theme.danger),
            _ => (IconName::Ellipsis, theme.muted_foreground),
        };
        let has_changes = call
            .content
            .iter()
            .any(|it| matches!(it, ToolCallContent::Diff(_)));
        let changes = self.expanded.get(&call.tool_call_id).cloned();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .id(("tool", index))
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(icon).small().text_color(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(call.title.clone()),
                    )
                    .when(has_changes, |row| {
                        let label = tr!("Changes: {title}", title = call.title);
                        row.cursor_pointer()
                            .reachable(Role::Button, label, cx)
                            .aria_expanded(changes.is_some())
                            .child(if changes.is_some() {
                                tr!("Hide")
                            } else {
                                tr!("Changes")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_changes(index, cx);
                            }))
                    }),
            )
            .children(
                changes.map(|changes| render_changes(("changes", index), &changes, px(260.), cx)),
            )
            .into_any_element()
    }

    fn render_plan(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let plan = &self.conversation.plan;
        if plan.is_empty() || !self.working {
            return None;
        }
        let rows = plan.iter().map(|step| {
            let (icon, color) = match step.status {
                PlanEntryStatus::Completed => (IconName::Check, cx.theme().success),
                PlanEntryStatus::InProgress => (IconName::ArrowRight, cx.theme().foreground),
                _ => (IconName::Ellipsis, cx.theme().muted_foreground),
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Icon::new(icon).xsmall().text_color(color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(step.content.clone()),
                )
        });
        Some(
            div()
                .id("plan")
                .flex_none()
                .max_h(px(140.))
                .overflow_y_scroll()
                .border_t_1()
                .border_color(cx.theme().border)
                .px_3()
                .py_2()
                .text_sm()
                .children(rows.collect::<Vec<_>>()),
        )
    }

    fn render_question(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let shown = |path: &Path| {
            let path = path.strip_prefix(&self.root).unwrap_or(path);
            path.display().to_string()
        };
        let mut details: Vec<AnyElement> = Vec::new();
        let mut buttons = Vec::new();
        let title = match &self.questions[index] {
            Question::Permission {
                request, changes, ..
            } => {
                let fields = &request.tool_call.fields;
                let known = self
                    .conversation
                    .entries
                    .iter()
                    .rev()
                    .find_map(|it| match it {
                        Entry::Tool(call)
                            if call.tool_call_id == request.tool_call.tool_call_id =>
                        {
                            Some(&**call)
                        }
                        _ => None,
                    });
                let input = fields
                    .raw_input
                    .as_ref()
                    .or_else(|| known?.raw_input.as_ref());
                // The title is the agent's own summary. Show the command too.
                if let Some(command) = input.and_then(|it| it["command"].as_str()) {
                    details.push(code(command, cx));
                }
                for (number, (path, changes)) in changes.iter().enumerate() {
                    details.push(shown(path).into_any_element());
                    details.push(
                        render_changes(("asked", index * 100 + number), changes, px(260.), cx)
                            .into_any_element(),
                    );
                }
                for (number, option) in request.options.iter().enumerate() {
                    // Lasting permission should be a deliberate choice.
                    let allows = option.kind == PermissionOptionKind::AllowOnce;
                    buttons.push(
                        Button::new(("option", index * 100 + number))
                            .small()
                            .when(allows, Button::primary)
                            .label(option.name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.answer(index, number, cx);
                            })),
                    );
                }
                fields
                    .title
                    .clone()
                    .or_else(|| Some(known?.title.clone()))
                    .unwrap_or_else(|| tr!("The agent asks for permission").into())
            }
            Question::Read { path, .. } => {
                tr!(
                    "Read {path}, outside of this project?",
                    path = path.display()
                )
            }
            Question::Write {
                path,
                outside,
                old,
                changes,
                ..
            } => {
                details.push(
                    render_changes(("write", index), changes, px(260.), cx).into_any_element(),
                );
                let action = if old.is_some() {
                    tr!("Change")
                } else {
                    tr!("Create")
                };
                let place = if *outside {
                    tr!(", outside of this project")
                } else {
                    ""
                };
                format!("{action} {}{place}?", shown(path))
            }
        };
        if buttons.is_empty() {
            for (id, label, agreed) in [
                ("accept", tr!("Accept"), true),
                ("reject", tr!("Reject"), false),
            ] {
                buttons.push(
                    Button::new((id, index))
                        .small()
                        .when(agreed, Button::primary)
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.decide(index, agreed, window, cx);
                        })),
                );
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_2()
            .text_sm()
            .child(title)
            .children(details)
            .child(div().flex().flex_wrap().gap_2().children(buttons))
            .into_any_element()
    }

    fn render_input(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = if self.working {
            Button::new("stop")
                .label(if self.cancelling {
                    tr!("Stopping…")
                } else {
                    tr!("Stop")
                })
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
        } else {
            Button::new("send")
                .primary()
                .label(tr!("Send"))
                .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)))
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .p_3()
            .child(
                LiveRegion::new(
                    "state",
                    match (self.working, self.conversation.entries.is_empty()) {
                        (true, _) => tr!("The agent is working"),
                        (false, true) => "",
                        (false, false) => tr!("The agent has finished"),
                    },
                )
                .absolute()
                .size_0()
                .overflow_hidden(),
            )
            .children(self.render_context(cx))
            .children(self.render_picker(cx))
            .child(
                div()
                    // Pictures and files from the clipboard are attached.
                    .capture_action(cx.listener(|this, _: &Paste, _, cx| {
                        if this.paste_files(cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .child(Textarea::new(&self.input)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        div().flex_1().child(
                            Checkbox::new("accept-edits")
                                .label(tr!("Accept edits"))
                                .tooltip(tr!(
                                    "Project files change without asking. Commands, hidden \
                                     files and files elsewhere still ask."
                                ))
                                .checked(self.accepts_edits(cx))
                                .on_change(cx.listener(|this, accept: &bool, window, cx| {
                                    this.accept_edits(*accept, window, cx);
                                })),
                        ),
                    )
                    .when(self.working, |row| row.child(tr!("Working…")))
                    .child(button.small()),
            )
    }
}

impl Focusable for Chat {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.has_input() {
            self.input.focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.state {
            State::Choosing => self.render_choice(cx),
            State::Login(methods) => self.render_login(methods, cx),
            State::Ready(_) if let Some(sessions) = &self.earlier => {
                self.render_earlier(sessions, cx)
            }
            State::Starting | State::Loading(_) => div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr!("Starting…"))
                .into_any_element(),
            State::Ready(_) => {
                let this = cx.entity();
                MessageScroller::new("messages", self.scroller.clone(), move |index, _, cx| {
                    this.update(cx, |this, cx| {
                        div().text_sm().child(this.render_entry(index, cx))
                    })
                })
                // Between messages; the toolkit leaves more space.
                .with_row_style(StyleRefinement::default().pb_3())
                .size_full()
                .into_any_element()
            }
        };
        let questions: Vec<_> = (0..self.questions.len())
            .map(|index| self.render_question(index, cx))
            .collect();
        let can_write = self.has_input();
        div()
            .id("chat")
            .track_focus(&self.focus)
            // While `@` lists files, these keys choose among them.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if !this.move_pick(-1, cx) {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if !this.move_pick(1, cx) {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if !this.pick(None, window, cx) {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if !this.dismiss_pick(cx) {
                    cx.propagate();
                }
            }))
            .size_full()
            .when(can_write, |panel| {
                panel
                    .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().muted))
                    .drag_over::<DraggedFile>(|style, _, _, cx| style.bg(cx.theme().muted))
                    .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| {
                        this.attach(files.paths(), cx);
                    }))
                    .on_drop(cx.listener(|this, file: &DraggedFile, _, cx| {
                        this.attach(std::slice::from_ref(&file.0), cx);
                    }))
            })
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(div().flex_1().min_h_0().child(body))
            .children(self.render_plan(cx))
            .when(!questions.is_empty(), |panel| {
                panel.child(
                    div()
                        .id("questions")
                        .flex_none()
                        .max_h(px(420.))
                        .overflow_y_scroll()
                        .children(questions),
                )
            })
            .when(!self.problem.is_empty(), |panel| {
                panel.child(
                    div()
                        .flex_none()
                        .px_3()
                        .py_2()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(self.problem.clone()),
                )
            })
            .when(can_write, |panel| panel.child(self.render_input(cx)))
    }
}

/// Shows an agent's text. A file the agent has read can make it write
/// anything, so nothing is fetched and only web pages can be opened.
fn markdown(id: (&'static str, usize), text: &str) -> TextView {
    TextView::markdown(id, text.to_string())
        .image_source(|_| ImageSource::Image(Arc::new(Image::empty())))
        .on_link_click(|address, _, _, cx| {
            if address.starts_with("https://") || address.starts_with("http://") {
                cx.open_url(address);
            }
        })
}

fn code(text: &str, cx: &App) -> AnyElement {
    div()
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted)
        .px_2()
        .py_1()
        .font_family(cx.theme().mono_font_family.clone())
        .child(text.to_string())
        .into_any_element()
}

fn changes_in(content: &ToolCallContent) -> Option<(PathBuf, Rc<[Line]>)> {
    let ToolCallContent::Diff(diff) = content else {
        return None;
    };
    let old = diff.old_text.as_deref().unwrap_or_default();
    Some((diff.path.clone(), compare(old, &diff.new_text)))
}

fn cancelled() -> RequestPermissionResponse {
    RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled)
}

fn needs_login(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<Refusal>()
        .is_some_and(Refusal::needs_login)
}

/// The part of a text that an agent asked for. Lines count from 1.
fn lines_of(text: &str, first: Option<u32>, count: Option<u32>) -> String {
    let skip = first.unwrap_or(1).saturating_sub(1) as usize;
    let count = count.map_or(usize::MAX, |count| count as usize);
    text.split_inclusive('\n').skip(skip).take(count).collect()
}

#[cfg(test)]
mod tests;
