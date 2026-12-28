//! Whether the system gets Ream from Ream's own repository for apt or dnf,
//! so that Ream can say to update it with the system. Only reads files that
//! everyone may read, and asks no package manager, which can be slow or want
//! a password.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Where Ream's repositories are, as in `packaging/publish/repositories.sh`,
/// without how it is asked for.
const ADDRESS: &str = "://t1sk3.github.io/ream/";

/// A package manager that brings new versions of Ream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Apt,
    Dnf,
}

impl PackageManager {
    /// The one that updates the Ream at `program`, if its repository is set
    /// up here and turned on.
    pub fn of(program: &Path) -> Option<Self> {
        let is_from_package = cfg!(target_os = "linux")
            && program.starts_with("/usr/")
            && !program.starts_with("/usr/local/");
        is_from_package
            .then(|| Self::set_up_in(Path::new("/")))
            .flatten()
    }

    fn set_up_in(root: &Path) -> Option<Self> {
        if is_in_apt(root) {
            Some(Self::Apt)
        } else if is_in_dnf(root) {
            Some(Self::Dnf)
        } else {
            None
        }
    }

    /// What updates Ream, and only Ream, in a terminal.
    pub fn command(self) -> &'static str {
        match self {
            Self::Apt => "sudo apt update && sudo apt install --only-upgrade ream",
            Self::Dnf => "sudo dnf upgrade --refresh ream",
        }
    }
}

/// The files in `folder` with this ending, by name, as the package managers
/// read them.
fn files(folder: PathBuf, ending: &str) -> Vec<String> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|it| it.path())
        .filter(|it| it.extension().is_some_and(|it| it == ending))
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|it| fs::read_to_string(it).ok())
        .collect()
}

fn is_in_apt(root: &Path) -> bool {
    let apt = root.join("etc/apt");
    let parts = apt.join("sources.list.d");
    let mut lists = files(parts.clone(), "list");
    lists.extend(fs::read_to_string(apt.join("sources.list")));
    let in_list = lists.iter().flat_map(|it| it.lines()).any(|line| {
        let line = line.trim_start();
        line.starts_with("deb ") && line.contains(ADDRESS)
    });
    in_list || files(parts, "sources").iter().any(|it| is_in_sources(it))
}

/// The newer kind of file, with a field on each line and an empty line
/// between two sources.
fn is_in_sources(text: &str) -> bool {
    let mut sources = vec![(false, true)];
    for line in text.lines() {
        if line.trim().is_empty() {
            sources.push((false, true));
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let source = sources.last_mut().expect("there is always one");
        let value = value.trim();
        if name.eq_ignore_ascii_case("uris") {
            source.0 = value.contains(ADDRESS);
        } else if name.eq_ignore_ascii_case("enabled") {
            // All words that apt takes for no.
            let no = ["no", "false", "without", "off", "disable", "0"];
            source.1 = !no.iter().any(|it| value.eq_ignore_ascii_case(it));
        }
    }
    sources.contains(&(true, true))
}

fn is_in_dnf(root: &Path) -> bool {
    // Whether each repository is Ream's, and whether it is on. What
    // "dnf config-manager" changes is in the last folder.
    let mut repositories = BTreeMap::<String, (bool, bool)>::new();
    let mut texts = files(root.join("etc/yum.repos.d"), "repo");
    texts.extend(files(root.join("etc/dnf/repos.override.d"), "repo"));
    for text in texts {
        let mut current = None;
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
                current = Some(name.to_string());
                continue;
            }
            let (Some(name), Some((key, value))) = (&current, line.split_once('=')) else {
                continue;
            };
            let repository = repositories.entry(name.clone()).or_insert((false, true));
            let value = value.trim();
            match key.trim() {
                "baseurl" => repository.0 = value.contains(ADDRESS),
                "enabled" => {
                    let no = ["0", "no", "false", "off"];
                    repository.1 = !no.iter().any(|it| value.eq_ignore_ascii_case(it));
                }
                _ => {}
            }
        }
    }
    repositories.values().any(|it| *it == (true, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the system says with only this file.
    fn with(path: &str, text: &str) -> Option<PackageManager> {
        with_all(&[(path, text)])
    }

    fn with_all(all: &[(&str, &str)]) -> Option<PackageManager> {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in all {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        PackageManager::set_up_in(root.path())
    }

    const SOURCES: &str = "# Ream, https://github.com/t1sk3/ream\nTypes: deb\n\
        URIs: https://t1sk3.github.io/ream/apt\nSuites: stable\nComponents: main\n\
        Signed-By:\n -----BEGIN PGP PUBLIC KEY BLOCK-----\n .\n abc=\n";
    const REPO: &str = "# Ream\n[ream]\nname=Ream\n\
        baseurl=https://t1sk3.github.io/ream/rpm/$basearch\nenabled=1\ngpgcheck=1\n";

    #[test]
    fn the_repository_is_found_by_its_address() {
        assert_eq!(with("etc/hostname", "computer"), None);
        // Whatever the file is called.
        for name in ["ream.sources", "other.sources"] {
            let path = format!("etc/apt/sources.list.d/{name}");
            assert_eq!(with(&path, SOURCES), Some(PackageManager::Apt));
        }
        let line = "deb [signed-by=/etc/apt/keyrings/ream.gpg] https://t1sk3.github.io/ream/apt stable main\n";
        for path in ["etc/apt/sources.list", "etc/apt/sources.list.d/ream.list"] {
            assert_eq!(with(path, line), Some(PackageManager::Apt));
            assert_eq!(with(path, &format!("# {line}")), None);
        }
        let repo = "etc/yum.repos.d/ream.repo";
        assert_eq!(with(repo, REPO), Some(PackageManager::Dnf));
    }

    #[test]
    fn one_that_is_off_does_not_count() {
        let sources = "etc/apt/sources.list.d/ream.sources";
        assert_eq!(with(sources, &format!("Enabled: no\n{SOURCES}")), None);
        // Another source that is off, beside Ream's.
        let two = format!("Types: deb\nURIs: https://example.com\nEnabled: no\n\n{SOURCES}");
        assert_eq!(with(sources, &two), Some(PackageManager::Apt));
        // As apt leaves them after an upgrade of the system.
        let saved = "etc/apt/sources.list.d/ream.sources.save";
        assert_eq!(with(saved, SOURCES), None);

        let repo = "etc/yum.repos.d/ream.repo";
        assert_eq!(with(repo, &REPO.replace("enabled=1", "enabled = 0")), None);
        let two = format!("{REPO}[other]\nbaseurl=https://example.com\nenabled=0\n");
        assert_eq!(with(repo, &two), Some(PackageManager::Dnf));
        let changed = "etc/dnf/repos.override.d/99-config_manager.repo";
        let off = "[ream]\nenabled=0\n";
        assert_eq!(with_all(&[(repo, REPO), (changed, off)]), None);
        assert_eq!(with(changed, "[ream]\nenabled=1\n"), None);
    }

    #[test]
    fn only_a_ream_from_a_package_is_updated_by_one() {
        for program in ["/usr/local/bin/ream", "/home/a/.local/bin/ream", ""] {
            assert_eq!(PackageManager::of(Path::new(program)), None);
        }
    }

    /// The address is written down twice; this is the other place.
    #[test]
    fn the_guide_names_the_same_address() {
        let guide = include_str!("../../../docs/guide.md");
        for file in ["ream.sources", "ream.repo"] {
            assert!(guide.contains(&format!("https{ADDRESS}{file}")));
        }
    }
}
