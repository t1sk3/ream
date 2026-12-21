//! The packages of Typst Universe, to choose from.

use std::{
    collections::HashMap,
    fs,
    io::Read as _,
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::{Context as _, Result};
use ream_toolchain::{Tool, Version, open_url};
use serde::Deserialize;

use crate::packages::Packages;

const INDEX: &str = "https://packages.typst.org/preview/index.json";

/// Much more than the list has.
const MAX_SIZE: u64 = 200_000_000;

const FRESH_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The newest version of a package that fits.
#[derive(Debug, Clone, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: Version,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    /// The oldest Typst that it works with.
    #[serde(default, deserialize_with = "lenient_version")]
    compiler: Option<Version>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    categories: Vec<String>,
    /// Present if it can start a new project.
    template: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "updatedAt")]
    updated: u64,
}

fn lenient_version<'de, D: serde::Deserializer<'de>>(
    source: D,
) -> Result<Option<Version>, D::Error> {
    let text = Option::<String>::deserialize(source)?;
    Ok(text.and_then(|it| Version::parse(&it).ok()))
}

impl Package {
    pub fn is_template(&self) -> bool {
        self.template.is_some()
    }

    /// `@preview/cetz:0.4.2`
    pub fn spec(&self) -> String {
        format!("@preview/{}:{}", self.name, self.version)
    }

    /// Whether it works without the internet.
    pub fn is_here(&self) -> bool {
        self.spec()
            .parse()
            .is_ok_and(|spec| Packages::shared().is_here(&spec))
    }

    pub fn page(&self) -> String {
        format!("https://typst.app/universe/package/{}", self.name)
    }
}

pub struct Catalog {
    /// Recently updated ones first.
    packages: Vec<Package>,
    /// Why this is an older list, if it is.
    pub problem: Option<String>,
}

impl Catalog {
    /// Gets the list, or uses the one in `file` if that is recent or there is
    /// no connection. `typst` is the version that is used, if not our own.
    pub fn load(file: &Path, typst: Option<&Version>) -> Result<Self> {
        let age = fs::metadata(file)
            .and_then(|it| it.modified())
            .ok()
            .and_then(|it| SystemTime::now().duration_since(it).ok());
        let mut problem = None;
        if age.is_none_or(|age| age > FRESH_FOR)
            && let Err(error) = download(file)
        {
            if age.is_none() {
                return Err(error);
            }
            problem = Some(tr!(
                "This list may be old: {error}",
                error = format!("{:#}", error)
            ));
        }
        let text = fs::read(file)?;
        let own = Version::parse(Tool::Typst.version())?;
        let packages = read(&text, typst.unwrap_or(&own)).inspect_err(|_| {
            // So that the next attempt gets a new one.
            fs::remove_file(file).ok();
        })?;
        Ok(Self { packages, problem })
    }

    /// Those that have all words, best first.
    pub fn search(&self, words: &str) -> Vec<&Package> {
        let words = words.to_lowercase();
        let words: Vec<_> = words.split_whitespace().collect();
        let mut found: Vec<_> = self
            .packages
            .iter()
            .filter_map(|package| Some((rank(package, &words)?, package)))
            .collect();
        // Keeps the order of those with the same rank.
        found.sort_by_key(|it| it.0);
        found.into_iter().map(|it| it.1).collect()
    }
}

/// Less is better. `None` if a word is missing.
fn rank(package: &Package, words: &[&str]) -> Option<u32> {
    let mut rank = 0;
    for word in words {
        let has = |text: &String| text.to_lowercase().contains(word);
        rank += if package.name == *word {
            0
        } else if package.name.starts_with(word) {
            1
        } else if package.name.contains(word) {
            2
        } else if package.keywords.iter().chain(&package.categories).any(has) {
            3
        } else if has(&package.description) {
            4
        } else {
            return None;
        };
    }
    Some(rank)
}

fn download(file: &Path) -> Result<()> {
    let (_, source) = open_url(INDEX).context("asking Typst Universe")?;
    let folder = file.parent().context("no place for the list")?;
    fs::create_dir_all(folder)?;
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    std::io::copy(&mut source.take(MAX_SIZE), &mut new).context("asking Typst Universe")?;
    new.persist(file)?;
    Ok(())
}

