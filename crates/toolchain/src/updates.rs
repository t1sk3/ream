//! Whether a newer Ream is out. Ream from a package repository is left to
//! its package manager.

use std::path::Path;

use anyhow::{Context as _, Result, bail};
use semver::Version;
use serde::Deserialize;

use crate::http;

const LATEST: &str = "https://api.github.com/repos/t1sk3/ream/releases/latest";

/// A release that is newer than this Ream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newer {
    pub version: Version,
    /// Its page on GitHub, with what changed and the files.
    pub page: String,
    /// Its files, to update with.
    pub assets: Vec<Asset>,
}

/// A file of a release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct Published {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// Asks GitHub for the newest release.
pub fn newer_than(current: &str) -> Result<Option<Newer>> {
    let response = http()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "ream")
        .call();
    let text = match response {
        Ok(mut response) => response
            .body_mut()
            .with_config()
            .limit(1_000_000)
            .read_to_string()?,
        // Before the first release.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => bail!("GitHub is busy"),
        Err(error) => return Err(error).context("asking GitHub"),
    };
    read(&text, current)
}

fn read(text: &str, current: &str) -> Result<Option<Newer>> {
    let published: Published = serde_json::from_str(text)?;
    let current = Version::parse(current)?;
    let tag = published.tag_name.trim_start_matches('v');
    let Ok(version) = Version::parse(tag) else {
        return Ok(None);
    };
    let is_ours = published
        .html_url
        .starts_with("https://github.com/t1sk3/ream/");
    let newer = version > current && is_ours && !published.draft && !published.prerelease;
    Ok(newer.then_some(Newer {
        version,
        page: published.html_url,
        assets: published.assets,
    }))
}

/// Ream from a package repository, which its package manager updates.
/// Ream's own `.rpm` and `.deb` come from no repository, so they hear of
/// new versions as the other downloads do; a package of a distribution
/// is built with `REAM_UPDATED_BY_SYSTEM` set.
pub fn is_updated_by_system(program: &Path) -> bool {
    is_from_repository(program, option_env!("REAM_UPDATED_BY_SYSTEM").is_some())
}

fn is_from_repository(program: &Path, is_built_for_one: bool) -> bool {
    is_built_for_one
        && cfg!(target_os = "linux")
        && program.starts_with("/usr/")
        && !program.starts_with("/usr/local/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/t1sk3/ream/releases/tag/{tag}","draft":false,"prerelease":false,"assets":[]}}"#
        )
    }

    #[test]
    fn only_newer_versions_are_offered() {
        let newer = read(&release("v1.2.0"), "1.1.3").unwrap().unwrap();
        assert_eq!(newer.version, Version::new(1, 2, 0));
        assert!(newer.page.ends_with("/tag/v1.2.0"));
        assert!(newer.assets.is_empty());
        assert_eq!(read(&release("v1.1.3"), "1.1.3").unwrap(), None);
        assert_eq!(read(&release("v1.0.0"), "1.1.3").unwrap(), None);
        assert_eq!(read(&release("nightly"), "1.1.3").unwrap(), None);
        let elsewhere = release("v9.0.0").replace("t1sk3/ream", "someone/else");
        assert_eq!(read(&elsewhere, "1.1.3").unwrap(), None);
    }

    /// Asks the real GitHub. Run with `--ignored` after each release.
    #[test]
    #[ignore = "needs the internet"]
    fn the_real_release_is_found() {
        let newer = newer_than("0.7.0").unwrap().unwrap();
        assert!(newer.version >= Version::new(0, 8, 0));
        assert!(
            newer
                .page
                .starts_with("https://github.com/t1sk3/ream/releases/tag/v")
        );
        assert_eq!(newer_than(&newer.version.to_string()).unwrap(), None);
    }

    #[test]
    fn packages_of_a_repository_are_left_alone() {
        assert_eq!(
            is_from_repository(Path::new("/usr/bin/ream"), true),
            cfg!(target_os = "linux")
        );
        assert!(!is_from_repository(Path::new("/usr/bin/ream"), false));
        assert!(!is_from_repository(Path::new("/usr/local/bin/ream"), true));
        assert!(!is_from_repository(
            Path::new("/home/a/.local/bin/ream"),
            true
        ));
    }
}
