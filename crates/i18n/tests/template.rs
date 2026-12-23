//! The template that translators start from, `po/ream.pot`, made from every
//! `tr!` and `trn!` in the code. Run with `REAM_UPDATE_TEMPLATE=1` to write
//! it anew after changing texts.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use syn::{
    Expr, Lit, Macro, Token,
    parse::{Parse, ParseStream, Parser as _},
    punctuated::Punctuated,
    visit::Visit,
};

#[derive(Debug, Default)]
struct Message {
    plural: Option<String>,
    files: BTreeSet<String>,
}

#[derive(Default)]
struct Collector {
    file: String,
    /// In the order of first appearance, by file.
    order: Vec<String>,
    messages: BTreeMap<String, Message>,
    problems: Vec<String>,
}

/// What a `tr!` or `trn!` gets: texts, then `name = value`.
struct Arguments(Punctuated<Expr, Token![,]>);

impl Parse for Arguments {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(Self(Punctuated::parse_terminated(input)?))
    }
}

fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

/// The `{name}` places of a text.
fn places(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        if let Some(end) = rest.find('}') {
            let name = &rest[..end];
            if !name.is_empty() && name.chars().all(|it| it.is_alphanumeric() || it == '_') {
                found.insert(name.to_owned());
            }
        }
    }
    found
}

impl Collector {
    fn add(&mut self, text: String, plural: Option<String>, names: BTreeSet<String>) {
        let mut wanted = places(&text);
        if let Some(plural) = &plural {
            wanted.extend(places(plural));
        }
        // A plural may show its number in another way than at `{n}`.
        let mut names = names;
        if plural.is_some() && !wanted.contains("n") {
            names.remove("n");
        }
        // Without values, braces are part of the text, as in LaTeX.
        if !names.is_empty() && wanted != names {
            self.problems.push(format!(
                "{}: {text:?} has the places {wanted:?} but gets {names:?}",
                self.file
            ));
        }
        if !self.messages.contains_key(&text) {
            self.order.push(text.clone());
        }
        let message = self.messages.entry(text.clone()).or_default();
        if message.plural.is_some() && plural.is_some() && message.plural != plural {
            self.problems.push(format!(
                "{text:?} has two plurals: {:?} and {plural:?}",
                message.plural
            ));
        }
        if plural.is_some() {
            message.plural = plural;
        }
        message.files.insert(self.file.clone());
    }

