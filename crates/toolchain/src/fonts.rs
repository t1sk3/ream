//! Free fonts from Google Fonts, for documents that ask for one that is not
//! there.

use std::{
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail, ensure};
use serde_json::Value;

use crate::open_url;

/// Fonts for Chinese, for example, have many characters.
const MAX_FONT: u64 = 60_000_000;
const MAX_LIST: u64 = 2_000_000;

/// Free fonts in which every letter is as wide as in a common one that costs
/// money, so that lines and pages break at the same places.
pub fn similar(family: &str) -> Option<&'static str> {
    Some(match family.to_lowercase().as_str() {
        "times new roman" | "times" => "Tinos",
        "arial" | "helvetica" | "helvetica neue" => "Arimo",
        "courier new" | "courier" => "Cousine",
        "calibri" => "Carlito",
        "cambria" => "Caladea",
        "georgia" => "Gelasio",
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
struct Font {
    weight: String,
    is_italic: bool,
    url: String,
}

/// Downloads the regular, bold and italic fonts of a family into `folder`.
/// Returns the name of the family, whose case may differ, and the files.
pub fn install(family: &str, folder: &Path) -> Result<(String, Vec<PathBuf>)> {
    for name in spellings(family) {
        if let Some(fonts) = find(&name)? {
            return Ok((name.clone(), save(&name, &fonts, folder)?));
        }
    }
    bail!(tr!(
        "Google Fonts has no font called {family}",
        family = family
    ))
}

/// The service wants the exact name, but compilers may write it in small
/// letters.
fn spellings(family: &str) -> Vec<String> {
    let family = family.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = |short_in_capitals: bool| {
        let words = family.split(' ').map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(_) if short_in_capitals && word.len() <= 2 => word.to_uppercase(),
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        });
        words.collect::<Vec<_>>().join(" ")
    };
    let mut all = vec![family.clone(), title(false), title(true)];
    all.dedup();
    all
}

/// `None` if there is no such family.
fn find(family: &str) -> Result<Option<Vec<Font>>> {
    let name = escape(family);
    // It refuses to answer if one of the styles does not exist.
    for styles in [
        ":ital,wght@0,400;0,700;1,400;1,700",
        ":wght@400;700",
        ":ital@0;1",
        "",
    ] {
        let url = format!("https://fonts.googleapis.com/css2?family={name}{styles}");
        match read(&url, MAX_LIST) {
            Ok(sheet) => {
                let fonts = parse(&String::from_utf8_lossy(&sheet));
                ensure!(
                    !fonts.is_empty(),
                    tr!("Google Fonts gave an unexpected answer")
                );
                return Ok(Some(fonts));
            }
            Err(error) if is_unknown(&error) => {}
            Err(error) => return Err(error).context("asking Google Fonts"),
        }
    }
    Ok(None)
}

fn is_unknown(error: &io::Error) -> bool {
    let inner = error.get_ref().and_then(|it| it.downcast_ref());
    error.kind() == io::ErrorKind::NotFound || matches!(inner, Some(ureq::Error::StatusCode(400)))
}

fn read(url: &str, limit: u64) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    open_url(url)?.1.take(limit + 1).read_to_end(&mut content)?;
    if content.len() as u64 > limit {
        return Err(io::Error::other("the download is larger than expected"));
    }
    Ok(content)
}

fn escape(family: &str) -> String {
    let bytes = family.bytes().map(|byte| match byte {
        b' ' => "+".to_string(),
        _ if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    });
    bytes.collect()
}

/// Reads the style sheet with the places of the files.
fn parse(sheet: &str) -> Vec<Font> {
    let faces = sheet.split("@font-face").skip(1);
    let fonts = faces.filter_map(|face| {
        let value = |name: &str| {
            let (_, rest) = face.split_once(name)?;
            Some(rest.split_once(';')?.0.trim())
        };
        let url = value("src:")?.strip_prefix("url(")?.split_once(')')?.0;
        let is_font = url.starts_with("https://fonts.gstatic.com/") && url.ends_with("tf");
        is_font.then(|| Font {
            weight: value("font-weight:").unwrap_or("400").to_string(),
            is_italic: value("font-style:") == Some("italic"),
            url: url.to_string(),
        })
    });
    fonts.collect()
}

