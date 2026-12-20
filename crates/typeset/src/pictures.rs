//! Writes the pages of a document as pictures.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context as _, Result, ensure};
use image::{ExtendedColorType, ImageFormat};

use crate::pdf::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
}

/// Sharp on paper: 300 dots per inch.
const SCALE: f32 = 300. / 72.;

impl Format {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }
}

/// Writes one page to `path`, or several to files with a number behind that
/// name. Returns them. Slow.
pub fn export(pdf: Arc<Vec<u8>>, format: Format, path: &Path) -> Result<Vec<PathBuf>> {
    let document = Document::open(pdf)?;
    let count = document.page_sizes().len();
    ensure!(count > 0, "the document has no pages");
    let files = files(path, format, count);
    if count > 1 {
        // Nobody was asked about these names.
        for file in &files {
            ensure!(!file.exists(), "{} is there already", file.display());
        }
    }
    for (page, file) in files.iter().enumerate() {
        let writing = || format!("writing {}", file.display());
        match format {
            Format::Png => {
                let picture = document.render(page, SCALE).context("no such page")?;
                image::save_buffer_with_format(
                    file,
                    &picture.rgba,
                    picture.width,
                    picture.height,
                    ExtendedColorType::Rgba8,
                    ImageFormat::Png,
                )
                .with_context(writing)?;
            }
            Format::Svg => {
                let picture = document.svg(page).context("no such page")?;
                fs::write(file, picture).with_context(writing)?;
            }
        }
    }
    Ok(files)
}

fn files(path: &Path, format: Format, count: usize) -> Vec<PathBuf> {
    let ending = format.ending();
    let has_ending = path
        .extension()
        .is_some_and(|it| it.eq_ignore_ascii_case(ending));
    let name = if has_ending {
        path.file_stem()
    } else {
        path.file_name()
    };
    let name = name.unwrap_or_default().to_string_lossy();
    if count == 1 {
        return vec![path.with_file_name(format!("{name}.{ending}"))];
    }
    // Sorted by name, they are in order.
    let digits = count.to_string().len();
    let numbers = 1..=count;
    let files = numbers.map(|it| path.with_file_name(format!("{name}-{it:0digits$}.{ending}")));
    files.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typst::Compiler;

    fn pdf(text: &str) -> Arc<Vec<u8>> {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("a.typ");
        fs::write(&main, text).unwrap();
        let mut compiler = Compiler::new(folder.path(), &main).unwrap();
        Arc::new(compiler.compile(&[]).pdf.unwrap())
    }

    #[test]
    fn pages_become_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("my.paper.png");
        let text = "#set page(width: 72pt, height: 36pt, margin: 0pt)\n#rect(fill: red)\n";
        let one = pdf(text);
        let files = export(one.clone(), Format::Png, &path).unwrap();
        assert_eq!(files, std::slice::from_ref(&path));
        let picture = image::open(&path).unwrap().to_rgba8();
        assert_eq!(picture.dimensions(), (300, 150));
        assert_eq!(picture.get_pixel(20, 20).0, [255, 65, 54, 255]);
        let files = export(one, Format::Svg, &path).unwrap();
        assert_eq!(files, [folder.path().join("my.paper.png.svg")]);
        let svg = fs::read_to_string(&files[0]).unwrap();
        assert!(svg.contains("<svg") && svg.contains("</svg>"), "{svg}");

        let two = pdf(&format!("{text}#pagebreak()\nA"));
        let files = export(two.clone(), Format::Png, &path).unwrap();
        let names = ["my.paper-1.png", "my.paper-2.png"].map(|it| folder.path().join(it));
        assert_eq!(files, names);
        assert!(export(two, Format::Png, &path).is_err());
    }
}
