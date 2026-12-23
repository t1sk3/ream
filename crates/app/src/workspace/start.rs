//! What the start page remembers between frames.

use std::time::{SystemTime, UNIX_EPOCH};

const KEYS: [&str; 10] = [
    "up", "up", "down", "down", "left", "right", "left", "right", "b", "a",
];

#[derive(Default)]
pub(super) struct StartPage {
    clicks: u32,
    /// How often the logo went around.
    pub turns: usize,
    keys: Vec<String>,
    pub typewriter: bool,
}

impl StartPage {
    /// Every seventh click on the logo turns it around once.
    pub fn click(&mut self) {
        self.clicks += 1;
        if self.clicks == 7 {
            self.clicks = 0;
            self.turns += 1;
        }
    }

    /// Whether the key changed the look.
    pub fn key(&mut self, key: &str) -> bool {
        if key == "escape" && self.typewriter {
            self.typewriter = false;
            return true;
        }
        self.keys.push(key.to_owned());
        if self.keys.len() > KEYS.len() {
            self.keys.remove(0);
        }
        if !self.typewriter && self.keys == KEYS {
            self.keys.clear();
            self.typewriter = true;
            return true;
        }
        false
    }
}

/// A line for the day that Ream 1.0 came out, on that day of each year.
pub(super) fn day_note((year, month, day): (i64, u32, u32)) -> Option<String> {
    if (month, day) != (12, 21) || year < 2026 {
        return None;
    }
    Some(match year - 2026 {
        0 => tr!("Ream 1.0 came out today.").into(),
        age => trn!(
            age,
            "Happy birthday, Ream! {n} year old today.",
            "Happy birthday, Ream! {n} years old today."
        ),
    })
}

/// The date in UTC as year, month and day.
pub(super) fn today() -> (i64, u32, u32) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |it| it.as_secs());
    date_of((seconds / 86_400) as i64)
}

/// From days since 1970, after Howard Hinnant's `civil_from_days`.
fn date_of(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A whole document of exactly one ream of paper.
pub(super) fn is_full_ream(before: Option<usize>, pages: usize) -> bool {
    pages == 500 && before != Some(500)
}

/// The page margin of new documents, the same in both languages: narrower
/// than either default, for more room to write.
pub const MARGIN: &str = "2cm";

/// The start of a new Typst document: A4, as in LaTeX, and the same margin.
pub fn typst_document() -> String {
    format!("#set page(paper: \"a4\", margin: {MARGIN})\n\n")
}

/// A LaTeX document to start from, and where the caret goes in it: below the
/// first heading.
pub fn latex_document(author: &str) -> (String, usize) {
    let before = format!(
        "\\documentclass[a4paper]{{article}}\n\\usepackage[margin={MARGIN}]{{geometry}}\n\\usepackage{{amsmath}}\n\\usepackage{{graphicx}}\n\\usepackage{{hyperref}}\n\n\\title{{{title}}}\n\\author{{{author}}}\n\\date{{\\today}}\n\n\\begin{{document}}\n\\maketitle\n\n\\section{{{introduction}}}\n",
        title = tr!("Untitled"),
        introduction = tr!("Introduction"),
        author = escape_latex(author),
    );
    let caret = before.len();
    (format!("{before}\n\n\\end{{document}}\n"), caret)
}

/// Signs that mean something to LaTeX, in a name.
fn escape_latex(text: &str) -> String {
    let mut escaped = String::new();
    for sign in text.chars() {
        match sign {
            '\\' => escaped.push_str("\\textbackslash{}"),
            '~' => escaped.push_str("\\textasciitilde{}"),
            '^' => escaped.push_str("\\textasciicircum{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                escaped.push('\\');
                escaped.push(sign);
            }
            _ => escaped.push(sign),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latex_documents_start_below_the_heading() {
        let (text, caret) = latex_document("Ada & 50% of #1_{x}");
        assert!(text.starts_with(
            "\\documentclass[a4paper]{article}\n\\usepackage[margin=2cm]{geometry}\n"
        ));
        assert!(text.contains("\\author{Ada \\& 50\\% of \\#1\\_\\{x\\}}"));
        assert!(text[..caret].ends_with("\\section{Introduction}\n"));
        assert!(text[caret..].starts_with("\n\n\\end{document}"));
        assert!(latex_document("").0.contains("\\author{}"));
    }

    #[test]
    fn dates_are_counted_from_1970() {
        assert_eq!(date_of(0), (1970, 1, 1));
        assert_eq!(date_of(11_016), (2000, 2, 29));
        assert_eq!(date_of(20_808), (2026, 12, 21));
        assert_eq!(date_of(20_819), (2027, 1, 1));
    }

    #[test]
    fn some_days_and_some_sizes_are_special() {
        assert_eq!(
            day_note((2026, 12, 21)).unwrap(),
            "Ream 1.0 came out today."
        );
        assert!(day_note((2028, 12, 21)).unwrap().contains("2 years"));
        assert_eq!(day_note((2027, 12, 22)), None);
        assert!(is_full_ream(Some(499), 500));
        assert!(is_full_ream(None, 500));
        assert!(!is_full_ream(Some(500), 500));
        assert!(!is_full_ream(Some(500), 501));
    }

    #[test]
    fn the_start_page_listens() {
        let mut page = StartPage::default();
        for _ in 0..6 {
            page.click();
        }
        assert_eq!(page.turns, 0);
        page.click();
        assert_eq!(page.turns, 1);
        assert!(!page.key("up"));
        for key in KEYS {
            page.key(key);
        }
        assert!(page.typewriter);
        assert!(page.key("escape"));
        assert!(!page.typewriter);
    }
}
