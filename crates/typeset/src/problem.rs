use std::{ops::Range, path::PathBuf};

/// An error or warning from a compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub is_error: bool,
    pub message: String,
    pub hints: Vec<String>,
    pub place: Option<Place>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Below the project root, or absolute for files elsewhere.
    pub file: PathBuf,
    /// Counted from 1.
    pub line: usize,
    /// Bytes in the file. LaTeX only reports lines.
    pub range: Option<Range<usize>>,
}

pub struct Output {
    /// Missing when the document has errors.
    pub pdf: Option<Vec<u8>>,
    pub problems: Vec<Problem>,
    /// Everything LaTeX printed.
    pub log: Option<String>,
}
