//! Finds, downloads and removes the programs Rustex works with.

mod agents;
mod downloads;
mod texlive;

use std::{
    env::{self, consts},
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read, Seek as _, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context as _, Result, bail, ensure};
use sha2::{Digest as _, Sha256};
use ureq::tls::{RootCerts, TlsConfig};

pub use agents::{InstalledAgent, Launch, Offer, offers};
use downloads::{DOWNLOADS, Download};
pub use texlive::{Scheme, TexLive, with_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Tectonic,
    Tinymist,
    Texlab,
    Node,
}

impl Tool {
    pub const ALL: [Self; 4] = [Self::Tinymist, Self::Texlab, Self::Tectonic, Self::Node];

    /// The name of its program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tectonic => "tectonic",
            Self::Tinymist => "tinymist",
            Self::Texlab => "texlab",
            Self::Node => "node",
        }
    }

    pub fn version(self) -> &'static str {
        match self {
            Self::Tectonic => "0.17.0",
            // Must understand the Typst version that is built in.
            Self::Tinymist => "0.15.14",
            Self::Texlab => "5.26.0",
            Self::Node => "26.15.1",
        }
    }

    pub fn purpose(self) -> &'static str {
        match self {
            Self::Tectonic => "Builds LaTeX without a TeX installation",
            Self::Tinymist => "Completion and help for Typst",
            Self::Texlab => "Completion and help for LaTeX",
            Self::Node => "Runs some of the AI agents",
        }
    }

    /// Bytes to download, or `None` if there is no build for this computer.
    pub fn download_size(self) -> Option<u64> {
        Some(self.download()?.size)
    }

    fn download(self) -> Option<&'static Download> {
        DOWNLOADS
            .iter()
            .find(|it| it.tool == self && it.os == consts::OS && it.arch == consts::ARCH)
    }

    fn file_name(self) -> String {
        format!("{}{}", self.name(), consts::EXE_SUFFIX)
    }

    /// Where the program is in the folder of the tool.
    fn program(self) -> PathBuf {
        let name = self.file_name();
        if self == Self::Node && !cfg!(windows) {
            Path::new("bin").join(name)
        } else {
            name.into()
        }
    }
}

/// Lets another thread watch and stop an installation.
#[derive(Debug, Clone, Default)]
pub struct Progress(Arc<State>);

#[derive(Debug, Default)]
struct State {
    bytes: AtomicU64,
    total: AtomicU64,
    /// Packages installed so far and in all, if it goes by packages.
    packages: Mutex<Option<(u64, u64)>>,
    cancelled: AtomicBool,
}

impl Progress {
    /// Bytes downloaded so far.
    pub fn bytes(&self) -> u64 {
        self.0.bytes.load(Ordering::Relaxed)
    }

    /// Bytes of the whole download, or 0 if unknown.
    pub fn total(&self) -> u64 {
        self.0.total.load(Ordering::Relaxed)
    }

    fn set_total(&self, total: u64) {
        self.0.bytes.store(0, Ordering::Relaxed);
        self.0.total.store(total, Ordering::Relaxed);
    }

    /// Packages installed so far and in all, while it goes by packages.
    pub fn packages(&self) -> Option<(u64, u64)> {
        *self
            .0
            .packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn set_packages(&self, done: u64, total: u64) {
        let mut packages = self
            .0
            .packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *packages = Some((done, total));
    }

    fn reset(&self) {
        self.set_total(0);
        *self
            .0
            .packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }
}

/// The folder with downloaded programs, one subfolder per tool and version.
#[derive(Debug, Clone)]
pub struct Toolbox {
    root: PathBuf,
}

impl Toolbox {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// A downloaded program, or else one that is installed on the system.
    pub fn find(&self, tool: Tool) -> Option<PathBuf> {
        self.downloaded(tool).or_else(|| on_path(tool.name()))
    }

    pub fn downloaded(&self, tool: Tool) -> Option<PathBuf> {
        let program = self.folder(tool).join(tool.program());
        program.is_file().then_some(program)
    }

    fn folder(&self, tool: Tool) -> PathBuf {
        self.root.join(tool.name()).join(tool.version())
    }

    /// Downloads a tool and returns its program. Blocks until done.
    pub fn install(&self, tool: Tool, progress: &Progress) -> Result<PathBuf> {
        let download = tool
            .download()
            .with_context(|| format!("there is no {} build for this computer", tool.name()))?;
        progress.set_total(download.size);
        let mut response = http().get(download.url).call().context("downloading")?;
        self.install_from(
            tool,
            &mut response.body_mut().as_reader(),
            download,
            progress,
        )
    }

