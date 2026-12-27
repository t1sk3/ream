//! What a host remembers about a shared project: the secret of its invite, and
//! who was let in. It is kept in the user's own data folder and not in the
//! project, which others may get in other ways.
//!
//! When something is unclear, the guestbook is as good as empty: old invites
//! do not work then, and the host is asked about everyone.

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::{
    PersonKey, Role, Secret,
    memory::name_of,
    new_secret,
    private::{remove, write_secret},
};

/// Who can come back to a project without the host doing anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Returning {
    /// Everyone with the invite, which stays valid.
    #[default]
    Everyone,
    Friends,
    Nobody,
}

/// Someone whom the host let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub key: PersonKey,
    pub name: String,
    pub role: Role,
}

/// What happens to someone who knocks with a valid invite, or as a friend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// They come in without a question.
    LetIn(Role),
    /// The host decides.
    Ask,
    Refuse,
}

/// The file.
#[derive(Serialize, Deserialize)]
struct Saved {
    root: PathBuf,
    /// Tells the folder from another one that came in its place.
    mark: String,
    returning: Returning,
    /// Only there if the invite stays valid.
    secret: Option<Secret>,
    known: Vec<Known>,
    removed: Vec<PersonKey>,
}

/// About one project folder. Each change is on the disk when the call returns,
/// so make it before acting on it. If that fails, the change still counts for
/// this session, and nothing is remembered for the next one.
pub struct Guestbook {
    file: PathBuf,
    root: PathBuf,
    mark: Option<String>,
    returning: Returning,
    secret: Secret,
    known: Vec<Known>,
    removed: Vec<PersonKey>,
}

impl Guestbook {
    /// For the project in `root`, which the caller has to have for itself: two
    /// sessions with one guestbook would undo each other's changes.
    pub fn open(store: &Path, root: &Path) -> Result<Self> {
        let file = file_of(store, root);
        let mark = mark_of(root);
        let saved = fs::read(&file).ok();
        let saved = saved.and_then(|it| serde_json::from_slice::<Saved>(&it).ok());
        let saved = saved.filter(|it| it.root == root && Some(&it.mark) == mark.as_ref());
        let mut this = Self {
            file,
            root: root.to_path_buf(),
            mark,
            returning: Returning::default(),
            secret: new_secret()?,
            known: Vec::new(),
            removed: Vec::new(),
        };
        if let Some(saved) = saved {
            this.returning = saved.returning;
            this.known = saved.known;
            this.removed = saved.removed;
            if let (Returning::Everyone, Some(secret)) = (saved.returning, saved.secret) {
                this.secret = secret;
            }
        }
        Ok(this)
    }

    /// Forgets everything, such as when someone else goes on as the host.
    pub fn forget(self) -> Result<()> {
        remove(&self.file).with_context(|| self.file.display().to_string())
    }

    pub fn save(&self) -> Result<()> {
        let result = self.write();
        if result.is_err() {
            // What it says may allow more than what was decided since.
            remove(&self.file).ok();
        }
        result
    }

    fn write(&self) -> Result<()> {
        let mark = self.mark.clone();
        let saved = Saved {
            root: self.root.clone(),
            mark: mark.context("the folder of the project cannot be recognized")?,
            returning: self.returning,
            secret: (self.returning == Returning::Everyone).then_some(self.secret),
            known: self.known.clone(),
            removed: self.removed.clone(),
        };
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        write_secret(&self.file, &serde_json::to_vec_pretty(&saved)?)
    }

    /// Who comes in without the host being asked. This is the only place that
    /// decides it.
    ///
    /// A valid invite or being a friend got them to the door already. Beyond
    /// that they need the key of someone whom the host let in before; the
    /// invite alone can be anybody's. `is_friend` is whether they are one now.
    pub fn verdict(&self, key: Option<PersonKey>, is_friend: bool) -> Verdict {
        let Some(key) = key else { return Verdict::Ask };
        if self.removed.contains(&key) {
            return Verdict::Refuse;
        }
        let may_return = match self.returning {
            Returning::Everyone => true,
            Returning::Friends => is_friend,
            Returning::Nobody => false,
        };
        let known = self.known.iter().find(|it| it.key == key);
        match known.filter(|_| may_return) {
            Some(known) => Verdict::LetIn(known.role),
            None => Verdict::Ask,
        }
    }

    /// Of the invite.
    pub fn secret(&self) -> Secret {
        self.secret
    }

    pub fn returning(&self) -> Returning {
        self.returning
    }

    pub fn known(&self) -> &[Known] {
        &self.known
    }

    fn is_removed(&self, key: PersonKey) -> bool {
        self.removed.contains(&key)
    }

    /// The host let someone in.
    pub fn let_in(&mut self, person: Known) -> Result<()> {
        self.removed.retain(|it| *it != person.key);
        self.known.retain(|it| it.key != person.key);
        if self.returning != Returning::Nobody {
            self.known.push(person);
        }
        self.save()
    }

