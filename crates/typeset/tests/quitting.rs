//! Quitting stops builds. A test program of its own, as it stops every build
//! of the process.
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    thread,
    time::{Duration, Instant},
};

use ream_typeset::{
    latex::{Builder, Cancel, Engine},
    scratch, stop_all,
};

#[test]
fn quitting_stops_builds_and_leaves_nothing() {
    // A latexmk that never ends.
    let programs = tempfile::tempdir().unwrap();
    let latexmk = programs.path().join("latexmk");
    fs::write(&latexmk, "#!/bin/sh\nsleep 30\n").unwrap();
    fs::set_permissions(&latexmk, fs::Permissions::from_mode(0o755)).unwrap();
    let project = tempfile::tempdir().unwrap();
    let main = project.path().join("main.tex");
    fs::write(&main, "\\documentclass{article}").unwrap();

    let builder = Builder::new(project.path(), &main).unwrap();
    let session = scratch::folder();
    assert!(session.starts_with(std::env::temp_dir()));
    assert!(fs::read_dir(&session).unwrap().count() > 1);
    let engine = Engine::Latexmk(Some(programs.path().to_path_buf()));
    let building = thread::spawn(move || builder.build(&engine, &Cancel::default()));
    thread::sleep(Duration::from_millis(500));

    let start = Instant::now();
    assert!(stop_all(Duration::from_secs(5)));
    assert!(building.join().unwrap().unwrap().is_none());
    assert!(start.elapsed() < Duration::from_secs(5));

    scratch::remove_own();
    assert!(!session.exists());
}
