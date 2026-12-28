//! For a guest: what is needed to go on with the project of someone else when
//! it is opened again.

use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, ensure};
use gpui_kit::{Context, SharedString};
use ream_collab::{Membership, ProjectId, SharedProject};

use super::{HOST, Session, SessionEvent};

/// What a session that starts by itself is about. Anything else that the host
/// may share now is not for this folder.
pub struct Expected {
    pub root: PathBuf,
    /// Not known for projects on a server.
    pub project: Option<ProjectId>,
}

impl Expected {
    pub(super) fn check(&self, id: ProjectId) -> Result<()> {
        ensure!(
            self.project.is_none_or(|it| it == id),
            tr!("The host shares another project now")
        );
        Ok(())
    }

    /// There can be two copies of one project on this computer.
    pub(super) fn check_root(&self, project: &SharedProject) -> Result<()> {
        ensure!(
            project.root() == self.root,
            tr!("Ream goes on with another copy of this project")
        );
        Ok(())
    }
}

fn memberships(store: &Path) -> PathBuf {
    store.with_file_name("joined")
}

/// The project of someone else that the folder `root` is a copy of.
pub fn membership_of(store: &Path, root: &Path) -> Option<Membership> {
    Membership::load(&memberships(store), root)
}

pub fn save_membership(store: &Path, member: &Membership) {
    if let Err(error) = member.save(&memberships(store)) {
        eprintln!("ream: cannot remember a joined project: {error:#}");
    }
}

pub fn forget_membership(store: &Path, root: &Path) {
    if let Err(error) = Membership::forget(&memberships(store), root) {
        eprintln!("ream: cannot forget a joined project: {error:#}");
    }
}

fn seconds(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH);
    since.map_or(0, |it| it.as_secs())
}

impl Session {
    /// The project is complete. Opening it is enough from now on, if the host
    /// can be found again.
    pub(super) fn remember_host(&mut self) {
        self.heard = SystemTime::now();
        let has_key = self.keys.contains_key(&HOST);
        let (Some(store), Some(project), Some(door)) = (&self.store, &self.project, &self.door)
        else {
            return;
        };
        if self.is_server || !has_key {
            return;
        }
        let (root, id) = (project.root(), project.id());
        let before = membership_of(store, root).filter(|it| it.project == id);
        let member = Membership::new(root, id, door.clone(), seconds(self.heard));
        self.member = member.map(|mut member| {
            member.only_by_hand = before.is_some_and(|it| it.only_by_hand);
            save_membership(store, &member);
            member
        });
    }

    /// At the end of a session, whichever way it ended.
    pub(super) fn remember_end(&mut self) {
        if self.is_refused {
            return self.forget_host();
        }
        let heard = seconds(self.heard);
        if let (Some(store), Some(member)) = (&self.store, &mut self.member) {
            member.heard = heard;
            save_membership(store, member);
        }
    }

    /// We do not go on with this project by ourselves any more.
    pub(super) fn forget_host(&mut self) {
        self.member = None;
        if self.is_host() || self.is_server {
            return;
        }
        let expected = self.expected.as_ref().map(|it| it.root.as_path());
        let root = self.root().or(expected);
        if let (Some(store), Some(root)) = (&self.store, root) {
            forget_membership(store, root);
        }
    }

    /// Whether opening the project goes on with it, if it could.
    pub fn is_going_on(&self) -> Option<bool> {
        self.member.as_ref().map(|it| !it.only_by_hand)
    }

    pub fn set_going_on(&mut self, is_on: bool, cx: &mut Context<Self>) {
        if let (Some(store), Some(member)) = (&self.store, &mut self.member) {
            member.only_by_hand = !is_on;
            save_membership(store, member);
        }
        cx.notify();
    }

    /// The host does not let us in, now or later.
    pub fn is_refused(&self) -> bool {
        self.is_refused
    }

    /// It started by itself.
    pub fn is_again(&self) -> bool {
        self.is_again
    }

    /// Tells what became of the files that the user may have open, while the
    /// two copies were apart.
    pub(super) fn tell_moves(
        &mut self,
        before: Vec<(ream_collab::FileId, PathBuf)>,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = &self.project else { return };
        for (id, from) in before {
            match project.location(id) {
                Some(to) if to != from => cx.emit(SessionEvent::Moved { from, to }),
                None if !from.exists() => cx.emit(SessionEvent::Removed(from)),
                _ => {}
            }
        }
    }

    pub(super) fn end_with(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        self.end(SharedString::from(format!("{error:#}")), cx);
    }
}
