//! Other versions of the tools than the one Ream brings or recommends, and
//! the versions that a project is bound to.

use std::{collections::BTreeMap, env::consts, fs, io, path::Path};

use anyhow::{Context as _, Result, bail};
use semver::Version;
use serde::Deserialize;
use toml_edit::{DocumentMut, Item, Table, value};

use crate::{Tool, http};

/// In the folder of a project. Meant to be shared along with its files.
pub const PROJECT_FILE: &str = "ream.toml";

/// One version of a tool for this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tool: Tool,
    pub version: Version,
    pub(crate) url: String,
    /// Bytes to download.
    pub size: u64,
    /// Missing for versions from before mid-2025.
    pub(crate) sha256: Option<String>,
}

impl Release {
    /// Whether a damaged download would be noticed.
    pub fn is_checked(&self) -> bool {
        self.sha256.is_some()
    }
}

#[derive(Deserialize)]
struct Published {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// `sha256:` and the checksum.
    digest: Option<String>,
    browser_download_url: String,
}

impl Tool {
    /// Those that a project can ask for in a certain version.
    pub const FOR_PROJECTS: [Self; 4] = [Self::Typst, Self::Tectonic, Self::Tinymist, Self::Texlab];

    /// Where it is developed on GitHub.
    fn repository(self) -> Option<&'static str> {
        match self {
            Self::Typst => Some("typst/typst"),
            Self::Tectonic => Some("tectonic-typesetting/tectonic"),
            Self::Tinymist => Some("Myriad-Dreamin/tinymist"),
            Self::Texlab => Some("latex-lsp/texlab"),
            Self::Uv => Some("astral-sh/uv"),
            Self::Biber | Self::Node => None,
        }
    }

    fn tag_start(self) -> &'static str {
        match self {
            Self::Tectonic => "tectonic@",
            Self::Uv => "",
            _ => "v",
        }
    }

    /// The name of the file with the program for this kind of computer.
    pub(crate) fn asset_name(self, version: &Version, os: &str, arch: &str) -> Option<String> {
        if self == Self::Typst {
            let (system, ending) = match os {
                "linux" => ("unknown-linux-musl", "tar.xz"),
                "macos" => ("apple-darwin", "tar.xz"),
                "windows" => ("pc-windows-msvc", "zip"),
                _ => return None,
            };
            return Some(format!("typst-{arch}-{system}.{ending}"));
        }
        // Named like the one that Ream knows.
        let known = self.download(os, arch)?.url.rsplit('/').next()?;
        Some(known.replace(self.version(), &version.to_string()))
    }

    /// What is published, newest first. Asks GitHub.
    pub fn releases(self) -> Result<Vec<Release>> {
        // Lists of tinymist are long, and Tectonic publishes its parts as well.
        let count = if self == Self::Tectonic { 100 } else { 20 };
        let published = ask(self, &format!("releases?per_page={count}"))?;
        let published: Vec<Published> = serde_json::from_str(&published)?;
        let mut releases: Vec<_> = published
            .into_iter()
            .filter(|it| !it.draft && !it.prerelease)
            .filter_map(|it| self.read_release(it))
            .collect();
        releases.sort_by(|a, b| b.version.cmp(&a.version));
        Ok(releases)
    }

    /// A certain version. Asks GitHub unless Ream knows it.
    pub fn release(self, version: &Version) -> Result<Release> {
        if let Some(recommended) = self.recommended()
            && recommended.version == *version
        {
            return Ok(recommended);
        }
        let tag = format!("{}{version}", self.tag_start()).replace('@', "%40");
        let published = ask(self, &format!("releases/tags/{tag}"))
            .with_context(|| format!("looking for {} {version}", self.name()))?;
        self.read_release(serde_json::from_str(&published)?)
            .with_context(|| format!("there is no {} {version} for this computer", self.name()))
    }

    fn read_release(self, published: Published) -> Option<Release> {
        let version = published.tag_name.strip_prefix(self.tag_start())?;
        let version = Version::parse(version).ok()?;
        let name = self.asset_name(&version, consts::OS, consts::ARCH)?;
        let asset = published.assets.into_iter().find(|it| it.name == name)?;
        let home = format!("https://github.com/{}/releases/", self.repository()?);
        let sha256 = asset
            .digest
            .and_then(|it| Some(it.strip_prefix("sha256:")?.to_string()));
        asset
            .browser_download_url
            .starts_with(&home)
            .then_some(Release {
                tool: self,
                version,
                url: asset.browser_download_url,
                size: asset.size,
                sha256,
            })
    }
}

fn ask(tool: Tool, what: &str) -> Result<String> {
    let repository = tool.repository().context("it is not on GitHub")?;
    let url = format!("https://api.github.com/repos/{repository}/{what}");
    let response = http()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "ream")
        .call();
    match response {
        Ok(mut response) => {
            let body = response.body_mut().with_config().limit(60_000_000);
            Ok(body.read_to_string()?)
        }
        Err(ureq::Error::StatusCode(404)) => bail!("it was never published"),
        Err(ureq::Error::StatusCode(403 | 429)) => {
            bail!("GitHub answers only a few questions per hour; try again later")
        }
        Err(error) => Err(error).context("asking GitHub"),
    }
}

