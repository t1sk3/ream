//! `cargo test --workspace --test download -- --ignored`

use std::process::Command;

use rustex_toolchain::{Progress, Tool, Toolbox, Version};

#[test]
#[ignore = "downloads about 200 MB"]
fn downloaded_tools_run() {
    let root = tempfile::tempdir().unwrap();
    let toolbox = Toolbox::new(root.path().into());
    for tool in Tool::ALL {
        let program = toolbox.install(tool, &Progress::default()).unwrap();
        let output = Command::new(program).arg("--version").output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let version = match tool {
            Tool::Biber => "2.17",
            _ => tool.version(),
        };
        assert!(text.contains(version), "{text}");
    }
    // An older one beside it, and one of a tool that is built in.
    for (tool, version) in [(Tool::Tectonic, "0.16.9"), (Tool::Typst, "0.14.2")] {
        let version = Version::parse(version).unwrap();
        let listed = tool.releases().unwrap();
        let release = tool.release(&version).unwrap();
        assert!(release.is_checked() && listed.contains(&release));
        let program = toolbox.install_release(&release, &Progress::default());
        let output = Command::new(program.unwrap()).arg("--version").output();
        let text = String::from_utf8_lossy(&output.unwrap().stdout).into_owned();
        assert!(text.contains(&version.to_string()), "{text}");
    }
    assert_eq!(toolbox.versions(Tool::Tectonic).len(), 2);
}
