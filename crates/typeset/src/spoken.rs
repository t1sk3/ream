//! The text of a page as it is read aloud: in paragraphs, with whole words,
//! and with formulas as well as their glyphs tell.

use unicode_normalization::UnicodeNormalization as _;

use crate::pdf::Piece;

/// Further than this many sizes down is a new paragraph, whatever the lines
/// before did.
const FAR: f64 = 1.75;
/// Words are further apart than the letters in them, in parts of the size.
const SPACE: f64 = 0.2;
/// Accents that TeX's older fonts put over a letter, with the character that
/// joins a letter.
const ACCENTS: [(char, char); 10] = [
    ('`', '\u{300}'),
    ('´', '\u{301}'),
    ('ˆ', '\u{302}'),
    ('˜', '\u{303}'),
    ('¯', '\u{304}'),
    ('˘', '\u{306}'),
    ('˙', '\u{307}'),
    ('¨', '\u{308}'),
    ('˚', '\u{30a}'),
    ('ˇ', '\u{30c}'),
];
/// Names that a formula has between its letters.
const FUNCTIONS: [&str; 14] = [
    "arg", "cos", "cot", "det", "dim", "exp", "gcd", "inf", "lim", "log", "max", "min", "sin",
    "tan",
];

#[derive(Debug, Default)]
struct Line {
    text: String,
    left: f64,
    right: f64,
    y: f64,
    size: f64,
    is_formula: bool,
}

/// A piece of the text of a page that is read in one go.
#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub text: String,
    pub is_formula: bool,
    /// Where it is on the page, in points from the top left corner: left, top,
    /// right and bottom.
    pub area: [f32; 4],
}

impl Paragraph {
    fn start(line: &Line) -> Self {
        Self {
            text: line.text.clone(),
            is_formula: line.is_formula,
            area: line.area(),
        }
    }

    fn extend(&mut self, line: &Line) {
        append(&mut self.text, &line.text);
        self.is_formula |= line.is_formula;
        let [left, top, right, bottom] = line.area();
        self.area = [
            self.area[0].min(left),
            self.area[1].min(top),
            self.area[2].max(right),
            self.area[3].max(bottom),
        ];
    }
}

/// In the order in which the page draws them, which is the order of reading in
/// what Typst and LaTeX write.
pub(crate) fn paragraphs(pieces: &[Piece]) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut before: Option<Line> = None;
    // How far the last two lines of the paragraph are apart.
    let mut step = None;
    for line in lines(pieces) {
        let last = before.as_ref().zip(paragraphs.last());
        let last = last.filter(|(last, whole)| continues(whole, last, &line, step));
        let last = last.map(|(last, _)| last);
        match (last, paragraphs.last_mut()) {
            (Some(last), Some(paragraph)) => {
                step = Some(line.y - last.y);
                paragraph.extend(&line);
            }
            _ => {
                step = None;
                paragraphs.push(Paragraph::start(&line));
            }
        }
        before = Some(line);
    }
    paragraphs
}

impl Line {
    #[allow(clippy::cast_possible_truncation)]
    fn area(&self) -> [f32; 4] {
        // Letters go a little below the line that they stand on.
        let (top, bottom) = (self.y - self.size * 0.8, self.y + self.size * 0.25);
        [self.left, top, self.right, bottom].map(|it| it as f32)
    }
}

/// Whether a line belongs to the paragraph or formula before it.
fn continues(whole: &Paragraph, last: &Line, line: &Line, step: Option<f64>) -> bool {
    let size = last.size.max(line.size);
    let down = line.y - last.y;
    if whole.is_formula || line.is_formula {
        // Such as both halves of a fraction. The next formula is further away.
        let is_beside = line.left < f64::from(whole.area[2]) + size * 2.0;
        return !has_words(&whole.text)
            && !has_words(&line.text)
            && down.abs() < size * FAR
            && is_beside;
    }
    let is_same_size = (last.size - line.size).abs() < size * 0.1;
    let limit = step.map_or(size * FAR, |step| (step * 1.2).min(size * FAR));
    // The first line of a paragraph is often indented.
    let is_indented = step.is_some() && line.left > last.left + size * 0.8;
    is_same_size && down > 0.0 && down <= limit && !is_indented
}

