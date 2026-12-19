//! `cargo test --workspace --test download -- --ignored`

use std::process::Command;

use rustex_toolchain::{Progress, Tool, Toolbox};

#[test]
#[ignore = "downloads about 120 MB"]
fn downloaded_tools_run() {
    let root = tempfile::tempdir().unwrap();
    let toolbox = Toolbox::new(root.path().into());
    for tool in Tool::ALL {
        let program = toolbox.install(tool, &Progress::default()).unwrap();
        let output = Command::new(program).arg("--version").output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(text.contains(tool.version()), "{text}");
    }
}
