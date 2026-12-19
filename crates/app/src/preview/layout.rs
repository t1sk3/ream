//! Where pages are on screen.

use std::ops::RangeInclusive;

/// Space around and between pages, whatever the zoom.
pub const GAP: f32 = 16.;

/// Screen pixels per PDF point.
pub const LIMITS: RangeInclusive<f32> = 0.2..=6.0;

/// Screen pixels per PDF point at which a page has its size on paper.
pub const FULL_SIZE: f32 = 96. / 72.;

/// Pages below each other, in the middle of the pane. Positions are in pixels
/// from the top left corner of everything that can be scrolled to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Widths and heights in points.
    pub pages: Vec<(f32, f32)>,
    pub zoom: f32,
    pub pane_width: f32,
}

impl Layout {
    /// The zoom at which the widest page fills the pane.
    pub fn fitting_zoom(&self) -> f32 {
        let widest = self.widest();
        if widest <= 0. || self.pane_width <= 0. {
            return FULL_SIZE;
        }
        ((self.pane_width - 2. * GAP) / widest).clamp(*LIMITS.start(), *LIMITS.end())
    }

    fn widest(&self) -> f32 {
        self.pages.iter().map(|it| it.0).fold(0., f32::max)
    }

    pub fn width(&self) -> f32 {
        self.pane_width.max(self.widest() * self.zoom + 2. * GAP)
    }

    pub fn height(&self) -> f32 {
        self.top_of(self.pages.len())
    }

    pub fn top_of(&self, page: usize) -> f32 {
        let above = self.pages.iter().take(page);
        GAP + above.map(|it| it.1 * self.zoom + GAP).sum::<f32>()
    }

    pub fn left_of(&self, page: usize) -> f32 {
        let width = self.pages.get(page).map_or(0., |it| it.0);
        (self.width() - width * self.zoom) / 2.
    }

    /// The page at or above a position, and the point on it.
    pub fn locate(&self, (x, y): (f32, f32)) -> (usize, (f32, f32)) {
        let (mut page, mut top) = (0, GAP);
        for (index, above) in self.pages.iter().enumerate() {
            let next = top + above.1 * self.zoom + GAP;
            if next > y || index + 1 == self.pages.len() {
                break;
            }
            (page, top) = (index + 1, next);
        }
        let point = ((x - self.left_of(page)) / self.zoom, (y - top) / self.zoom);
        (page, point)
    }

    pub fn position_of(&self, page: usize, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.left_of(page) + x * self.zoom,
            self.top_of(page) + y * self.zoom,
        )
    }

    /// The pages that are at least partly between two heights.
    pub fn between(&self, top: f32, bottom: f32) -> Vec<usize> {
        let mut start = GAP;
        let mut found = Vec::new();
        for (index, page) in self.pages.iter().enumerate() {
            let end = start + page.1 * self.zoom;
            if end >= top && start <= bottom {
                found.push(index);
            }
            start = end + GAP;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(zoom: f32, pane_width: f32) -> Layout {
        Layout {
            pages: vec![(100., 200.), (200., 100.), (100., 200.)],
            zoom,
            pane_width,
        }
    }

    #[test]
    fn fits_the_widest_page() {
        assert_eq!(layout(1., 432.).fitting_zoom(), 2.);
        assert_eq!(layout(1., 10.).fitting_zoom(), *LIMITS.start());
        assert_eq!(layout(1., 1e6).fitting_zoom(), *LIMITS.end());
        assert_eq!(Layout::default().fitting_zoom(), FULL_SIZE);
    }

    #[test]
    fn centers_pages() {
        let wide = layout(1., 400.);
        assert_eq!((wide.left_of(0), wide.left_of(1)), (150., 100.));
        // Wider than the pane.
        let narrow = layout(2., 100.);
        assert_eq!(narrow.width(), 432.);
        assert_eq!((narrow.left_of(0), narrow.left_of(1)), (116., GAP));
    }

    #[test]
    fn finds_points_again() {
        let layout = layout(1.5, 300.);
        for page in 0..3 {
            let position = layout.position_of(page, (10., 20.));
            let (found, (x, y)) = layout.locate(position);
            assert_eq!(found, page);
            assert!((x - 10.).abs() < 0.01 && (y - 20.).abs() < 0.01);
        }
        assert_eq!(layout.locate((0., 0.)).0, 0);
        assert_eq!(layout.locate((0., 1e6)).0, 2);
    }

    #[test]
    fn knows_what_is_visible() {
        let layout = layout(1., 300.);
        assert_eq!(layout.between(0., 100.), [0]);
        assert_eq!(layout.between(210., 240.), [0, 1]);
        assert_eq!(layout.between(0., layout.height()), [0, 1, 2]);
    }
}
