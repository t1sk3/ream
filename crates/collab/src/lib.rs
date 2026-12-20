//! Shared projects: documents that merge, and the peer-to-peer connection that
//! carries their changes. No server is needed, but one can take part.

pub mod comments;
mod identity;
mod memory;
mod network;
pub mod node;
mod project;
mod shared_text;
mod wire;

pub use iroh::RelayUrl;

pub use identity::{Friend, PersonKey};
pub use memory::ProjectId;
pub use network::{
    Event, Events, Host, Link, Peer, REFUSED, Reach, Secret, host, host_with, join, join_friend,
    new_secret, relay_address,
};
pub use project::{Change, SharedProject, Taken, is_safe_path};
pub use shared_text::{SharedText, merge_texts};
pub use wire::{Caret, FileId, Invites, Manage, Message, Person, Place, Remark, Role};
