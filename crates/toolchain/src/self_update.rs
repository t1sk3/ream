//! Ream updates itself where no package manager does it: the AppImage, the
//! tarball, the app on macOS and the installer on Windows. Each file of a
//! release has a minisign signature, made with a key whose public half is
//! part of Ream, so that a file that someone else made or changed is
//! refused, without a paid certificate.

use std::{
    env, fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::{Context as _, Result, bail, ensure};
use minisign_verify::{PublicKey, Signature};
use semver::Version;

use crate::updates::{Asset, Newer};

/// The public key that every release is signed with. Its secret half is a
/// secret of the repository, for the job that drafts releases.
pub const PUBLIC_KEY: &str = "RWTXxCvxg3zQ5ZlADOKI9hgWzhM4m5tzRI1Y9u0m8RsKO4thWsozVL8e";

/// What the trusted comment of a signature says: the name of the file,
/// which holds its version, so that an older file cannot pass for a newer.
pub fn trusted_comment(name: &str) -> String {
    format!("file:{name}")
}

/// How this Ream was installed, and so how it updates itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    /// The AppImage at this path.
    AppImage(PathBuf),
    /// The tarball, unpacked into this folder, such as `~/.local`.
    Tarball(PathBuf),
    /// `Ream.app` at this path.
    MacApp(PathBuf),
    /// By the installer, into this folder; for all users if under Program
    /// Files.
    Windows { folder: PathBuf, all_users: bool },
    /// By a package manager, or in a way Ream does not know: it only says
    /// that a newer version is out.
    Other,
}

impl Installation {
    /// This Ream's.
    pub fn current() -> Self {
        let program = env::current_exe()
            .and_then(fs::canonicalize)
            .unwrap_or_default();
        let appimage = env::var_os("APPIMAGE").map(PathBuf::from);
        let mounted = env::var_os("APPDIR").and_then(|it| fs::canonicalize(it).ok());
        let program_files = env::var_os("ProgramFiles").map(PathBuf::from);
        Self::of(&program, appimage.zip(mounted), program_files.as_deref())
    }

    /// `appimage` is the path of an AppImage and where it is mounted. All that
    /// it starts hears of it too, so a Ream that was started from the terminal
    /// of another program must not take that program for itself.
    fn of(
        program: &Path,
        appimage: Option<(PathBuf, PathBuf)>,
        program_files: Option<&Path>,
    ) -> Self {
        if cfg!(target_os = "linux") {
            if let Some((appimage, mounted)) = appimage
                && appimage.is_absolute()
                && program.starts_with(mounted)
            {
                return Self::AppImage(appimage);
            }
            // A tarball holds bin/ream and share/applications/ream.desktop;
            // a package of the system is in /usr and updated with it.
            let prefix = program.parent().and_then(Path::parent);
            return match prefix {
                Some(prefix)
                    if program.parent().is_some_and(|it| it.ends_with("bin"))
                        && prefix.join("share/applications/ream.desktop").is_file()
                        && !(prefix.starts_with("/usr") && !prefix.starts_with("/usr/local")) =>
                {
                    Self::Tarball(prefix.to_path_buf())
                }
                _ => Self::Other,
            };
        }
        if cfg!(target_os = "macos") {
            // Ream.app/Contents/MacOS/ream
            let app = program.ancestors().nth(3);
            return match app {
                Some(app) if app.extension().is_some_and(|it| it == "app") => {
                    Self::MacApp(app.to_path_buf())
                }
                _ => Self::Other,
            };
        }
        if cfg!(windows) {
            let Some(folder) = program.parent() else {
                return Self::Other;
            };
            if !folder.join("unins000.exe").is_file() {
                return Self::Other;
            }
            let all_users = program_files.is_some_and(|it| folder.starts_with(it));
            return Self::Windows {
                folder: folder.to_path_buf(),
                all_users,
            };
        }
        Self::Other
    }

    /// Whether Ream can update this installation itself.
    pub fn updates_itself(&self) -> bool {
        *self != Self::Other
    }