    fn install_from(
        &self,
        tool: Tool,
        source: &mut dyn Read,
        download: &Download,
        progress: &Progress,
    ) -> Result<PathBuf> {
        let target = self.folder(tool);
        let parent = self.root.join(tool.name());
        fs::create_dir_all(&parent)?;
        // Same file system as the target, so that moving it is one step.
        let staging = tempfile::Builder::new()
            .prefix(".new-")
            .tempdir_in(&parent)?;
        let mut archive = tempfile::tempfile_in(staging.path())?;
        fetch(
            source,
            &mut archive,
            download.size,
            Some(download.sha256),
            progress,
        )?;

        if tool == Tool::Node {
            let files = staging.path().join("files");
            unpack_all(&mut archive, &files)?;
            // Everything is in one folder with the name of the version.
            let folder = fs::read_dir(&files)?.next().context("an empty archive")??;
            return replace(&folder.path(), &target, &parent).map(|()| target.join(tool.program()));
        }

        let name = tool.file_name();
        let program = staging.path().join(&name);
        unpack(&mut archive, download.url, &name, &program)?;
        drop(archive);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
            fs::set_permissions(staging.path(), fs::Permissions::from_mode(0o755))?;
        }
        replace(staging.path(), &target, &parent)?;
        Ok(target.join(name))
    }

    /// Removes a downloaded tool. One that came with the system stays.
    pub fn remove(&self, tool: Tool) -> io::Result<()> {
        match fs::remove_dir_all(self.root.join(tool.name())) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Starts a download and returns its size, if known, and its content. Fails
/// with [`io::ErrorKind::NotFound`] if the server does not have it.
pub fn open_url(url: &str) -> io::Result<(Option<u64>, Box<dyn Read>)> {
    let response = http().get(url).call().map_err(|error| match error {
        ureq::Error::StatusCode(404) => io::ErrorKind::NotFound.into(),
        ureq::Error::Io(error) => error,
        error => io::Error::other(error),
    })?;
    let body = response.into_body();
    Ok((body.content_length(), Box::new(body.into_reader())))
}

fn http() -> ureq::Agent {
    #[expect(deprecated, reason = "the replacement needs a C toolchain to build")]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        // Also trusts what a company or school has added to the system.
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(tls)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // A dead connection must end at some point, a slow one may not.
            .timeout_recv_body(Some(Duration::from_secs(60 * 60)))
            .build(),
    )
}

fn fetch(
    source: &mut dyn Read,
    archive: &mut File,
    max_size: u64,
    sha256: Option<&str>,
    progress: &Progress,
) -> Result<()> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        ensure!(!progress.is_cancelled(), "cancelled");
        let count = source.read(&mut buffer).context("downloading")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        ensure!(total <= max_size, "the download is larger than expected");
        hash.update(&buffer[..count]);
        archive.write_all(&buffer[..count])?;
        progress.0.bytes.store(total, Ordering::Relaxed);
    }
    let found: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    ensure!(
        sha256.is_none_or(|expected| expected == found),
        "the download is damaged or was changed, so it was not installed"
    );
    archive.rewind()?;
    Ok(())
}

/// Moves `new` to `target` and removes other versions next to it.
fn replace(new: &Path, target: &Path, parent: &Path) -> Result<()> {
    if target.exists() {
        fs::remove_dir_all(target)?;
    }
    fs::rename(new, target)?;
    // Versions from before an update of Rustex.
    for old in fs::read_dir(parent)?.flatten() {
        let hidden = old.file_name().to_string_lossy().starts_with('.');
        if old.path() != target && !hidden {
            fs::remove_dir_all(old.path()).ok();
        }
    }
    Ok(())
}

/// Unpacks a whole archive, whose kind shows in its first bytes. The libraries
/// refuse paths that lead out of `folder`. Returns whether it is an archive.
fn unpack_all(archive: &mut File, folder: &Path) -> Result<bool> {
    let mut start = Vec::new();
    archive.rewind()?;
    (&mut *archive).take(4).read_to_end(&mut start)?;
    archive.rewind()?;
    if start.starts_with(b"PK") {
        zip::ZipArchive::new(archive)?.extract(folder)?;
    } else if start.starts_with(&[0x1f, 0x8b]) {
        tar::Archive::new(flate2::read::GzDecoder::new(archive)).unpack(folder)?;
    } else if start.starts_with(b"BZh") {
        tar::Archive::new(bzip2::read::BzDecoder::new(archive)).unpack(folder)?;
    } else {
        return Ok(false);
    }
    Ok(true)
}

