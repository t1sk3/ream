use std::sync::Arc;

use anyhow::{Result, anyhow};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{Pdf, PdfData, page::Page},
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

/// A PDF whose pages are rendered one at a time.
pub struct Document(Pdf);

impl Document {
    pub fn open(pdf: Arc<Vec<u8>>) -> Result<Self> {
        Ok(Self(open(pdf)?))
    }

    /// Width and height of every page in points.
    pub fn page_sizes(&self) -> Vec<(f32, f32)> {
        let pages = self.0.pages().iter();
        pages.map(Page::render_dimensions).collect()
    }

    /// `page` counts from 0. `None` if it does not exist.
    pub fn render(&self, page: usize, scale: f32) -> Option<PageImage> {
        let page = self.0.pages().get(page)?;
        Some(render_one(page, &RenderCache::new(), scale))
    }

    /// A page as an SVG file. `page` counts from 0.
    pub fn svg(&self, page: usize) -> Option<String> {
        let page = self.0.pages().get(page)?;
        let white = hayro_svg::SvgRenderSettings { bg_color: [255; 4] };
        let cache = hayro_svg::RenderCache::new();
        Some(hayro_svg::convert(
            page,
            &cache,
            &InterpreterSettings::default(),
            &white,
        ))
    }
}

/// Renders every page. A `scale` of 1 is 72 dots per inch.
pub fn render_pages(pdf: Vec<u8>, scale: f32) -> Result<Vec<PageImage>> {
    let pdf = open(pdf)?;
    let cache = RenderCache::new();
    let pages = pdf.pages().iter();
    Ok(pages.map(|page| render_one(page, &cache, scale)).collect())
}

fn open(pdf: impl Into<PdfData>) -> Result<Pdf> {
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