    /// The file of `version` that updates it, as the packaging names it.
    pub fn file_name(&self, version: &Version) -> Option<String> {
        let arch = env::consts::ARCH;
        match self {
            Self::AppImage(_) => Some(format!("Ream-{version}-{arch}.AppImage")),
            Self::Tarball(_) => Some(format!("ream-{version}-linux-{arch}.tar.gz")),
            Self::MacApp(_) => Some(format!("Ream-{version}-macos.dmg")),
            Self::Windows { .. } => Some(format!("Ream-{version}-windows-{arch}-setup.exe")),
            Self::Other => None,
        }
    }

    /// Where a download is kept until it is checked: beside what it
    /// replaces, so that putting it in place is a rename on one disk.
    fn staging(&self) -> Option<PathBuf> {
        match self {
            Self::AppImage(path) => path.parent().map(Path::to_path_buf),
            Self::Tarball(prefix) => Some(prefix.clone()),
            Self::MacApp(app) => app.parent().map(Path::to_path_buf),
            Self::Windows { .. } => Some(env::temp_dir()),
            Self::Other => None,
        }
    }
}

/// How the folders of downloads start.
const FOLDER: &str = ".ream-update-";

/// Removes the installers of earlier updates. They could not be removed after
/// starting them. One from the last hour may still be in use.
pub fn clean_up() {
    if cfg!(windows) {
        remove_old(&env::temp_dir(), Duration::from_secs(60 * 60));
    }
}

fn remove_old(folder: &Path, age: Duration) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_ours = entry.file_name().to_string_lossy().starts_with(FOLDER);
        let is_old = || {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some(modified.elapsed().ok()? >= age)
        };
        if is_ours && is_old() == Some(true) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
}

/// Checks that `bytes` are the file `name`, signed with `key`.
pub fn verify(bytes: &[u8], signature: &str, name: &str, key: &str) -> Result<()> {
    let key = PublicKey::from_base64(key).context("the key of Ream is broken")?;
    let signature = Signature::decode(signature).context("the signature is broken")?;
    key.verify(bytes, &signature, false)
        .context("the signature does not match the file")?;
    ensure!(
        signature.trusted_comment() == trusted_comment(name),
        "the signature is for another file"
    );
    Ok(())
}

/// A file of the release, downloaded and checked, ready to be put in place.
pub struct Checked {
    path: PathBuf,
    installation: Installation,
    folder: tempfile::TempDir,
}

/// Downloads the file of `newer` for this installation and its signature,
/// and checks it.
pub fn download(newer: &Newer, installation: &Installation) -> Result<Checked> {
    let name = installation
        .file_name(&newer.version)
        .context("Ream cannot update itself here")?;
    let asset = find(&newer.assets, &name)?;
    let signature =
        find(&newer.assets, &format!("{name}.minisig")).context("this release is not signed")?;
    let staging = installation
        .staging()
        .context("Ream cannot update itself here")?;
    let folder = tempfile::Builder::new()
        .prefix(FOLDER)
        .tempdir_in(&staging)
        .with_context(|| format!("cannot write into {}", staging.display()))?;
    let signature = String::from_utf8(fetch(&signature.url, 64 * 1024)?)?;
    let bytes = fetch(&asset.url, asset.size.saturating_add(1))?;
    ensure!(
        bytes.len() as u64 == asset.size,
        "the download is incomplete"
    );
    verify(&bytes, &signature, &name, PUBLIC_KEY)?;
    let path = folder.path().join(&name);
    fs::write(&path, &bytes)?;
    Ok(Checked {
        path,
        installation: installation.clone(),
        folder,
    })
}

fn find<'a>(assets: &'a [Asset], name: &str) -> Result<&'a Asset> {
    assets
        .iter()
        .find(|it| it.name == name)
        .with_context(|| format!("the release has no {name}"))
}

fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    ensure!(
        url.starts_with("https://github.com/t1sk3/ream/releases/download/"),
        "not a file of Ream's releases"
    );
    let (_, reader) = crate::open_url(url).with_context(|| format!("downloading {url}"))?;
    let mut bytes = Vec::new();
    reader.take(limit).read_to_end(&mut bytes)?;
    ensure!((bytes.len() as u64) < limit, "the download is too large");
    Ok(bytes)
}

