//! Lets an agent look at the finished document.
//!
//! Agents get tools through the Model Context Protocol: they start a program
//! and talk to it. That program is Ream itself, which then only connects the
//! agent to the window it belongs to.

use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool, atomic::Ordering, mpsc as blocking},
    thread,
    time::Duration,
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use futures_channel::mpsc;
use serde_json::{Value, json};

use crate::protocol::{EnvVariable, McpServer, McpServerStdio};

const ADDRESS: &str = "REAM_TOOLS_ADDRESS";
const TOKEN: &str = "REAM_TOOLS_TOKEN";

/// The argument that makes the Ream program call [`connect`].
pub const ARGUMENT: &str = "--agent-tools";

/// No request is this long.
const MAX_REQUEST: u64 = 1024 * 1024;

/// What an agent wants to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// A file of the project. Otherwise it is the document that is open.
    pub file: Option<PathBuf>,
    pub look: Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    /// The log file of LaTeX.
    Latex,
    /// What Biber or BibTeX wrote.
    Bibliography,
    /// What the programs printed.
    Console,
}

impl LogKind {
    pub const ALL: [Self; 3] = [Self::Latex, Self::Bibliography, Self::Console];

    pub fn name(self) -> &'static str {
        match self {
            Self::Latex => "latex",
            Self::Bibliography => "bibliography",
            Self::Console => "console",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// Build the document and tell what is wrong with it.
    Check,
    /// Show a page, counted from 1.
    Page(usize),
    /// Read a part of a log of the last build.
    Log(LogKind, Part),
    /// Read the text of so many pages, from one counted from 1.
    Text(usize, usize),
    /// Get the PDF as a file.
    PdfFile,
}

/// Pages of text in one answer, at most.
pub const MAX_TEXT_PAGES: usize = 50;
const DEFAULT_TEXT_PAGES: usize = 10;

/// Which lines of a log an agent wants. All of them could be too much for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// So many lines, from one that is counted from 1.
    Lines(usize, usize),
    /// Lines with this text, and those around them.
    Search(String),
}

const DEFAULT_LINES: usize = 200;
const MAX_LINES: usize = 500;
/// Lines before and after one that was searched for.
const AROUND: usize = 2;
const MAX_LINE: usize = 1000;

impl Part {
    /// Takes the part out of a log. Each line starts with its number.
    pub fn of<'a>(&self, lines: impl Iterator<Item = &'a str>) -> String {
        let lines: Vec<_> = lines.collect();
        let (wanted, note) = match self {
            Self::Lines(from, count) => {
                let start = from.saturating_sub(1).min(lines.len());
                let end = start
                    .saturating_add((*count).min(MAX_LINES))
                    .min(lines.len());
                ((start..end).collect(), String::new())
            }
            Self::Search(text) => {
                let text = text.to_lowercase();
                let mut wanted: Vec<usize> = Vec::new();
                let mut found = 0;
                for (index, line) in lines.iter().enumerate() {
                    if line.to_lowercase().contains(&text) {
                        found += 1;
                        let start = index.saturating_sub(AROUND);
                        let start = start.max(wanted.last().map_or(0, |it| it + 1));
                        wanted.extend(start..(index + AROUND + 1).min(lines.len()));
                    }
                }
                (wanted, format!(" Lines that match: {found}."))
            }
        };
        let left = wanted.len().saturating_sub(MAX_LINES);
        let mut result = format!("The log has {} lines.{note}", lines.len());
        if left > 0 {
            result += &format!(" Only the first {MAX_LINES} lines are shown.");
        }
        let mut before = None;
        for index in wanted.into_iter().take(MAX_LINES) {
            if before.is_some_and(|it| it + 1 != index) {
                result += "\n…";
            }
            before = Some(index);
            let line = lines[index];
            let end = line.char_indices().nth(MAX_LINE).map(|it| it.0);
            let (line, rest) = end.map_or((line, ""), |end| (&line[..end], "…"));
            result += &format!("\n{}: {line}{rest}", index + 1);
        }
        result
    }
}

pub enum Sight {
    Text(String),
    Png(Vec<u8>),
}

pub type Answer = Result<Sight, String>;

/// A request and where to send the answer.
pub type Looks = mpsc::UnboundedReceiver<(Request, blocking::Sender<Answer>)>;

