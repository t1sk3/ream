//! Reads the library of a Zotero that runs on this computer.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

const ADDRESS: &str = "http://127.0.0.1:23119/api";
const MAX_LIBRARY: u64 = 200 << 20;

#[derive(Deserialize)]
struct Group {
    id: u64,
}

/// All items in the user's library and in those of their groups, as `bibtex`
/// or `biblatex`.
pub fn library(format: &str) -> Result<String> {
    library_at(ADDRESS, format)
}

fn library_at(address: &str, format: &str) -> Result<String> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            // It is on this computer.
            .proxy(None)
            // Large libraries take Zotero a while.
            .timeout_global(Some(Duration::from_secs(120)))
            .build(),
    );
    let get = |path: &str| -> Result<String> {
        let answer = agent.get(format!("{address}/{path}")).call();
        let mut answer = match answer {
            Ok(answer) => answer,
            Err(ureq::Error::StatusCode(403)) => bail!(tr!(
                "Zotero does not allow it yet. In Zotero's settings, under Advanced, turn on \
                 “Allow other applications on this computer to communicate with Zotero”."
            )),
            Err(ureq::Error::StatusCode(404)) => {
                bail!(tr!("This Zotero is too old. Please update it."))
            }
            Err(ureq::Error::ConnectionFailed | ureq::Error::Io(_)) => {
                bail!(tr!("Zotero is not running. Please start it and try again."))
            }
            Err(error) => return Err(error).context(tr!("Zotero did not answer as expected")),
        };
        let body = answer.body_mut().with_config().limit(MAX_LIBRARY);
        Ok(body.read_to_string()?)
    };
    let mut library = get(&format!("users/0/items/top?format={format}"))?;
    // Without its groups, a library is still useful.
    let groups = get("users/0/groups").ok();
    let groups: Vec<Group> = groups
        .and_then(|it| serde_json::from_str(&it).ok())
        .unwrap_or_default();
    for Group { id } in groups {
        if let Ok(items) = get(&format!("groups/{id}/items/top?format={format}")) {
            library.push('\n');
            library.push_str(&items);
        }
    }
    Ok(library)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead as _, BufReader, Write as _},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Answers like Zotero, as far as its documentation says.
    fn stand_in(answer: fn(&str) -> (u16, &'static str)) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/api", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|it| !it.unwrap().is_empty()) {}
                let (status, body) = answer(first.split(' ').nth(1).unwrap());
                let length = body.len();
                write!(
                    stream,
                    "HTTP/1.1 {status} x\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                )
                .unwrap();
            }
        });
        address
    }

    #[test]
    fn reads_the_library_with_groups() {
        let address = stand_in(|path| match path {
            "/api/users/0/items/top?format=bibtex" => (200, "@book{a, title={A}}"),
            "/api/users/0/groups" => (200, r#"[{"id": 7, "data": {"name": "Lab"}}]"#),
            "/api/groups/7/items/top?format=bibtex" => (200, "@book{b, title={B}}"),
            _ => (404, ""),
        });
        let library = library_at(&address, "bibtex").unwrap();
        assert_eq!(library, "@book{a, title={A}}\n@book{b, title={B}}");
    }

    #[test]
    fn says_what_to_do() {
        let address = stand_in(|_| (403, "Local API is not enabled"));
        let error = library_at(&address, "bibtex").unwrap_err().to_string();
        assert!(error.contains("Allow other applications"), "{error}");
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let address = format!("http://{}/api", free.unwrap());
        let error = library_at(&address, "bibtex").unwrap_err().to_string();
        assert!(error.contains("not running"), "{error}");
    }
}
