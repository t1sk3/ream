//! Today, as the clock of the user has it, and dates in words.

use chrono::{Datelike as _, Local};

/// Year, month and day.
pub type Date = (i64, u32, u32);

/// In the time zone of the user: late in the evening, UTC may already have the
/// next day.
pub fn today() -> Date {
    let now = Local::now();
    (now.year().into(), now.month(), now.day())
}

/// Such as `2026-09-07`, which sorts by itself.
pub fn sortable((year, month, day): Date) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

/// Such as `7 September 2026`, in the language with this code. English for
/// those without a list of months here.
pub fn in_words((year, month, day): Date, language: &str) -> String {
    let months = match language.split('-').next().unwrap_or_default() {
        "nl" => {
            "januari februari maart april mei juni juli augustus september oktober november december"
        }
        "de" => {
            "Januar Februar März April Mai Juni Juli August September Oktober November Dezember"
        }
        "fr" => {
            "janvier février mars avril mai juin juillet août septembre octobre novembre décembre"
        }
        "es" => {
            "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre"
        }
        "it" => {
            "gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre"
        }
        _ => {
            "January February March April May June July August September October November December"
        }
    };
    let month = months.split(' ').nth(month as usize - 1).unwrap_or("");
    match language.split('-').next().unwrap_or_default() {
        "de" => format!("{day}. {month} {year}"),
        "fr" if day == 1 => format!("1er {month} {year}"),
        "it" if day == 1 => format!("1º {month} {year}"),
        "es" => format!("{day} de {month} de {year}"),
        _ => format!("{day} {month} {year}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_in_the_language_of_the_document() {
        let date = (2026, 3, 1);
        assert_eq!(sortable(date), "2026-03-01");
        for (language, text) in [
            ("en-gb", "1 March 2026"),
            ("nl", "1 maart 2026"),
            ("de", "1. März 2026"),
            ("fr", "1er mars 2026"),
            ("es", "1 de marzo de 2026"),
            ("it", "1º marzo 2026"),
            ("pl", "1 March 2026"),
        ] {
            assert_eq!(in_words(date, language), text);
            assert!(in_words((2026, 12, 31), language).ends_with("2026"));
            assert!(!in_words((2026, 12, 31), language).contains("  "));
        }
    }

    #[test]
    fn today_is_a_day() {
        let (year, month, day) = today();
        assert!(year > 2025 && (1..=12).contains(&month) && (1..=31).contains(&day));
    }
}
