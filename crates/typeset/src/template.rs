//! Starts projects from the templates on Typst Universe.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context as _, Result, anyhow, ensure};
use typst::syntax::package::{PackageManifest, PackageSpec};

use crate::packages::Packages;

/// A template on this computer.
pub struct Template {
    files: PathBuf,
    main: PathBuf,
}

impl Template {
    /// Downloads the package if necessary. Slow.
    pub fn get(spec: &str) -> Result<Self> {
        let spec: PackageSpec = spec.parse().map_err(|it| anyhow!("{it}"))?;
        let root = Packages::shared().obtain(&spec);
        let root = root.map_err(|it| anyhow!("{it}"))?;
        Self::read(root.path())
    }

    fn read(package: &Path) -> Result<Self> {
        let manifest = fs::read_to_string(package.join("typst.toml"))?;
        let manifest: PackageManifest =
            toml::from_str(&manifest).context("its typst.toml has mistakes")?;
        let template = manifest.template.context("it is not a template")?;
        let main = inside(&template.entrypoint)?;
        let files = package.join(inside(&template.path)?);
        ensure!(files.join(&main).is_file(), "its main file is missing");
        Ok(Self { files, main })
    }

    /// Copies the files into an empty folder and returns the main one.
    pub fn copy_to(&self, folder: &Path) -> Result<PathBuf> {
        copy(&self.files, folder)?;
        Ok(folder.join(&self.main))
    }
}

/// Packages are written by anyone, and have no business elsewhere.
fn inside(path: &str) -> Result<PathBuf> {
    let parts = Path::new(path).components();
    let parts = parts.filter(|it| *it != Component::CurDir);
    let parts = parts.map(|it| match it {
        Component::Normal(_) => Ok(it),
        _ => Err(anyhow!("it refers to files outside of the package")),
    });
    parts.collect()
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, target) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else if kind.is_file() {
            // Not with `fs::copy`, because the original may be read-only.
            fs::write(&target, fs::read(entry.path())?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(path: &str, main: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let manifest = format!(
            "[package]\nname = \"a\"\nversion = \"1.0.0\"\nentrypoint = \"lib.typ\"\n\
             [template]\npath = \"{path}\"\nentrypoint = \"{main}\"\n"
        );
        fs::write(folder.path().join("typst.toml"), manifest).unwrap();
        let chapters = folder.path().join("template/chapters");
        fs::create_dir_all(&chapters).unwrap();
        fs::write(folder.path().join("template/main.typ"), "main").unwrap();
        fs::write(chapters.join("one.typ"), "one").unwrap();
        folder
    }

    #[test]
    fn copies_a_template() {
        let package = package("./template", "main.typ");
        let target = tempfile::tempdir().unwrap();
        let template = Template::read(package.path()).unwrap();
        let main = template.copy_to(target.path()).unwrap();
        assert_eq!(fs::read_to_string(main).unwrap(), "main");
        assert!(target.path().join("chapters/one.typ").exists());
        assert!(!target.path().join("typst.toml").exists());
    }

    #[test]
    fn templates_stay_inside_their_package() {
        for (path, main) in [
            ("..", "a"),
            ("/etc", "hosts"),
            ("template", "../typst.toml"),
        ] {
            assert!(
                Template::read(package(path, main).path()).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    #[ignore = "downloads a package into the cache folder of Typst"]
    fn real_templates_start_projects() {
        let template = Template::get("@preview/charged-ieee:0.1.4").unwrap();
        let target = tempfile::tempdir().unwrap();
        assert!(template.copy_to(target.path()).unwrap().exists());
    }
}
