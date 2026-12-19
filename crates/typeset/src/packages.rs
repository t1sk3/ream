//! Packages for Typst, from the same folders that the `typst` command uses, or
//! else from Typst Universe.

use std::{
    any::Any,
    collections::HashMap,
    io::{self, Read},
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
        let (size, source) = rustex_toolchain::open_url(url)?;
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
