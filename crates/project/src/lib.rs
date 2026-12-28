//! Files and text edits, independent of the user interface.

#[macro_use]
extern crate ream_i18n;

mod edit;
pub mod encoding;
mod folder;
pub mod history;
pub mod manage;
mod recovery;
mod text_file;

pub use edit::{EditError, TextEdit, apply_edits};
pub use encoding::OldEncoding;
pub use folder::{Entry, scan};
pub use recovery::{Recovery, Unsaved};
pub use text_file::TextFile;
