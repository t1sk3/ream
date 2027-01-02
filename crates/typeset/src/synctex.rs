//! Reads SyncTeX files, which link places in a PDF to lines of the source.

use std::{
    collections::HashMap,
    fs::File,
    io::Read as _,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};

use crate::Spot;

/// TeX's smallest unit, in the points that PDF uses.
const POINTS: f64 = 72. / 72.27 / 65536.;

pub(crate) struct Links {
    /// Files by their number in the rest of the data.
    files: HashMap<u32, PathBuf>,
    rows: Vec<Row>,
}

/// A horizontal box, usually one line of text.
#[derive(Debug, Default)]
struct Row {
    page: usize,
    file: u32,
    line: usize,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    baseline: f64,
    /// Files, lines and horizontal places of what is directly in the box.
    marks: Vec<(u32, usize, f64)>,
}

impl Row {
    fn has_size(&self) -> bool {
        self.right > self.left && self.bottom > self.top
    }

    fn distance(&self, x: f64, y: f64) -> f64 {
        let outside = |value: f64, from: f64, to: f64| (from - value).max(value - to).max(0.);
        // Being on the right line matters most.
        outside(y, self.top, self.bottom) * 10. + outside(x, self.left, self.right)
    }
}

impl Links {
    pub fn read(path: &Path) -> Result<Self> {
        let file = File::open(path).context("there is no SyncTeX data")?;
        let mut data = Vec::new();
        flate2::read::GzDecoder::new(file).read_to_end(&mut data)?;
        Ok(Self::parse(&String::from_utf8_lossy(&data)))
    }

