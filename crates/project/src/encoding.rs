//! LaTeX files in an encoding from before UTF-8, which has one byte for each
//! letter.

use std::{borrow::Cow, fmt, fs, io, path::Path};

use encoding_rs::{Encoding, WINDOWS_1252};

/// An encoding other than UTF-8. Reading a file in it and writing it again
/// gives the same bytes, whatever they are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OldEncoding(&'static Encoding);

/// The encodings by what `inputenc` calls them, and by the name to show.
/// Windows-1252 has all of Latin-1, with quotes and dashes in places where
/// Latin-1 has nothing.
const ENCODINGS: &[(&[&str], &str, &Encoding)] = &[
    (
        &["latin1", "ansinew", "cp1252"],
        "Windows-1252",
        WINDOWS_1252,
    ),
    (&["latin9"], "Latin-9", encoding_rs::ISO_8859_15),
    (&["latin2"], "Latin-2", encoding_rs::ISO_8859_2),
    (&["latin4"], "Latin-4", encoding_rs::ISO_8859_4),
    (&["latin5"], "Latin-5", encoding_rs::WINDOWS_1254),
    (&["latin10"], "Latin-10", encoding_rs::ISO_8859_16),
    (&["cp1250"], "Windows-1250", encoding_rs::WINDOWS_1250),
    (&["cp1251"], "Windows-1251", encoding_rs::WINDOWS_1251),
    (&["applemac"], "Mac Roman", encoding_rs::MACINTOSH),
    (&["koi8-r"], "KOI8-R", encoding_rs::KOI8_R),
    (&["koi8-u"], "KOI8-U", encoding_rs::KOI8_U),
    (&["cp866"], "CP866", encoding_rs::IBM866),
];

/// More that `inputenc` knows, and Ream does not.
const UNKNOWN: &[&str] = &[
    "latin3", "cp437", "cp437de", "cp850", "cp852", "cp855", "cp858", "cp865", "cp1257", "macce",
    "maccyr", "next", "decmulti",
];

impl OldEncoding {
    pub const WINDOWS_1252: Self = Self(WINDOWS_1252);

    /// Its name for people.
    pub fn name(self) -> &'static str {
        let known = ENCODINGS.iter().find(|it| it.2 == self.0);
        known.map_or(self.0.name(), |it| it.1)
    }

    fn named(option: &str) -> Option<Self> {
        let known = ENCODINGS.iter().find(|it| it.0.contains(&option));
        known.map(|it| Self(it.2))
    }

    /// The one that a LaTeX file asks for, as `\usepackage[latin1]{inputenc}`
    /// does, if Ream knows it.
    pub fn declared(source: &[u8]) -> Option<Self> {
        // What it asks with has plain letters in all of them.
        let source = String::from_utf8_lossy(source);
        let places = declarations(&source);
        places
            .into_iter()
            .find_map(|it| Self::named(&source[it.start..it.end]))
    }

    fn decode(self, bytes: &[u8]) -> Option<String> {
        let text = self
            .0
            .decode_without_bom_handling_and_without_replacement(bytes)?;
        Some(text.into_owned())
    }

    /// The bytes of `text`. Fails if it has letters that this encoding lacks,
    /// and names them.
    pub fn encode(self, text: &str) -> io::Result<Cow<'_, [u8]>> {
        let (bytes, _, is_lossy) = self.0.encode(text);
        if !is_lossy {
            return Ok(bytes);
        }
        let mut missing: Vec<char> = Vec::new();
        for letter in text.chars().filter(|it| !it.is_ascii()) {
            if missing.len() < 10
                && !missing.contains(&letter)
                && self.0.encode(letter.encode_utf8(&mut [0; 4])).2
            {
                missing.push(letter);
            }
        }
        let missing: Vec<_> = missing.iter().map(char::to_string).collect();
        Err(io::Error::other(tr!(
            "The file is in {encoding}, which does not have: {letters}. Convert it to UTF-8, or leave them out.",
            encoding = self.name(),
            letters = missing.join(" ")
        )))
    }
}

impl fmt::Debug for OldEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Whether LaTeX and its helpers read the file, so that it may be in an older
/// encoding. Typst only reads UTF-8.
pub fn is_latex(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str());
    ending.is_some_and(|it| {
        let endings = ["tex", "ltx", "bib", "sty", "cls"];
        endings.contains(&it.to_ascii_lowercase().as_str())
    })
}

