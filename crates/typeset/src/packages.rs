//! Packages for Typst, from the same folders that the `typst` command uses, or
//! else from Typst Universe.

use std::{
    any::Any,
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use typst::{
    diag::{PackageError, PackageResult},
    syntax::package::PackageSpec,
};
use typst_kit::{downloader::Downloader, files::FsRoot, packages::SystemPackages};

/// Every change builds again, and must not ask for a missing package again.
const RETRY_AFTER: Duration = Duration::from_secs(20);

/// Much more than any package has.
const MAX_SIZE: u64 = 500_000_000;

static DOWNLOADING: Mutex<Option<String>> = Mutex::new(None);

/// The package that is being downloaded at the moment.
pub fn downloading() -> Option<String> {
    lock(&DOWNLOADING).clone()
}

pub(crate) struct Packages {
    system: SystemPackages,
    failed: Mutex<HashMap<PackageSpec, (Instant, PackageError)>>,
}

impl Packages {
    pub fn shared() -> &'static Self {
        static PACKAGES: OnceLock<Packages> = OnceLock::new();
        PACKAGES.get_or_init(|| Self::new(SystemPackages::new(Web)))
    }

    fn new(system: SystemPackages) -> Self {
        Self {
            system,
            failed: Mutex::default(),
        }
    }

    /// Whether a package needs no download.
    pub fn is_here(&self, package: &PackageSpec) -> bool {
        let places = [self.system.data(), self.system.cache()];
        let mut places = places.into_iter().flatten();
        places.any(|it| it.obtain(package).is_some())
    }

    /// Where the files of a package are. Blocks while it is downloaded.
    pub fn obtain(&self, package: &PackageSpec) -> PackageResult<FsRoot> {
        if let Some((when, error)) = lock(&self.failed).get(package)
            && when.elapsed() < RETRY_AFTER
        {
            return Err(error.clone());
        }
        let result = self.system.obtain(package);
        let mut failed = lock(&self.failed);
        match &result {
            Ok(_) => failed.remove(package),
            Err(error) => failed.insert(package.clone(), (Instant::now(), error.clone())),
        };
        result
    }
}

/// A package that was downloaded, and can go again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    /// Such as `@preview/cetz:0.4.2`.
    pub spec: String,
    pub folder: PathBuf,
    /// In bytes.
    pub size: u64,
}

/// Those in the folder where Typst keeps downloaded packages, the largest
/// first. Packages of the user's own, in Typst's data folder, are not among
/// them.
pub fn downloaded() -> Vec<Downloaded> {
    let cache = Packages::shared().system.cache();
    cache.map_or_else(Vec::new, |it| downloaded_in(it.path()))
}

/// Those in `root`, laid out as `namespace/name/version`.
pub fn downloaded_in(root: &Path) -> Vec<Downloaded> {
    let folders = |path: &Path| {
        let entries = fs::read_dir(path).into_iter().flatten().flatten();
        let entries = entries.filter(|it| it.file_type().is_ok_and(|it| it.is_dir()));
        entries
            .map(|it| (it.file_name().to_string_lossy().into_owned(), it.path()))
            .collect::<Vec<_>>()
    };
    let mut found = Vec::new();
    for (namespace, path) in folders(root) {
        for (name, path) in folders(&path) {
            for (version, folder) in folders(&path) {
                found.push(Downloaded {
                    spec: format!("@{namespace}/{name}:{version}"),
                    size: size_of(&folder),
                    folder,
                });
            }
        }
    }
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.spec.cmp(&b.spec)));
    found
}

fn size_of(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|it| match it.file_type() {
            Ok(kind) if kind.is_dir() => size_of(&it.path()),
            Ok(kind) if kind.is_file() => it.metadata().map_or(0, |it| it.len()),
            _ => 0,
        })
        .sum()
}

/// Deletes a downloaded package, and the folders that it leaves empty. Typst
/// downloads it again when a document needs it.
pub fn remove(package: &Downloaded) -> io::Result<()> {
    fs::remove_dir_all(&package.folder)?;
    let mut folder = package.folder.parent();
    // Those of its name and its namespace.
    for _ in 0..2 {
        let Some(parent) = folder else { break };
        if fs::remove_dir(parent).is_err() {
            break;
        }
        folder = parent.parent();
    }
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Web;

impl Downloader for Web {
    fn stream(&self, _: &dyn Any, url: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
        let name = url.rsplit('/').next().unwrap_or(url);
        let name = name
            .strip_suffix(".tar.gz")
            .unwrap_or("the list of packages");
        let running = Running::start(name);
        let (size, source) = ream_toolchain::open_url(url)?;
        let source = Download {
            source: source.take(MAX_SIZE),
            _running: running,
        };
        let size = size.and_then(|it| usize::try_from(it.min(MAX_SIZE)).ok());
        Ok((size, Box::new(source)))
    }
}

/// Says what is downloaded until it is dropped.
struct Running;

impl Running {
    fn start(name: &str) -> Self {
        *lock(&DOWNLOADING) = Some(name.to_string());
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        *lock(&DOWNLOADING) = None;
    }
}

struct Download<R> {
    source: R,
    _running: Running,
}

impl<R: Read> Read for Download<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.source.read(buffer)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use typst_kit::packages::{FsPackages, UniversePackages};

    use super::*;

    struct Offline(Arc<AtomicUsize>);

    impl Downloader for Offline {
        fn stream(&self, _: &dyn Any, _: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Err(io::ErrorKind::HostUnreachable.into())
        }
    }

    #[test]
    fn downloaded_packages_are_listed_and_removed() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let write = |path: &str, size: usize| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![b'x'; size]).unwrap();
        };
        write("preview/cetz/0.4.2/typst.toml", 10);
        write("preview/cetz/0.4.2/src/lib.typ", 90);
        write("preview/cetz/0.3.0/typst.toml", 5);
        write("preview/tiny/1.0.0/typst.toml", 1);
        let found = downloaded_in(root);
        let found: Vec<_> = found.iter().map(|it| (it.spec.as_str(), it.size)).collect();
        assert_eq!(
            found,
            [
                ("@preview/cetz:0.4.2", 100),
                ("@preview/cetz:0.3.0", 5),
                ("@preview/tiny:1.0.0", 1)
            ]
        );
        for package in downloaded_in(root)
            .iter()
            .filter(|it| it.spec.contains("cetz"))
        {
            remove(package).unwrap();
        }
        assert!(!root.join("preview/cetz").exists());
        let tiny = downloaded_in(root);
        assert_eq!(tiny.len(), 1);
        remove(&tiny[0]).unwrap();
        // The folder of the downloads stays.
        assert!(!root.join("preview").exists() && root.exists());
    }

    #[test]
    fn uses_local_packages_and_does_not_hammer_the_server() {
        let folder = tempfile::tempdir().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        let packages = Packages::new(SystemPackages::from_parts(
            Some(FsPackages::new(folder.path().join("data"))),
            Some(FsPackages::new(folder.path().join("cache"))),
            UniversePackages::new(Offline(asked.clone())),
        ));
        let own = folder.path().join("data/local/mine/0.1.0");
        std::fs::create_dir_all(&own).unwrap();
        let found = packages.obtain(&"@local/mine:0.1.0".parse().unwrap());
        assert_eq!(found.unwrap().path(), own);

        let missing = "@preview/cetz:0.3.4".parse().unwrap();
        packages.obtain(&missing).unwrap_err();
        let asked_once = asked.load(Ordering::Relaxed);
        assert!(asked_once > 0);
        packages.obtain(&missing).unwrap_err();
        assert_eq!(asked.load(Ordering::Relaxed), asked_once);
    }
}
