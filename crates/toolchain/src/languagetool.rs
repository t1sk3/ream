//! Asks a LanguageTool server about the grammar of a text: one that runs on
//! this computer, or one that the user chose. Never one of its own accord.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

/// Where LanguageTool's own server and its usual Docker image listen.
pub const ON_THIS_COMPUTER: [&str; 2] = ["http://localhost:8081", "http://localhost:8010"];
const MAX_ANSWER: u64 = 20 << 20;

/// Something that may be wrong, in UTF-16 units of the text, as Java counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub offset: usize,
    pub length: usize,
    pub message: String,
    pub better: Vec<String>,
}

#[derive(Deserialize)]
struct Answer {
    matches: Vec<Found>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    offset: usize,
    length: usize,
    message: String,
    #[serde(default)]
    replacements: Vec<Replacement>,
    rule: Option<Rule>,
}

#[derive(Deserialize)]
struct Replacement {
    value: String,
}

#[derive(Deserialize)]
struct Rule {
    #[serde(default)]
    category: Option<Category>,
}

#[derive(Deserialize)]
struct Category {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Known {
    long_code: String,
}

/// Whether the server is on this computer, so that the text stays here.
pub fn is_local(address: &str) -> bool {
    let rest = address.split_once("://").map_or(address, |it| it.1);
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(inside) => inside.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn agent(address: &str, timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder().timeout_global(Some(timeout));
    // One on this computer is not behind a proxy.
    let config = if is_local(address) {
        config.proxy(None)
    } else {
        config
    };
    ureq::Agent::new_with_config(config.build())
}

/// The language codes it knows, such as `de-DE`. Also tells whether one runs
/// there at all.
pub fn languages(address: &str) -> Result<Vec<String>> {
    let address = address.trim_end_matches('/');
    let agent = agent(address, Duration::from_secs(5));
    let answer = agent.get(format!("{address}/v2/languages")).call();
    let mut answer =
        answer.with_context(|| tr!("No LanguageTool answers at {address}", address = address))?;
    let body = answer.body_mut().with_config().limit(MAX_ANSWER);
    let known: Vec<Known> = serde_json::from_str(&body.read_to_string()?)
        .with_context(|| tr!("{address} is not a LanguageTool server", address = address))?;
    Ok(known.into_iter().map(|it| it.long_code).collect())
}

/// How LanguageTool names one of Ream's languages: `en-gb` is `en-GB`.
pub fn code_for(language: &str) -> String {
    match language.split_once('-') {
        Some((language, region)) => format!("{language}-{}", region.to_uppercase()),
        None => language.to_string(),
    }
}

/// What it finds in `text`, which is in `language`, such as `nl` or `en-gb`.
/// Spelling is left out: Ream's own dictionaries do that.
pub fn check(address: &str, language: &str, text: &str) -> Result<Vec<Match>> {
    let address = address.trim_end_matches('/');
    let agent = agent(address, Duration::from_secs(60));
    let code = code_for(language);
    let form = [
        ("text", text),
        ("language", code.as_str()),
        ("disabledCategories", "TYPOS"),
    ];
    let answer = agent.post(format!("{address}/v2/check")).send_form(form);
    let mut answer = match answer {
        Ok(answer) => answer,
        Err(ureq::Error::StatusCode(400)) => {
            bail!(tr!(
                "LanguageTool does not know the language {code}",
                code = code
            ))
        }
        Err(error) => {
            return Err(error).context(tr!(
                "No LanguageTool answers at {address}",
                address = address
            ));
        }
    };
    let body = answer.body_mut().with_config().limit(MAX_ANSWER);
    let answer: Answer = serde_json::from_str(&body.read_to_string()?)
        .with_context(|| tr!("{address} is not a LanguageTool server", address = address))?;
    let matches = answer.matches.into_iter().filter(|it| {
        let category = it.rule.as_ref().and_then(|it| it.category.as_ref());
        category.is_none_or(|it| it.id != "TYPOS")
    });
    let matches = matches.map(|it| Match {
        offset: it.offset,
        length: it.length,
        message: it.message,
        better: it.replacements.into_iter().map(|it| it.value).collect(),
    });
    Ok(matches.collect())
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead as _, BufReader, Read as _, Write as _},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    use super::*;

    /// Answers like LanguageTool, and passes on what it was asked.
    fn stand_in(answer: &'static str) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, questions) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let question = format!("{}{}", line.trim(), String::from_utf8(body).unwrap());
                // Not all tests listen.
                asked.send(question).ok();
                let length = answer.len();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}"
                )
                .unwrap();
            }
        });
        (address, questions)
    }

    #[test]
    fn finds_what_languagetool_finds() {
        let (address, questions) = stand_in(
            r#"{"matches": [
                {"offset": 4, "length": 4, "message": "Use is.", "replacements": [{"value": "is"}],
                 "rule": {"id": "A", "category": {"id": "GRAMMAR"}}},
                {"offset": 9, "length": 3, "message": "Unknown word", "replacements": [],
                 "rule": {"id": "B", "category": {"id": "TYPOS"}}}
            ]}"#,
        );
        let found = check(&address, "nl-be", "Dit zijn een fout.").unwrap();
        assert_eq!(
            found,
            [Match {
                offset: 4,
                length: 4,
                message: "Use is.".into(),
                better: vec!["is".into()],
            }]
        );
        let question = questions.recv().unwrap();
        assert!(question.starts_with("POST /v2/check"), "{question}");
        assert!(question.contains("language=nl-BE"), "{question}");
        assert!(question.contains("text=Dit+zijn+een+fout."), "{question}");
    }

    #[test]
    fn knows_where_the_text_stays() {
        for address in [
            "http://localhost:8081",
            "http://127.0.0.1",
            "http://[::1]:8010/",
        ] {
            assert!(is_local(address), "{address}");
        }
        for address in [
            "https://api.languagetool.org",
            "http://localhost.example.com",
            "http://10.0.0.2:8081",
        ] {
            assert!(!is_local(address), "{address}");
        }
        let (address, _) = stand_in(r#"[{"name": "Dutch", "code": "nl", "longCode": "nl-NL"}]"#);
        assert_eq!(languages(&address).unwrap(), ["nl-NL"]);
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        assert!(languages(&format!("http://{}", free.unwrap())).is_err());
    }
}
