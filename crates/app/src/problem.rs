//! What went wrong, in the language of Ream. Errors from deeper code, from
//! the system and from the network, explain themselves in English and in
//! the words of programmers: "Permission denied (os error 13)". Where Ream
//! can tell the cause, it says it in its own words instead; the whole
//! English chain still goes to the terminal for whoever looks into it.

use std::{error::Error, io};

/// The error as it is shown: the cause in Ream's words where it is known,
/// the error's own text otherwise.
pub fn explain(error: &(impl Problem + ?Sized)) -> String {
    error.explained()
}

/// An error that Ream can show.
pub trait Problem {
    fn explained(&self) -> String;
}

impl Problem for anyhow::Error {
    fn explained(&self) -> String {
        match known(self.chain()) {
            Some(text) => {
                if !cfg!(test) {
                    eprintln!("ream: {self:#}");
                }
                text
            }
            None => format!("{self:#}"),
        }
    }
}

impl Problem for io::Error {
    fn explained(&self) -> String {
        match known(std::iter::successors(
            Some(self as &(dyn Error + 'static)),
            |it: &&(dyn Error + 'static)| (*it).source(),
        )) {
            Some(text) => {
                if !cfg!(test) {
                    eprintln!("ream: {self}");
                }
                text
            }
            None => self.to_string(),
        }
    }
}

/// Texts that are already what is shown, such as Ream's own.
impl Problem for str {
    fn explained(&self) -> String {
        self.to_owned()
    }
}

impl Problem for String {
    fn explained(&self) -> String {
        self.clone()
    }
}

/// The deepest cause in the chain that Ream has words for: the deepest is
/// the most exact, such as the system's error under a download's.
fn known<'a>(chain: impl Iterator<Item = &'a (dyn Error + 'static)>) -> Option<String> {
    chain.filter_map(cause).last()
}

fn cause(error: &(dyn Error + 'static)) -> Option<String> {
    if let Some(error) = error.downcast_ref::<io::Error>() {
        return system(error.kind());
    }
    if let Some(error) = error.downcast_ref::<ureq::Error>() {
        return network(error);
    }
    None
}

fn system(kind: io::ErrorKind) -> Option<String> {
    use io::ErrorKind::*;
    Some(match kind {
        NotFound => tr!("The file or folder does not exist").into(),
        PermissionDenied => tr!("You have no permission for this file or folder").into(),
        AlreadyExists => tr!("There is already a file or folder with that name").into(),
        StorageFull | QuotaExceeded => tr!("The disk is full").into(),
        ReadOnlyFilesystem => tr!("The disk can only be read, not written").into(),
        DirectoryNotEmpty => tr!("The folder is not empty").into(),
        IsADirectory => tr!("This is a folder, not a file").into(),
        NotADirectory => tr!("This is a file, not a folder").into(),
        InvalidFilename => {
            tr!("The name is too long or has signs that are not allowed here").into()
        }
        FileTooLarge => tr!("The file is too large").into(),
        ResourceBusy | ExecutableFileBusy => tr!("Another program is using the file").into(),
        ConnectionRefused | ConnectionReset | ConnectionAborted | NotConnected
        | NetworkUnreachable | HostUnreachable | NetworkDown | BrokenPipe => {
            tr!("The connection failed. Are you online?").into()
        }
        TimedOut => tr!("There was no answer in time").into(),
        OutOfMemory => tr!("There is not enough memory").into(),
        _ => return None,
    })
}

fn network(error: &ureq::Error) -> Option<String> {
    use ureq::Error::*;
    Some(match error {
        StatusCode(code @ (404 | 410)) => tr!(
            "The server does not have it ({code})",
            code = code.to_string()
        ),
        StatusCode(code @ (401 | 403)) => tr!(
            "The server does not allow it ({code})",
            code = code.to_string()
        ),
        StatusCode(code @ 429) => tr!(
            "The server is busy. Try again later ({code})",
            code = code.to_string()
        ),
        StatusCode(code @ 500..=599) => {
            tr!(
                "The server has a problem. Try again later ({code})",
                code = code.to_string()
            )
        }
        StatusCode(code) => tr!("The server answered with {code}", code = code.to_string()),
        HostNotFound => tr!("The server cannot be found. Are you online?").into(),
        ConnectionFailed => tr!("The connection failed. Are you online?").into(),
        Timeout(_) | BodyStalled => tr!("There was no answer in time").into(),
        Tls(_) | Rustls(_) | Pem(_) | TlsRequired => {
            tr!("The connection could not be made safe").into()
        }
        Io(error) => return system(error.kind()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use anyhow::Context as _;

    use super::*;

    #[test]
    fn known_causes_are_said_in_reams_words() {
        let missing = std::fs::read("/no/such/file/for/ream").context("reading the catalog");
        assert_eq!(
            explain(&missing.unwrap_err()),
            "The file or folder does not exist"
        );

        let full =
            anyhow::Error::from(io::Error::from(io::ErrorKind::StorageFull)).context("saving");
        assert_eq!(explain(&full), "The disk is full");

        let gone = anyhow::Error::from(ureq::Error::StatusCode(404)).context("downloading");
        assert_eq!(explain(&gone), "The server does not have it (404)");

        let offline = anyhow::Error::from(ureq::Error::Io(io::Error::from(
            io::ErrorKind::NetworkUnreachable,
        )));
        assert_eq!(explain(&offline), "The connection failed. Are you online?");
    }

    #[test]
    fn other_errors_keep_their_own_text() {
        let other = anyhow::anyhow!("no \\documentclass").context("building");
        assert_eq!(explain(&other), "building: no \\documentclass");
    }
}
