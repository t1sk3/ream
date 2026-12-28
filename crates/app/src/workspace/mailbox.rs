//! Sealed projects: shared through a folder that a sync program keeps the
//! same on everyone's computer, or through a server. What goes there is
//! encrypted, and nobody needs to be online at the same time.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _,
    PathPromptOptions, Styled as _, Task, Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
    },
    div,
    prelude::FluentBuilder as _,
};
use ream_collab::{
    ProjectId, Reach, Secret, new_secret,
    node::{NodeStore, place_of},
    vault::{
        FolderStore, Invitation, Key, Store, Synced, Vault, mailbox_in,
        nearby::{Nearby, NearbyEvent, nearby},
    },
    version,
};
use serde::{Deserialize, Serialize};

use super::{
    Workspace,
    session_chat::{FolderTalk, SessionChat},
    sharing::SharingPanel,
};
use crate::{
    session::{color_of, default_folder, new_folder, store},
    settings::Settings,
    shared_editor::PeerCaret,
};

/// How often our caret goes to others who have the project open.
const CARET_PAUSE: Duration = Duration::from_millis(300);

/// How often to look into the mailbox while the project is open.
const PAUSE: Duration = Duration::from_secs(20);
/// A server answers faster.
const SERVER_PAUSE: Duration = Duration::from_secs(3);
/// While others have it open: what is saved goes to them at once.
const NEARBY_PAUSE: Duration = Duration::from_secs(2);

/// A project that is shared through a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedProject {
    #[serde(default)]
    pub project: ProjectId,
    /// The copy on this computer.
    pub folder: PathBuf,
    /// In the shared folder.
    #[serde(default)]
    pub mailbox: Option<PathBuf>,
    /// Where the server is.
    #[serde(default)]
    pub server: Option<String>,
    /// For the one who put it on the server: lets them change the key.
    #[serde(default)]
    pub owner: Option<Secret>,
    /// Where this copy remembers what it knows.
    pub state: PathBuf,
    /// Connects straight to others who have it open at the same time, through
    /// a sealed note in the shared folder.
    #[serde(default)]
    pub nearby: bool,
}

type SharedStore = Arc<dyn Store + Send + Sync>;

impl SealedProject {
    pub(super) fn is_on_server(&self) -> bool {
        self.server.is_some()
    }

    fn store(&self, access: Secret) -> Result<SharedStore> {
        if let Some(server) = &self.server {
            return Ok(Arc::new(NodeStore::new(
                server,
                self.project,
                access,
                reach(),
            )?));
        }
        let mailbox = self.mailbox.as_ref().context("nowhere to share it")?;
        Ok(Arc::new(FolderStore::new(mailbox)))
    }
}

fn reach() -> Reach {
    if cfg!(test) {
        Reach::LocalNetwork
    } else {
        Reach::Internet
    }
}

pub(super) struct Sealed {
    project: SealedProject,
    store: Option<SharedStore>,
    /// The first click on "Change the key" only asks.
    pub(super) is_rotation_sure: bool,
    /// Away while it syncs.
    vault: Option<Vault>,
    pub(super) invite: Option<String>,
    /// Another sync is wanted when this one is done.
    again: bool,
    state: State,
    /// The newer Ream that some changes need, which was said already.
    needs: Option<String>,
    /// Others who have it open, when the project wants that.
    nearby: Option<(Nearby, [Task<()>; 2])>,
    /// Changes that they passed on, for the next sync.
    arrived: Vec<(String, Vec<u8>)>,
    pub(super) people: usize,
    /// Their carets and what they write, while they have it open too.
    pub(super) talk: Option<Entity<FolderTalk>>,
    /// Made when it is first shown.
    pub(super) chat: Option<Entity<SessionChat>>,
    pub(super) chat_is_shown: bool,
    /// The open files that show the carets of others.
    with_carets: Vec<PathBuf>,
    _timer: Task<()>,
}

impl Sealed {
    pub(super) fn is_on_server(&self) -> bool {
        self.project.is_on_server()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    Syncing,
    Synced,
    Failed(String),
}

fn state_file(project: &str) -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir()
            .join("ream-tests")
            .join(format!("{project}.state"));
    }
    store()
        .with_file_name("sealed")
        .join(format!("{project}.state"))
}

