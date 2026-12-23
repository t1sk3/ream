//! The component library has texts of its own, such as "Search..." above
//! the settings, in the languages that it has. Ream lends it its own
//! translations of them, so that they are in every language that Ream is
//! in: translators find them in Ream's template with the rest.

use std::{borrow::Cow, sync::Once};

use rust_i18n::Backend;

/// The library's keys for the texts that Ream shows, with their English.
const TEXTS: &[(&str, &str)] = &[
    ("Select.placeholder", tr_mark!("Please select")),
    ("ComboBox.placeholder", tr_mark!("Please select")),
    ("ComboBox.search_placeholder", tr_mark!("Search...")),
    ("ComboBox.empty", tr_mark!("No results")),
    ("Dialog.ok", tr_mark!("OK")),
    ("Dialog.cancel", tr_mark!("Cancel")),
    ("List.search_placeholder", tr_mark!("Search...")),
    ("Copy", tr_mark!("Copy")),
    ("Input.Decrement", tr_mark!("Decrement")),
    ("Input.Increment", tr_mark!("Increment")),
    ("Input.Replace", tr_mark!("Replace")),
    ("Input.Replace All", tr_mark!("Replace All")),
    ("Input.Whole Word", tr_mark!("Whole Word")),
    ("Input.Clear", tr_mark!("Clear")),
    ("Input.Cut", tr_mark!("Cut")),
    ("Input.Copy", tr_mark!("Copy")),
    ("Input.Paste", tr_mark!("Paste")),
    ("Input.Select All", tr_mark!("Select All")),
    ("Input.No Guesses Found", tr_mark!("No Guesses Found")),
    ("Input.Learn Spelling", tr_mark!("Learn Spelling")),
    ("Input.Go to Definition", tr_mark!("Go to Definition")),
    ("Input.Show Code Actions", tr_mark!("Show Code Actions")),
    ("Input.Show Password", tr_mark!("Show password")),
    ("Input.Hide Password", tr_mark!("Hide password")),
    ("Settings.search_placeholder", tr_mark!("Search...")),
    ("Settings.no_results", tr_mark!("No matching settings")),
    (
        "Settings.no_results_description",
        tr_mark!("Try a different keyword."),
    ),
    ("Settings.Reset All", tr_mark!("Reset All")),
    ("TitleBar.minimize", tr_mark!("Minimize")),
    ("TitleBar.maximize", tr_mark!("Maximize")),
    ("TitleBar.restore", tr_mark!("Restore")),
    ("TitleBar.close", tr_mark!("Close")),
];

/// The library asks for `ream.` and its key.
const NAMESPACE: &str = "ream";

struct Lent;

impl Lent {
    /// The language that the library asks for, as Ream names its own.
    fn is_reams(locale: &str) -> bool {
        ream_i18n::language().is_some_and(|it| it.replace('_', "-") == locale)
    }
}

impl Backend for Lent {
    fn available_locales(&self) -> Vec<Cow<'_, str>> {
        ream_i18n::language()
            .map(|it| vec![Cow::Owned(it.replace('_', "-"))])
            .unwrap_or_default()
    }

    fn translate(&self, locale: &str, key: &str) -> Option<Cow<'_, str>> {
        if !Self::is_reams(locale) {
            return None;
        }
        let key = key.strip_prefix(NAMESPACE)?.strip_prefix('.')?;
        let (_, english) = TEXTS.iter().find(|(it, _)| *it == key)?;
        ream_i18n::translation(english).map(Cow::Borrowed)
    }

    fn messages_for_locale(&self, locale: &str) -> Option<Vec<(Cow<'_, str>, Cow<'_, str>)>> {
        if !Self::is_reams(locale) {
            return None;
        }
        let messages: Vec<_> = TEXTS
            .iter()
            .filter_map(|(key, english)| {
                let text = ream_i18n::translation(english)?;
                Some((
                    Cow::Owned(format!("{NAMESPACE}.{key}")),
                    Cow::Borrowed(text),
                ))
            })
            .collect();
        (!messages.is_empty()).then_some(messages)
    }
}

/// Lends the library Ream's translations, once: they follow the language
/// that Ream is in from then on.
pub fn lend() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| gpui_kit::component::_rust_i18n_extend(&Lent, NAMESPACE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_are_the_librarys() {
        for (key, english) in TEXTS {
            let theirs = gpui_kit::component::_rust_i18n_try_translate("en", key);
            assert_eq!(theirs.as_deref(), Some(*english), "{key}");
        }
    }
}
