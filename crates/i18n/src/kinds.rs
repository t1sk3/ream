//! Which text of the interface something on screen was made from, for a
//! report that may not say what was filled in.

use std::sync::LazyLock;

use crate::{catalog, po};

/// Every text of the interface in English, from the template for
/// translators: the singular, and the plural if it has one.
static TEXTS: LazyLock<Vec<Vec<String>>> =
    LazyLock::new(|| po::english(include_str!("../po/ream.pot")));

/// The English text that `shown` was made from, with its places still
/// empty, such as "Added to {file}". `None` if no text fits. Nothing of
/// `shown` itself is in the answer.
pub fn kind_of(shown: &str) -> Option<&'static str> {
    let catalog = catalog();
    let fitting = TEXTS.iter().filter_map(|forms| {
        let translated = catalog.and_then(|it| it.forms(&forms[0]));
        let score = (forms.iter().chain(translated.into_iter().flatten()))
            .filter_map(|it| fit(it, shown))
            .max()?;
        Some((score, forms[0].as_str()))
    });
    // The one with the most words of its own says the most.
    fitting.max_by_key(|it| it.0).map(|it| it.1)
}

/// How many letters `template` itself has in `shown`, if it can have made it.
fn fit(template: &str, shown: &str) -> Option<usize> {
    let parts = literals(template);
    let letters: usize = parts
        .iter()
        .flat_map(|it| it.chars())
        .filter(|it| it.is_alphabetic())
        .count();
    // Such as "{done} / {total}", which fits too much to mean anything.
    if letters < 4 {
        return None;
    }
    let (first, others) = parts.split_first()?;
    let mut rest = shown.strip_prefix(first)?;
    let Some((last, middle)) = others.split_last() else {
        return rest.is_empty().then_some(letters);
    };
    for part in middle {
        rest = &rest[rest.find(part)? + part.len()..];
    }
    rest.ends_with(last).then_some(letters)
}

/// The text between the `{name}` places.
fn literals(template: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut from = 0;
    while let Some(open) = template[from..].find('{').map(|it| from + it) {
        from = open + 1;
        let Some(close) = template[from..].find('}').map(|it| from + it) else {
            break;
        };
        let name = &template[from..close];
        if !name.is_empty() && name.chars().all(|it| it.is_alphanumeric() || it == '_') {
            parts.push(&template[start..open]);
            start = close + 1;
            from = start;
        }
    }
    parts.push(&template[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_known_without_its_values() {
        assert_eq!(kind_of("Added to zebra.bib"), Some("Added to {file}"));
        assert_eq!(kind_of("No problems"), Some("No problems"));
        assert_eq!(kind_of("zebra crossing the road"), None);
        assert_eq!(kind_of(""), None);
    }

    #[test]
    fn places_split_a_text() {
        assert_eq!(literals("Get {program} {version}"), ["Get ", " ", ""]);
        assert_eq!(literals("a {} b { c"), ["a {} b { c"]);
        assert_eq!(fit("From {a} to {b}", "From x to y"), Some(6));
        assert_eq!(fit("From {a} to {b}", "From x"), None);
        assert_eq!(fit("{a} / {b}", "1 / 2"), None);
    }
}
