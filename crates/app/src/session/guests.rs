//! For the host: who comes in, who may come back, and who may not. What is
//! decided is written down first and done after that, so that it also holds
//! if Ream stops in between.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gpui_kit::{Context, SharedString};
use ream_collab::{
    Guestbook, Host, Known, Message, Peer, Person, PersonKey, Reach, Returning, Role, Verdict,
    new_secret,
};

use super::{HOST, Line, Session, friend_keys};

/// Where the guestbooks of the user's shared projects are.
fn guestbooks(store: &Path) -> PathBuf {
    store.with_file_name("hosting")
}

/// How to share the project in `root` again, if the user did not stop it.
pub fn shared_before(store: &Path, root: &Path) -> Option<Reach> {
    Guestbook::shared_before(&guestbooks(store), root)
}

/// For a project that now has another host, or none: sealed ones have none.
pub fn stop_sharing(store: &Path, root: &Path) {
    if let Err(error) = Guestbook::stop_in(&guestbooks(store), root) {
        eprintln!("ream: cannot write down that sharing ended: {error:#}");
    }
}

impl Session {
    /// Goes on with those who were let in before. The project has to be ours
    /// already, so that no other session has the same guestbook.
    pub(super) fn open_guestbook(&mut self, store: &Path, root: &Path) -> Result<()> {
        let book = Guestbook::open(&guestbooks(store), root)?;
        self.note(book.save());
        self.book = Some(book);
        Ok(())
    }

    /// Others can join. From now on, opening the project shares it again.
    pub(super) fn remember_sharing(&mut self) {
        // A server is about to have the project. Without our usual key, the
        // others would not find us next time.
        if let Some(reach) = self.reach.clone()
            && self.handover.is_none()
            && !self.is_anonymous
        {
            self.write_down(|book| book.start(&reach));
        }
    }

    /// Guests who are here hear that they need not come back.
    fn tell_stop(&self) {
        if let Line::Host(host) = &self.line {
            host.stop();
        }
    }

    /// Opening the project does not share it or join it again. Returns what
    /// went wrong.
    pub fn stop_for_good(&mut self) -> Option<SharedString> {
        self.forget_host();
        self.tell_stop();
        let result = self.book.as_mut()?.stop();
        let is_wrong = result.is_err();
        self.note(result);
        self.problem.clone().filter(|_| is_wrong)
    }

    /// Whether opening the project shares it again.
    pub fn is_shared_again(&self) -> bool {
        self.book.as_ref().is_some_and(|it| !it.is_only_by_hand())
    }

    pub fn set_shared_again(&mut self, is_on: bool, cx: &mut Context<Self>) {
        self.write_down(|book| book.set_only_by_hand(!is_on));
        cx.notify();
    }

    /// Someone else goes on as the host, so nobody comes back to us.
    pub(super) fn give_up_guestbook(&mut self) {
        self.tell_stop();
        if let Some(book) = self.book.take() {
            let result = book.forget();
            self.note(result);
        }
    }

    /// The host has to know that a decision may not hold next time.
    fn note(&mut self, result: Result<()>) {
        if let Err(error) = result {
            let error = crate::problem::explain(&error);
            self.problem = Some(
                tr!(
                    "Ream cannot write down who may come back: {error}",
                    error = error
                )
                .into(),
            );
        }
    }

    /// Changes the guestbook, if this session has one.
    fn write_down(&mut self, change: impl FnOnce(&mut Guestbook) -> Result<()>) {
        if let Some(book) = &mut self.book {
            let result = change(book);
            self.note(result);
        }
    }

    /// Who can come back without a question, if that is ours to decide.
    pub fn returning(&self) -> Option<Returning> {
        // Without our usual key, nobody finds us again with this invite.
        let book = self.book.as_ref().filter(|_| !self.is_anonymous)?;
        Some(book.returning())
    }

    pub fn set_returning(&mut self, returning: Returning, cx: &mut Context<Self>) {
        let here = self.people.iter().filter(|it| it.id != HOST);
        let here = here.filter_map(|it| self.known(it, it.role)).collect();
        self.write_down(|book| book.set_returning(returning, here));
        cx.notify();
    }

    /// Those who can come back and are not here now.
    pub fn away(&self) -> Vec<Known> {
        let Some(book) = self.book.as_ref().filter(|_| !self.is_anonymous) else {
            return Vec::new();
        };
        let here: Vec<_> = self
            .people
            .iter()
            .filter_map(|it| self.key_of(it.id))
            .collect();
        let known = book.known().iter();
        known
            .filter(|it| !here.contains(&it.key))
            .cloned()
            .collect()
    }

