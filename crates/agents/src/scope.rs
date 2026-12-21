use std::path::{Component, Path, PathBuf};

/// Whether an agent may touch a file without asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// Part of the project. Symlinks are resolved.
    Project(PathBuf),
    /// Elsewhere, possibly through a symlink inside the project.
    Outside(PathBuf),
}

/// Finds out where `path` really leads. `root` must be canonical. The file need
/// not exist. `None` for paths that are relative or cannot be resolved.
pub fn access(root: &Path, path: &Path) -> Option<Access> {
    if !path.is_absolute() {
        return None;
    }
    // Resolve the part that exists, then add the rest.
    let existing = path.ancestors().find(|it| it.symlink_metadata().is_ok())?;
    let mut real = existing.canonicalize().ok()?;
    for part in path.strip_prefix(existing).ok()?.components() {
        match part {
            Component::Normal(name) => real.push(name),
            // Cannot be resolved without the folders before it.
            Component::ParentDir => return None,
            _ => {}
        }
    }
    Some(if real.starts_with(root) {
        Access::Project(real)
    } else {
        Access::Outside(real)
    })
}

/// Whether a project file is hidden or in a hidden folder. Such files often
/// hold programs or settings that run by themselves, as in `.git/hooks`.
pub fn is_hidden(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|path| {
        path.components()
            .any(|it| it.as_os_str().to_string_lossy().starts_with('.'))
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn sees_through_detours() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let root = folder.join("project");
        fs::create_dir_all(root.join("parts")).unwrap();
        fs::create_dir_all(folder.join("project-other")).unwrap();
        fs::write(folder.join("secret"), "").unwrap();

        let inside = |path: &str| Some(Access::Project(root.join(path)));
        assert_eq!(access(&root, &root.join("new.tex")), inside("new.tex"));
        assert_eq!(access(&root, &root.join("a/b/c.tex")), inside("a/b/c.tex"));
        assert_eq!(access(&root, &root.join("parts/../x")), inside("x"));

        let secret = Some(Access::Outside(folder.join("secret")));
        assert_eq!(access(&root, &root.join("../secret")), secret);
        assert_eq!(access(&root, &root.join("parts/../../secret")), secret);
        assert!(matches!(
            access(&root, &folder.join("project-other/x")),
            Some(Access::Outside(_))
        ));
        // Unix cannot go back out of a folder that is not there; Windows
        // reads `..` by its letters. Never inside, either way.
        let detour = access(&root, &root.join("missing/../../secret"));
        if cfg!(windows) {
            assert_eq!(detour, secret);
        } else {
            assert_eq!(detour, None);
        }
        assert_eq!(access(&root, Path::new("new.tex")), None);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&folder, root.join("out")).unwrap();
            assert_eq!(access(&root, &root.join("out/secret")), secret);
            // A link to nothing must not be taken for a new file.
            std::os::unix::fs::symlink(folder.join("gone"), root.join("dead")).unwrap();
            assert_eq!(access(&root, &root.join("dead")), None);
        }
    }
}
