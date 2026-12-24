# Translating Ream

Ream is written in English, and every text of its interface can be translated. A translation is one file, such as `nl.po` for Dutch, in the folder `crates/i18n/po`. It is built into Ream, so nothing needs installing.

## Starting a translation

1. Copy `crates/i18n/po/ream.pot` to `crates/i18n/po/` with the code of your language as its name: `nl.po`, `de.po`, or `pt_BR.po` for Portuguese as in Brazil.
2. Open it in a program for translations, such as [Poedit](https://poedit.net), which is free. Poedit asks for the language and fills in the header, including how your language makes plurals. Weblate and Lokalize work too, as do other programs for `.po` files.
3. Translate as much as you like. What you leave empty shows in English.
4. The first text, "English", is special: write the name of your language there, in your language, such as "Nederlands". The settings show that name.
5. The second, "1,234.5", is special too: write that number as your language does, such as "1.234,5" or "1 234,5". Ream writes all numbers that way, in word counts, sizes and the like.

To try it, build Ream (see [building Ream](building.md)) and start it. It follows the language of the system. To choose another one, use *Language of Ream* in the settings, which appears as soon as there is a translation; menus and windows change at once.

## Places and plurals

Some texts have places in braces, such as `Cannot open {file}: {error}`. Ream puts something in there, so keep every place, with its name unchanged; their order may change. A test checks this, so a mistake shows up before a release.

Texts that depend on a number come in a singular and a plural, such as `{n} file` and `{n} files`. Poedit shows as many forms as your language needs, from the plural rule in the header.

Programs and names stay as they are: LaTeX, Typst, Git, Tectonic, Zotero and Ream itself.

A few texts, such as "Search..." and "Please select", come from the library that draws buttons, lists and fields. Ream gives that library your translation of them, so translate them like the rest; the template lists them under `crates/app/src/component_texts.rs`.

## When Ream changes

The template `ream.pot` holds every text of the current code. To bring a translation up to date, open it in Poedit and choose *Translation → Update from POT File…* with the new template. Changed texts are then marked as fuzzy, which means they need a look; Ream shows them in English until the mark is removed.

## For developers

Write every text of the interface inside `tr!`, and name the values that go into it:

```rust
let status = tr!("Cannot open {file}: {error}", file = path.display(), error = error);
```

Use `trn!` for texts with a number, so that each language can use its own plurals:

```rust
let label = trn!(count, "{n} file", "{n} files");
```

Use `tr_mark!` where a text cannot be translated yet, as in a constant, and `ream_i18n::text` where it is shown. Texts that go to another computer or to an AI agent stay in English. Numbers shown to the user go through `ream_i18n::number` or `ream_i18n::decimal`, and the `{n}` of `trn!` already does.

After changing texts, run this to write the template anew:

```sh
REAM_UPDATE_TEMPLATE=1 cargo test -p ream-i18n --test template
```

Without it, the same test fails when the template is out of date.
