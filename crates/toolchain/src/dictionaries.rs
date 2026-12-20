//! Hunspell dictionaries, as the npm registry has them for many languages.

use std::{
    fs, io,
    io::Read as _,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, ensure};
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest as _, Sha512};

use crate::open_url;

const MAX_ANSWER: u64 = 2_000_000;
const MAX_PACKAGE: u64 = 50_000_000;
const MAX_UNPACKED: u64 = 200_000_000;
/// The licence belongs to the words.
const FILES: [&str; 3] = ["index.aff", "index.dic", "license"];

#[derive(Deserialize)]
struct Package {
    dist: Archive,
}

#[derive(Deserialize)]
struct Archive {
    tarball: String,
    integrity: String,
}

/// The folder of a dictionary, if it is there. `root` holds all of them.
pub fn find(root: &Path, language: &str) -> Option<PathBuf> {
    let folder = root.join(language);
    folder.join(FILES[1]).is_file().then_some(folder)
}

/// Downloads the dictionary of a language, such as `en-gb`.
pub fn install(root: &Path, language: &str) -> Result<PathBuf> {
    let url = format!("https://registry.npmjs.org/dictionary-{language}/latest");
    let answer = read(&url, MAX_ANSWER).context("asking for the dictionary")?;
    let Archive { tarball, integrity } = serde_json::from_slice::<Package>(&answer)?.dist;
    ensure!(
        tarball.starts_with("https://registry.npmjs.org/"),
        "the dictionary is at an unexpected place"
    );
    let archive = read(&tarball, MAX_PACKAGE).context("downloading the dictionary")?;
    unpack(&archive, &integrity, root, language)
}

pub fn remove(root: &Path, language: &str) -> io::Result<()> {
    fs::remove_dir_all(root.join(language))
}

fn unpack(archive: &[u8], integrity: &str, root: &Path, language: &str) -> Result<PathBuf> {
    let sum = format!("sha512-{}", base64(&Sha512::digest(archive)));
    ensure!(sum == integrity, "the download is damaged");
    fs::create_dir_all(root)?;
    let folder = tempfile::tempdir_in(root)?;
    let unpacked = GzDecoder::new(archive).take(MAX_UNPACKED);
    for entry in tar::Archive::new(unpacked).entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let name = FILES
            .iter()
            .find(|it| path == Path::new("package").join(it));
        if let Some(name) = name {
            let mut file = fs::File::create(folder.path().join(name))?;
            io::copy(&mut entry, &mut file)?;
        }
    }
    for name in &FILES[..2] {
        ensure!(folder.path().join(name).is_file(), "{name} is missing");
    }
    let target = root.join(language);
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(folder.keep(), &target)?;
    Ok(target)
}

fn read(url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut content = Vec::new();
    open_url(url)?.1.take(limit + 1).read_to_end(&mut content)?;
    ensure!(
        content.len() as u64 <= limit,
        "the download is larger than expected"
    );
    Ok(content)
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let number = (0..3).fold(0, |number, index| {
            number << 8 | usize::from(part.get(index).copied().unwrap_or(0))
        });
        for index in 0..4 {
            text.push(if index <= part.len() {
                char::from(SIGNS[number >> (18 - 6 * index) & 63])
            } else {
                '='
            });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use flate2::{Compression, write::GzEncoder};

    use super::*;

    #[test]
    fn writes_base64() {
        for (text, code) in [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man!", "TWFuIQ=="),
        ] {
            assert_eq!(base64(text.as_bytes()), code);
        }
    }

    #[test]
    fn unpacks_only_what_is_checked() {
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for name in ["index.aff", "index.dic", "index.js"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(1);
            header.set_mode(0o644);
            archive
                .append_data(&mut header, format!("package/{name}"), &b"x"[..])
                .unwrap();
        }
        let archive = archive.into_inner().unwrap().finish().unwrap();
        let root = tempfile::tempdir().unwrap();
        assert!(unpack(&archive, "sha512-no", root.path(), "nl").is_err());
        assert_eq!(find(root.path(), "nl"), None);
        let sum = format!("sha512-{}", base64(&Sha512::digest(&archive)));
        // The second one replaces the first.
        for _ in 0..2 {
            let folder = unpack(&archive, &sum, root.path(), "nl").unwrap();
            assert_eq!(find(root.path(), "nl"), Some(folder.clone()));
            assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
        }
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        remove(root.path(), "nl").unwrap();
        assert_eq!(find(root.path(), "nl"), None);
    }

    #[test]
    #[ignore = "needs internet"]
    fn downloads_a_dictionary() {
        let root = tempfile::tempdir().unwrap();
        let folder = install(root.path(), "en-gb").unwrap();
        assert!(fs::metadata(folder.join("index.dic")).unwrap().len() > 100_000);
        assert!(install(root.path(), "no-such-language").is_err());
    }
}