/// Listens on this computer until dropped. A random token keeps other programs
/// out.
pub struct ToolServer {
    address: SocketAddr,
    token: String,
    is_closed: Arc<AtomicBool>,
}

impl ToolServer {
    pub fn start() -> io::Result<(Self, Looks)> {
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let token = BASE64_STANDARD.encode(secret);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let this = Self {
            address: listener.local_addr()?,
            token: token.clone(),
            is_closed: Arc::default(),
        };
        let (looks, receiver) = mpsc::unbounded();
        let is_closed = this.is_closed.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                if is_closed.load(Ordering::Relaxed) {
                    return;
                }
                let (Ok(stream), token, looks) = (stream, token.clone(), looks.clone()) else {
                    continue;
                };
                thread::spawn(move || serve(&stream, &token, &looks).ok());
            }
        });
        Ok((this, receiver))
    }

    /// What tells an agent how to get the tools.
    pub fn describe(&self, program: &Path) -> McpServer {
        let server = McpServerStdio::new("ream", program)
            .args(vec![ARGUMENT.to_string()])
            .env(vec![
                EnvVariable::new(ADDRESS, self.address.to_string()),
                EnvVariable::new(TOKEN, self.token.clone()),
            ]);
        McpServer::Stdio(server)
    }
}

impl Drop for ToolServer {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Relaxed);
        // Wakes the listening thread.
        TcpStream::connect_timeout(&self.address, Duration::from_secs(1)).ok();
    }
}

/// What the program that the agent starts does: pass everything along.
pub fn connect() -> io::Result<()> {
    let setting = |name| env::var(name).map_err(io::Error::other);
    let address: SocketAddr = setting(ADDRESS)?.parse().map_err(io::Error::other)?;
    let mut stream = TcpStream::connect(address)?;
    writeln!(stream, "{}", setting(TOKEN)?)?;
    let mut answers = stream.try_clone()?;
    thread::spawn(move || {
        io::copy(&mut io::stdin().lock(), &mut stream).ok();
        stream.shutdown(Shutdown::Write).ok();
    });
    let mut output = io::stdout().lock();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let count = answers.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        output.write_all(&buffer[..count])?;
        output.flush()?;
    }
}

type Requests = mpsc::UnboundedSender<(Request, blocking::Sender<Answer>)>;

