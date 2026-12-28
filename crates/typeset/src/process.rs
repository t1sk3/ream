//! Runs compilers that are programs of their own.

use std::{
    io::ErrorKind,
    process::{Child, Command},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};

/// Stops the build it was handed to.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Ream is quitting: every build stops, and no new one starts.
static QUITTING: AtomicBool = AtomicBool::new(false);
/// What stops the programs that `run` waits for.
static RUNNING: Mutex<Vec<Cancel>> = Mutex::new(Vec::new());

fn running() -> MutexGuard<'static, Vec<Cancel>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stops every build, for quitting, and waits up to `patience` for the
/// programs to end. Returns whether they all did.
pub fn stop_all(patience: Duration) -> bool {
    QUITTING.store(true, Ordering::Relaxed);
    wait_while(patience, || !running().is_empty())
}

/// Waits up to `patience` until every program that was cancelled has ended.
/// Returns whether they all did. None of them starts after that, also if its
/// build had only just begun.
pub fn wait_for_cancelled(patience: Duration) -> bool {
    wait_while(patience, || running().iter().any(Cancel::is_cancelled))
}

fn wait_while(patience: Duration, is_running: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while is_running() {
        if start.elapsed() > patience {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Lists a running program for as long as it lives.
struct Listed(Cancel);

impl Listed {
    /// `None` if it may not start. That is looked up while nobody else reads
    /// the list, so that whoever cancels it and then waits does not miss it.
    fn new(cancel: &Cancel) -> Option<Self> {
        let mut running = running();
        if cancel.is_cancelled() || QUITTING.load(Ordering::Relaxed) {
            return None;
        }
        running.push(cancel.clone());
        Some(Self(cancel.clone()))
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        let mut running = running();
        if let Some(at) = running.iter().position(|it| Arc::ptr_eq(&it.0, &self.0.0)) {
            running.swap_remove(at);
        }
    }
}

/// Keeps Windows from opening a console.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// Runs a program called `name` for people. Returns whether the command succeeded, or `None` if it was cancelled.
pub fn run(command: &mut Command, name: &str, cancel: &Cancel) -> Result<Option<bool>> {
    // latexmk starts other programs, which have to stop with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, NO_WINDOW);
    let is_stopped = || cancel.is_cancelled() || QUITTING.load(Ordering::Relaxed);
    let Some(_listed) = Listed::new(cancel) else {
        return Ok(None);
    };
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            bail!("{name} is not installed")
        }
        Err(error) => return Err(error).with_context(|| format!("starting {name}")),
    };
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.success()));
        }
        if is_stopped() {
            stop(&mut child);
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn stop(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if let Some(group) = Pid::from_raw(child.id().cast_signed()) {
        kill_process_group(group, Signal::KILL).ok();
    }
}

#[cfg(windows)]
fn stop(child: &mut Child) {
    use std::process::Stdio;
    ream_toolchain::hidden("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
    child.kill().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a file at the start, and one at the end, which takes long.
    #[cfg(unix)]
    const SLOW: [&str; 3] = ["sh", "-c", "touch started; sleep 30; touch over"];
    /// `timeout` needs a console, so this waits with `ping`.
    #[cfg(windows)]
    const SLOW: [&str; 3] = [
        "cmd",
        "/C",
        "echo x> started & ping -n 30 127.0.0.1 > nul & echo x> over",
    ];

    #[test]
    fn a_cancelled_program_is_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let started = folder.path().join("started");
        let cancel = Cancel::default();
        let start = |cancel: &Cancel| {
            let (cancel, folder) = (cancel.clone(), folder.path().to_path_buf());
            thread::spawn(move || {
                let mut command = Command::new(SLOW[0]);
                command.args(&SLOW[1..]);
                run(command.current_dir(folder), SLOW[0], &cancel).unwrap()
            })
        };
        let program = start(&cancel);
        while !started.exists() {
            thread::sleep(Duration::from_millis(5));
        }
        // One that was not cancelled goes on, and is not waited for.
        let is_running = || running().iter().any(|it| Arc::ptr_eq(&it.0, &cancel.0));
        assert!(wait_for_cancelled(Duration::from_secs(10)));
        assert!(is_running());
        cancel.cancel();
        assert!(wait_for_cancelled(Duration::from_secs(10)));
        assert!(!is_running());
        assert_eq!(program.join().unwrap(), None);

        std::fs::remove_file(&started).unwrap();
        assert_eq!(start(&cancel).join().unwrap(), None);
        assert!(!started.exists());
    }
}