/// The versions that a project is bound to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Versions(BTreeMap<Tool, Version>);

impl Versions {
    pub fn get(&self, tool: Tool) -> Option<&Version> {
        self.0.get(&tool)
    }

    /// Reads the project file, which need not exist.
    pub fn read(folder: &Path) -> Result<Self> {
        let Some(text) = read(folder)? else {
            return Ok(Self::default());
        };
        Self::parse(&text).with_context(|| format!("reading {PROJECT_FILE}"))
    }

    fn parse(text: &str) -> Result<Self> {
        let document: DocumentMut = text.parse()?;
        let mut versions = BTreeMap::new();
        for tool in Tool::FOR_PROJECTS {
            let found = document.get("versions").and_then(|it| it.get(tool.name()));
            if let Some(found) = found {
                // This becomes the name of a folder, so it must be a version.
                let version = found.as_str().and_then(|it| Version::parse(it).ok());
                let version = version
                    .with_context(|| format!("{} needs a version like \"1.2.3\"", tool.name()))?;
                versions.insert(tool, version);
            }
        }
        Ok(Self(versions))
    }

    /// Changes one version in the project file and keeps the rest of it.
    pub fn set(folder: &Path, tool: Tool, version: Option<&Version>) -> Result<()> {
        let old = read(folder)?;
        let new = with_version(old.as_deref().unwrap_or_default(), tool, version)?;
        let file = folder.join(PROJECT_FILE);
        if new.trim().is_empty() {
            return match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            };
        }
        Ok(fs::write(file, new)?)
    }
}

fn read(folder: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(folder.join(PROJECT_FILE)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn with_version(text: &str, tool: Tool, version: Option<&Version>) -> Result<String> {
    let mut document: DocumentMut = text
        .parse()
        .with_context(|| format!("reading {PROJECT_FILE}"))?;
    let versions = document
        .entry("versions")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .with_context(|| format!("\"versions\" in {PROJECT_FILE} is not a table"))?;
    match version {
        Some(version) => {
            versions.insert(tool.name(), value(version.to_string()));
        }
        None => {
            versions.remove(tool.name());
        }
    }
    if versions.is_empty() {
        document.remove("versions");
    }
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn projects_keep_their_versions() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Versions::read(folder.path()).unwrap(), Versions::default());
        let file = folder.path().join(PROJECT_FILE);
        Versions::set(folder.path(), Tool::Typst, None).unwrap();
        assert!(!file.exists());
        let old = version("0.14.2");
        Versions::set(folder.path(), Tool::Typst, Some(&old)).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text, "[versions]\ntypst = \"0.14.2\"\n");
        let versions = Versions::read(folder.path()).unwrap();
        assert_eq!(versions.get(Tool::Typst), Some(&old));
        assert_eq!(versions.get(Tool::Texlab), None);
        Versions::set(folder.path(), Tool::Typst, None).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn the_rest_of_the_project_file_stays() {
        let text = "# ours\nname = \"x\" # y\n\n[versions]\ntexlab = \"5.0.0\"\n";
        let new = with_version(text, Tool::Tectonic, Some(&version("0.16.9"))).unwrap();
        assert_eq!(new, format!("{text}tectonic = \"0.16.9\"\n"));
        let new = with_version(text, Tool::Texlab, None).unwrap();
        assert_eq!(new, "# ours\nname = \"x\" # y\n");
    }

    #[test]
    fn refuses_what_is_no_version() {
        for bad in ["\"../../evil\"", "\"1.2\"", "3", "\"\""] {
            let text = format!("[versions]\ntypst = {bad}\n");
            assert!(Versions::parse(&text).is_err(), "{bad}");
        }
        assert!(Versions::parse("[versions").is_err());
        assert!(Versions::parse("versions = 3").is_ok());
        assert!(with_version("versions = 3", Tool::Typst, None).is_err());
    }

    #[test]
    fn finds_the_program_for_this_computer() {
        let name = Tool::Typst.asset_name(&version("0.14.2"), consts::OS, consts::ARCH);
        let Some(name) = name else { return };
        let published = |url: &str| Published {
            tag_name: "v0.14.2".into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: name.clone(),
                size: 5,
                digest: Some("sha256:abc".into()),
                browser_download_url: url.into(),
            }],
        };
        let home = "https://github.com/typst/typst/releases/download/v0.14.2/x";
        let release = Tool::Typst.read_release(published(home)).unwrap();
        assert_eq!(release.version, version("0.14.2"));
        assert_eq!(release.sha256.as_deref(), Some("abc"));
        let elsewhere = published("https://example.org/typst");
        assert_eq!(Tool::Typst.read_release(elsewhere), None);
        assert_eq!(
            Tool::Tectonic
                .asset_name(&version("0.16.9"), "linux", "x86_64")
                .unwrap(),
            "tectonic-0.16.9-x86_64-unknown-linux-musl.tar.gz"
        );
    }

    #[test]
    fn knows_which_typst_is_built_in() {
        let lock = include_str!("../../../Cargo.lock").replace("\r\n", "\n");
        let entry = format!("name = \"typst\"\nversion = \"{}\"", Tool::Typst.version());
        assert!(lock.contains(&entry));
    }
}