/// What to start once Ream has quit, to finish the update or to open the
/// new version.
#[derive(Debug)]
pub struct Then(Command);

impl Then {
    pub fn start(mut self) -> io::Result<()> {
        self.0.spawn().map(|_| ())
    }
}

/// Puts the checked file in place. Returns what to start after quitting.
pub fn install(checked: Checked) -> Result<Then> {
    match &checked.installation {
        Installation::AppImage(path) => {
            set_executable(&checked.path)?;
            fs::rename(&checked.path, path)?;
            Ok(Then(Command::new(path)))
        }
        Installation::Tarball(prefix) => {
            unpack_over(&checked.path, prefix)?;
            Ok(Then(Command::new(prefix.join("bin").join("ream"))))
        }
        Installation::MacApp(app) => {
            replace_app(&checked.path, app)?;
            let mut open = Command::new("/usr/bin/open");
            open.arg("-n").arg(app);
            Ok(Then(open))
        }
        Installation::Windows { all_users, .. } => {
            // The installer keeps the folder and choices of before, closes
            // Ream, and starts it again with /update=1.
            let setup = checked.path.with_file_name("ream-update-setup.exe");
            fs::copy(&checked.path, &setup)?;
            let mut command = Command::new(setup);
            command.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NOCANCEL", "/update=1"]);
            command.arg(if *all_users {
                "/ALLUSERS"
            } else {
                "/CURRENTUSER"
            });
            // It starts only after Ream has quit; clean_up removes it later.
            let _ = checked.folder.keep();
            Ok(Then(command))
        }
        Installation::Other => bail!("Ream cannot update itself here"),
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Unpacks the tarball into a folder beside `prefix`, then moves each file
/// over the old one. Files of the old version that the new one lacks stay.
fn unpack_over(tarball: &Path, prefix: &Path) -> Result<()> {
    let unpacked = tarball.with_extension("unpacked");
    fs::create_dir_all(&unpacked)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(tarball)?));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        // Only plain paths below the folder.
        ensure!(
            path.components().all(|it| matches!(
                it,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )),
            "the tarball has a strange path: {}",
            path.display()
        );
        entry.unpack_in(&unpacked)?;
    }
    ensure!(
        unpacked
            .join("bin")
            .join(format!("ream{}", env::consts::EXE_SUFFIX))
            .is_file(),
        "the tarball has no Ream in it"
    );
    move_over(&unpacked, prefix)
}