fn read(text: &[u8], typst: &Version) -> Result<Vec<Package>> {
    // One odd entry must not hide the others.
    let entries: Vec<serde_json::Value> = serde_json::from_slice(text)?;
    let mut newest: HashMap<String, Package> = HashMap::new();
    for entry in entries {
        let Ok(package) = serde_json::from_value::<Package>(entry) else {
            continue;
        };
        let fits = package.compiler.as_ref().is_none_or(|it| it <= typst);
        let known = newest.get(&package.name);
        if fits && known.is_none_or(|it| it.version < package.version) {
            newest.insert(package.name.clone(), package);
        }
    }
    let mut packages: Vec<_> = newest.into_values().collect();
    packages.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.name.cmp(&b.name)));
    Ok(packages)
}

/// Adds an import to the others at the top of a document, or changes the
/// version of one that is there. `None` if nothing has to change.
pub fn with_import(text: &str, package: &Package) -> Option<String> {
    let spec = package.spec();
    let any_version = format!("@preview/{}:", package.name);
    if let Some(start) = text.find(&any_version) {
        let version = start + any_version.len();
        let end = text[version..]
            .find(|it: char| !it.is_ascii_alphanumeric() && it != '.' && it != '-')
            .map_or(text.len(), |it| version + it);
        let new = format!("{}{spec}{}", &text[..start], &text[end..]);
        return (new != text).then_some(new);
    }
    let (before, after) = text.split_at(end_of_imports(text));
    let gap = if before.is_empty() && !after.is_empty() {
        "\n"
    } else {
        ""
    };
    let before = with_line_end(before);
    Some(format!("{before}#import \"{spec}\": *\n{gap}{after}"))
}

pub(crate) fn with_line_end(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

/// Where the imports at the top of a document end.
pub(crate) fn end_of_imports(text: &str) -> usize {
    let mut position = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        offset += line.len();
        let line = line.trim();
        // An import over several lines is left whole, with the new one above.
        if line.starts_with("#import") && !line.ends_with(['(', ',']) {
            position = offset;
        } else if !line.is_empty() && !line.starts_with("//") {
            break;
        }
    }
    position
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packages(typst: &str) -> Vec<Package> {
        let index = r#"[
            {"name": "plot", "version": "0.9.0", "description": "Draws", "updatedAt": 1},
            {"name": "plot", "version": "0.10.0", "compiler": "0.14.0", "updatedAt": 5},
            {"name": "plot", "version": "0.11.0", "compiler": "0.99.0", "updatedAt": 9},
            {"name": "odd", "version": 3},
            {"name": "thesis", "version": "1.0.0", "description": "A plot of land",
             "template": {"path": "x"}, "keywords": ["University"], "updatedAt": 7}
        ]"#;
        read(index.as_bytes(), &Version::parse(typst).unwrap()).unwrap()
    }

    #[test]
    fn offers_the_newest_version_that_fits() {
        let specs = |typst| -> Vec<_> { packages(typst).iter().map(Package::spec).collect() };
        assert_eq!(
            specs("0.15.1"),
            ["@preview/thesis:1.0.0", "@preview/plot:0.10.0"]
        );
        assert_eq!(
            specs("0.13.0"),
            ["@preview/thesis:1.0.0", "@preview/plot:0.9.0"]
        );
    }

    #[test]
    fn searches_names_first() {
        let catalog = Catalog {
            packages: packages("0.13.0"),
            problem: None,
        };
        let search = |words| -> Vec<_> {
            let found = catalog.search(words);
            found.iter().map(|it| it.name.as_str()).collect()
        };
        assert_eq!(search("plot"), ["plot", "thesis"]);
        assert_eq!(search("university land"), ["thesis"]);
        assert_eq!(search("nothing"), [""; 0]);
        assert_eq!(search("").len(), 2);
    }

    #[test]
    fn imports_go_below_the_others() {
        let plot = &packages("0.15.1")[1];
        let add = |text: &str| with_import(text, plot);
        let import = "#import \"@preview/plot:0.10.0\": *\n";
        assert_eq!(add("").unwrap(), import);
        assert_eq!(add("= Title\n").unwrap(), format!("{import}\n= Title\n"));
        let others = "// Hi\n#import \"a.typ\": x\n";
        assert_eq!(
            add(&format!("{others}\n= Title")).unwrap(),
            format!("{others}{import}\n= Title")
        );
        assert_eq!(
            add("#import \"a.typ\"").unwrap(),
            format!("#import \"a.typ\"\n{import}")
        );
        // The name may only be changed as a whole, and what is imported stays.
        let old = "#import \"@preview/plot:0.9.0\": draw\n";
        assert_eq!(add(old).unwrap(), old.replace("0.9.0", "0.10.0"));
        assert_eq!(add(import), None);
    }
}
