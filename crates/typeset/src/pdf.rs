use std::sync::Arc;

use anyhow::{Result, anyhow};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
        InterpreterCache, InterpreterSettings, SoftMask, TransformExt as _,
        font::{Glyph, GlyphRun},
        hayro_cmap::BfString,
        interpret_page,
        kurbo::{Affine, BezPath, Point, Rect, Shape as _},
    },
    hayro_syntax::{Pdf, PdfData, page::Page},
    render,
    vello_cpu::color::palette::css::WHITE,
};

pub use crate::spoken::Paragraph;
use crate::{
    Spot,
    words::{Clicked, Joiner, Next, Plain},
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

    /// The text of a page, line by line, as far as its fonts tell what their
    /// glyphs are. `page` counts from 0. `None` if it does not exist.
    pub fn text(&self, page: usize) -> Option<String> {
        Some(self.read(page)?.lines())
    }

    /// The words of a page in the order of reading, with their places.
    /// `page` counts from 0. Empty if it does not exist.
    pub fn words(&self, page: usize) -> Vec<PageWord> {
        self.read(page).map(|it| it.words()).unwrap_or_default()
    }

    /// The word at a point with those around it, if there is one.
    pub fn word_at(&self, spot: Spot) -> Option<Clicked> {
        let words = self.words(spot.page);
        let index = nearest(&words, f64::from(spot.x), f64::from(spot.y))?;
        let plain: Vec<_> = words.into_iter().map(|it| it.plain).collect();
        Some(Clicked::new(&plain, index))
    }

    /// The text of a page to read aloud. Empty if there is none on it, such as
    /// on a scan. `None` if the page does not exist.
    pub fn paragraphs(&self, page: usize) -> Option<Vec<Paragraph>> {
        self.read(page)
            .map(|reader| crate::spoken::paragraphs(&reader.pieces))
    }

    fn read(&self, page: usize) -> Option<TextReader> {
        let page = self.0.pages().get(page)?;
        let (width, height) = page.render_dimensions();
        let cache = InterpreterCache::new();
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut reader = TextReader::default();
        interpret_page(page, &mut context, &mut reader);
        Some(reader)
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

/// A glyph with its text, where it is on the page: from the left of its ink
/// to the right and from its top to its bottom, on a line at `y`, which grows
/// downwards.
pub(crate) struct Piece {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub y: f64,
    pub size: f64,
    pub text: String,
}

/// A word on a page.
pub struct PageWord {
    pub plain: Plain,
    /// Two if it is broken at the end of a line.
    pub parts: Vec<Part>,
}

/// Where a word is, or the part of it on one line, in points from the top
/// left corner of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub left: f64,
    pub right: f64,
    pub baseline: f64,
    /// Of the font.
    pub size: f64,
}

/// The word at a point, or right beside it.
fn nearest(words: &[PageWord], x: f64, y: f64) -> Option<usize> {
    let parts = words
        .iter()
        .enumerate()
        .flat_map(|(index, word)| word.parts.iter().map(move |part| (index, part)));
    let on_row = parts.filter(|(_, part)| {
        let below = y - part.baseline;
        (-part.size..part.size * 0.4).contains(&below)
    });
    on_row
        .map(|(index, part)| (index, part, (part.left - x).max(x - part.right).max(0.0)))
        .filter(|(_, part, beside)| *beside < part.size * 0.5)
        .min_by(|a, b| {
            // Rows can overlap: then the middle of the letters decides.
            let above = |part: &Part| (part.baseline - part.size * 0.3 - y).abs();
            a.2.total_cmp(&b.2).then(above(a.1).total_cmp(&above(b.1)))
        })
        .map(|(index, ..)| index)
}

/// Collects the glyphs of a page and nothing else.
#[derive(Default)]
struct TextReader {
    pieces: Vec<Piece>,
}

/// Words are further apart than the letters in them, in parts of the size.
const SPACE: f64 = 0.2;

impl TextReader {
    /// The glyphs in the order the page draws them, which is the order of
    /// reading in what Typst and LaTeX write, as lines of words.
    fn lines(&self) -> String {
        let mut text = String::new();
        let mut before: Option<&Piece> = None;
        for piece in &self.pieces {
            if let Some(last) = before {
                let size = last.size.max(piece.size);
                let down = piece.y - last.y;
                if down.abs() > size * 0.5 || piece.right < last.left {
                    // A gap of more than a line is a new paragraph.
                    text.push_str(if down > size * 2.0 { "\n\n" } else { "\n" });
                } else if piece.left - last.right > size * SPACE {
                    text.push(' ');
                }
            }
            text.push_str(&piece.text);
            before = Some(piece);
        }
        text.trim().to_owned()
    }

    fn words(&self) -> Vec<PageWord> {
        let mut words = Vec::new();
        let mut joiner = Joiner::default();
        let mut parts: Vec<Part> = Vec::new();
        let mut before: Option<&Piece> = None;
        let mut add = |text: Option<String>, is_cut: bool, parts: &mut Vec<Part>| {
            if let Some(text) = text {
                words.push(PageWord {
                    plain: Plain { text, is_cut },
                    parts: std::mem::take(parts),
                });
            }
        };
        for piece in &self.pieces {
            let mut is_other_row = false;
            if let Some(last) = before {
                let size = last.size.max(piece.size);
                let down = (piece.y - last.y).abs();
                is_other_row = down > size * 0.5 || piece.right < last.left;
                // Such as the number of a footnote.
                let is_raised = down > size * 0.2 && last.size.min(piece.size) < size * 0.9;
                let is_apart = piece.left - last.right > size * SPACE;
                let goes_on =
                    is_other_row && joiner.is_open() && piece.text.starts_with(char::is_alphabetic);
                if (is_other_row || is_raised || is_apart) && !goes_on {
                    let is_cut = is_other_row && joiner.is_open();
                    add(joiner.finish(), is_cut, &mut parts);
                }
            }
            before = Some(piece);
            let part = Part {
                left: piece.left,
                right: piece.right,
                baseline: piece.y,
                size: piece.size,
            };
            for letter in piece.text.chars() {
                match joiner.push(letter) {
                    Next::Same => match parts.last_mut() {
                        Some(last) if !is_other_row => {
                            last.left = last.left.min(part.left);
                            last.right = last.right.max(part.right);
                        }
                        Some(_) => parts.push(part),
                        // An accent before its letter.
                        None => {}
                    },
                    Next::New(old) => {
                        add(old, false, &mut parts);
                        parts = vec![part];
                    }
                    Next::End(old) => add(old, false, &mut parts),
                }
                is_other_row = false;
            }
        }
        let is_cut = joiner.is_open();
        add(joiner.finish(), is_cut, &mut parts);
        words
    }
}

impl<'a> Device<'a> for TextReader {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let Some(text) = glyph.as_unicode() else {
                continue;
            };
            let text = match text {
                BfString::Char(it) => it.to_string(),
                BfString::String(it) => it,
            };
            // Glyphs are drawn at a size of 1000 units.
            let place: Affine = props.transform * glyph.transform();
            let origin = place * Point::ORIGIN;
            let size = (place * Point::new(0.0, 1000.0)).distance(origin);
            // Letters go a little below the line that they stand on.
            let usual = (origin.y - size * 0.8, origin.y + size * 0.25);
            let (left, right, (top, bottom)) = match &**glyph {
                Glyph::Outline(outline) => {
                    let ink = outline.outline().bounding_box();
                    let left = (place * Point::new(ink.x0, 0.0)).x;
                    let right = (place * Point::new(ink.x1, 0.0)).x;
                    let ends = [ink.y0, ink.y1].map(|y| (place * Point::new(0.0, y)).y);
                    let height = (ends[0].min(ends[1]), ends[0].max(ends[1]));
                    // A glyph without ink, such as a space, takes no room.
                    if ink.width() > 0.0 {
                        (left, right, height)
                    } else {
                        (origin.x, origin.x, usual)
                    }
                }
                Glyph::Type3(glyph) => {
                    let advance = f64::from(glyph.advance_width().unwrap_or(500.0));
                    (origin.x, (place * Point::new(advance, 0.0)).x, usual)
                }
            };
            if text.trim().is_empty() {
                continue;
            }
            self.pieces.push(Piece {
                left,
                right,
                top,
                bottom,
                y: origin.y,
                size,
                text,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
