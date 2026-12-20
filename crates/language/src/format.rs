//! Tidies the layout of a document without changing what it says.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use anyhow::{Result, anyhow, bail};
use tex_fmt::args::{Args, OptionArgs};
use typstyle_core::{Config, Typstyle};

/// Keeps the line breaks inside paragraphs: those who work on one document
/// would otherwise change each other's lines all the time.
pub fn format(text: &str, language: &str) -> Result<String> {
    match language {
        "typst" => Typstyle::new(Config::default())
            .format_text(text)
            .render()
            .map_err(|_| anyhow!("the document has errors")),
        "latex" | "bibtex" => format_tex(text, language),
        _ => bail!("only LaTeX, Typst and BibTeX files can be formatted"),
    }
}

fn format_tex(text: &str, language: &str) -> Result<String> {
    let options = OptionArgs {
        wrap: Some(false),
        ..OptionArgs::default()
    };
    // Only its ending matters.
    let file = Path::new(if language == "latex" {
        "a.tex"
    } else {
        "a.bib"
    });
    let work = || tex_fmt::format::format_file(text, file, &Args::from(options), &mut Vec::new());
    // A mistake in it must not end the program.
    let new = catch_unwind(AssertUnwindSafe(work)).map_err(|_| anyhow!("the formatter failed"))?;
    let new = new.replace("\r\n", "\n");
    if !without_spaces(text).eq(without_spaces(&new)) {
        bail!("the formatter would change more than the layout");
    }
    Ok(new)
}

fn without_spaces(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(|it| !it.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_each_language() {
        let latex = "\\begin{document}\nA   long line that stays one, whatever its length may be, \
            because wrapping disturbs others.\n\\begin{itemize}\n\\item a\n\\item b\n\\end{itemize}\n\
            \\begin{verbatim}\n x   y\n\\end{verbatim}\n\\end{document}\n";
        let new = format(latex, "latex").unwrap();
        assert!(new.contains("\n  \\item a\n  \\item b\n"), "{new}");
        assert!(new.contains("\n x   y\n"), "{new}");
        assert_eq!(new.lines().count(), latex.lines().count());
        assert_eq!(format(&new, "latex").unwrap(), new);

        let new = format("#let  f(x)=x+1\n$a  + b$\n", "typst").unwrap();
        assert_eq!(new, "#let f(x) = x + 1\n$a + b$\n");
        assert!(format("#let f(", "typst").is_err());

        let new = format("@book{a,\ntitle = {A},\n}\n", "bibtex").unwrap();
        assert_eq!(new, "@book{a,\n  title = {A},\n}\n");
        assert!(format("a", "text").is_err());
    }
}
