//! Mergeable documents and the peer-to-peer connection that syncs them.

mod shared_text;
mod sync;

pub use shared_text::SharedText;
pub use sync::{ALPN, MAX_MESSAGE, accept_sync, sync_with};