    fn read(&mut self, mac: &Macro) -> bool {
        let Some(name) = mac.path.segments.last().map(|it| it.ident.to_string()) else {
            return false;
        };
        if !["tr", "trn", "tr_mark"].contains(&name.as_str()) {
            return false;
        }
        let Ok(arguments) = Arguments::parse.parse2(mac.tokens.clone()) else {
            self.problems
                .push(format!("{}: cannot read {name}!", self.file));
            return true;
        };
        let arguments: Vec<_> = arguments.0.into_iter().collect();
        let skip = usize::from(name == "trn");
        let mut names = BTreeSet::new();
        if name == "trn" {
            names.insert("n".to_owned());
        }
        for argument in arguments.iter().skip(skip) {
            if let Expr::Assign(assign) = argument
                && let Expr::Path(path) = &*assign.left
                && let Some(ident) = path.path.get_ident()
            {
                names.insert(ident.to_string());
            }
        }
        let text = arguments.get(skip).and_then(literal);
        let plural = (name == "trn").then(|| arguments.get(2).and_then(literal));
        match (text, plural) {
            (Some(text), None) => self.add(text, None, names),
            (Some(text), Some(Some(plural))) => self.add(text, Some(plural), names),
            _ => self.problems.push(format!(
                "{}: {name}! needs its texts written out, not made",
                self.file
            )),
        }
        true
    }
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_macro(&mut self, mac: &'ast Macro) {
        if self.read(mac) {
            return;
        }
        // Such as `format!` and `vec!`, which may have texts inside.
        if let Ok(arguments) = Arguments::parse.parse2(mac.tokens.clone()) {
            for expr in &arguments.0 {
                self.visit_expr(expr);
            }
        }
    }

    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if module.ident != "tests" {
            syn::visit::visit_item_mod(self, module);
        }
    }
}

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|it| it == "rs")
            && path.file_name().is_some_and(|it| it != "tests.rs")
        {
            files.push(path);
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn collect() -> Collector {
    let root = root();
    let mut files = Vec::new();
    for krate in fs::read_dir(root.join("crates")).unwrap().flatten() {
        rust_files(&krate.path().join("src"), &mut files);
    }
    files.sort();
    let mut collector = Collector::default();
    for file in files {
        let relative = file.strip_prefix(&root).unwrap();
        collector.file = relative.to_string_lossy().replace('\\', "/");
        let source = fs::read_to_string(&file).unwrap();
        // The crate that defines the macros.
        if collector.file.starts_with("crates/i18n/") {
            continue;
        }
        let parsed = syn::parse_file(&source).unwrap();
        collector.visit_file(&parsed);
    }
    collector
}

fn quote(text: &str) -> String {
    let escaped = |it: &str| {
        it.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
    };
    if !text.contains('\n') || text.trim_end_matches('\n').find('\n').is_none() {
        return format!("\"{}\"", escaped(text));
    }
    let mut lines = String::from("\"\"");
    for line in text.split_inclusive('\n') {
        lines += &format!("\n\"{}\"", escaped(line));
    }
    lines
}

fn template(collector: &Collector) -> String {
    let mut pot = String::from(
        "# The texts of Ream, for translating. Made by `crates/i18n/tests/template.rs`\n\
         # from the code: do not change it by hand. docs/translating.md explains how\n\
         # to start a translation from it.\n\
         msgid \"\"\n\
         msgstr \"\"\n\
         \"Project-Id-Version: Ream\\n\"\n\
         \"Language: \\n\"\n\
         \"MIME-Version: 1.0\\n\"\n\
         \"Content-Type: text/plain; charset=UTF-8\\n\"\n\
         \"Content-Transfer-Encoding: 8bit\\n\"\n\
         \"Plural-Forms: nplurals=INTEGER; plural=EXPRESSION;\\n\"\n\
         \n\
         #. The name of this language, in this language, such as Nederlands.\n\
         msgid \"English\"\n\
         msgstr \"\"\n\
         \n\
         #. This number as your language writes it, such as 1.234,5 or 1 234,5.\n\
         #. Ream writes every number the same way.\n\
         msgid \"1,234.5\"\n\
         msgstr \"\"\n",
    );
    for text in &collector.order {
        let message = &collector.messages[text];
        pot += "\n";
        let files: Vec<_> = message.files.iter().map(String::as_str).collect();
        if places(text).iter().any(|it| it == "n") && message.plural.is_some() {
            pot += "#. {n} is the number.\n";
        }
        pot += &format!("#: {}\n", files.join(" "));
        if text.contains('{') {
            pot += "#, ream-format\n";
        }
        pot += &format!("msgid {}\n", quote(text));
        match &message.plural {
            Some(plural) => {
                pot += &format!("msgid_plural {}\n", quote(plural));
                pot += "msgstr[0] \"\"\nmsgstr[1] \"\"\n";
            }
            None => pot += "msgstr \"\"\n",
        }
    }
    pot
}

#[test]
fn the_template_has_every_text() {
    let collector = collect();
    assert!(collector.problems.is_empty(), "{:#?}", collector.problems);
    let pot = template(&collector);
    let path = root().join("crates/i18n/po/ream.pot");
    if std::env::var_os("REAM_UPDATE_TEMPLATE").is_some() {
        fs::write(&path, &pot).unwrap();
    }
    let current = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        current == pot,
        "crates/i18n/po/ream.pot is out of date: run \
         `REAM_UPDATE_TEMPLATE=1 cargo test -p ream-i18n --test template`"
    );
}

/// A translation keeps the places of the English text, so that no value
/// goes missing.
#[test]
fn translations_keep_their_places() {
    let collector = collect();
    let folder = root().join("crates/i18n/po");
    let mut problems = Vec::new();
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|it| it != "po") {
            continue;
        }
        let catalog = ream_i18n::Catalog::parse(&fs::read_to_string(&path).unwrap());
        for (text, message) in &collector.messages {
            let mut wanted = places(text);
            if let Some(plural) = &message.plural {
                wanted.extend(places(plural));
            }
            let mut forms = Vec::new();
            match &message.plural {
                None => forms.extend(catalog.text(text)),
                Some(_) => forms.extend((0..200).filter_map(|n| catalog.plural(text, n))),
            }
            for form in forms {
                let found = places(form);
                // A form for exactly one may leave out the number.
                let mut allowed = found.clone();
                if message.plural.is_some() {
                    allowed.insert("n".into());
                }
                if !found.is_subset(&wanted) || !wanted.is_subset(&allowed) {
                    problems.push(format!(
                        "{}: {form:?} has {found:?}, {text:?} has {wanted:?}",
                        path.display()
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
