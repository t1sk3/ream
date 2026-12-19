//! Renders a `.pdf` or `.typ` file to PNGs: `render <file> <out-dir> [scale]`

use std::{env, fs, path::PathBuf, time::Instant};

use anyhow::{Context as _, Result};
use rustex_typeset::{pdf, typst::Compiler};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let usage = "usage: render <file> <out-dir> [scale]";
    let file = PathBuf::from(args.next().context(usage)?).canonicalize()?;
    let out = PathBuf::from(args.next().context(usage)?);
    let scale = args.next().map_or(Ok(2.0), |scale| scale.parse())?;
    let bytes = if file.extension().is_some_and(|it| it == "typ") {
        let root = file.parent().context("no parent folder")?;
        let mut compiler = Compiler::new(root, &file)?;
        let text = fs::read_to_string(&file)?;
        for attempt in ["first", "unchanged"] {
            let start = Instant::now();
            compiler.compile(&text);
            println!("{attempt} compile: {:?}", start.elapsed());
        }
        let output = compiler.compile(&text);
        println!("{:#?}", output.problems);
        output.pdf.context("the document has errors")?
    } else {
        fs::read(&file)?
    };
    let start = Instant::now();
    let pages = pdf::render_pages(bytes, scale)?;
    println!("{} pages rendered in {:?}", pages.len(), start.elapsed());
    fs::create_dir_all(&out)?;
    for (index, page) in pages.into_iter().enumerate() {
        image::RgbaImage::from_raw(page.width, page.height, page.rgba)
            .context("unexpected image size")?
            .save(out.join(format!("{:03}.png", index + 1)))?;
    }
    Ok(())
}
