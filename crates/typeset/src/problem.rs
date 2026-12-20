use std::{ops::Range, path::PathBuf};

/// An error or warning from a compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub is_error: bool,
    pub message: String,
    pub hints: Vec<String>,
    pub place: Option<Place>,
}

/// The font that a message says is missing. Typst writes it in small letters.
pub fn missing_font(message: &str) -> Option<&str> {
    let font = if let Some((_, font)) = message.split_once("unknown font family: ") {
        font
    } else {
        let (_, rest) = message.split_once("The font \"")?;
        rest.split_once("\" cannot be found")?.0
    };
    // Those with an ending are files of the project.
    let is_file = [".ttf", ".otf", ".ttc"]
        .iter()
        .any(|it| font.to_lowercase().ends_with(it));
    (!is_file && !font.is_empty() && font.len() < 100).then(|| font.trim())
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

/// A point in the finished document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Counted from 0.
    pub page: usize,
    /// PDF points from the top left corner.
    pub x: f32,
    pub y: f32,
}

/// What a point in the finished document leads to.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// The text that produced it.
    Source(Place),
    /// Another point, through a link or reference.
    Spot(Spot),
    Url(String),
}

pub struct Output {
    /// Missing when the document has errors.
    pub pdf: Option<Vec<u8>>,
    pub problems: Vec<Problem>,
    /// Everything LaTeX printed.
    pub log: Option<String>,
    /// What Biber or BibTeX wrote about the bibliography.
    pub bibliography: Option<String>,
    /// What the programs printed while they ran.
    pub console: Option<String>,
}