/// Takes the one file called `name` out of an archive. Paths inside the archive
/// are never used.
fn unpack(archive: &mut File, url: &str, name: &str, target: &Path) -> Result<()> {
    if url.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(archive)?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            if entry.is_file() && entry.name()?.rsplit(['/', '\\']).next() == Some(name) {
                io::copy(&mut entry, &mut File::create(target)?)?;
                return Ok(());
            }
        }
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
        for entry in archive.entries()? {
            let mut entry = entry?;
            let is_file = entry.header().entry_type().is_file();
            if is_file && entry.path()?.file_name() == Some(OsStr::new(name)) {
                io::copy(&mut entry, &mut File::create(target)?)?;
                return Ok(());
            }
        }
    }
    bail!("the download does not contain {name}")
}

/// Finds an installed program by its name without an ending.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", consts::EXE_SUFFIX);
    env::split_paths(&env::var_os("PATH")?)
        // A relative entry could start a program from the project.
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(&name))
        .find(|program| program.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_gz(path: &str, content: &[u8]) -> Vec<u8> {
        let mut archive = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        archive.append_data(&mut header, path, content).unwrap();
        archive.into_inner().unwrap().finish().unwrap()
    }

    fn zipped(path: &str, content: &[u8]) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        archive
            .start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(content).unwrap();
        archive.finish().unwrap().into_inner()
    }

    fn describe(bytes: &[u8], url: &'static str) -> Download {
        let hash: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Download {
            tool: Tool::Texlab,
            os: "",
            arch: "",
            url,
            size: bytes.len() as u64,
            sha256: hash.leak(),
        }
    }

    #[test]
    fn installs_replaces_and_removes() {
        let root = tempfile::tempdir().unwrap();
        let toolbox = Toolbox::new(root.path().into());
        let old = root.path().join("texlab").join("1.0.0");
        fs::create_dir_all(&old).unwrap();
        let path = format!("some folder/{}", Tool::Texlab.file_name());
        for (bytes, url) in [
            (tar_gz(&path, b"one"), "a.tar.gz"),
            (zipped(&path, b"two"), "a.zip"),
        ] {
            let progress = Progress::default();
            let download = describe(&bytes, url);
            let program = toolbox
                .install_from(Tool::Texlab, &mut &*bytes, &download, &progress)
                .unwrap();
            let expected: &[u8] = if url == "a.zip" { b"two" } else { b"one" };
            assert_eq!(fs::read(&program).unwrap(), expected);
            assert_eq!(toolbox.find(Tool::Texlab), Some(program));
            assert_eq!(progress.bytes(), download.size);
        }
        // Only the current version is left, without temporary files.
        let tools = root.path().join("texlab");
        assert_eq!(fs::read_dir(tools).unwrap().count(), 1);
        toolbox.remove(Tool::Texlab).unwrap();
        toolbox.remove(Tool::Texlab).unwrap();
        assert_eq!(toolbox.downloaded(Tool::Texlab), None);
    }

    #[test]
    fn refuses_changed_oversized_and_cancelled_downloads() {
        let root = tempfile::tempdir().unwrap();
        let toolbox = Toolbox::new(root.path().into());
        let good = tar_gz(&Tool::Texlab.file_name(), b"program");
        let download = describe(&good, "a.tar.gz");
        let install = |mut bytes: &[u8], progress: &Progress| {
            toolbox
                .install_from(Tool::Texlab, &mut bytes, &download, progress)
                .unwrap_err()
                .to_string()
        };
        let mut changed = good.clone();
        changed[12] ^= 1;
        assert!(install(&changed, &Progress::default()).contains("changed"));
        assert!(install(&good[1..], &Progress::default()).contains("changed"));
        let longer = [good.as_slice(), b"x"].concat();
        assert!(install(&longer, &Progress::default()).contains("larger"));
        let cancelled = Progress::default();
        cancelled.cancel();
        assert_eq!(install(&good, &cancelled), "cancelled");
        assert_eq!(toolbox.downloaded(Tool::Texlab), None);
        assert_eq!(fs::read_dir(root.path().join("texlab")).unwrap().count(), 0);
    }

    #[test]
    fn every_supported_computer_gets_every_tool() {
        for os in ["linux", "macos", "windows"] {
            for tool in Tool::ALL {
                let find = |arch| {
                    DOWNLOADS
                        .iter()
                        .find(|it| (it.tool, it.os, it.arch) == (tool, os, arch))
                };
                let download = find("x86_64").unwrap();
                assert!(download.url.contains(tool.version()), "{}", download.url);
                // Tectonic has no build for Windows on ARM.
                if (tool, os) != (Tool::Tectonic, "windows") {
                    assert!(find("aarch64").unwrap().url.contains(tool.version()));
                }
            }
        }
    }
}
