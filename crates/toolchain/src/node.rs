//! Ream's own Node follows the security releases of its line: when one is
//! out that is newer than the downloaded Node, Ream installs the newest
//! release of the same major version, checked with the SHA-256 that
//! nodejs.org publishes beside it.

use anyhow::{Context as _, Result};
use semver::Version;
use serde::Deserialize;

use crate::{Release, Tool, Toolbox, http};

const INDEX: &str = "https://nodejs.org/dist/index.json";

#[derive(Deserialize)]
struct Published {
    version: String,
    #[serde(default)]
    security: bool,
}

/// The newest release of the line of `installed`, if a security release
/// newer than `installed` is among them.
fn newest_after(index: &str, installed: &Version) -> Result<Option<Version>> {
    let published: Vec<Published> = serde_json::from_str(index)?;
    let line: Vec<_> = published
        .iter()
        .filter_map(|it| {
            let version = Version::parse(it.version.strip_prefix('v')?).ok()?;
            (version.major == installed.major && version > *installed && version.pre.is_empty())
                .then_some((version, it.security))
        })
        .collect();
    if !line.iter().any(|(_, security)| *security) {
        return Ok(None);
    }
    Ok(line.into_iter().map(|(it, _)| it).max())
}

/// The SHA-256 of `name` in a `SHASUMS256.txt`.
fn checksum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim() == name && hash.len() == 64).then(|| hash.to_lowercase())
    })
}

fn read(url: &str, limit: u64) -> Result<String> {
    let mut response = http()
        .get(url)
        .header("User-Agent", "ream")
        .call()
        .with_context(|| format!("asking {url}"))?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_string()?)
}

impl Toolbox {
    /// A newer Node for Ream's own, when a security release came out after
    /// it. `None` if Ream has no Node of its own, or it is up to date.
    pub fn node_security_update(&self) -> Result<Option<Release>> {
        let Some(installed) = self.versions(Tool::Node).into_iter().next() else {
            return Ok(None);
        };
        let Some(recommended) = Tool::Node.recommended() else {
            return Ok(None);
        };
        let Some(newest) = newest_after(&read(INDEX, 4_000_000)?, &installed)? else {
            return Ok(None);
        };
        let name = Tool::Node
            .asset_name(&newest, std::env::consts::OS, std::env::consts::ARCH)
            .context("there is no Node for this computer")?;
        let folder = format!("https://nodejs.org/dist/v{newest}/");
        let sums = read(&format!("{folder}SHASUMS256.txt"), 200_000)?;
        let sha256 = checksum(&sums, &name).context("nodejs.org has no checksum for it")?;
        Ok(Some(Release {
            tool: Tool::Node,
            version: newest,
            url: format!("{folder}{name}"),
            // A later release of the line is about as large.
            size: recommended.size.saturating_mul(2),
            sha256: Some(sha256),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"[
        {"version":"v27.0.0","security":false},
        {"version":"v26.16.0","security":false},
        {"version":"v26.15.2","security":true},
        {"version":"v26.15.1","security":false},
        {"version":"v24.9.0","security":true}
    ]"#;

    #[test]
    fn a_security_release_brings_the_newest_of_the_line() {
        let installed = Version::new(26, 15, 1);
        assert_eq!(
            newest_after(INDEX, &installed).unwrap(),
            Some(Version::new(26, 16, 0))
        );
        // Nothing to fix since then.
        assert_eq!(newest_after(INDEX, &Version::new(26, 15, 2)).unwrap(), None);
        // Never another major version.
        assert_eq!(newest_after(INDEX, &Version::new(25, 0, 0)).unwrap(), None);
    }

    #[test]
    fn the_checksum_is_found_by_name() {
        let sums = format!(
            "{}  node-v26.16.0-linux-x64.tar.gz\n{}  node-v26.16.0-linux-x64.tar.xz\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(
            checksum(&sums, "node-v26.16.0-linux-x64.tar.gz"),
            Some("a".repeat(64))
        );
        assert_eq!(checksum(&sums, "node-v26.16.0-win-x64.zip"), None);
    }

    /// Asks the real nodejs.org.
    #[test]
    #[ignore = "needs the internet"]
    fn the_real_index_reads() {
        let index = read(super::INDEX, 4_000_000).unwrap();
        newest_after(&index, &Version::new(26, 0, 0)).unwrap();
        let sums = read("https://nodejs.org/dist/v26.15.1/SHASUMS256.txt", 200_000).unwrap();
        assert!(checksum(&sums, "node-v26.15.1-linux-x64.tar.gz").is_some());
    }
}