    fn known(&self, person: &Person, role: Role) -> Option<Known> {
        Some(Known {
            key: self.key_of(person.id)?,
            name: person.name.clone(),
            role,
        })
    }

    pub(super) fn verdict(&self, key: Option<PersonKey>, cx: &Context<Self>) -> Verdict {
        let is_friend = key.is_some_and(|it| friend_keys(cx).contains(&it));
        let book = self.book.as_ref();
        book.map_or(Verdict::Ask, |it| it.verdict(key, is_friend))
    }

    /// The host lets someone in who asks.
    pub fn admit(&mut self, peer: Peer, role: Role, cx: &mut Context<Self>) {
        let person = self.asking.iter().find(|it| it.id == peer);
        if let Some(known) = person.and_then(|it| self.known(it, role)) {
            self.write_down(|book| book.let_in(known));
        }
        self.open_door(peer, role, cx);
    }

    /// Lets someone in, without writing it down.
    pub(super) fn open_door(&mut self, peer: Peer, role: Role, cx: &mut Context<Self>) {
        if let Some(person) = self.asking.iter_mut().find(|it| it.id == peer) {
            person.role = role;
        }
        #[cfg(test)]
        self.opened.insert(peer, role);
        self.decide(peer, Host::admit, cx);
    }

    pub fn refuse(&mut self, peer: Peer, cx: &mut Context<Self>) {
        if let Some(key) = self.key_of(peer) {
            self.write_down(|book| book.declined(key));
        }
        self.turn_away(peer, cx);
    }

    pub(super) fn turn_away(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.decide(peer, Host::refuse, cx);
        self.asking.retain(|it| it.id != peer);
        self.keys.remove(&peer);
    }

    pub(super) fn decide(&self, peer: Peer, act: fn(&Host, Peer), cx: &mut Context<Self>) {
        if let Line::Host(host) = &self.line {
            act(host, peer);
        }
        cx.notify();
    }

    /// Someone may be connected twice for a moment, when they come back before
    /// we notice that they were gone. What is decided is for both.
    fn all_of(&self, peer: Peer) -> Vec<Peer> {
        let key = self.key_of(peer);
        let same = self.keys.iter().filter(|(_, it)| Some(**it) == key);
        let mut all: Vec<_> = same.map(|(it, _)| *it).collect();
        if !all.contains(&peer) {
            all.push(peer);
        }
        all
    }

    pub fn remove(&mut self, peer: Peer, cx: &mut Context<Self>) {
        if !self.is_host() {
            let wish = ream_collab::Manage::Remove(peer);
            return self.send(Message::Manage(wish), None);
        }
        match self.key_of(peer) {
            Some(key) => self.remove_known(key, cx),
            None => self.decide(peer, Host::remove, cx),
        }
    }

    /// Also for someone who is not here now.
    pub fn remove_known(&mut self, key: PersonKey, cx: &mut Context<Self>) {
        self.write_down(|book| book.remove(key));
        let same = self.keys.iter().filter(|(_, it)| **it == key);
        let peers: Vec<_> = same.map(|(it, _)| *it).collect();
        for peer in peers {
            // Whichever they are: here, or still at the door.
            self.decide(peer, Host::remove, cx);
            self.decide(peer, Host::refuse, cx);
        }
        let is_theirs = |it: &Person| self.keys.get(&it.id) == Some(&key);
        self.asking.retain(|it| !is_theirs(it));
        cx.notify();
    }

    /// For the host, who changes what someone may do, now and later.
    pub(super) fn write_role(&mut self, peer: Peer, role: Role) -> Vec<Peer> {
        if let Some(key) = self.key_of(peer) {
            self.write_down(|book| book.set_role(key, role));
        }
        self.all_of(peer)
    }

    /// Makes the invite that was sent useless, for those who should not have
    /// it, and shows a new one.
    pub fn renew_invite(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let secret = new_secret()?;
        self.write_down(|book| book.renew(secret));
        let Line::Host(host) = &self.line else {
            return Ok(());
        };
        let invite = host.renew_invite(secret).context("no new invite")?;
        self.invite = Some(SharedString::from(invite));
        self.renewed += 1;
        cx.notify();
        Ok(())
    }
}