fn save(family: &str, fonts: &[Font], folder: &Path) -> Result<Vec<PathBuf>> {
    let letters = family.chars().filter(|it| it.is_alphanumeric());
    let stem: String = letters.collect();
    let mut files = Vec::new();
    for font in fonts {
        let content = read(&font.url, MAX_FONT).context("downloading the font")?;
        let is_font = [&b"\0\x01\0\0"[..], b"OTTO", b"true"]
            .iter()
            .any(|it| content.starts_with(it));
        ensure!(is_font, "the download is not a font");
        let style = match (font.weight.as_str(), font.is_italic) {
            ("700", false) => "Bold",
            ("700", true) => "BoldItalic",
            (_, true) => "Italic",
            _ => "Regular",
        };
        let ending = if content.starts_with(b"OTTO") {
            "otf"
        } else {
            "ttf"
        };
        files.push((format!("{stem}-{style}.{ending}"), content));
    }
    // Whoever passes the project on has to pass on the licence as well. Not
    // having it is no reason to fail.
    if let Ok(text) = license(family) {
        files.push((format!("{stem}-LICENSE.txt"), text.into_bytes()));
    }
    fs::create_dir_all(folder)?;
    let mut saved = Vec::new();
    for (name, content) in files {
        let path = folder.join(name);
        if !path.exists() {
            fs::write(&path, content)?;
        }
        saved.push(path);
    }
    Ok(saved)
}

fn license(family: &str) -> Result<String> {
    let name = escape(family);
    let url = format!("https://fonts.google.com/download/list?family={name}");
    let list = read(&url, MAX_LIST)?;
    let list = String::from_utf8(list)?;
    // It starts with a line that stops browsers from running it.
    let json = &list[list.find('{').context("no list")?..];
    let list: Value = serde_json::from_str(json)?;
    let files = list["manifest"]["files"].as_array().context("no files")?;
    let text = files.iter().find_map(|file| {
        let name = file["filename"].as_str()?;
        ["OFL.txt", "LICENSE.txt", "UFL.txt"]
            .contains(&name)
            .then(|| file["contents"].as_str())?
    });
    Ok(text.context("no licence")?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_written_as_the_service_wants() {
        assert_eq!(
            spellings("eb  garamond"),
            ["eb garamond", "Eb Garamond", "EB Garamond"]
        );
        assert_eq!(spellings("Tinos"), ["Tinos"]);
        assert_eq!(escape("M PLUS 1&x=é"), "M+PLUS+1%26x%3D%C3%A9");
        assert_eq!(similar("times new roman"), Some("Tinos"));
    }

    #[test]
    fn reads_the_style_sheet() {
        let sheet = "@font-face {\n  font-family: 'A';\n  font-style: italic;\n  font-weight: 700;\n  \
                     src: url(https://fonts.gstatic.com/s/a.ttf) format('truetype');\n}\n\
                     @font-face {\n  src: url(https://example.com/b.ttf) format('truetype');\n}";
        let font = Font {
            weight: "700".into(),
            is_italic: true,
            url: "https://fonts.gstatic.com/s/a.ttf".into(),
        };
        assert_eq!(parse(sheet), [font]);
    }

    #[test]
    #[ignore = "needs internet"]
    fn downloads_a_font() {
        let folder = tempfile::tempdir().unwrap();
        let (name, files) = install("roboto slab", folder.path()).unwrap();
        assert_eq!(name, "Roboto Slab");
        let names = files
            .iter()
            .map(|it| it.file_name().unwrap().to_str().unwrap());
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "RobotoSlab-Regular.ttf",
                "RobotoSlab-Bold.ttf",
                "RobotoSlab-LICENSE.txt"
            ]
        );
        assert_eq!(install("EB Garamond", folder.path()).unwrap().1.len(), 5);
        let error = install("Nonsense Xyz", folder.path()).unwrap_err();
        assert!(error.to_string().contains("has no font"), "{error:#}");
    }
}
