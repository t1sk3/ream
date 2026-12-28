//! Projects on a server, which are there when nobody else is.

use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Task, Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
    },
    div,
};
use ream_collab::{
    REFUSED, Reach,
    node::{Kept, Reply, Request, ask, is_code},
    relay_address,
};

use super::{
    Workspace,
    sharing::{SharingPanel, Start},
};
use crate::{
    session::{Door, Session},
    settings::{ServerProject, Settings},
};

/// How long to wait before looking for a lost server again.
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(300);

/// The open folder belongs to a server, and goes back to it by itself.
pub(super) struct Return {
    /// Before the next attempt, if this one fails too.
    pause: Duration,
    waiting: Option<Task<()>>,
}

impl Return {
    pub fn stop_waiting(&mut self) {
        self.waiting = None;
    }
}

fn reach(cx: &gpui_kit::App) -> Result<Reach> {
    if cfg!(test) {
        return Ok(Reach::LocalNetwork);
    }
    let relay = &cx.global::<Settings>().relay;
    Ok(if relay.is_empty() {
        Reach::Internet
    } else {
        Reach::Relay(relay_address(relay)?)
    })
}

impl Workspace {
    /// Copies the open folder to the user's server.
    pub(super) fn keep_folder(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = cx.global::<Settings>().server.clone();
        let reach = reach(cx)?;
        self.share_folder(name, window, cx)?;
        let open = self
            .sharing
            .session
            .as_ref()
            .context("there is no session")?;
        open.session.update(cx, |it, _| it.hand_over(code, reach));
        Ok(())
    }

    /// The server is the host from now on, and we are its first guest.
    pub(super) fn go_to_server(
        &mut self,
        kept: &Kept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_session(cx);
        let Some(folder) = self.folder.clone() else {
            return;
        };
        remember(kept.invite.clone(), folder, cx);
        self.return_to_server(window, cx);
    }

    /// Joins again if the open folder is a copy of a project on a server.
    pub(super) fn return_to_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Settings {
            server_projects,
            name,
            ..
        } = cx.global::<Settings>();
        let project = server_projects
            .iter()
            .find(|it| Some(&it.folder) == self.folder.as_ref());
        let Some(door) = project.map(|it| Door::Invite(it.invite.clone())) else {
            self.sharing.returning = None;
            return;
        };
        let name = name.clone();
        self.sharing.returning.get_or_insert(Return {
            pause: FIRST_PAUSE,
            waiting: None,
        });
        if let Err(error) = self.join_project(&door, &name, window, cx) {
            self.sharing.returning = None;
            self.status = tr!(
                "Cannot go to the server: {error}",
                error = crate::problem::explain(&error)
            )
            .into();
            cx.notify();
        }
    }

    /// After the connection to a server was lost, or if there was none.
    pub(super) fn come_back_later(
        &mut self,
        reason: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(returning) = &mut self.sharing.returning else {
            return;
        };
        if reason == ream_i18n::text(REFUSED) {
            self.sharing.returning = None;
            return;
        }
        let pause = returning.pause;
        returning.pause = (pause * 2).min(LONGEST_PAUSE);
        returning.waiting = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(pause).await;
            this.update_in(cx, |this, window, cx| {
                if this.sharing.session.is_none() {
                    this.return_to_server(window, cx);
                }
            })
            .ok();
        }));
        self.status = tr!(
            "The server cannot be reached. You can go on, and what you change is \
                       merged later."
        )
        .into();
    }

    /// So that opening the folder is enough next time.
    pub(super) fn remember_server(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.sharing.session else {
            return;
        };
        let session = open.session.read(cx);
        let (Some(invite), Some(root)) = (session.server_invite(), session.root()) else {
            return;
        };
        let (invite, root) = (invite.to_string(), root.to_path_buf());
        remember(invite, root, cx);
        self.sharing.returning = Some(Return {
            pause: FIRST_PAUSE,
            waiting: None,
        });
    }

    /// Instead of the people, while there is no connection.
    pub(super) fn render_returning(&self, cx: &mut Context<Self>) -> Option<Button> {
        self.sharing.returning.as_ref()?.waiting.as_ref()?;
        Some(
            Button::new("people")
                .xsmall()
                .ghost()
                .label(tr!("Server not reached"))
                .tooltip(tr!("Ream keeps trying. Click to try now."))
                .on_click(cx.listener(|this, _, window, cx| this.return_to_server(window, cx))),
        )
    }
}

fn remember(invite: String, folder: std::path::PathBuf, cx: &mut gpui_kit::App) {
    let new = ServerProject { invite, folder };
    if cx.global::<Settings>().server_projects.contains(&new) {
        return;
    }
    Settings::update(cx, |settings| {
        let projects = &mut settings.server_projects;
        projects.retain(|it| it.folder != new.folder);
        projects.push(new);
    });
}

pub(super) fn describe(session: &Session) -> &'static str {
    if session.is_in_charge() {
        tr!(
            "A server keeps this project available. Whoever has an invite can come in at any time, \
         without you, so send invites only to people you trust. Removing someone makes old invites useless. The others who were here can \
         still come back."
        )
    } else if session.is_viewer() {
        tr!(
            "A server keeps this project available. You can look at everything, but change nothing."
        )
    } else {
        tr!("A server keeps this project available, also when nobody else is here.")
    }
}

/// For the owner of a project on a server.
pub(super) fn render_invites(session: &Session) -> Option<impl IntoElement + use<>> {
    let invites = session.invites()?.clone();
    let copy = |id: &'static str, label: &'static str, invite: String| {
        Button::new(id)
            .small()
            .label(label)
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(invite.clone()));
            })
    };
    Some(
        div()
            .flex()
            .gap_2()
            .child(copy("copy-edit", tr!("Copy invite to edit"), invites.to_edit).primary())
            .child(copy(
                "copy-view",
                tr!("Copy invite to view"),
                invites.to_view,
            )),
    )
}

