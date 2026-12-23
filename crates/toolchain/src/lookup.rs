//! Asks doi.org, Open Library or arXiv about a source. Only the number
//! that was typed goes out.

use std::io::Read as _;

use anyhow::{Result, bail};

/// More than any one source needs.
const MAX_ANSWER: u64 = 4 << 20;

/// The answer at `address`, asking for `accept`.
pub fn answer(address: &str, accept: &str) -> Result<String> {
    let answer = super::http()
        .get(address)
        .header("Accept", accept)
        .header("User-Agent", concat!("Ream/", env!("CARGO_PKG_VERSION")))
        .call();
    let answer = match answer {
        Ok(answer) => answer,
        Err(ureq::Error::StatusCode(404)) => bail!(tr!("Nothing was found under this number")),
        Err(ureq::Error::StatusCode(code)) => {
            bail!(tr!("The server answered with error {code}", code = code))
        }
        Err(error) => bail!(tr!(
            "Could not ask: {error}. Are you online?",
            error = error.to_string()
        )),
    };
    let mut text = String::new();
    answer
        .into_body()
        .into_reader()
        .take(MAX_ANSWER)
        .read_to_string(&mut text)?;
    Ok(text)
}