impl Workspace {
    /// Starts to share the open folder through `shared`.
    pub(super) fn share_through(&mut self, shared: &Path, cx: &mut Context<Self>) -> Result<()> {
        let folder = self.folder.clone().context(tr!("Open a folder first"))?;
        let id = format!("{:x}", rand_u64()?);
        let state = state_file(&id);
        let vault = Vault::create(&folder, &state, Key::new()?)?;
        let mailbox = mailbox_in(shared, vault.project());
        std::fs::create_dir_all(&mailbox)?;
        vault.save()?;
        let project = SealedProject {
            project: vault.project(),
            folder,
            mailbox: Some(mailbox),
            server: None,
            owner: None,
            state,
            nearby: false,
        };
        remember(project.clone(), cx);
        self.start_sealed(project, Some(vault), cx);
        Ok(())
    }

    /// Puts the open folder on the user's server, sealed: the server keeps
    /// it, but cannot read it.
    pub(super) fn seal_on_server(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let folder = self.folder.clone().context(tr!("Open a folder first"))?;
        let code = cx.global::<Settings>().server.clone();
        let server = place_of(&code)?;
        let state = state_file(&format!("{:x}", rand_u64()?));
        let key = Key::new()?;
        let vault = Vault::create(&folder, &state, key.clone())?;
        let owner = new_secret()?;
        let project = SealedProject {
            project: vault.project(),
            folder,
            mailbox: None,
            server: Some(server),
            owner: Some(owner),
            state,
            nearby: false,
        };
        let store = NodeStore::new(&code, vault.project(), key.access(), reach())?;
        vault.save()?;
        self.sharing.sealed = None;
        self.status = tr!("Putting the project on your server…").into();
        cx.spawn(async move |this, cx| {
            let created = cx.background_spawn(async move { store.create(&code, owner) });
            let result = created.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    remember(project.clone(), cx);
                    this.start_sealed(project, Some(vault), cx);
                    this.status = tr!(
                        "Sealed on your server. Under Work Together, copy the invite \
                                   for the others."
                    )
                    .into();
                }
                Err(error) => {
                    this.status = tr!(
                        "Not possible: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// Joins with an invite. `shared` is this computer's copy of the folder
    /// that the mailbox is in, unless the project is on a server.
    pub(super) fn join_through(
        &mut self,
        invite: &str,
        shared: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let invitation = Invitation::parse(invite)?;
        // A new key for a project that we have.
        let known = cx.global::<Settings>().sealed.iter();
        let known = known
            .clone()
            .find(|it| it.project == invitation.project)
            .cloned();
        if let Some(known) = known {
            let mut vault = Vault::open(&known.state)?;
            vault.add_key(invitation.key)?;
            self.change_folder(known.folder, window, cx, |_, _, _| {});
            self.status = tr!("You have the new key of this project.").into();
            return Ok(());
        }
        let mailbox = match (&invitation.server, shared) {
            (Some(_), _) => None,
            (None, Some(shared)) => {
                let mailbox = mailbox_in(shared, invitation.project);
                anyhow::ensure!(
                    mailbox.is_dir(),
                    tr!(
                        "The project is not in this folder. Choose the folder that it was shared \
                     through, once your sync program has brought it here."
                    )
                );
                Some(mailbox)
            }
            (None, None) => anyhow::bail!(tr!("Choose the shared folder")),
        };
        let folder = new_folder(&default_folder(), &invitation.name)?;
        let state = state_file(&format!("{:x}", rand_u64()?));
        let vault = Vault::join(invitation.project, &folder, &state, invitation.key)?;
        vault.save()?;
        let project = SealedProject {
            project: invitation.project,
            folder: folder.clone(),
            mailbox,
            server: invitation.server,
            owner: None,
            state,
            nearby: false,
        };
        remember(project, cx);
        self.change_folder(folder, window, cx, |_, _, _| {});
        Ok(())
    }

    /// Goes on with the open folder if it is shared through a folder.
    pub(super) fn open_sealed(&mut self, cx: &mut Context<Self>) {
        self.sharing.sealed = None;
        let projects = &cx.global::<Settings>().sealed;
        let project = projects
            .iter()
            .find(|it| Some(&it.folder) == self.folder.as_ref());
        if let Some(project) = project.cloned() {
            match Vault::open(&project.state) {
                Ok(vault) => self.start_sealed(project, Some(vault), cx),
                Err(error) => {
                    self.status = tr!(
                        "Cannot go on with the shared folder: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                }
            }
        }
    }

    fn start_sealed(
        &mut self,
        project: SealedProject,
        vault: Option<Vault>,
        cx: &mut Context<Self>,
    ) {
        self.prefer_utf8(cx);
        let invite = vault.as_ref().and_then(|it| invite_of(it, &project));
        let access = vault.as_ref().map(|it| it.keys().newest().access());
        let store = access.and_then(|it| project.store(it).ok());
        let is_server = project.server.is_some();
        let timer = cx.spawn(async move |this, cx| {
            loop {
                let people = this.update(cx, |this, cx| {
                    this.sync_sealed(cx);
                    this.sharing.sealed.as_ref().map_or(0, |it| it.people)
                });
                let Ok(people) = people else { break };
                let pause = match (is_server, people) {
                    (true, _) => SERVER_PAUSE,
                    (false, 0) => PAUSE,
                    _ => NEARBY_PAUSE,
                };
                cx.background_executor().timer(pause).await;
            }
        });
        let wants_nearby = project.nearby;
        Self::mark_shared(&project.folder, cx);
        // It reaches the others in this way now, not in two.
        crate::session::stop_sharing(&self.sharing.store, &project.folder);
        self.sharing.sealed = Some(Sealed {
            project,
            store,
            is_rotation_sure: false,
            vault,
            invite,
            again: false,
            state: State::Syncing,
            needs: None,
            nearby: None,
            arrived: Vec::new(),
            people: 0,
            talk: None,
            chat: None,
            chat_is_shown: false,
            with_carets: Vec::new(),
            _timer: timer,
        });
        if wants_nearby {
            self.start_nearby(cx);
        }
        cx.notify();
    }

    /// Looks for others who have the project open, if it is shared through a
    /// folder and the vault is here.
    fn start_nearby(&mut self, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        let (Some(mailbox), Some(vault)) = (&sealed.project.mailbox, &sealed.vault) else {
            return;
        };
        let (link, mut events) = nearby(mailbox, vault.keys().clone(), vault.writer(), reach());
        let name = cx.global::<Settings>().name.clone();
        let (talker, writer) = (link.talker(), vault.writer());
        sealed.talk = Some(cx.new(|_| FolderTalk::new(talker, writer, name)));
        sealed.chat = None;
        let folder = sealed.project.folder.clone();
        let listening = cx.spawn(async move |this, cx| {
            use futures_util::StreamExt as _;
            while let Some(event) = events.next().await {
                let is_gone = this.update(cx, |this, cx| {
                    let Some(sealed) = this
                        .sharing
                        .sealed
                        .as_mut()
                        .filter(|it| it.project.folder == folder)
                    else {
                        return true;
                    };
                    match event {
                        NearbyEvent::Arrived {
                            name,
                            sealed: change,
                        } => {
                            sealed.arrived.push((name, change));
                            this.sync_sealed(cx);
                        }
                        NearbyEvent::People(people) => sealed.people = people,
                        NearbyEvent::Caret {
                            writer,
                            name,
                            place,
                        } => {
                            if let Some(talk) = &sealed.talk {
                                talk.update(cx, |it, _| it.carets.insert(writer, (name, place)));
                            }
                            this.show_folder_carets(true, cx);
                        }
                        NearbyEvent::Remark { writer, name, text } => {
                            if let Some(talk) = &sealed.talk {
                                let remark = ream_collab::Remark {
                                    person: writer,
                                    name,
                                    text,
                                };
                                talk.update(cx, |it, cx| it.hear(remark, cx));
                            }
                        }
                        NearbyEvent::OtherVersion(theirs) => {
                            this.status = version::cannot_connect(&theirs).into();
                        }
                        NearbyEvent::Left(writer) => {
                            if let Some(talk) = &sealed.talk {
                                talk.update(cx, |it, _| it.carets.remove(&writer));
                            }
                            this.show_folder_carets(true, cx);
                        }
                        NearbyEvent::Ended(reason) => {
                            sealed.people = 0;
                            this.status = tr!(
                                "Others who have it open cannot be reached: {reason}",
                                reason = reason
                            )
                            .into();
                        }
                    }
                    cx.notify();
                    false
                });
                if is_gone.unwrap_or(true) {
                    break;
                }
            }
        });
        // Our caret goes along, as in a live session.
        let carets = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CARET_PAUSE).await;
                let done = this.update(cx, |this, cx| {
                    this.send_folder_caret(cx);
                    this.show_folder_carets(false, cx);
                });
                if done.is_err() {
                    break;
                }
            }
        });
        sealed.nearby = Some((link, [listening, carets]));
    }

    /// Tells the others who have the project open where our caret is.
    fn send_folder_caret(&mut self, cx: &mut Context<Self>) {
        let Some(sealed) = &self.sharing.sealed else {
            return;
        };
        let Some(talk) = sealed.talk.clone() else {
            return;
        };
        let folder = sealed.project.folder.clone();
        let place = self.active_document().and_then(|document| {
            let document = document.read(cx);
            let path = document.path()?.strip_prefix(&folder).ok()?;
            let parts: Option<Vec<_>> = path
                .components()
                .map(|it| it.as_os_str().to_str())
                .collect();
            let (anchor, head) = document.editor.read(cx).selection(cx);
            Some((parts?.join("/"), anchor, head))
        });
        talk.update(cx, |it, _| it.send_caret(place));
    }

    /// Shows where the others are, in the files that are open. `again` when
    /// a caret moved; otherwise only for files that opened since.
    fn show_folder_carets(&mut self, again: bool, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        let Some(talk) = sealed.talk.clone() else {
            return;
        };
        let folder = sealed.project.folder.clone();
        let open: Vec<_> = self
            .tabs
            .documents
            .iter()
            .filter_map(|it| it.document.read(cx).path().map(Path::to_path_buf))
            .collect();
        if !again && open == sealed.with_carets {
            return;
        }
        sealed.with_carets.clone_from(&open);
        let carets = talk.read(cx).carets.clone();
        for open in &self.tabs.documents {
            let document = open.document.read(cx);
            let Some(path) = document.path().and_then(|it| it.strip_prefix(&folder).ok()) else {
                continue;
            };
            let parts: Option<Vec<_>> = path
                .components()
                .map(|it| it.as_os_str().to_str())
                .collect();
            let Some(name) = parts.map(|it| it.join("/")) else {
                continue;
            };
            let text = document.text(cx);
            // Their text may differ from ours for a moment.
            let fit = |mut at: usize| {
                at = at.min(text.len());
                while !text.is_char_boundary(at) {
                    at -= 1;
                }
                at
            };
            let peers = carets
                .iter()
                .filter_map(|(writer, (person, place))| {
                    let (file, anchor, head) = place.as_ref()?;
                    (*file == name).then(|| PeerCaret {
                        anchor: fit(*anchor),
                        head: fit(*head),
                        color: color_of(*writer),
                        name: person.clone().into(),
                    })
                })
                .collect();
            let editor = document.editor.clone();
            editor.update(cx, |it, cx| it.set_peers(peers, cx));
        }
    }

    /// Turns connecting to others who have it open on or off, for this project.
    pub(super) fn set_nearby(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        sealed.project.nearby = on;
        remember(sealed.project.clone(), cx);
        sealed.nearby = None;
        sealed.people = 0;
        if on {
            self.start_nearby(cx);
        }
        cx.notify();
    }

    /// Exchanges what is saved with the others.
    pub(super) fn sync_sealed(&mut self, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        let Some(mut vault) = sealed.vault.take() else {
            sealed.again = true;
            return;
        };
        if cfg!(test) {
            vault.discard = |path| std::fs::remove_file(path);
        }
        sealed.state = State::Syncing;
        let mailbox = sealed.project.mailbox.clone();
        let store = sealed.store.clone();
        let arrived = std::mem::take(&mut sealed.arrived);
        cx.spawn(async move |this, cx| {
            let work = async move {
                let result = match (store, mailbox) {
                    (_, Some(mailbox)) if !mailbox.is_dir() => {
                        Err(anyhow::anyhow!("{} is not there", mailbox.display()))
                    }
                    (Some(store), _) => vault.sync_with(&*store, arrived),
                    (None, _) => Err(anyhow::anyhow!("nowhere to share it")),
                };
                (vault, result)
            };
            let (vault, result) = cx.background_spawn(work).await;
            this.update(cx, |this, cx| this.synced(vault, result, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn synced(&mut self, vault: Vault, result: Result<Synced>, cx: &mut Context<Self>) {
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        // Another folder may be open by now.
        if vault.root() != sealed.project.folder {
            return;
        }
        sealed.vault = Some(vault);
        match result {
            Ok(mut synced) => {
                sealed.state = match (&synced.needs, synced.problem.take()) {
                    (_, Some(problem)) => State::Failed(problem),
                    (Some(theirs), None) => State::Failed(version::cannot_read(theirs)),
                    (None, None) => State::Synced,
                };
                let is_news = sealed.needs != synced.needs;
                sealed.needs = synced.needs.take();
                let needs = sealed.needs.clone().filter(|_| is_news);
                if let (Some((nearby, _)), Some((name, change))) =
                    (&sealed.nearby, synced.sent_change.take())
                {
                    nearby.pass(name, change);
                }
                if !synced.changed.is_empty() {
                    self.take_sealed_changes(&synced.changed, cx);
                }
                if !synced.comments.is_empty() {
                    self.take_comments(synced.comments, cx);
                }
                // Once, and after what else arrived.
                if let Some(theirs) = needs {
                    self.status = version::cannot_read(&theirs).into();
                }
            }
            Err(error) => sealed.state = State::Failed(format!("{error:#}")),
        }
        let Some(sealed) = &mut self.sharing.sealed else {
            return;
        };
        if std::mem::take(&mut sealed.again) {
            self.sync_sealed(cx);
        }
        cx.notify();
    }

    fn take_sealed_changes(&mut self, changed: &[PathBuf], cx: &mut Context<Self>) {
        let Some(window) = cx.windows().first().copied() else {
            return;
        };
        let documents: Vec<_> = self
            .tabs
            .documents
            .iter()
            .map(|it| it.document.clone())
            .filter(|it| {
                it.read(cx)
                    .path()
                    .is_some_and(|path| changed.iter().any(|it| it == path))
            })
            .collect();
        window
            .update(cx, |_, window, cx| {
                for document in documents {
                    document.update(cx, |it, cx| it.merge_with_disk(window, cx));
                }
            })
            .ok();
        self.scan_folder(cx);
        self.refresh_live_previews(cx);
        self.status = tr!("Changes from the others arrived.").into();
    }

    pub(super) fn is_sealed(&self) -> bool {
        self.sharing.sealed.is_some()
    }

    /// A new key for everyone who gets the new invite. The others keep what
    /// they have, but see nothing new.
    pub(super) fn rotate_key(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let sealed = self.sharing.sealed.as_mut().context("not sealed")?;
        let mut vault = sealed
            .vault
            .take()
            .context(tr!("It is syncing. Try again in a moment."))?;
        let project = sealed.project.clone();
        sealed.state = State::Syncing;
        cx.spawn(async move |this, cx| {
            let work = async move {
                let result = (|| {
                    let key = Key::new()?;
                    if let Some(server) = &project.server {
                        let owner = project
                            .owner
                            .context(tr!("Only the one who put it on the server can do this"))?;
                        let access = vault.keys().newest().access();
                        let store = NodeStore::new(server, project.project, access, reach())?;
                        store.rotate(owner, key.access())?;
                    }
                    vault.rotate(key)?;
                    anyhow::Ok(())
                })();
                (vault, result)
            };
            let (vault, result) = cx.background_spawn(work).await;
            this.update(cx, |this, cx| {
                let Some(sealed) = &mut this.sharing.sealed else {
                    return;
                };
                let rotated = result.is_ok();
                if let Err(error) = result {
                    this.status = tr!(
                        "The key stays: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into();
                }
                if rotated {
                    let access = vault.keys().newest().access();
                    sealed.store = sealed.project.store(access).ok();
                    sealed.invite = invite_of(&vault, &sealed.project);
                    this.status =
                        tr!("The key is new. Send the new invite to everyone who should stay.")
                            .into();
                }
                let Some(sealed) = &mut this.sharing.sealed else {
                    return;
                };
                sealed.vault = Some(vault);
                this.sync_sealed(cx);
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// In the status bar.
    pub(super) fn render_sealed(&self, cx: &mut Context<Self>) -> Option<Button> {
        let sealed = self.sharing.sealed.as_ref()?;
        let (label, tooltip) = match &sealed.state {
            State::Syncing => (
                tr!("Syncing…"),
                tr!("Exchanging saved changes through the shared folder").to_string(),
            ),
            State::Synced if sealed.project.server.is_some() => (
                tr!("Sealed on the server"),
                tr!("What you save reaches the others through your server, which cannot read it")
                    .to_string(),
            ),
            State::Synced => (
                tr!("Shared through a folder"),
                tr!("What you save reaches the others through the folder, and theirs reaches you")
                    .to_string(),
            ),
            State::Failed(error) => (tr!("Not synced"), error.clone()),
        };
        Some(
            Button::new("sealed")
                .xsmall()
                .ghost()
                .label(label)
                .tooltip(tooltip)
                .on_click(cx.listener(|this, _, window, cx| this.open_sharing(window, cx))),
        )
    }
}

impl Sealed {
    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        self.vault.is_some() && self.state == State::Synced
    }
}

fn invite_of(vault: &Vault, project: &SealedProject) -> Option<String> {
    let mut invitation = vault.invitation();
    invitation.server.clone_from(&project.server);
    invitation.to_text().ok()
}

fn rand_u64() -> Result<u64> {
    let secret = ream_collab::new_secret()?;
    Ok(u64::from_le_bytes(secret[..8].try_into()?))
}

fn remember(project: SealedProject, cx: &mut App) {
    Settings::update(cx, |settings| {
        settings.sealed.retain(|it| it.folder != project.folder);
        settings.sealed.push(project);
    });
}

/// Asks for the shared folder, then does `then` with it.
fn choose_folder(
    panel: &SharingPanel,
    then: impl FnOnce(&mut Workspace, PathBuf, &mut Window, &mut Context<Workspace>) -> Result<()>
    + 'static,
    window: &mut Window,
    cx: &mut Context<SharingPanel>,
) {
    let answer = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(tr!("Choose the shared folder").into()),
    });
    let workspace = panel.workspace.clone();
    cx.spawn_in(window, async move |this, cx| {
        let Ok(Ok(Some(paths))) = answer.await else {
            return;
        };
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        this.update_in(cx, |this, window, cx| {
            let result = workspace.update(cx, |it, cx| then(it, path, window, cx));
            match result {
                Ok(()) => this.problem = Default::default(),
                Err(error) => {
                    this.problem = tr!(
                        "Not possible: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into()
                }
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

impl SharingPanel {
    pub(super) fn join_sealed(
        &mut self,
        invite: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let invitation = match Invitation::parse(&invite) {
            Ok(invitation) => invitation,
            Err(error) => {
                self.problem = format!("{error:#}").into();
                return cx.notify();
            }
        };
        let is_known = cx.global::<Settings>().sealed.iter();
        let is_known = is_known.clone().any(|it| it.project == invitation.project);
        if invitation.server.is_some() || is_known {
            let result = self
                .workspace
                .update(cx, |it, cx| it.join_through(&invite, None, window, cx));
            match result {
                Ok(()) => window.close_dialog(cx),
                Err(error) => {
                    self.problem = tr!(
                        "Not possible: {error}",
                        error = crate::problem::explain(&error)
                    )
                    .into()
                }
            }
            return cx.notify();
        }
        choose_folder(
            self,
            move |it, shared, window, cx| it.join_through(&invite, Some(&shared), window, cx),
            window,
            cx,
        );
    }

    pub(super) fn render_mailbox(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let note = |text: &str| div().text_sm().text_color(muted).child(text.to_string());
        let part = div().flex().flex_col().gap_2();
        let workspace = self.workspace.read(cx);
        if let Some(sealed) = &workspace.sharing.sealed {
            let invite = sealed.invite.clone();
            return part
                .child(note(if sealed.project.server.is_some() {
                    tr!(
                        "This project is sealed on a server, which cannot read it. What you save \
                         reaches the others within seconds, also when you are not online at the \
                         same time. Only people with the invite can read it; send it only to \
                         people you trust, as they can change every file."
                    )
                } else {
                    tr!(
                        "This project is shared through a folder that a sync program keeps the \
                         same on everyone's computer. What you save reaches the others, and \
                         theirs reaches you, also when you are not online at the same time. Only \
                         people with the invite can read it; send it only to people you trust, \
                         as they can change every file. They need the shared folder as well."
                    )
                }))
                .when(sealed.project.mailbox.is_some(), |part| {
                    let people = match sealed.people {
                        _ if !sealed.project.nearby => String::new(),
                        0 => tr!("Nobody else has it open right now.").into(),
                        1 => {
                            tr!("One other person has it open: changes go straight to them.").into()
                        }
                        count => {
                            format!("{count} others have it open: changes go straight to them.")
                        }
                    };
                    part.child(
                        Checkbox::new("nearby")
                            .label(tr!("Connect to others who have it open"))
                            .tooltip(tr!(
                                "Leaves a note in the shared folder that only people with the \
                                 invite can read, with how to reach this computer. While you \
                                 both have the project open, what you save reaches the other \
                                 within seconds, without waiting for the sync program."
                            ))
                            .checked(sealed.project.nearby)
                            .on_change(cx.listener(|this, on: &bool, _, cx| {
                                let on = *on;
                                this.workspace.update(cx, |it, cx| it.set_nearby(on, cx));
                            })),
                    )
                    .when(!people.is_empty(), |part| part.child(note(&people)))
                })
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .children(invite.map(|invite| {
                            Button::new("copy-sealed")
                                .small()
                                .primary()
                                .label(tr!("Copy invite"))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        invite.clone(),
                                    ));
                                })
                        }))
                        .child(
                            Button::new("sync-sealed")
                                .small()
                                .label(tr!("Sync now"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace.update(cx, Workspace::sync_sealed);
                                })),
                        )
                        .child(
                            Button::new("rotate")
                                .small()
                                .ghost()
                                .label(if sealed.is_rotation_sure {
                                    tr!("New key: send it to all who stay")
                                } else {
                                    tr!("Change the key…")
                                })
                                .tooltip(tr!(
                                    "To shut someone out. They keep what they have, but see \
                                     nothing new. Everyone else needs the new invite."
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace.update(cx, |it, cx| {
                                        let Some(sealed) = &mut it.sharing.sealed else {
                                            return;
                                        };
                                        if !std::mem::replace(&mut sealed.is_rotation_sure, true) {
                                            return cx.notify();
                                        }
                                        sealed.is_rotation_sure = false;
                                        if let Err(error) = it.rotate_key(cx) {
                                            it.status = format!("{error:#}").into();
                                        }
                                        cx.notify();
                                    });
                                })),
                        )
                        .child(
                            Button::new("stop-sealed")
                                .small()
                                .ghost()
                                .label(tr!("Stop sharing it"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace.update(cx, |it, cx| {
                                        let folder = it.folder.clone();
                                        Settings::update(cx, |settings| {
                                            settings
                                                .sealed
                                                .retain(|it| Some(&it.folder) != folder.as_ref());
                                        });
                                        it.sharing.sealed = None;
                                        it.status = tr!(
                                            "This copy is not shared any more. It stays as it is."
                                        )
                                        .into();
                                        cx.notify();
                                    });
                                })),
                        ),
                );
        }
        if workspace.folder.is_none() {
            return part;
        }
        part.child(note(tr!(
            "Or share it through a folder that Nextcloud, Syncthing, Dropbox or the like keeps \
             the same for everyone. Nobody needs to be online at the same time, and only people \
             with your invite can read it. Changes arrive when the folder is synced."
        )))
        .child(
            div().flex().child(
                Button::new("share-sealed")
                    .small()
                    .label(tr!("Share through a folder…"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        choose_folder(
                            this,
                            |it, shared, _, cx| it.share_through(&shared, cx),
                            window,
                            cx,
                        );
                    })),
            ),
        )
    }
}