/// The text of the file at `path`, which holds `bytes`: in UTF-8, or for LaTeX
/// in an older encoding. That is the one the file asks for itself, or else
/// `usual`, or else Windows-1252, which most of them are in. Fails if it is not
/// text.
///
/// With only plain letters, a file is the same in all of them. Then it is in
/// the one that LaTeX expects, for the letters that come in later.
pub fn decode(
    path: &Path,
    bytes: Vec<u8>,
    usual: Option<OldEncoding>,
) -> io::Result<(String, Option<OldEncoding>)> {
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => {
            let is_open = text.is_ascii() && is_latex(path);
            let encoding = is_open.then(|| OldEncoding::declared(text.as_bytes()).or(usual));
            return Ok((text, encoding.flatten()));
        }
        Err(error) => error.into_bytes(),
    };
    // No text has a zero, except in UTF-16, which LaTeX does not read.
    if !is_latex(path) || bytes.contains(&0) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let asked = OldEncoding::declared(&bytes);
    let tried = asked.into_iter().chain(usual);
    tried
        .chain([OldEncoding::WINDOWS_1252])
        .find_map(|it| Some((it.decode(&bytes)?, Some(it))))
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// As [`decode`], for a file that is open and was in `encoding`. It stays in
/// that one, also if the text now asks for another.
pub fn decode_again(
    path: &Path,
    bytes: Vec<u8>,
    encoding: Option<OldEncoding>,
) -> io::Result<(String, Option<OldEncoding>)> {
    let is_plain = bytes.is_ascii();
    if let Some(old) = encoding
        && str::from_utf8(&bytes).is_err()
        && let Some(text) = old.decode(&bytes)
    {
        return Ok((text, encoding));
    }
    let (text, found) = decode(path, bytes, None)?;
    Ok((text, if is_plain { encoding } else { found }))
}

/// Reads a file of a project to look something up in it, also a LaTeX file in
/// an older encoding.
pub fn read_text(path: &Path) -> io::Result<String> {
    Ok(decode(path, fs::read(path)?, None)?.0)
}

/// `text` with every request for an older encoding changed to UTF-8, or `None`
/// if it has none. Fails with the name of an encoding that Ream does not know:
/// what was read may then have wrong letters.
pub fn ask_for_utf8(text: &str) -> Result<Option<String>, String> {
    let places = declarations(text);
    if places.is_empty() {
        return Ok(None);
    }
    let mut result = String::with_capacity(text.len());
    let mut done = 0;
    for place in places {
        let name = &text[place.start..place.end];
        if UNKNOWN.contains(&name) {
            return Err(name.to_string());
        }
        result.push_str(&text[done..place.start]);
        result.push_str(place.utf8);
        done = place.end;
    }
    result.push_str(&text[done..]);
    Ok(Some(result))
}

/// Where a text names an older encoding for LaTeX, and what UTF-8 is called
/// there.
struct Declaration {
    start: usize,
    end: usize,
    utf8: &'static str,
}

/// Commands that name an encoding as `[…]{inputenc}`, as `{…}{inputenc}` or as
/// `{…}`, and options of packages such as `bibencoding=…`.
fn declarations(text: &str) -> Vec<Declaration> {
    let mut found = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let code = &line[..comment_start(line)];
        for command in ["\\usepackage", "\\RequirePackage"] {
            for at in places_of(code, command) {
                options_in(text, start + at + command.len(), ('[', ']'), &mut found);
            }
        }
        for at in places_of(code, "\\PassOptionsToPackage") {
            let after = start + at + "\\PassOptionsToPackage".len();
            options_in(text, after, ('{', '}'), &mut found);
        }
        for command in ["\\inputencoding", "\\XeTeXinputencoding"] {
            for at in places_of(code, command) {
                let from = start + at + command.len();
                let rest = &text[from..start + code.len()];
                let skipped = rest.len() - rest.trim_start_matches([' ', '{', '"']).len();
                // XeTeX calls it by another name.
                let utf8 = if command == "\\inputencoding" {
                    "utf8"
                } else {
                    "utf-8"
                };
                add_name(text, from + skipped, utf8, &mut found);
            }
        }
        for option in ["bibencoding", "inputencoding"] {
            for at in places_of(code, option) {
                let from = start + at + option.len();
                let rest = &text[from..start + code.len()];
                if let Some(value) = rest.trim_start().strip_prefix('=') {
                    let value = value.trim_start_matches([' ', '{']);
                    let from = start + code.len() - value.len();
                    add_name(text, from, "utf8", &mut found);
                }
            }
        }
        start += line.len();
    }
    found.sort_by_key(|it| it.start);
    found.dedup_by_key(|it| it.start);
    found
}

fn places_of(code: &str, what: &str) -> Vec<usize> {
    code.match_indices(what).map(|it| it.0).collect()
}

fn comment_start(line: &str) -> usize {
    let mut is_escaped = false;
    for (at, letter) in line.char_indices() {
        match letter {
            '%' if !is_escaped => return at,
            '\\' => is_escaped = !is_escaped,
            _ => is_escaped = false,
        }
    }
    line.len()
}

/// The options between `around` that begin at `from`, if they are for
/// `inputenc`. They may go on over several lines.
fn options_in(text: &str, from: usize, around: (char, char), found: &mut Vec<Declaration>) {
    let inside = |from: usize, around: (char, char)| {
        let rest = &text[from..];
        let begin = from + rest.len() - rest.trim_start().len();
        let inside = text[begin..].strip_prefix(around.0)?;
        let length = inside.find(around.1)?;
        Some(begin + 1..begin + 1 + length)
    };
    let Some(options) = inside(from, around) else {
        return;
    };
    let Some(packages) = inside(options.end + 1, ('{', '}')) else {
        return;
    };
    if !text[packages].split(',').any(|it| it.trim() == "inputenc") {
        return;
    }
    let mut at = options.start;
    for option in text[options].split(',') {
        // There may be a comment before it, to join two lines.
        let mut name = option.trim_start();
        while name.starts_with('%') {
            name = name.split_once('\n').map_or("", |it| it.1.trim_start());
        }
        add_name(text, at + option.len() - name.len(), "utf8", found);
        at += option.len() + 1;
    }
}