/// The part of the dialog about the user's own server.
pub(super) struct ServerPart {
    code: Entity<InputState>,
    is_shown: bool,
    /// The first click only asks.
    is_removal_sure: bool,
    work: Option<Task<()>>,
}

impl ServerPart {
    pub fn new(window: &mut Window, cx: &mut Context<SharingPanel>) -> Self {
        Self {
            code: cx.new(|cx| InputState::new(window, cx).placeholder("ream-server-…")),
            is_shown: false,
            is_removal_sure: false,
            work: None,
        }
    }
}

impl SharingPanel {
    fn use_server(&mut self, cx: &mut Context<Self>) {
        let code = self.server.code.read(cx).value().trim().to_string();
        if is_code(&code) {
            self.problem = SharedString::default();
            Settings::update(cx, |settings| settings.server = code);
        } else {
            self.problem =
                tr!("This is not the code of a server. It starts with ream-server-").into();
        }
        cx.notify();
    }

    pub(super) fn render_server(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_sm().text_color(muted).child(text);
        let part = div().flex().flex_col().gap_2();
        let workspace = self.workspace.read(cx);
        let folder = workspace.folder.as_ref();
        if !cx.global::<Settings>().server.is_empty() {
            let name = folder.and_then(|it| it.file_name());
            let keep = name.map(|name| {
                let label = tr!(
                    "Keep “{name}” on your server",
                    name = name.to_string_lossy()
                );
                Button::new("keep").label(label).on_click(
                    cx.listener(|this, _, window, cx| this.start(Start::Keep, window, cx)),
                )
            });
            let seal = folder.is_some().then(|| {
                Button::new("seal")
                    .label(tr!("Keep it sealed"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let result = this.workspace.update(cx, Workspace::seal_on_server);
                        match result {
                            Ok(()) => window.close_dialog(cx),
                            Err(error) => {
                                this.problem = tr!(
                                    "Not possible: {error}",
                                    error = crate::problem::explain(&error)
                                )
                                .into()
                            }
                        }
                        cx.notify();
                    }))
            });
            return part
                .child(note(
                    tr!("Your server keeps a project available when nobody is online. Kept as it is, \
                     you work together live, and the server can read the project. Kept sealed, \
                     the server cannot read it, and what you save reaches the others within \
                     seconds.")
                        .into(),
                ))
                .child(
                    div().flex().gap_2().children(keep).children(seal).child(
                        Button::new("forget-server")
                            .ghost()
                            .label(tr!("Forget the server"))
                            .on_click(|_, _, cx| {
                                Settings::update(cx, |settings| settings.server.clear());
                                cx.refresh_windows();
                            }),
                    ),
                );
        }
        if !self.server.is_shown {
            return part.child(
                div().flex().child(
                    Button::new("server")
                        .small()
                        .ghost()
                        .label(tr!("Use your own server…"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.server.is_shown = true;
                            cx.notify();
                        })),
                ),
            );
        }
        part.child(note(
            tr!("A server of your own, such as a Raspberry Pi, keeps projects available when nobody \
             is online. Run ream-node on it and paste the code that it prints.")
                .into(),
        ))
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    div().flex_1().child(
                        Input::new(&self.server.code)
                            .aria_label(tr!("Code of the server")),
                    ),
                )
                .child(
                    Button::new("use-server")
                        .label(tr!("Use"))
                        .on_click(cx.listener(|this, _, _, cx| this.use_server(cx))),
                ),
        )
    }

    /// For owners with a server of their own.
    pub(super) fn render_removal(
        &self,
        session: &Entity<Session>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let state = session.read(cx);
        let has_server = !cx.global::<Settings>().server.is_empty();
        if state.invites().is_none() || !has_server {
            return None;
        }
        let label = match (&self.server.work, self.server.is_removal_sure) {
            (Some(_), _) => tr!("Removing…"),
            (_, true) => tr!("Remove it, also for everyone else"),
            _ => tr!("Take it off the server…"),
        };
        let button = Button::new("take-off").ghost().label(label);
        Some(button.on_click(cx.listener(|this, _, _, cx| this.take_off(cx))))
    }

    fn take_off(&mut self, cx: &mut Context<Self>) {
        if self.server.work.is_some() {
            return;
        }
        if !std::mem::replace(&mut self.server.is_removal_sure, true) {
            return cx.notify();
        }
        self.server.is_removal_sure = false;
        let open = self.workspace.read(cx).sharing.session.as_ref();
        let Some(id) = open.and_then(|it| it.session.read(cx).project_id()) else {
            return;
        };
        let code = cx.global::<Settings>().server.clone();
        let Ok(reach) = reach(cx) else { return };
        let answer = ask(&code, Request::Forget(id), reach);
        self.server.work = Some(cx.spawn(async move |this, cx| {
            let result = answer.await;
            this.update(cx, |this, cx| {
                this.server.work = None;
                let workspace = this.workspace.clone();
                match result {
                    Ok(Ok(Reply::Forgotten)) => workspace.update(cx, |it, cx| {
                        let folder = it.folder.clone();
                        Settings::update(cx, |settings| {
                            let projects = &mut settings.server_projects;
                            projects.retain(|it| Some(&it.folder) != folder.as_ref());
                        });
                        it.end_session(cx);
                        it.status = tr!("The server has removed its copy. Yours stays.").into();
                    }),
                    Ok(Err(error)) => workspace.update(cx, |it, _| {
                        it.status = format!("{error:#}").into();
                    }),
                    _ => {}
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
