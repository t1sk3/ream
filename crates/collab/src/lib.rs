//! Shared projects: documents that merge, and the peer-to-peer connection that
//! carries their changes. No server is needed, but one can take part.

#[macro_use]
extern crate ream_i18n;

pub mod comments;
mod guestbook;
mod identity;
mod membership;
mod memory;
mod network;
pub mod node;
mod private;
mod project;
mod renames;
mod shared_text;
pub mod vault;
pub mod version;
mod wire;

pub use iroh::RelayUrl;

pub use guestbook::{Guestbook, Known, Returning, Verdict};
pub use identity::{Friend, PersonKey};
pub use membership::{Door, Membership};
pub use memory::{ProjectId, was_in_session};
pub use network::{
    Event, Events, Host, Link, Peer, REFUSED, Reach, Secret, host, host_with, is_same_secret, join,
    join_again, join_friend, local_addresses, new_secret, relay_address,
};
pub use private::write_secret;
pub use project::{Change, SharedProject, Taken, is_safe_path};
pub use renames::FolderRename;
pub use shared_text::{SharedText, merge_texts};
pub use wire::{Caret, FileId, Invites, Manage, Message, Person, Place, Remark, Role};
