//! Who someone is, across sessions. Each installation has a secret key, and
//! connections prove that the other side has the one they claim.

use std::{
    fs::{File, OpenOptions},
    io::{Read as _, Seek as _, Write as _},
    path::Path,
    time::Duration,
};

use anyhow::{Context as _, Result};
use iroh::{EndpointId, RelayUrl, SecretKey};
use serde::{Deserialize, Serialize};

/// Public, and the same in every session.
pub type PersonKey = EndpointId;

/// Someone who may ask to join without an invite, and whose sessions the user
/// can ask to join without one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    pub key: PersonKey,
    pub name: String,
    /// Their own relay, if they use one.
    #[serde(default)]
    pub relay: Option<RelayUrl>,
}

pub(crate) struct Identity {
    pub key: SecretKey,
    /// Two endpoints with one key would disturb each other, so only one session
    /// has it at a time. Others are strangers and have none of this.
    lock: Option<File>,
}

impl Identity {
    /// Takes the key in this file, or a new one for a file that is not there.
    pub async fn take(file: Option<&Path>) -> Result<Self> {
        if let Some(file) = file {
            // The session before this one may still be closing.
            for _ in 0..20 {
                match Self::open(file) {
                    Ok(Some(identity)) => return Ok(identity),
                    Ok(None) => tokio::time::sleep(Duration::from_millis(200)).await,
                    // Invites work without it.
                    Err(_) => break,
                }
            }
        }
        Ok(Self {
            key: new_key()?,
            lock: None,
        })
    }

    /// Whether others can recognize this person later.
    pub fn is_lasting(&self) -> bool {
        self.lock.is_some()
    }

    /// `None` if another session has it.
    fn open(path: &Path) -> Result<Option<Self>> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
        }
        let mut bytes = Vec::new();
        (&mut file).take(33).read_to_end(&mut bytes)?;
        let key = match <[u8; 32]>::try_from(bytes) {
            Ok(bytes) => SecretKey::from_bytes(&bytes),
            Err(_) => {
                let key = new_key()?;
                file.set_len(0)?;
                file.rewind()?;
                file.write_all(&key.to_bytes())?;
                file.sync_all()?;
                key
            }
        };
        Ok(Some(Self {
            key,
            lock: Some(file),
        }))
    }
}

fn new_key() -> Result<SecretKey> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).context("no random numbers")?;
    Ok(SecretKey::from_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_lasts_and_belongs_to_one_session() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("identity");
        let first = Identity::open(&path).unwrap().unwrap();
        assert!(first.is_lasting());
        assert!(Identity::open(&path).unwrap().is_none());
        let key = first.key.public();
        drop(first);
        let again = Identity::open(&path).unwrap().unwrap();
        assert_eq!(again.key.public(), key);
        drop(again);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(&path, "damaged").unwrap();
        let other = Identity::open(&path).unwrap().unwrap();
        assert_ne!(other.key.public(), key);
    }
}