/// Puts a line after the text before it, without the hyphen that the end of
/// the line needed.
fn append(text: &mut String, line: &str) {
    let mut end = text.chars().rev();
    let hyphen = end.next().filter(|it| matches!(it, '-' | '\u{ad}' | '‐'));
    let is_split = hyphen.is_some()
        && end.next().is_some_and(char::is_alphabetic)
        && line.starts_with(char::is_lowercase);
    if is_split {
        text.pop();
    } else {
        text.push(' ');
    }
    text.push_str(line);
}

fn lines(pieces: &[Piece]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut before: Option<&Piece> = None;
    // Above or below the line, such as an exponent.
    let mut raised = 0;
    let mut accent = None;
    for piece in pieces {
        let follows = before.is_some_and(|last| {
            let size = last.size.max(piece.size);
            (piece.y - last.y).abs() <= size * 0.7 && piece.right >= last.left
        });
        if !follows || lines.is_empty() {
            finish(lines.last_mut());
            lines.push(Line {
                left: piece.left,
                right: piece.right,
                y: piece.y,
                size: piece.size,
                ..Line::default()
            });
            raised = 0;
        } else if let (Some(last), Some(line)) = (before, lines.last_mut()) {
            if piece.size > line.size * 1.1 {
                // It began with something small, such as the number of a note.
                (line.size, line.y) = (piece.size, piece.y);
            }
            let place = script(line, piece);
            let gap = piece.left - last.right;
            if accent.is_none() && gap > last.size.max(piece.size) * SPACE {
                line.text.push(' ');
            }
            if place != raised && place != 0 {
                line.text.push(if place > 0 { '^' } else { '_' });
            }
            raised = place;
            line.right = line.right.max(piece.right);
        }
        let Some(line) = lines.last_mut() else {
            continue;
        };
        let next_accent = accent_of(&piece.text);
        if let Some((mark, right)) = accent.take() {
            // Over the letter, not a mark of its own in the text.
            if piece.left < right {
                line.text.pop();
                line.text.push_str(&piece.text);
                line.text.push(mark);
                before = Some(piece);
                continue;
            }
        }
        accent = next_accent.map(|mark| (mark, piece.right));
        line.text.push_str(&piece.text);
        before = Some(piece);
    }
    finish(lines.last_mut());
    lines
}

fn accent_of(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let (only, None) = (chars.next()?, chars.next()) else {
        return None;
    };
    let found = ACCENTS.iter().find(|(accent, _)| *accent == only);
    found.map(|(_, mark)| *mark)
}

/// 1 above the line, -1 below it, 0 on it.
fn script(line: &Line, piece: &Piece) -> i8 {
    let up = line.y - piece.y;
    if piece.size > line.size * 0.9 || up.abs() < line.size * 0.08 {
        0
    } else if up > 0.0 {
        1
    } else {
        -1
    }
}

fn finish(line: Option<&mut Line>) {
    let Some(line) = line else { return };
    line.is_formula = is_formula(&line.text);
    line.text = plain(&line.text);
}

/// Without ligatures and the special letters of formulas, which voices skip or
/// spell out.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\u{fb00}'..='\u{fb06}' | '\u{1d400}'..='\u{1d7ff}' | '\u{2100}'..='\u{214f}' => {
                plain.extend(letter.nfkc());
            }
            _ => plain.push(letter),
        }
    }
    plain.nfc().collect::<String>().trim().to_owned()
}

/// Whether a line is only a formula. Words around one make it a sentence.
fn is_formula(text: &str) -> bool {
    let has_sign = text.chars().any(|it| {
        matches!(it, '=' | '<' | '>' | '±' | '×' | '^' | '_')
            || matches!(it, '\u{2190}'..='\u{22ff}' | '\u{27c0}'..='\u{27ef}')
            || matches!(it, '\u{2980}'..='\u{2aff}' | '\u{1d400}'..='\u{1d7ff}')
    });
    has_sign && !has_words(text)
}

/// Letters of formulas are no words, however many there are.
fn has_words(text: &str) -> bool {
    let is_letter = |it: char| it.is_alphabetic() && !matches!(it, '\u{1d400}'..='\u{1d7ff}');
    let mut words = text.split(|it| !is_letter(it));
    words.any(|word| word.chars().count() > 2 && !FUNCTIONS.contains(&word))
}
