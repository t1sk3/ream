//! The system, and the names of places on it that say nothing about whose
//! computer it is.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use super::programs;

/// Distributions that go in by name. One that a company made for itself
/// could say which company.
const DISTRIBUTIONS: &[&str] = &[
    "almalinux",
    "alpine",
    "arch",
    "bazzite",
    "cachyos",
    "centos",
    "debian",
    "elementary",
    "endeavouros",
    "fedora",
    "gentoo",
    "kali",
    "linuxmint",
    "manjaro",
    "neon",
    "nixos",
    "opensuse-leap",
    "opensuse-tumbleweed",
    "pop",
    "raspbian",
    "rhel",
    "rocky",
    "silverblue",
    "steamos",
    "ubuntu",
    "void",
    "zorin",
];

/// Folders for programs that go in by name.
const FOLDERS: &[&str] = &[
    "/bin",
    "/sbin",
    "/usr/bin",
    "/usr/sbin",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/lib/ccache",
    "/usr/lib64/ccache",
    "/usr/games",
    "/usr/local/games",
    "/snap/bin",
    "/var/lib/flatpak/exports/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/default/bin",
    "/home/linuxbrew/.linuxbrew/bin",
    "/opt/homebrew/bin",
    "/opt/homebrew/sbin",
    "/opt/local/bin",
    "/opt/local/sbin",
    "/Library/TeX/texbin",
    "/System/Cryptexes/App/usr/bin",
    "/Library/Apple/usr/bin",
    "C:/Windows",
    "C:/Windows/System32",
    "C:/Program Files/Git/cmd",
    "C:/Program Files/Git/bin",
    "C:/Program Files/nodejs",
    "C:/Program Files/MiKTeX/miktex/bin/x64",
];

/// The same in the home folder.
const HOME_FOLDERS: &[&str] = &[
    "bin",
    ".local/bin",
    ".cargo/bin",
    ".bun/bin",
    ".deno/bin",
    ".nix-profile/bin",
    ".npm-global/bin",
    ".volta/bin",
    "go/bin",
    "scoop/shims",
    "AppData/Local/Microsoft/WindowsApps",
    "AppData/Local/Programs/Git/cmd",
    "AppData/Local/Programs/MiKTeX/miktex/bin/x64",
    "AppData/Roaming/npm",
];

/// Kinds of computers, as TeX Live names their folders.
const TEXLIVE_KINDS: &[&str] = &[
    "aarch64-linux",
    "universal-darwin",
    "win32",
    "windows",
    "x86_64-darwinlegacy",
    "x86_64-linux",
    "x86_64-linuxmusl",
];

/// Where something is, as far as a report may say it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Known(String),
    InHome,
    Elsewhere,
}

impl Place {
    pub fn of(folder: &Path) -> Self {
        Self::within(folder, dirs::home_dir().as_deref())
    }

    fn within(folder: &Path, home: Option<&Path>) -> Self {
        if let Some(name) = known(folder, FOLDERS).or_else(|| texlive(folder, "/usr/local/")) {
            return Self::Known(name);
        }
        if let Some(name) = texlive(folder, "C:/") {
            return Self::Known(name);
        }
        let Some(rest) = home.and_then(|it| folder.strip_prefix(it).ok()) else {
            return Self::Elsewhere;
        };
        let name = known(rest, HOME_FOLDERS).or_else(|| texlive(rest, ""));
        name.map_or(Self::InHome, |it| Self::Known(format!("~/{it}")))
    }
}

fn with_slashes(path: &Path) -> String {
    let path = path.to_string_lossy();
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    };
    path.trim_end_matches('/').to_string()
}

