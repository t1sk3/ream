//! EPS figures are programs that only Ghostscript can run.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use anyhow::{Context as _, Result, ensure};

use crate::{latex::Cancel, process::run};

/// Some never end.
const PATIENCE: Duration = Duration::from_secs(30);

/// What Ghostscript is called, depending on the system.
pub const PROGRAMS: [&str; 3] = ["gs", "gswin64c", "gswin32c"];

/// Turns a figure into a PDF file with the figure's size.
pub fn to_pdf(ghostscript: &Path, file: &Path) -> Result<Vec<u8>> {
    // A relative name could look like an option.
    let file = file.canonicalize()?;
    let folder = tempfile::tempdir()?;
    let target = folder.path().join("figure.pdf");
    let mut command = Command::new(ghostscript);
    command
        // It may not read or write other files.
        .args(["-dSAFER", "-dBATCH", "-dNOPAUSE", "-dEPSCrop", "-q"])
        .arg("-sDEVICE=pdfwrite")
        .arg({
            let mut output = std::ffi::OsString::from("-sOutputFile=");
            output.push(&target);
            output
        })
        .arg(plain(&file))
        .current_dir(folder.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let cancel = Cancel::default();
    let timer = cancel.clone();
    thread::spawn(move || {
        thread::sleep(PATIENCE);
        timer.cancel();
    });
    let is_done = run(&mut command, "Ghostscript", &cancel)?;
    let is_done = is_done.context(tr!("Ghostscript took too long"))?;
    ensure!(is_done, tr!("Ghostscript found an error in it"));
    Ok(fs::read(target)?)
}

/// Ghostscript does not know the long form of paths on Windows.
fn plain(file: &Path) -> &Path {
    let text = file.to_str().and_then(|it| it.strip_prefix(r"\\?\"));
    text.filter(|it| !it.starts_with("UNC"))
        .map_or(file, Path::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs Ghostscript"]
    fn figures_become_pdf() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a b.eps");
        let start = "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 72 36\n";
        fs::write(&file, format!("{start}0 0 72 36 rectfill showpage\n")).unwrap();
        let pdf = to_pdf(Path::new("gs"), &file).unwrap();
        let document = crate::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
        assert_eq!(document.page_sizes(), [(72., 36.)]);

        // It must not reach other files.
        let secret = folder.path().join("secret");
        fs::write(&secret, "x").unwrap();
        let evil = format!("{start}({}) (r) file pop showpage\n", secret.display());
        fs::write(&file, evil).unwrap();
        assert!(to_pdf(Path::new("gs"), &file).is_err());
    }
}
