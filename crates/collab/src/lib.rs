//! Shared projects: documents that merge, and the peer-to-peer connection that
//! carries their changes. No server stores anything.

mod memory;
mod network;
mod project;
mod shared_text;
mod wire;

pub use memory::ProjectId;
pub use network::{Event, Events, Host, Link, Peer, Reach, host, join, relay_address};
pub use project::{Change, SharedProject, Taken, is_safe_path};
pub use shared_text::{SharedText, merge_texts};
pub use wire::{Caret, FileId, Message, Person, Place, Remark, Role};
