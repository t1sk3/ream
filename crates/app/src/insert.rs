//! Puts files into documents: the code for them, and copies in the project or
//! in another format where that is necessary.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::ImageFormat;
use ream_project::manage;
use ream_toolchain::on_path;
use ream_typeset::{eps, media, svg};

use crate::{languages::language_of, table::Table, viewer::Kind};

const MAX_TABLE: u64 = 50 * 1024 * 1024;

/// The document that files go into.
#[derive(Debug, Clone)]
pub struct Target {
    /// `latex` or `typst`.
    pub language: &'static str,
    /// Paths in the document start here.
    pub from: PathBuf,
    /// Files elsewhere are copied, because other people do not have them.
    pub project: PathBuf,
    /// Links work in LaTeX.
    pub has_links: bool,
}

/// The ending of the format that the compiler can read instead.
pub fn conversion(kind: Kind, language: &str) -> Option<&'static str> {
    use ImageFormat::{Bmp, Gif, Svg, Tiff, Webp};
    match (kind, language) {
        (Kind::Image(Svg), "latex") | (Kind::Eps, "typst") => Some("pdf"),
        (Kind::Image(Gif | Webp), "latex") | (Kind::Image(Bmp | Tiff), _) | (Kind::Video, _) => {
            Some("png")
        }
        _ => None,
    }
}

impl Target {
    /// Returns the code for a file, after copying and converting it if needed.
    /// `None` if it has no place in a document. Slow.
    pub fn prepare(&self, file: &Path) -> Result<Option<String>> {
        let file = file.canonicalize()?;
        let kind = Kind::of(&file);
        let file = if file.starts_with(&self.project) {
            file
        } else {
            manage::copy_into(&self.folder_for(kind), &file)?
        };
        let path = relative(&file, &self.from);
        if let Some(ending) = conversion(kind, self.language) {
            let converted = convert(&file, kind, ending)?;
            let picture = relative(&converted, &self.from);
            return Ok(Some(match (kind, self.language) {
                (Kind::Video, "typst") => {
                    format!("#link({}, image({}))", quote(&path), quote(&picture))
                }
                (Kind::Video, _) if self.has_links => {
                    format!("\\href{{run:{path}}}{{{}}}", self.picture(&picture))
                }
                _ => self.picture(&picture),
            }));
        }
        Ok(match (kind, language_of(&file), self.language) {
            (Kind::Image(_) | Kind::Pdf | Kind::Eps, ..) => Some(self.picture(&path)),
            (Kind::Table, ..) => {
                let size = fs::metadata(&file)?.len();
                ensure!(size <= MAX_TABLE, "the table is too large");
                let table = Table::read(&fs::read(&file)?)?;
                let code = table.code_for(&path, self.language);
                Some(code.map_err(anyhow::Error::msg)?)
            }
            (_, "latex", "latex") if path.ends_with(".tex") => {
                Some(format!("\\input{{{}}}", path.trim_end_matches(".tex")))
            }
            (_, "typst", "typst") => Some(format!("#include {}", quote(&path))),
            (_, "bibtex", "typst") => Some(format!("#bibliography({})", quote(&path))),
            _ => None,
        })
    }

    /// The same for a picture from the clipboard, in a folder that goes away.
    /// Windows gives screenshots as a bitmap of many megabytes. Only the PNG
    /// that the document can use goes into the project, not the bitmap too.
    pub fn prepare_pasted(&self, file: &Path) -> Result<Option<String>> {
        let kind = Kind::of(file);
        match conversion(kind, self.language) {
            // The drawing in an SVG can still be changed, unlike its PDF.
            Some("png") => self.prepare(&convert(file, kind, "png")?),
            _ => self.prepare(file),
        }
    }

    fn picture(&self, path: &str) -> String {
        if self.language == "typst" {
            format!("#image({})", quote(path))
        } else {
            format!("\\includegraphics[width=\\linewidth]{{{path}}}")
        }
    }

    /// Where the project keeps such files, or else beside the main file.
    fn folder_for(&self, kind: Kind) -> PathBuf {
        let usual: &[&str] = match kind {
            Kind::Image(_) | Kind::Pdf | Kind::Eps | Kind::Video => {
                &["figures", "images", "img", "graphics", "pictures", "assets"]
            }
            Kind::Table => &["data", "tables", "assets"],
            Kind::Font => &["fonts"],
            _ => &[],
        };
        let folders = fs::read_dir(&self.project).into_iter().flatten().flatten();
        let mut folders: Vec<_> = folders
            .filter(|it| it.file_type().is_ok_and(|it| it.is_dir()))
            .filter_map(|it| {
                let name = it.file_name().to_string_lossy().to_lowercase();
                let rank = usual.iter().position(|it| *it == name)?;
                Some((rank, it.path()))
            })
            .collect();
        folders.sort();
        match folders.into_iter().next() {
            Some((_, folder)) => folder,
            None => self.from.clone(),
        }
    }
}

/// Whether LaTeX code loads a package, perhaps through another one.
pub fn has_package(text: &str, package: &str) -> bool {
    let others: &[&str] = match package {
        "amsmath" => &["amsmath", "mathtools", "unicode-math"],
        "amssymb" => &["amssymb", "unicode-math", "newtxmath", "newpxmath"],
        "graphicx" => &["graphicx", "{beamer}"],
        _ => &[],
    };
    let mut names = others.iter().copied().chain([package]);
    names.any(|it| text.contains(it))
}