fn is_same(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// The name from the list, not the one that was given.
fn known(folder: &Path, list: &[&str]) -> Option<String> {
    let folder = with_slashes(folder);
    let name = list.iter().find(|it| is_same(it, &folder))?;
    Some((*name).to_string())
}

/// Such as `/usr/local/texlive/2026/bin/x86_64-linux`.
fn texlive(folder: &Path, root: &str) -> Option<String> {
    let folder = with_slashes(folder);
    let start = folder.get(..root.len()).filter(|it| is_same(it, root))?;
    let parts: Vec<_> = folder[start.len()..].split('/').collect();
    let [name, year, "bin", kind] = parts[..] else {
        return None;
    };
    let name = ["texlive", ".texlive"].iter().find(|it| **it == name)?;
    let year: u16 = year.parse().ok().filter(|it| (2000..2100).contains(it))?;
    let kind = TEXLIVE_KINDS.iter().find(|it| **it == kind)?;
    Some(format!("{root}{name}/{year}/bin/{kind}"))
}

/// The folders where programs are looked for, those that exist and those
/// that do not.
pub fn search_path() -> String {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in env::split_paths(&path) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let folders = folders.iter().map(|it| (Place::of(it), it.is_dir()));
    describe_folders(&folders.collect::<Vec<_>>())
}

fn describe_folders(folders: &[(Place, bool)]) -> String {
    let mut parts: Vec<_> = folders
        .iter()
        .filter_map(|(place, exists)| match place {
            Place::Known(name) if *exists => Some(name.clone()),
            Place::Known(name) => Some(format!("{name} (missing)")),
            _ => None,
        })
        .collect();
    for (kind, name) in [
        (Place::InHome, "in the home folder"),
        (Place::Elsewhere, "elsewhere"),
    ] {
        let of_kind = folders.iter().filter(|it| it.0 == kind);
        let missing = of_kind.clone().filter(|it| !it.1).count();
        match (of_kind.count(), missing) {
            (0, _) => {}
            (count, 0) => parts.push(format!("{count} more {name}")),
            (count, missing) => parts.push(format!("{count} more {name} ({missing} missing)")),
        }
    }
    if parts.is_empty() {
        return "empty".into();
    }
    parts.join(", ")
}

/// Its name and version.
pub fn system() -> String {
    if cfg!(target_os = "macos") {
        let version = programs::ask(Path::new("/usr/bin/sw_vers"), &["-productVersion"], None);
        return with_version("macOS", version.as_deref().and_then(programs::number));
    }
    if cfg!(windows) {
        let version = programs::ask(Path::new("cmd"), &["/c", "ver"], None);
        return with_version("Windows", version.as_deref().and_then(programs::number));
    }
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let desktop = if env::var_os("WAYLAND_DISPLAY").is_some_and(|it| !it.is_empty()) {
        "Wayland"
    } else if env::var_os("DISPLAY").is_some_and(|it| !it.is_empty()) {
        "X11"
    } else {
        "no desktop"
    };
    let kernel = with_version("kernel", programs::number(&kernel));
    format!("{}, {kernel}, {desktop}", distribution(&release))
}

fn with_version(name: &str, version: Option<String>) -> String {
    match version {
        Some(version) => format!("{name} {version}"),
        None => name.to_string(),
    }
}

/// From the text of `/etc/os-release`.
fn distribution(release: &str) -> String {
    let value = |name: &str| {
        let mut lines = release.lines().filter_map(|it| it.split_once('='));
        let value = lines.find(|it| it.0 == name)?.1;
        Some(value.trim_matches(['"', '\'']))
    };
    let known = |id: &str| DISTRIBUTIONS.iter().find(|it| **it == id);
    let Some(name) = value("ID").and_then(known) else {
        let like = value("ID_LIKE").unwrap_or_default();
        return match like.split(' ').find_map(known) {
            Some(name) => format!("a Linux like {name}"),
            None => "another Linux".into(),
        };
    };
    let version = value("VERSION_ID")
        .filter(|it| it.len() <= 12 && it.chars().all(|it| it.is_ascii_digit() || it == '.'));
    with_version(&format!("Linux, {name}"), version.map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_folders_go_in_by_name() {
        let home = Path::new("/home/zebra");
        let name = |folder: &str| Place::within(Path::new(folder), Some(home));
        let known = |it: &str| Place::Known(it.into());
        assert_eq!(name("/usr/bin"), known("/usr/bin"));
        assert_eq!(name("/usr/bin/"), known("/usr/bin"));
        assert_eq!(name("/home/zebra/.cargo/bin"), known("~/.cargo/bin"));
        assert_eq!(
            name("/usr/local/texlive/2026/bin/x86_64-linux"),
            known("/usr/local/texlive/2026/bin/x86_64-linux")
        );
        assert_eq!(
            name("/home/zebra/texlive/2026/bin/x86_64-linux"),
            known("~/texlive/2026/bin/x86_64-linux")
        );
        for folder in ["/home/zebra", "/home/zebra/work/bin"] {
            assert_eq!(name(folder), Place::InHome);
        }
        for folder in [
            "/opt/zebra/bin",
            "/home/other/bin",
            "/usr/local/texlive/zebra/bin/x86_64-linux",
            "/usr/local/texlive/2026/bin/zebra",
            "",
        ] {
            assert_eq!(name(folder), Place::Elsewhere, "{folder}");
        }
        assert_eq!(
            describe_folders(&[
                (known("/usr/bin"), true),
                (known("/snap/bin"), false),
                (Place::InHome, true),
                (Place::Elsewhere, true),
                (Place::Elsewhere, false),
            ]),
            "/usr/bin, /snap/bin (missing), 1 more in the home folder, \
             2 more elsewhere (1 missing)"
        );
    }

    #[test]
    fn only_known_distributions_go_in_by_name() {
        let fedora = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=45\n";
        assert_eq!(distribution(fedora), "Linux, fedora 45");
        let own = "ID=zebra\nID_LIKE=\"zebra debian\"\nVERSION_ID=\"1\"";
        assert_eq!(distribution(own), "a Linux like debian");
        assert_eq!(distribution("ID=arch\nVERSION_ID=zebra"), "Linux, arch");
        assert_eq!(distribution(""), "another Linux");
    }
}
