use anyhow::{Result, anyhow};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{Pdf, page::Page},
    render,
    vello_cpu::color::palette::css::WHITE,
};

/// hayro addresses pixels with `u16`; stay well below that and bound memory.
const MAX_SIDE: f32 = 8192.0;

pub struct PageImage {
    pub width: u32,
    pub height: u32,
    /// Opaque RGBA, four bytes per pixel, rows from the top.
    pub rgba: Vec<u8>,
}

/// Renders every page. A `scale` of 1 is 72 dots per inch.
pub fn render_pages(pdf: Vec<u8>, scale: f32) -> Result<Vec<PageImage>> {
    let pdf = open(pdf)?;
    let cache = RenderCache::new();
    let pages = pdf.pages().iter();
    Ok(pages.map(|page| render_one(page, &cache, scale)).collect())
}

/// Renders one page, counted from 0, or returns `None` if it does not exist.
pub fn render_page(pdf: Vec<u8>, page: usize, scale: f32) -> Result<Option<PageImage>> {
    let pdf = open(pdf)?;
    let page = pdf.pages().get(page);
    Ok(page.map(|page| render_one(page, &RenderCache::new(), scale)))
}

fn open(pdf: Vec<u8>) -> Result<Pdf> {
    Pdf::new(pdf).map_err(|error| anyhow!("unreadable PDF: {error:?}"))
}

fn render_one<'a>(page: &'a Page<'a>, cache: &RenderCache<'a>, scale: f32) -> PageImage {
    let (width, height) = page.render_dimensions();
    let scale = scale.min(MAX_SIDE / width.max(height));
    let pixmap = render(
        page,
        cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    PageImage {
        width: pixmap.width().into(),
        height: pixmap.height().into(),
        rgba: pixmap.data_as_u8_slice().to_vec(),
    }
}