    /// The host changed what someone may do, which then counts next time too.
    pub fn set_role(&mut self, key: PersonKey, role: Role) -> Result<()> {
        match self.known.iter_mut().find(|it| it.key == key) {
            Some(known) => known.role = role,
            None => return Ok(()),
        }
        self.save()
    }

    /// The host did not let someone in, and is asked again next time.
    pub fn declined(&mut self, key: PersonKey) -> Result<()> {
        let before = self.known.len();
        self.known.retain(|it| it.key != key);
        if self.known.len() == before {
            return Ok(());
        }
        self.save()
    }

    /// They cannot come back until there is a new invite.
    pub fn remove(&mut self, key: PersonKey) -> Result<()> {
        self.known.retain(|it| it.key != key);
        if !self.is_removed(key) {
            self.removed.push(key);
        }
        self.save()
    }

    /// Makes the invite before this one useless. Whoever was removed has to
    /// get the new one, or be a friend, and then the host is asked.
    pub fn renew(&mut self, secret: Secret) -> Result<()> {
        self.secret = secret;
        self.removed.clear();
        self.save()
    }

    /// `present` are those who are in the session now.
    pub fn set_returning(&mut self, returning: Returning, present: Vec<Known>) -> Result<()> {
        let before = std::mem::replace(&mut self.returning, returning);
        if returning == Returning::Nobody {
            self.known.clear();
        } else if before == Returning::Nobody {
            self.known = present;
        }
        self.save()
    }
}

fn file_of(store: &Path, root: &Path) -> PathBuf {
    store.join(format!("{}.json", name_of(root)))
}

