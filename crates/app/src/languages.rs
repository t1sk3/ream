pub mod bibtex;

use std::path::Path;

use gpui_kit::component::highlighter::{GrammarConfig, LanguageRegistry};

/// Teaches the editor LaTeX and Typst. [`bibtex`] works without a grammar.
pub fn register() {
    let languages = [
        (
            "latex",
            tree_sitter_latex::LANGUAGE,
            include_str!("../languages/latex.scm"),
        ),
        (
            "typst",
            tree_sitter_typst::LANGUAGE,
            include_str!("../languages/typst.scm"),
        ),
    ];
    for (name, grammar, highlights) in languages {
        let config = GrammarConfig::new(name, grammar.into(), Vec::new(), highlights, "", "");
        LanguageRegistry::singleton().register(name, &config);
    }
}

pub fn language_of(path: &Path) -> &'static str {
    match path.extension().and_then(|it| it.to_str()) {
        Some("tex" | "sty" | "cls" | "ltx") => "latex",
        Some("typ") => "typst",
        Some("bib") => "bibtex",
        _ => "text",
    }
}