fn move_over(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&target)?;
            move_over(&entry.path(), &target)?;
        } else {
            // A running program can be replaced, not written into.
            fs::rename(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Mounts the disk image, copies the app beside the old one, and swaps
/// them.
fn replace_app(dmg: &Path, app: &Path) -> Result<()> {
    let mount = dmg.with_extension("mounted");
    fs::create_dir_all(&mount)?;
    let status = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(dmg)
        .status()?;
    ensure!(status.success(), "cannot open the disk image");
    let copied = dmg.with_extension("app");
    let copy = Command::new("/usr/bin/ditto")
        .arg(mount.join("Ream.app"))
        .arg(&copied)
        .status();
    Command::new("/usr/bin/hdiutil")
        .arg("detach")
        .arg(&mount)
        .status()
        .ok();
    ensure!(copy?.success(), "cannot copy Ream from the disk image");
    let old = dmg.with_extension("old");
    fs::rename(app, &old)?;
    if let Err(error) = fs::rename(&copied, app) {
        fs::rename(&old, app).ok();
        return Err(error.into());
    }
    fs::remove_dir_all(&old).ok();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file and its signature, made with a key of the tests:
    /// `minisign -S -s test.key -m Ream-0.10.0-x86_64.AppImage -t file:Ream-0.10.0-x86_64.AppImage`.
    const TEST_KEY: &str = include_str!("../tests/fixtures/update/test.pub");
    const FILE: &[u8] = include_bytes!("../tests/fixtures/update/Ream-0.10.0-x86_64.AppImage");
    const SIGNATURE: &str =
        include_str!("../tests/fixtures/update/Ream-0.10.0-x86_64.AppImage.minisig");
    const NAME: &str = "Ream-0.10.0-x86_64.AppImage";

    fn key() -> &'static str {
        TEST_KEY.lines().nth(1).unwrap()
    }

    #[test]
    fn a_signed_file_passes() {
        verify(FILE, SIGNATURE, NAME, key()).unwrap();
    }

    #[test]
    fn a_changed_file_or_a_wrong_signature_is_refused() {
        let mut changed = FILE.to_vec();
        changed[0] ^= 1;
        assert!(verify(&changed, SIGNATURE, NAME, key()).is_err());
        // Ream's own key did not sign it.
        assert!(verify(FILE, SIGNATURE, NAME, PUBLIC_KEY).is_err());
        // The signature of another file.
        assert!(verify(FILE, SIGNATURE, "Ream-0.11.0-x86_64.AppImage", key()).is_err());
        assert!(verify(FILE, "untrusted comment: x\nbroken", NAME, key()).is_err());
    }

    #[test]
    fn ream_knows_its_key() {
        assert!(PublicKey::from_base64(PUBLIC_KEY).is_ok());
    }

    #[test]
    fn the_installation_is_told_by_its_place() {
        let folder = tempfile::tempdir().unwrap();
        let prefix = folder.path().join("local");
        fs::create_dir_all(prefix.join("bin")).unwrap();
        fs::create_dir_all(prefix.join("share/applications")).unwrap();
        fs::write(prefix.join("share/applications/ream.desktop"), "").unwrap();
        let program = prefix.join("bin/ream");
        let found = Installation::of(&program, None, None);
        let appimage = PathBuf::from("/home/a/Ream.AppImage");
        let version = Version::new(0, 10, 0);
        if cfg!(target_os = "linux") {
            assert_eq!(found, Installation::Tarball(prefix.clone()));
            assert_eq!(
                Installation::of(
                    Path::new("/tmp/.mount_Ream/usr/bin/ream"),
                    Some((appimage.clone(), "/tmp/.mount_Ream".into())),
                    None
                ),
                Installation::AppImage(appimage.clone())
            );
            // From the terminal of an editor that is an AppImage.
            assert_eq!(
                Installation::of(
                    &program,
                    Some((appimage, "/tmp/.mount_Editor".into())),
                    None
                ),
                Installation::Tarball(prefix.clone())
            );
            // The .rpm and .deb.
            assert_eq!(
                Installation::of(Path::new("/usr/bin/ream"), None, None),
                Installation::Other
            );
            assert_eq!(
                found.file_name(&version).unwrap(),
                format!("ream-0.10.0-linux-{}.tar.gz", env::consts::ARCH)
            );
        }
        if cfg!(target_os = "macos") {
            let app = Path::new("/Applications/Ream.app/Contents/MacOS/ream");
            assert_eq!(
                Installation::of(app, None, None),
                Installation::MacApp("/Applications/Ream.app".into())
            );
        }
        assert_eq!(Installation::Other.file_name(&version), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_tarball_goes_over_the_old_files() {
        let folder = tempfile::tempdir().unwrap();
        let prefix = folder.path().join("local");
        fs::create_dir_all(prefix.join("bin")).unwrap();
        fs::write(prefix.join("bin/ream"), "old").unwrap();
        fs::write(prefix.join("bin/mine"), "mine").unwrap();
        // A tarball as tarball.sh makes it.
        let tarball = folder.path().join("ream.tar.gz");
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            fs::File::create(&tarball).unwrap(),
            flate2::Compression::fast(),
        ));
        for (name, text) in [
            ("./bin/ream", "new"),
            ("./share/applications/ream.desktop", ""),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, name, text.as_bytes())
                .unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap();
        unpack_over(&tarball, &prefix).unwrap();
        assert_eq!(fs::read_to_string(prefix.join("bin/ream")).unwrap(), "new");
        assert_eq!(fs::read_to_string(prefix.join("bin/mine")).unwrap(), "mine");
        assert!(prefix.join("share/applications/ream.desktop").exists());
    }

    /// A release that is out, with the size of each file.
    fn published(version: &str, installation: &Installation) -> Newer {
        let version = Version::parse(version).unwrap();
        let name = installation.file_name(&version).unwrap();
        let asset = |name: String| {
            let url = format!("https://github.com/t1sk3/ream/releases/download/v{version}/{name}");
            let size = crate::open_url(&url).unwrap().0.unwrap();
            Asset { name, url, size }
        };
        let assets = vec![asset(name.clone()), asset(format!("{name}.minisig"))];
        Newer {
            page: String::new(),
            version,
            assets,
        }
    }

    #[test]
    fn the_installer_is_there_after_quitting() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("setup.exe");
        fs::write(&path, "installer").unwrap();
        let checked = Checked {
            path,
            installation: Installation::Windows {
                folder: PathBuf::new(),
                all_users: false,
            },
            folder,
        };
        let then = install(checked).unwrap();
        let setup = Path::new(then.0.get_program());
        assert_eq!(fs::read_to_string(setup).unwrap(), "installer");
        fs::remove_dir_all(setup.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_old_downloads_are_removed() {
        let folder = tempfile::tempdir().unwrap();
        let ours = folder.path().join(format!("{FOLDER}a"));
        let other = folder.path().join("other");
        fs::create_dir(&ours).unwrap();
        fs::create_dir(&other).unwrap();
        remove_old(folder.path(), Duration::from_secs(60 * 60));
        assert!(ours.exists());
        remove_old(folder.path(), Duration::ZERO);
        assert!(!ours.exists());
        assert!(other.exists());
    }

    /// Installs a published version over something old, from GitHub. On
    /// Windows this really installs Ream for the current user.
    #[test]
    #[ignore = "downloads a release, and installs it on Windows"]
    fn installs_a_published_release() {
        const VERSION: &str = "0.10.0";
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let update = |installation: &Installation| {
            install(download(&published(VERSION, installation), installation).unwrap()).unwrap()
        };
        let says_its_version = |program: &Path| {
            let output = Command::new(program).arg("--version").output().unwrap();
            let said = String::from_utf8_lossy(&output.stdout).into_owned();
            assert!(said.contains(VERSION), "{program:?}: {said}");
        };
        if cfg!(target_os = "linux") {
            let prefix = root.join("local");
            fs::create_dir_all(prefix.join("bin")).unwrap();
            fs::write(prefix.join("bin/ream"), "old").unwrap();
            update(&Installation::Tarball(prefix.clone()));
            says_its_version(&prefix.join("bin/ream"));
            let appimage = root.join("Ream.AppImage");
            fs::write(&appimage, "old").unwrap();
            update(&Installation::AppImage(appimage.clone()));
            // Without FUSE, as on GitHub, it unpacks itself.
            let output = Command::new(&appimage)
                .args(["--appimage-extract-and-run", "--version"])
                .output()
                .unwrap();
            assert!(String::from_utf8_lossy(&output.stdout).contains(VERSION));
        }
        if cfg!(target_os = "macos") {
            let app = root.join("Ream.app");
            fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            fs::write(app.join("Contents/MacOS/ream"), "old").unwrap();
            update(&Installation::MacApp(app.clone()));
            says_its_version(&app.join("Contents/MacOS/ream"));
        }
        if cfg!(windows) {
            let then = update(&Installation::Windows {
                folder: PathBuf::new(),
                all_users: false,
            });
            let mut command = then.0;
            assert!(command.status().unwrap().success());
            let programs = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
            let program = programs.join("Programs/Ream/ream.exe");
            assert!(program.is_file());
        }
        // Nothing of the download stays beside it.
        let left = fs::read_dir(root).unwrap().flatten();
        let left: Vec<_> = left
            .filter(|it| it.file_name().to_string_lossy().starts_with(FOLDER))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