/// Makes a main file in LaTeX load a package. `None` if it is another file.
pub fn with_package(text: &str, package: &str) -> Option<String> {
    let start = text.find("\\documentclass")?;
    let class = &text[start..start + text[start..].find('}')?];
    let end = start + class.len() + 1;
    let (before, after) = text.split_at(end);
    Some(format!("{before}\n\\usepackage{{{package}}}{after}"))
}

/// How to write the path of `file` in a document in `folder`.
pub fn relative(file: &Path, folder: &Path) -> String {
    let shared = file.iter().zip(folder.iter()).take_while(|it| it.0 == it.1);
    let shared = shared.count();
    let up = folder.iter().skip(shared).map(|_| "..".to_string());
    let down = file.iter().skip(shared);
    let down = down.map(|it| it.to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

fn quote(path: &str) -> String {
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Writes it beside the original. A file of that name which is not older was
/// made from it before, by Ream or by the user, and is used as it is.
fn convert(file: &Path, kind: Kind, ending: &str) -> Result<PathBuf> {
    let changed = |path: &Path| fs::metadata(path).and_then(|it| it.modified()).ok();
    let target = file.with_extension(ending);
    if target.is_file() && changed(&target) >= changed(file) {
        return Ok(target);
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let bytes = match kind {
        Kind::Image(ImageFormat::Svg) => svg::to_pdf(file),
        Kind::Eps => {
            let program = eps::PROGRAMS.iter().find_map(|it| on_path(it));
            let program = program.context("this needs Ghostscript, which is not installed");
            program.and_then(|it| eps::to_pdf(&it, file))
        }
        Kind::Video => media::still(file, media::video_info(file).length),
        _ => to_png(file),
    };
    let bytes = bytes.with_context(|| format!("cannot convert {name}"))?;
    let (target, mut new) = manage::create_free(&target)?;
    new.write_all(&bytes)?;
    Ok(target)
}

fn to_png(file: &Path) -> Result<Vec<u8>> {
    let picture = image::ImageReader::open(file)?
        .with_guessed_format()?
        .decode()?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, image::ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_added_once() {
        assert_eq!(
            with_package("\\documentclass[a4paper]{article}\nx", "graphicx").unwrap(),
            "\\documentclass[a4paper]{article}\n\\usepackage{graphicx}\nx"
        );
        assert_eq!(with_package("\\section{Part}", "graphicx"), None);
        assert!(has_package("\\usepackage{a,graphicx}", "graphicx"));
        assert!(has_package("\\documentclass{beamer}", "graphicx"));
        assert!(has_package("\\usepackage{mathtools}", "amsmath"));
        assert!(!has_package("\\documentclass{article}", "amsmath"));
    }

    #[test]
    fn files_become_code() {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().canonicalize().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let outside = outside.path().canonicalize().unwrap();
        fs::create_dir(project.join("Images")).unwrap();
        fs::create_dir(project.join("parts")).unwrap();
        // Windows allows no quotes in file names.
        #[cfg(not(windows))]
        fs::write(project.join("a\"b.png"), "x").unwrap();
        fs::write(project.join("parts/one.tex"), "x").unwrap();
        let target = |language| Target {
            language,
            from: project.clone(),
            project: project.clone(),
            has_links: false,
        };
        let code = |language, file: PathBuf| target(language).prepare(&file).unwrap();
        let (latex, typst) = ("latex", "typst");
        #[cfg(not(windows))]
        assert_eq!(
            code(typst, project.join("a\"b.png")).unwrap(),
            "#image(\"a\\\"b.png\")"
        );
        assert_eq!(
            code(latex, project.join("parts/one.tex")).unwrap(),
            "\\input{parts/one}"
        );
        assert_eq!(code(typst, project.join("parts/one.tex")), None);

        // From outside, into the folder for pictures.
        let picture = image::DynamicImage::new_rgb8(3, 2);
        picture.save(outside.join("p.webp")).unwrap();
        for _ in 0..2 {
            assert_eq!(
                code(latex, outside.join("p.webp")).unwrap(),
                "\\includegraphics[width=\\linewidth]{Images/p.png}"
            );
        }
        assert_eq!(
            code(typst, outside.join("p.webp")).unwrap(),
            "#image(\"Images/p.webp\")"
        );
        let images = fs::read_dir(project.join("Images")).unwrap();
        assert_eq!(images.count(), 2);
        let from = Target {
            from: project.join("parts"),
            ..target(typst)
        };
        assert_eq!(
            from.prepare(&project.join("Images/p.png"))
                .unwrap()
                .unwrap(),
            "#image(\"../Images/p.png\")"
        );
        // A pasted bitmap leaves only the PNG, and only once.
        picture.save(outside.join("picture.bmp")).unwrap();
        for _ in 0..2 {
            for (language, code) in [
                (
                    latex,
                    "\\includegraphics[width=\\linewidth]{Images/picture.png}",
                ),
                (typst, "#image(\"Images/picture.png\")"),
            ] {
                let pasted = target(language).prepare_pasted(&outside.join("picture.bmp"));
                assert_eq!(pasted.unwrap().unwrap(), code);
            }
        }
        let images = fs::read_dir(project.join("Images")).unwrap();
        assert_eq!(images.count(), 3);
        fs::write(outside.join("bad.svg"), "no").unwrap();
        assert!(target(latex).prepare(&outside.join("bad.svg")).is_err());
    }
}
