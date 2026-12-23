//! What members of a session say to each other.

use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

use crate::{ProjectId, comments::Comment, identity::PersonKey};

/// Stays with a file when it is renamed. Random, so that everyone can make one.
pub type FileId = u64;

/// Members are not trusted to send sane lengths.
pub(crate) const MAX_MESSAGE: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: u64,
    pub name: String,
    pub role: Role,
}

/// What a guest may do. The host enforces it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    #[default]
    Editor,
    /// Sees everything, but changes nothing.
    Viewer,
}

/// Something that a person wrote to the others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remark {
    pub person: u64,
    /// Stays readable after the person has left.
    pub name: String,
    pub text: String,
}

/// Positions that stay with the text around them, from
/// [`SharedText::anchor`](crate::SharedText::anchor).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub file: FileId,
    pub anchor: Vec<u8>,
    pub head: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caret {
    pub person: u64,
    /// `None` if the person is in no shared file.
    pub place: Option<Place>,
}

/// Paths are relative to the project, with `/` between their parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Message {
    /// The first files come after this, until [`Self::Ready`].
    Welcome {
        project: String,
        /// Tells whether the guest has a copy already.
        id: ProjectId,
        you: u64,
        /// The file to build, if the host chose one.
        main: Option<String>,
        role: Role,
        /// Whether the host is a server, which stays when people leave.
        is_server: bool,
    },
    /// A new text file.
    Text {
        id: FileId,
        path: String,
        snapshot: Vec<u8>,
    },
    /// Another new file, or new content for one.
    Binary {
        id: FileId,
        path: String,
        /// SHA-256 of the content that this replaces.
        base: Option<[u8; 32]>,
        content: Vec<u8>,
    },
    Ready,
    Update {
        id: FileId,
        update: Vec<u8>,
    },
    Moved {
        id: FileId,
        path: String,
    },
    Removed {
        id: FileId,
    },
    /// Everyone in the session, whenever that changes.
    People(Vec<Person>),
    Caret(Caret),
    /// The host changes what a guest may do. The guest sends it back behind its
    /// last changes, so that none of them is lost.
    Role(Role),
    /// What someone says. The host passes it on to all, also to the sender, so
    /// that everyone sees the same order.
    Remark(Remark),
    /// What was said before a guest came.
    Remarks(Vec<Remark>),
    /// Comments that are new or have changed.
    Comments(Vec<Comment>),
    /// An owner asks a server to do what hosts do themselves.
    Manage(Manage),
    /// A server tells an owner how to invite others.
    Invites(Invites),
    /// An empty folder came, or a shared one went. It stays shared when files
    /// go into it. The host sends it back to the sender too, so that all
    /// take the changes of a folder in the same order.
    Folder {
        path: String,
        is_there: bool,
    },
    /// The host asks an editor to go on as the host, with the roles that
    /// those who follow keep: by their key, or else by their name.
    HandOver {
        roles: Vec<(Option<PersonKey>, String, Role)>,
    },
    /// Where the session goes on: from the new host to the old one, who
    /// passes it on to everyone.
    NewHost {
        invite: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Manage {
    Role(u64, Role),
    /// They cannot come back, also not with the invite that they had.
    Remove(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invites {
    pub to_edit: String,
    pub to_view: String,
}

pub(crate) async fn write<T: Serialize>(
    to: &mut (impl AsyncWrite + Unpin),
    message: &T,
) -> Result<()> {
    let bytes = postcard::to_stdvec(message)?;
    ensure!(bytes.len() <= MAX_MESSAGE, "a file is too large to share");
    to.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    to.write_all(&bytes).await?;
    Ok(())
}

pub(crate) async fn read<T: DeserializeOwned>(
    from: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<T> {
    let mut length = [0; 4];
    from.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!(length <= limit, "an oversized message arrived");
    // Grows as content arrives, so that a length alone takes no memory.
    let mut bytes = Vec::new();
    let mut body = from.take(length as u64);
    body.read_to_end(&mut bytes).await?;
    ensure!(bytes.len() == length, "a message was cut off");
    postcard::from_bytes(&bytes).context("an unreadable message arrived")
}