/// Adds the name at `start`, if it is that of an older encoding.
fn add_name(text: &str, start: usize, utf8: &'static str, found: &mut Vec<Declaration>) {
    let rest = &text[start..];
    let length = rest
        .find(|it: char| !it.is_ascii_alphanumeric() && it != '-')
        .unwrap_or(rest.len());
    let name = &rest[..length];
    if OldEncoding::named(name).is_some() || UNKNOWN.contains(&name) {
        let end = start + length;
        found.push(Declaration { start, end, utf8 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_survives() {
        let bytes: Vec<u8> = (0..=255).collect();
        for (_, name, encoding) in ENCODINGS {
            let encoding = OldEncoding(encoding);
            let Some(text) = encoding.decode(&bytes) else {
                panic!("{name} has holes");
            };
            assert_eq!(encoding.encode(&text).unwrap(), bytes.as_slice(), "{name}");
        }
    }

    #[test]
    fn reads_the_encoding_that_a_file_asks_for() {
        let read = |name: &str, bytes: &[u8]| decode(Path::new(name), bytes.to_vec(), None);
        let (text, encoding) = read("a.tex", b"caf\xe9 \x80").unwrap();
        assert_eq!(text, "café €");
        assert_eq!(encoding, Some(OldEncoding::WINDOWS_1252));
        let (text, encoding) = read("a.tex", b"\\usepackage[latin9]{inputenc} \xa4").unwrap();
        assert!(text.ends_with('€'));
        assert_eq!(encoding.unwrap().name(), "Latin-9");
        let polish = OldEncoding::declared(b"\\usepackage[ latin2 ]{fontenc,inputenc}");
        let (text, _) = decode(Path::new("b.BIB"), b"\xb3".to_vec(), polish).unwrap();
        assert_eq!(text, "ł");
        // One with only plain letters gets what it asks for.
        let plain = b"\\usepackage[latin1]{inputenc}";
        assert_eq!(
            read("a.tex", plain).unwrap().1,
            Some(OldEncoding::WINDOWS_1252)
        );
        assert_eq!(read("a.tex", b"plain").unwrap().1, None);
        assert_eq!(read("a.txt", plain).unwrap().1, None);
        // UTF-8 stays that, whatever it asks for.
        let utf8 = "\\usepackage[latin1]{inputenc} é";
        assert_eq!(
            read("a.tex", utf8.as_bytes()).unwrap(),
            (utf8.to_string(), None)
        );
        for (name, bytes) in [("a.typ", &b"\xe9"[..]), ("a.tex", b"\xff\xfea\0")] {
            let error = read(name, bytes).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
    }

    #[test]
    fn letters_that_an_encoding_lacks_are_named() {
        let error = OldEncoding::WINDOWS_1252.encode("é ł → ł").unwrap_err();
        let error = error.to_string();
        assert!(error.contains("Windows-1252"), "{error}");
        assert!(error.contains(": ł →."), "{error}");
    }

    #[test]
    fn asks_for_utf8_instead() {
        for (before, after) in [
            (
                "\\usepackage[latin1]{inputenc}",
                "\\usepackage[utf8]{inputenc}",
            ),
            (
                "\\usepackage [T1, ansinew] {fontenc, inputenc}",
                "\\usepackage [T1, utf8] {fontenc, inputenc}",
            ),
            (
                "\\RequirePackage[%\n  latin9\n]{inputenc}",
                "\\RequirePackage[%\n  utf8\n]{inputenc}",
            ),
            (
                "\\PassOptionsToPackage{applemac}{inputenc}",
                "\\PassOptionsToPackage{utf8}{inputenc}",
            ),
            ("\\inputencoding{latin1} é", "\\inputencoding{utf8} é"),
            (
                "\\XeTeXinputencoding \"cp1252\"",
                "\\XeTeXinputencoding \"utf-8\"",
            ),
            (
                "\\usepackage[style=apa, bibencoding = latin1]{biblatex}",
                "\\usepackage[style=apa, bibencoding = utf8]{biblatex}",
            ),
        ] {
            assert_eq!(ask_for_utf8(before).unwrap().as_deref(), Some(after));
            assert_eq!(ask_for_utf8(after), Ok(None));
        }
        for same in [
            "\\usepackage[utf8]{inputenc}",
            "\\usepackage[latin1]{other}",
            "% \\usepackage[latin1]{inputenc}",
            "\\usepackage{inputenc}",
            "\\usepackage[latin1",
            "\\inputencoding",
            "in latin1, bibencoding matters",
            "",
        ] {
            assert_eq!(ask_for_utf8(same), Ok(None), "{same}");
        }
        assert_eq!(
            ask_for_utf8("\\usepackage[cp850]{inputenc}"),
            Err("cp850".to_string())
        );
    }
}
