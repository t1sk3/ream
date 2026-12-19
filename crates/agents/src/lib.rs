//! Talks to AI agents over the Agent Client Protocol.

mod connection;
mod conversation;
mod known;
mod scope;
pub mod tools;

/// The messages of the protocol.
pub use agent_client_protocol_schema::v1 as protocol;
#[cfg(feature = "test-support")]
pub use connection::FakeAgent;
pub use connection::{Agent, Event, Events, Refusal, Reply};
pub use conversation::{Conversation, Entry};
pub use known::{Command, installed};
pub use scope::{Access, access, is_hidden};
