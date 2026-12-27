//! Which Ream wrote a sealed change. It stands behind the change, inside the
//! seal, where every Ream since 0.8.0 ignores it: they stop reading at the end
//! of what they know.

use crate::version;

/// Goes up when changes are written in a way that older versions misread.
/// Those from 0.11 on then leave them for later, and say which Ream is needed.
/// What is in a folder stays there, so a newer Ream reads all older formats.
const FORMAT: u8 = 1;
const MARK: &[u8] = b"written by ream";

pub fn sign(plain: Vec<u8>) -> Vec<u8> {
    sign_as(plain, FORMAT, version::THIS)
}

pub(super) fn sign_as(mut plain: Vec<u8>, format: u8, ream: &str) -> Vec<u8> {
    plain.extend_from_slice(ream.as_bytes());
    plain.push(ream.len() as u8);
    plain.push(format);
    plain.extend_from_slice(MARK);
    plain
}

pub struct Writer {
    format: u8,
    ream: String,
}

impl Writer {
    /// `None` before 0.11, which did not say it.
    pub fn of(plain: &[u8]) -> Option<Self> {
        let [rest @ .., length, format] = plain.strip_suffix(MARK)? else {
            return None;
        };
        let start = rest.len().checked_sub(usize::from(*length))?;
        let ream = std::str::from_utf8(&rest[start..]).ok()?;
        Some(Self {
            format: *format,
            ream: version::tidy(ream).ok()?,
        })
    }

    /// Whether this Ream might misread it.
    pub fn is_ahead(&self) -> bool {
        self.format > FORMAT
    }

    /// Its version, if that is newer than this one.
    pub fn newer(self) -> Option<String> {
        version::is_theirs_newer(&self.ream).then_some(self.ream)
    }
}
