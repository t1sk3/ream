//! The Dutch translation, and switching languages while running. In a test
//! file of its own, as the language is the same for the whole program.

use ream_i18n::{decimal, language, languages, number, set_language, text, trn};

#[test]
fn ream_speaks_dutch_and_switches_back() {
    assert!(
        languages()
            .iter()
            .any(|it| it.code == "nl" && it.name == "Nederlands")
    );

    set_language(Some("nl"));
    assert_eq!(language(), Some("nl"));
    assert_eq!(text("File"), "Bestand");
    assert_eq!(number(3456u32), "3.456");
    assert_eq!(decimal(0.26, 1), "0,3");
    assert_eq!(
        trn!(1234, "{all} word", "{all} words", all = number(1234u32)),
        "1.234 woorden"
    );

    // Belgian Dutch gets Dutch too.
    set_language(Some("nl-BE"));
    assert_eq!(text("File"), "Bestand");

    set_language(Some("en"));
    assert_eq!(language(), None);
    assert_eq!(text("File"), "File");
    assert_eq!(number(3456u32), "3,456");
}