/// The number of a folder can be used again once it is gone, but not together
/// with the moment it was made. `None` where the system knows neither.
fn mark_of(root: &Path) -> Option<String> {
    let about = fs::metadata(root).ok()?;
    let made = about.created().ok();
    let made = made.and_then(|it| it.duration_since(UNIX_EPOCH).ok());
    #[cfg(unix)]
    let number = Some(std::os::unix::fs::MetadataExt::ino(&about));
    #[cfg(not(unix))]
    let number: Option<u64> = None;
    if made.is_none() && number.is_none() {
        return None;
    }
    let number = number.unwrap_or_default();
    let made = made.unwrap_or_default().as_nanos();
    Some(format!("{number}-{made}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place {
        folder: tempfile::TempDir,
    }

    impl Place {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("thesis")).unwrap();
            Self { folder }
        }

        fn store(&self) -> PathBuf {
            self.folder.path().join("hosting")
        }

        fn root(&self) -> PathBuf {
            self.folder.path().join("thesis")
        }

        /// As after a restart.
        fn open(&self) -> Guestbook {
            Guestbook::open(&self.store(), &self.root()).unwrap()
        }
    }

    fn key(number: u8) -> PersonKey {
        iroh::SecretKey::from_bytes(&[number; 32]).public()
    }

    fn known(number: u8, role: Role) -> Known {
        Known {
            key: key(number),
            name: "Ada".into(),
            role,
        }
    }

    #[test]
    fn everyone_with_the_invite_comes_back_as_they_were() {
        let place = Place::new();
        let mut book = place.open();
        assert_eq!(book.returning(), Returning::Everyone);
        // The invite alone is not enough the first time.
        assert_eq!(book.verdict(Some(key(1)), false), Verdict::Ask);
        assert_eq!(book.verdict(Some(key(1)), true), Verdict::Ask);
        book.let_in(known(1, Role::Viewer)).unwrap();
        book.let_in(known(2, Role::Editor)).unwrap();
        let secret = book.secret();

        let mut book = place.open();
        assert_eq!(book.secret(), secret);
        let verdict = |book: &Guestbook, it| book.verdict(Some(key(it)), false);
        assert_eq!(verdict(&book, 1), Verdict::LetIn(Role::Viewer));
        assert_eq!(verdict(&book, 2), Verdict::LetIn(Role::Editor));
        assert_eq!(verdict(&book, 3), Verdict::Ask);
        assert_eq!(book.verdict(None, false), Verdict::Ask);

        // The role that they were given last is the one that counts.
        book.set_role(key(2), Role::Viewer).unwrap();
        assert_eq!(verdict(&place.open(), 2), Verdict::LetIn(Role::Viewer));
        // Strangers do not get in by it.
        book.set_role(key(3), Role::Editor).unwrap();
        assert_eq!(verdict(&place.open(), 3), Verdict::Ask);
        // Whoever is declined later has to ask again.
        book.declined(key(1)).unwrap();
        assert_eq!(verdict(&place.open(), 1), Verdict::Ask);
    }

    #[test]
    fn only_friends_come_back() {
        let place = Place::new();
        let mut book = place.open();
        book.let_in(known(1, Role::Editor)).unwrap();
        book.set_returning(Returning::Friends, Vec::new()).unwrap();
        let secret = book.secret();

        let book = place.open();
        assert_eq!(book.returning(), Returning::Friends);
        assert_ne!(book.secret(), secret);
        assert_eq!(book.verdict(Some(key(1)), false), Verdict::Ask);
        assert_eq!(
            book.verdict(Some(key(1)), true),
            Verdict::LetIn(Role::Editor)
        );
        // A friend who was never let in is no exception.
        assert_eq!(book.verdict(Some(key(2)), true), Verdict::Ask);
    }

    #[test]
    fn nobody_comes_back() {
        let place = Place::new();
        let mut book = place.open();
        book.let_in(known(1, Role::Editor)).unwrap();
        book.set_returning(Returning::Nobody, Vec::new()).unwrap();
        book.let_in(known(2, Role::Editor)).unwrap();
        let secret = book.secret();

        let mut book = place.open();
        assert_ne!(book.secret(), secret);
        for number in [1, 2] {
            assert_eq!(book.verdict(Some(key(number)), true), Verdict::Ask);
        }
        // After a change of mind, those who are there now can.
        let present = vec![known(2, Role::Viewer)];
        book.set_returning(Returning::Everyone, present).unwrap();
        let again = place.open();
        assert_eq!(again.secret(), book.secret());
        assert_eq!(again.verdict(Some(key(1)), false), Verdict::Ask);
        assert_eq!(
            again.verdict(Some(key(2)), false),
            Verdict::LetIn(Role::Viewer)
        );
    }

    #[test]
    fn whoever_was_removed_stays_out() {
        let place = Place::new();
        let mut book = place.open();
        book.let_in(known(1, Role::Editor)).unwrap();
        book.let_in(known(2, Role::Editor)).unwrap();
        book.remove(key(1)).unwrap();

        let mut book = place.open();
        for is_friend in [false, true] {
            assert_eq!(book.verdict(Some(key(1)), is_friend), Verdict::Refuse);
        }
        assert_eq!(
            book.verdict(Some(key(2)), false),
            Verdict::LetIn(Role::Editor)
        );
        // Nothing else makes them known again.
        book.set_role(key(1), Role::Editor).unwrap();
        book.set_returning(Returning::Friends, Vec::new()).unwrap();
        book.set_returning(Returning::Everyone, Vec::new()).unwrap();
        assert_eq!(place.open().verdict(Some(key(1)), true), Verdict::Refuse);
        // With a new invite, the host is asked, and can change their mind.
        let old = book.secret();
        book.renew([9; 16]).unwrap();
        let mut book = place.open();
        assert_ne!(book.secret(), old);
        assert_eq!(book.verdict(Some(key(1)), true), Verdict::Ask);
        book.let_in(known(1, Role::Viewer)).unwrap();
        assert_eq!(
            place.open().verdict(Some(key(1)), false),
            Verdict::LetIn(Role::Viewer)
        );
    }

    #[test]
    fn another_folder_or_a_damaged_file_starts_anew() {
        let place = Place::new();
        let mut book = place.open();
        book.let_in(known(1, Role::Editor)).unwrap();
        let secret = book.secret();
        let is_new = |book: Guestbook| {
            assert_ne!(book.secret(), secret);
            assert_eq!(book.verdict(Some(key(1)), true), Verdict::Ask);
        };

        // A copy, also with the file of the project it was copied from.
        let copy = place.folder.path().join("copy");
        fs::create_dir(&copy).unwrap();
        is_new(Guestbook::open(&place.store(), &copy).unwrap());
        fs::copy(&book.file, file_of(&place.store(), &copy)).unwrap();
        is_new(Guestbook::open(&place.store(), &copy).unwrap());

        fs::write(&book.file, "{ \"root\":").unwrap();
        is_new(place.open());
        book.save().unwrap();
        assert_eq!(place.open().secret(), secret);
        place.open().forget().unwrap();
        is_new(place.open());
        // Also if there is nothing.
        place.open().forget().unwrap();
    }

    /// Windows only knows when a folder was made, and gives a new one the time
    /// of the one that had the name a moment ago.
    #[cfg(unix)]
    #[test]
    fn another_folder_in_the_same_place_starts_anew() {
        let place = Place::new();
        let book = place.open();
        book.save().unwrap();
        let old = place.folder.path().join("old");
        fs::rename(place.root(), &old).unwrap();
        fs::create_dir(place.root()).unwrap();
        assert_ne!(place.open().secret(), book.secret());
        fs::remove_dir(place.root()).unwrap();
        fs::rename(&old, place.root()).unwrap();
        assert_eq!(place.open().secret(), book.secret());
    }

    #[test]
    fn what_cannot_be_written_does_not_leave_the_old_state() {
        let place = Place::new();
        let mut book = place.open();
        book.let_in(known(1, Role::Editor)).unwrap();
        // A folder in the way of the new file.
        let new = book.file.with_extension("new");
        fs::create_dir_all(new.join("full")).unwrap();
        assert!(book.remove(key(1)).is_err());
        assert_eq!(book.verdict(Some(key(1)), false), Verdict::Refuse);
        assert!(!book.file.exists());
        assert_eq!(place.open().verdict(Some(key(1)), false), Verdict::Ask);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let place = Place::new();
        let book = place.open();
        // Left by a crash, for all to read.
        fs::create_dir_all(place.store()).unwrap();
        fs::write(book.file.with_extension("new"), "").unwrap();
        book.save().unwrap();
        let mode = fs::metadata(&book.file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