fn serve(mut stream: &TcpStream, token: &str, looks: &Requests) -> io::Result<()> {
    let mut input = BufReader::new(stream);
    let mut line = String::new();
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    (&mut input).take(1000).read_line(&mut line)?;
    if line.trim_end() != token {
        return Ok(());
    }
    stream.set_read_timeout(None)?;
    loop {
        line.clear();
        let length = (&mut input).take(MAX_REQUEST).read_line(&mut line)?;
        if length == 0 || length as u64 == MAX_REQUEST {
            return Ok(());
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        // Messages without a number want no answer.
        let Some(id) = request.get("id") else {
            continue;
        };
        let mut answer = json!({ "jsonrpc": "2.0", "id": id });
        match respond(&request, looks) {
            Some(result) => answer["result"] = result,
            None => answer["error"] = json!({ "code": -32601, "message": "not supported" }),
        }
        let mut answer = answer.to_string();
        answer.push('\n');
        stream.write_all(answer.as_bytes())?;
    }
}

fn respond(request: &Value, looks: &Requests) -> Option<Value> {
    let parameters = &request["params"];
    let file = json!({
        "type": "string",
        "description": "A Typst or LaTeX file of the project. Without it, the document that is \
            open in Ream is meant. A part is built with its main file.",
    });
    match request["method"].as_str()? {
        "initialize" => Some(json!({
            "protocolVersion": parameters["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "ream", "version": env!("CARGO_PKG_VERSION") },
        })),
        "ping" => Some(json!({})),
        "tools/list" => Some(json!({ "tools": [
            {
                "name": "check_document",
                "description": "Builds a Typst or LaTeX document and returns all errors and \
                    warnings with their places and hints, the number of pages, and which logs \
                    there are. Use it after changing the document.",
                "inputSchema": { "type": "object", "properties": { "file": file } },
                "annotations": { "readOnlyHint": true },
            },
            {
                "name": "view_page",
                "description": "Returns a picture of a page of the document as it was last built. \
                    Use it to check the layout.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": file,
                        "page": { "type": "integer", "minimum": 1, "description": "Counted from 1" },
                    },
                    "required": ["page"],
                },
                "annotations": { "readOnlyHint": true },
            },
            {
                "name": "read_pdf_text",
                "description": "Returns the text of pages of the PDF as it was last built, page \
                    by page, with the number of pages. Formulas and pictures come out only in \
                    part: use view_page to see them.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": file,
                        "from_page": { "type": "integer", "minimum": 1, "default": 1 },
                        "pages": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": MAX_TEXT_PAGES,
                            "default": DEFAULT_TEXT_PAGES,
                        },
                    },
                },
                "annotations": { "readOnlyHint": true },
            },
            {
                "name": "get_pdf_file",
                "description": "Writes the PDF as it was last built to a file outside the \
                    project and returns its path, to read it with your own tools.",
                "inputSchema": { "type": "object", "properties": { "file": file } },
                "annotations": { "readOnlyHint": true },
            },
            {
                "name": "read_build_log",
                "description": "Returns lines of a full log of the last build, with their \
                    numbers. Search for a text first if the log is long. Use it if \
                    check_document does not explain enough.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": file,
                        "log": {
                            "type": "string",
                            "enum": LogKind::ALL.map(LogKind::name),
                            "description": "latex: the log file of LaTeX. bibliography: what \
                                Biber or BibTeX wrote. console: what the programs printed.",
                        },
                        "search": {
                            "type": "string",
                            "description": "Only lines with this text, and those around them",
                        },
                        "from_line": { "type": "integer", "minimum": 1, "default": 1 },
                        "lines": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": MAX_LINES,
                            "default": DEFAULT_LINES,
                        },
                    },
                    "required": ["log"],
                },
                "annotations": { "readOnlyHint": true },
            },
        ] })),
        "tools/call" => {
            let arguments = &parameters["arguments"];
            let number = |name: &str, usual| {
                let number = arguments[name].as_u64().unwrap_or(usual);
                usize::try_from(number).unwrap_or(usize::MAX)
            };
            let look = match parameters["name"].as_str()? {
                "check_document" => Look::Check,
                "view_page" => Look::Page(number("page", 1)),
                "read_pdf_text" => Look::Text(
                    number("from_page", 1),
                    number("pages", DEFAULT_TEXT_PAGES as u64),
                ),
                "get_pdf_file" => Look::PdfFile,
                "read_build_log" => {
                    let name = arguments["log"].as_str().unwrap_or_default();
                    let Some(kind) = LogKind::ALL.into_iter().find(|it| it.name() == name) else {
                        return Some(failure("log must be latex, bibliography or console"));
                    };
                    let search = arguments["search"].as_str().filter(|it| !it.is_empty());
                    let part = search.map_or_else(
                        || {
                            Part::Lines(
                                number("from_line", 1),
                                number("lines", DEFAULT_LINES as u64),
                            )
                        },
                        |it| Part::Search(it.into()),
                    );
                    Look::Log(kind, part)
                }
                _ => return None,
            };
            let (sender, answer) = blocking::channel();
            let file = arguments["file"].as_str().filter(|it| !it.is_empty());
            let request = Request {
                file: file.map(PathBuf::from),
                look,
            };
            looks.unbounded_send((request, sender)).ok();
            let answer = answer
                .recv()
                .unwrap_or_else(|_| Err("Ream did not answer".to_string()));
            Some(match answer {
                Ok(Sight::Text(text)) => json!({ "content": [{ "type": "text", "text": text }] }),
                Ok(Sight::Png(image)) => json!({ "content": [{
                    "type": "image",
                    "data": BASE64_STANDARD.encode(image),
                    "mimeType": "image/png",
                }] }),
                Err(error) => failure(&error),
            })
        }
        _ => None,
    }
}

fn failure(reason: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": reason }], "isError": true })
}

#[cfg(test)]
mod tests {
    use futures_executor::block_on_stream;

    use super::*;

