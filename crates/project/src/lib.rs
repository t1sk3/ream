//! Files and text edits, independent of the user interface.

mod edit;
mod folder;
mod text_file;

pub use edit::{EditError, TextEdit, apply_edits};
pub use folder::{Entry, scan};
pub use text_file::TextFile;