    fn parse(data: &str) -> Self {
        let mut files = HashMap::new();
        let mut rows = Vec::new();
        // Boxes that are not closed yet. `None` for vertical ones.
        let mut open: Vec<Option<Row>> = Vec::new();
        let mut page = 0;
        let mut unit = POINTS;
        let mut magnification = 1.;
        // Included graphics describe their own coordinates.
        let mut in_form = false;
        let mut last_v = 0.;
        for line in data.lines() {
            if let Some(input) = line.strip_prefix("Input:") {
                if let Some((number, path)) = input.split_once(':')
                    && let Ok(number) = number.parse()
                    && !path.is_empty()
                {
                    files.insert(number, PathBuf::from(path));
                }
                continue;
            }
            if let Some(value) = line.strip_prefix("Magnification:") {
                magnification = value.parse::<f64>().unwrap_or(1000.) / 1000.;
                continue;
            }
            if let Some(value) = line.strip_prefix("Unit:") {
                unit = value.parse::<f64>().unwrap_or(1.) * POINTS * magnification;
                continue;
            }
            let Some(kind) = line.chars().next() else {
                continue;
            };
            let rest = &line[kind.len_utf8()..];
            match kind {
                '{' => {
                    page = rest.parse::<usize>().unwrap_or(1).saturating_sub(1);
                    open.clear();
                }
                '<' => in_form = true,
                '>' => in_form = false,
                ']' | ')' if !in_form => rows.extend(open.pop().flatten()),
                '[' | '(' | 'h' | 'x' | 'k' | 'g' | '$' if !in_form => {
                    let Some(record) = Record::parse(rest, &mut last_v) else {
                        continue;
                    };
                    let x = record.h * unit;
                    if matches!(kind, 'x' | 'k' | 'g' | '$')
                        && let Some(Some(row)) = open.last_mut()
                    {
                        row.marks.push((record.file, record.line, x));
                    }
                    let [width, height, depth] = record.size.map(|it| it * unit);
                    let baseline = record.v * unit;
                    let row = Row {
                        page,
                        file: record.file,
                        line: record.line,
                        left: x.min(x + width),
                        right: x.max(x + width),
                        top: baseline - height,
                        bottom: baseline + depth,
                        baseline,
                        marks: Vec::new(),
                    };
                    match kind {
                        '[' => open.push(None),
                        '(' => open.push(Some(row)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Self { files, rows }
    }

    /// The file and line at a point.
    pub fn source_at(&self, spot: Spot) -> Option<(&Path, usize)> {
        let (x, y) = (f64::from(spot.x), f64::from(spot.y));
        let row = self
            .rows
            .iter()
            .filter(|row| row.page == spot.page && row.has_size())
            .filter(|row| self.files.contains_key(&row.file))
            .min_by(|a, b| {
                let area = |row: &Row| (row.right - row.left) * (row.bottom - row.top);
                a.distance(x, y)
                    .total_cmp(&b.distance(x, y))
                    .then(area(a).total_cmp(&area(b)))
            })?;
        let nearest = row
            .marks
            .iter()
            .filter(|(file, ..)| self.files.contains_key(file))
            .min_by(|a, b| (a.2 - x).abs().total_cmp(&(b.2 - x).abs()));
        let (file, line) = nearest.map_or((row.file, row.line), |it| (it.0, it.1));
        Some((&self.files[&file], line))
    }

    /// The rows with text of a line, or else of the next one that is in the
    /// document.
    pub fn rows_of(&self, is_file: impl Fn(&Path) -> bool, line: usize) -> Vec<RowPlace> {
        let numbers = self.numbers(is_file);
        let marks = |row: &Row| {
            let marks = row.marks.iter().filter(|mark| numbers.contains(&mark.0));
            marks.map(|mark| mark.1).collect::<Vec<_>>()
        };
        let rows = self.rows.iter().filter(|row| row.has_size());
        let rows: Vec<_> = rows.map(|row| (row, marks(row))).collect();
        let all = rows.iter().flat_map(|(_, lines)| lines);
        let Some(nearest) = all.min_by_key(|it| (**it < line, it.abs_diff(line))) else {
            return Vec::new();
        };
        rows.iter()
            .filter(|(_, lines)| lines.contains(nearest))
            .map(|(row, _)| RowPlace {
                page: row.page,
                top: row.top,
                bottom: row.bottom,
            })
            .collect()
    }

    fn numbers(&self, is_file: impl Fn(&Path) -> bool) -> Vec<u32> {
        let files = self.files.iter().filter(|(_, path)| is_file(path));
        files.map(|(number, _)| *number).collect()
    }

    /// Where a line ended up, or else the next one that is in the document.
    pub fn spot_of(&self, is_file: impl Fn(&Path) -> bool, line: usize) -> Option<Spot> {
        let numbers = self.numbers(is_file);
        let marks = self.rows.iter().filter(|row| row.has_size());
        let marks = marks.flat_map(|row| row.marks.iter().map(move |mark| (row, mark)));
        let (row, mark) = marks
            .filter(|(_, mark)| numbers.contains(&mark.0))
            // Of equals, this takes the first.
            .min_by_key(|(_, mark)| (mark.1 < line, mark.1.abs_diff(line)))?;
        Some(Spot {
            page: row.page,
            x: mark.2 as f32,
            y: row.baseline as f32,
        })
    }
}

/// Where a row is on the pages.
pub(crate) struct RowPlace {
    pub page: usize,
    pub top: f64,
    pub bottom: f64,
}

struct Record {
    file: u32,
    line: usize,
    h: f64,
    v: f64,
    /// Width, height and depth.
    size: [f64; 3],
}

impl Record {
    /// `file,line:h,v` and for some `:width,height,depth`.
    fn parse(text: &str, last_v: &mut f64) -> Option<Self> {
        let mut parts = text.split(':');
        let mut link = parts.next()?.split(',');
        let (h, v) = parts.next()?.split_once(',')?;
        let mut size = [0.; 3];
        for (value, text) in size.iter_mut().zip(parts.next().unwrap_or("").split(',')) {
            *value = text.parse().unwrap_or(0.);
        }
        // Short for the same height as before.
        if v != "=" {
            *last_v = v.parse().ok()?;
        }
        Some(Self {
            file: link.next()?.parse().ok()?,
            line: link.next()?.parse().ok()?,
            h: h.parse().ok()?,
            v: *last_v,
            size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_both_ways() {
        // Two rows of text, the second with words from two lines.
        let links = Links::parse(
            "SyncTeX Version:1\nInput:1:/a/./main.tex\nInput:2:\nMagnification:1000\nUnit:1\n\
             Content:\n{1\n[1,9:0,50000000:40000000,50000000,0\n\
             (1,3:6578176,6578176:13156352,657817,0\nx1,3:6578176,=\ng1,3:9000000,6578176\n)\n\
             (1,6:6578176,13156352:13156352,657817,0\nx1,5:6578176,=\nx1,6:19000000,=\n)\n]\n}1\n",
        );
        let at = |x, y| {
            let spot = Spot { page: 0, x, y };
            links.source_at(spot).map(|(_, line)| line)
        };
        assert_eq!(at(110., 95.), Some(3));
        assert_eq!(at(110., 198.), Some(5));
        assert_eq!(at(280., 198.), Some(6));
        assert_eq!(at(280., 500.), Some(6));
        assert_eq!(
            links.source_at(Spot {
                page: 1,
                x: 0.,
                y: 0.
            }),
            None
        );

        let find = |line| {
            let spot = links
                .spot_of(|path| path.ends_with("main.tex"), line)
                .unwrap();
            (spot.x.round() as i32, spot.y.round() as i32)
        };
        assert_eq!(find(3), (100, 100));
        assert_eq!(find(4), (100, 200));
        assert_eq!(find(99), (289, 200));
        assert!(links.spot_of(|_| false, 3).is_none());

        let tops = |line| {
            let rows = links.rows_of(|path| path.ends_with("main.tex"), line);
            let tops = rows.iter().map(|row| row.top.round() as i32);
            tops.collect::<Vec<_>>()
        };
        assert_eq!(tops(3), [90]);
        assert_eq!(tops(4), [190]);
        assert!(links.rows_of(|_| false, 3).is_empty());
    }
}