    fn ask(stream: &TcpStream, request: &Value) -> Value {
        let mut writer = stream;
        writeln!(writer, "{request}").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn offers_its_tools() {
        let (server, looks) = ToolServer::start().unwrap();
        thread::spawn(move || {
            for (look, answer) in block_on_stream(looks) {
                let sight = match look.look {
                    Look::Log(kind, part) => {
                        assert_eq!(look.file, Some("a.tex".into()));
                        Ok(Sight::Text(format!("{kind:?} {part:?}")))
                    }
                    Look::Check => Ok(Sight::Text("fine".into())),
                    Look::Page(2) => Ok(Sight::Png(b"png".to_vec())),
                    Look::Page(_) => Err("no such page".into()),
                    Look::Text(from, count) => Ok(Sight::Text(format!("{from} {count}"))),
                    Look::PdfFile => Ok(Sight::Text("/a.pdf".into())),
                };
                answer.send(sight).ok();
            }
        });
        let mut stream = TcpStream::connect(server.address).unwrap();
        writeln!(stream, "{}", server.token).unwrap();
        let hello = json!({ "id": 0, "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" } });
        assert_eq!(
            ask(&stream, &hello)["result"]["protocolVersion"],
            "2025-03-26"
        );
        writeln!(stream, r#"{{ "method": "notifications/initialized" }}"#).unwrap();
        let tools = ask(&stream, &json!({ "id": 1, "method": "tools/list" }));
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 5);

        let call = |name: &str, page: u64| {
            let parameters = json!({ "name": name, "arguments": { "page": page } });
            let request = json!({ "id": 2, "method": "tools/call", "params": parameters });
            ask(&stream, &request)["result"].clone()
        };
        assert_eq!(call("check_document", 0)["content"][0]["text"], "fine");
        assert_eq!(call("view_page", 2)["content"][0]["data"], "cG5n");
        assert_eq!(call("view_page", 3)["isError"], true);
        assert_eq!(call("read_pdf_text", 2)["content"][0]["text"], "1 10");
        assert_eq!(call("get_pdf_file", 0)["content"][0]["text"], "/a.pdf");
        let log = |arguments: Value| {
            let parameters = json!({ "name": "read_build_log", "arguments": arguments });
            let request = json!({ "id": 4, "method": "tools/call", "params": parameters });
            ask(&stream, &request)["result"]["content"][0]["text"].clone()
        };
        assert_eq!(
            log(json!({ "file": "a.tex", "log": "latex", "from_line": 7 })),
            "Latex Lines(7, 200)"
        );
        assert_eq!(
            log(json!({ "file": "a.tex", "log": "bibliography", "search": "x" })),
            "Bibliography Search(\"x\")"
        );
        assert!(
            log(json!({ "log": "x" }))
                .as_str()
                .unwrap()
                .contains("must be")
        );
        let unknown = ask(&stream, &json!({ "id": 3, "method": "resources/list" }));
        assert_eq!(unknown["error"]["code"], -32601);
    }

    #[test]
    fn logs_are_read_in_parts() {
        let log: Vec<_> = (1..=2000).map(|it| format!("line {it}")).collect();
        let read = |part: Part| part.of(log.iter().map(String::as_str));
        assert_eq!(
            read(Part::Lines(1999, 50)),
            "The log has 2000 lines.\n1999: line 1999\n2000: line 2000"
        );
        assert_eq!(read(Part::Lines(0, usize::MAX)).lines().count(), 501);
        assert_eq!(read(Part::Lines(9999, 5)), "The log has 2000 lines.");
        let found = read(Part::Search("LINE 150".into()));
        assert!(found.starts_with("The log has 2000 lines. Lines that match: 11.\n148: "));
        assert!(found.contains("\n152: line 152\n…\n1498: line 1498\n"));
        assert!(found.ends_with("\n1511: line 1511"));
        let all = read(Part::Search("line".into()));
        assert!(all.contains("Only the first 500 lines are shown."));
        let long = "é".repeat(5000);
        assert!(Part::Lines(1, 1).of([long.as_str()].into_iter()).len() < 2100);
    }

    #[test]
    fn hangs_up_on_strangers() {
        let (server, _looks) = ToolServer::start().unwrap();
        let mut stream = TcpStream::connect(server.address).unwrap();
        writeln!(stream, "guess\n{{\"id\": 1, \"method\": \"ping\"}}").unwrap();
        let mut answer = String::new();
        // Either end of the connection may notice first.
        stream.read_to_string(&mut answer).ok();
        assert_eq!(answer, "");
    }
}
