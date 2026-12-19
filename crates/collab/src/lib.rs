//! Shared projects: documents that merge, and the peer-to-peer connection that
//! carries their changes. No server stores anything.

mod network;
mod project;
mod shared_text;
mod wire;

pub use network::{Event, Events, Host, Link, Peer, Reach, host, join};
pub use project::{Change, SharedProject, Taken, is_safe_path};
pub use shared_text::SharedText;
pub use wire::{Caret, FileId, Message, Person, Place};
