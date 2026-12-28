//! Shared projects: documents that merge, and the peer-to-peer connection that
//! carries their changes. No server is needed, but one can take part.

#[macro_use]
extern crate ream_i18n;

pub mod comments;
mod identity;
mod memory;
mod network;
pub mod node;
mod project;
mod renames;
mod shared_text;
pub mod vault;
pub mod version;
mod wire;

pub use iroh::RelayUrl;

pub use identity::{Friend, PersonKey};
pub use memory::{ProjectId, was_in_session};
pub use network::{
    Event, Events, Host, Link, Peer, REFUSED, Reach, Secret, host, host_with, is_same_secret, join,
    join_friend, new_secret, relay_address,
};
pub use project::{Change, SharedProject, Taken, is_safe_path};
pub use renames::FolderRename;
pub use shared_text::{SharedText, merge_texts};
pub use wire::{Caret, FileId, Invites, Manage, Message, Person, Place, Remark, Role};
