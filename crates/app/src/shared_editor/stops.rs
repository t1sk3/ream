//! The places to fill in of suggestions that were taken.

use std::ops::Range;

use rustex_project::TextEdit;

/// The places of one suggestion.
#[derive(Debug)]
struct Form {
    stops: Vec<Vec<Range<usize>>>,
    current: usize,
}

/// A suggestion may be taken inside of a place of another one, so there can be
/// several, the innermost last.
#[derive(Debug, Default)]
pub struct Stops(Vec<Form>);

impl Stops {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Starts with text that was put at `offset`. Returns the first place.
    pub fn start(
        &mut self,
        offset: usize,
        stops: &[Vec<Range<usize>>],
        is_block: bool,
    ) -> Option<Vec<Range<usize>>> {
        if is_block {
            // Tab indents in there, so it should not lead out.
            self.clear();
        }
        let move_by = |it: &Range<usize>| it.start + offset..it.end + offset;
        let stops: Vec<Vec<_>> = stops
            .iter()
            .map(|it| it.iter().map(move_by).collect())
            .collect();
        let first = stops.first()?.clone();
        if stops.len() > 1 {
            self.0.push(Form { stops, current: 0 });
        }
        Some(first)
    }

    /// Where Tab leads from a caret, or back.
    pub fn step(&mut self, caret: usize, back: bool) -> Option<Vec<Range<usize>>> {
        while let Some(form) = self.0.last_mut() {
            let here = &form.stops[form.current];
            let is_here = here.iter().any(|it| (it.start..=it.end).contains(&caret));
            let next = if back {
                form.current.checked_sub(1)
            } else {
                Some(form.current + 1)
            };
            let Some(next) = next.filter(|_| is_here) else {
                self.0.pop();
                continue;
            };
            let place = form.stops[next].clone();
            form.current = next;
            if next + 1 == form.stops.len() {
                self.0.pop();
            }
            return Some(place);
        }
        None
    }

    pub fn follow(&mut self, edit: &TextEdit) {
        for form in &mut self.0 {
            for (index, places) in form.stops.iter_mut().enumerate() {
                for place in places {
                    *place = moved(place, edit, index == form.current);
                }
            }
        }
    }
}

/// Text typed at the edge of the current place belongs to it.
fn moved(place: &Range<usize>, edit: &TextEdit, is_current: bool) -> Range<usize> {
    let (old, new) = (edit.range.len(), edit.new_text.len());
    if is_current && place.start <= edit.range.start && edit.range.end <= place.end {
        place.start..place.end - old + new
    } else if edit.range.end <= place.start {
        place.start - old + new..place.end - old + new
    } else if edit.range.start >= place.end {
        place.clone()
    } else {
        let start = edit.map_offset(place.start);
        start..edit.map_offset(place.end).max(start)
    }
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "these are places")]
mod tests {
    use super::*;

    #[test]
    fn places_follow_the_text() {
        // `frac{}{}` at 10
        let mut stops = Stops::default();
        let places = [vec![5..5], vec![7..7], vec![8..8]];
        assert_eq!(stops.start(10, &places, false), Some(vec![15..15]));
        stops.follow(&TextEdit::new(15..15, "abc"));
        stops.follow(&TextEdit::new(0..0, "!"));
        assert_eq!(stops.step(19, false), Some(vec![21..21]));
        assert_eq!(stops.step(21, true), Some(vec![16..19]));
        // One inside of it.
        stops.follow(&TextEdit::new(19..19, "sqrt{}"));
        assert_eq!(
            stops.start(19, &[vec![5..5], vec![6..6]], false),
            Some(vec![24..24])
        );
        assert_eq!(stops.step(24, false), Some(vec![25..25]));
        assert_eq!(stops.step(25, false), Some(vec![27..27]));
        assert_eq!(stops.step(27, false), Some(vec![28..28]));
        assert_eq!(stops.step(28, false), None);

        // Elsewhere, Tab is Tab.
        stops.start(0, &places, false);
        assert_eq!(stops.step(50, false), None);
        assert_eq!(stops.step(5, false), None);
    }
}
