//! Keys that only the people in a project have.

use std::fmt;

use anyhow::{Context as _, Result, anyhow, ensure};
use ring::{aead, hmac};
use serde::{Deserialize, Serialize};

const ID: usize = 8;
const NONCE: usize = 12;

/// Encrypts and checks what the people in a project exchange. Each has its own
/// id, so that what was sealed with an older one can still be opened.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    id: [u8; ID],
    secret: [u8; 32],
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key({})", hex(&self.id))
    }
}

impl Key {
    pub fn new() -> Result<Self> {
        let mut this = Self {
            id: [0; ID],
            secret: [0; 32],
        };
        getrandom::fill(&mut this.id).context("no random numbers")?;
        getrandom::fill(&mut this.secret).context("no random numbers")?;
        Ok(this)
    }

    /// A key of its own for each use of the secret, so that none of them can
    /// tell anything about another.
    fn derive(&self, purpose: &[u8]) -> hmac::Tag {
        hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &self.secret), purpose)
    }

    fn cipher(&self) -> Result<aead::LessSafeKey> {
        let derived = self.derive(b"ream seal");
        let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, derived.as_ref());
        Ok(aead::LessSafeKey::new(key.map_err(|_| anyhow!("bad key"))?))
    }

    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce).context("no random numbers")?;
        let mut data = plain.to_vec();
        let nonce_value = aead::Nonce::assume_unique_for_key(nonce);
        self.cipher()?
            .seal_in_place_append_tag(nonce_value, aead::Aad::from(self.id), &mut data)
            .map_err(|_| anyhow!("cannot encrypt"))?;
        let mut sealed = Vec::with_capacity(ID + NONCE + data.len());
        sealed.extend_from_slice(&self.id);
        sealed.extend_from_slice(&nonce);
        sealed.extend(data);
        Ok(sealed)
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        ensure!(sealed.len() >= ID + NONCE, "too short");
        let (nonce, data) = sealed[ID..].split_at(NONCE);
        let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| anyhow!("bad"))?;
        let mut data = data.to_vec();
        let plain = self
            .cipher()?
            .open_in_place(nonce, aead::Aad::from(self.id), &mut data)
            .map_err(|_| anyhow!("damaged, or sealed with another key"))?;
        Ok(plain.to_vec())
    }

    /// Lets those with the key in at a server, which never learns the key.
    pub fn access(&self) -> [u8; 16] {
        let tag = self.derive(b"ream access");
        tag.as_ref()[..16].try_into().expect("long enough")
    }

    /// A name that tells nothing about the content to those without the key.
    pub fn name_of(&self, content_hash: &[u8]) -> String {
        let derived = self.derive(b"ream names");
        let key = hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref());
        hex(&hmac::sign(&key, content_hash).as_ref()[..16])
    }
}

/// All keys of a project so far, the newest last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keyring(Vec<Key>);

impl Keyring {
    pub fn new(key: Key) -> Self {
        Self(vec![key])
    }

    pub fn newest(&self) -> &Key {
        self.0.last().expect("there is always a key")
    }

    pub fn add(&mut self, key: Key) {
        if !self.0.contains(&key) {
            self.0.push(key);
        }
    }

    /// Whether we have the key that this says it is sealed with.
    pub fn has_key_of(&self, sealed: &[u8]) -> bool {
        self.0.iter().any(|it| sealed.starts_with(&it.id))
    }

    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        let id = sealed.get(..ID).context("too short")?;
        let key = self.0.iter().find(|it| it.id == id);
        key.context("sealed with a key that we do not have")?
            .open(sealed)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|it| format!("{it:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_key_opens() {
        let (one, two) = (Key::new().unwrap(), Key::new().unwrap());
        let sealed = one.seal(b"secret thesis").unwrap();
        assert!(!sealed.windows(6).any(|it| it == b"secret"));
        let mut ring = Keyring::new(two.clone());
        assert!(ring.open(&sealed).is_err());
        ring.add(one.clone());
        assert_eq!(ring.open(&sealed).unwrap(), b"secret thesis");
        let mut damaged = sealed.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(ring.open(&damaged).is_err());
        assert_ne!(one.name_of(b"x"), two.name_of(b"x"));
        assert_eq!(one.name_of(b"x"), one.name_of(b"x"));
    }
}
