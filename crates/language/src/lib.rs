//! A client for language servers such as tinymist and texlab.

#[macro_use]
extern crate ream_i18n;

pub mod bibliography;
pub mod blocks;
mod builtin;
pub mod format;
pub mod formulas;
pub mod grammar;
mod latex;
pub mod lists;
pub mod names;
pub mod notebook;
pub mod place;
pub mod prose;
pub mod short_codes;
mod snippet;
pub mod source;
pub mod spelling;
pub mod structure;
mod text;

use std::{
    collections::HashMap,
    ffi::OsStr,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI64, Ordering},
        mpsc,
    },
    thread,
};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use futures_channel::oneshot;
use lsp_types::{
    CompletionItem, CompletionResponse, CompletionTextEdit, Documentation, Hover, InsertTextFormat,
    Range, TextEdit,
};
use serde_json::{Value, json};
use url::Url;

pub use builtin::Builtin;
pub use snippet::Snippet;

/// No honest answer is this large.
const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// More would only slow the menu down.
const MAX_COMPLETIONS: usize = 200;

/// Requests that wait for an answer. `None` once the server is gone.
type Pending = Arc<Mutex<Option<HashMap<i64, oneshot::Sender<Result<Value>>>>>>;

/// A running language server. It is stopped when dropped.
pub struct Server {
    outgoing: mpsc::Sender<Value>,
    pending: Pending,
    next_id: AtomicI64,
    /// What the server knows about open files: version and text.
    documents: Mutex<HashMap<String, (i32, String)>>,
    process: Option<Mutex<Child>>,
}

impl Server {
    /// Starts a server for the files below `root`. `path` replaces the `PATH`
    /// of this program.
    pub fn start(
        program: &Path,
        arguments: &[&str],
        root: &Path,
        path: Option<&OsStr>,
    ) -> Result<Self> {
        let mut command = Command::new(program);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        command
            .args(arguments)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
        let mut process = command
            .spawn()
            .with_context(|| format!("starting {}", program.display()))?;
        let input = process.stdout.take().context("no output pipe")?;
        let output = process.stdin.take().context("no input pipe")?;
        let mut server = Self::connect(input, output, root)?;
        server.process = Some(Mutex::new(process));
        Ok(server)
    }

    /// Talks to a server over any pair of streams.
    pub fn connect(
        input: impl Read + Send + 'static,
        output: impl Write + Send + 'static,
        root: &Path,
    ) -> Result<Self> {
        let (outgoing, messages) = mpsc::channel::<Value>();
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));
        let (ready, initialized) = mpsc::channel();
        let initialize = request(0, "initialize", &initialize_parameters(root)?);
        thread::spawn({
            let replies = outgoing.clone();
            let pending = pending.clone();
            move || {
                read_messages(input, &replies, &pending, &ready).ok();
                // Dropping the waiting senders tells everyone that waits.
                lock(&pending).take();
            }
        });
        thread::spawn(move || write_messages(output, &initialize, &initialized, &messages).ok());
        Ok(Self {
            outgoing,
            pending,
            next_id: AtomicI64::new(1),
            documents: Mutex::default(),
            process: None,
        })
    }

    pub fn is_running(&self) -> bool {
        lock(&self.pending).is_some()
    }

    /// Tells the server what a file contains now, if that changed.
    pub fn sync(&self, file: &Path, language: &str, text: &str) -> Result<()> {
        let uri = to_url(file)?;
        let mut documents = lock(&self.documents);
        match documents.get_mut(&uri) {
            Some((_, known)) if known == text => {}
            Some((version, known)) => {
                *version += 1;
                text.clone_into(known);
                self.notify(
                    "textDocument/didChange",
                    &json!({
                        "textDocument": { "uri": uri, "version": version },
                        "contentChanges": [{ "text": text }],
                    }),
                );
            }
            None => {
                documents.insert(uri.clone(), (0, text.to_string()));
                self.notify(
                    "textDocument/didOpen",
                    &json!({ "textDocument": {
                        "uri": uri, "languageId": language, "version": 0, "text": text,
                    }}),
                );
            }
        }
        Ok(())
    }

    /// The file is no longer open; the server reads it from disk again.
    pub fn close(&self, file: &Path) {
        if let Ok(uri) = to_url(file)
            && lock(&self.documents).remove(&uri).is_some()
        {
            let document = json!({ "textDocument": { "uri": uri } });
            self.notify("textDocument/didClose", &document);
        }
    }

    /// Suggestions for a caret in `text`, which [`Self::sync`] must have sent.
    /// The best come first, and every one says what it replaces.
    pub fn completions(
        &self,
        file: &Path,
        text: &str,
        offset: usize,
    ) -> impl Future<Output = Result<Vec<CompletionItem>>> + Send + use<> {
        let answer = self.ask("textDocument/completion", file, text, offset);
        let text = text.to_string();
        async move {
            let answer: Option<CompletionResponse> = serde_json::from_value(answer?.await?)?;
            let mut items = match answer {
                Some(CompletionResponse::Array(items)) => items,
                Some(CompletionResponse::List(list)) => list.items,
                None => Vec::new(),
            };
            for item in &mut items {
                // texlab adds a picture of the symbol, which the editor cannot
                // show.
                if let Some(Documentation::MarkupContent(text)) = &item.documentation
                    && text.value.starts_with("![")
                {
                    item.documentation = None;
                }
            }
            Ok(prepare(items, &text, offset))
        }
    }

    /// An explanation of what is at `offset`.
    pub fn hover(
        &self,
        file: &Path,
        text: &str,
        offset: usize,
    ) -> impl Future<Output = Result<Option<Hover>>> + Send + use<> {
        let answer = self.ask("textDocument/hover", file, text, offset);
        let text = text.to_string();
        async move {
            let mut hover: Option<Hover> = serde_json::from_value(answer?.await?)?;
            if let Some(range) = hover.as_mut().and_then(|hover| hover.range.as_mut()) {
                *range = to_editor_range(&text, *range);
            }
            Ok(hover)
        }
    }

    fn ask(
        &self,
        method: &str,
        file: &Path,
        text: &str,
        offset: usize,
    ) -> Result<impl Future<Output = Result<Value>> + Send + use<>> {
        let parameters = json!({
            "textDocument": { "uri": to_url(file)? },
            "position": text::to_server(text, offset),
        });
        let (sender, answer) = oneshot::channel();
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        match lock(&self.pending).as_mut() {
            Some(pending) => pending.insert(id, sender),
            None => bail!("the language server stopped"),
        };
        self.outgoing.send(request(id, method, &parameters)).ok();
        Ok(async move { answer.await.context("the language server stopped")? })
    }

    fn notify(&self, method: &str, parameters: &Value) {
        // Fails only if the server is gone, which requests report.
        self.outgoing
            .send(json!({ "jsonrpc": "2.0", "method": method, "params": parameters }))
            .ok();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(process) = self.process.take() {
            let mut process = process.into_inner().unwrap_or_else(PoisonError::into_inner);
            process.kill().ok();
            process.wait().ok();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn to_url(path: &Path) -> Result<String> {
    Url::from_file_path(path)
        .map(String::from)
        .map_err(|()| anyhow!("{} is not absolute", path.display()))
}

fn request(id: i64, method: &str, parameters: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": parameters })
}

fn initialize_parameters(root: &Path) -> Result<Value> {
    let uri = Url::from_directory_path(root)
        .map(String::from)
        .map_err(|()| anyhow!("{} is not absolute", root.display()))?;
    Ok(json!({
        "processId": std::process::id(),
        "clientInfo": { "name": "Ream" },
        "rootUri": uri,
        "workspaceFolders": [{ "uri": uri, "name": "project" }],
        "capabilities": {
            "general": { "positionEncodings": ["utf-16"] },
            "textDocument": {
                "completion": {
                    "contextSupport": false,
                    "completionItem": {
                        "snippetSupport": true,
                        "insertReplaceSupport": false,
                        "documentationFormat": ["markdown", "plaintext"],
                    },
                },
                "hover": { "contentFormat": ["markdown", "plaintext"] },
            },
            "workspace": { "configuration": true, "workspaceFolders": true },
        },
    }))
}

fn write_messages(
    output: impl Write,
    initialize: &Value,
    initialized: &mpsc::Receiver<()>,
    messages: &mpsc::Receiver<Value>,
) -> Result<()> {
    let mut output = BufWriter::new(output);
    write_message(&mut output, initialize)?;
    // Nothing else may be sent before the server has answered.
    initialized.recv()?;
    let method = json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} });
    write_message(&mut output, &method)?;
    for message in messages {
        write_message(&mut output, &message)?;
    }
    Ok(())
}

fn write_message(output: &mut impl Write, message: &Value) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    write!(output, "Content-Length: {}\r\n\r\n", body.len())?;
    output.write_all(&body)?;
    output.flush()?;
    Ok(())
}

fn read_message(input: &mut impl BufRead) -> Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    let length = length.context("a message without a length")?;
    ensure!(length <= MAX_MESSAGE, "a message that is too long");
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn read_messages(
    input: impl Read,
    replies: &mpsc::Sender<Value>,
    pending: &Pending,
    ready: &mpsc::Sender<()>,
) -> Result<()> {
    let mut input = BufReader::new(input);
    while let Some(mut message) = read_message(&mut input)? {
        let id = message.get("id").cloned();
        match (message.get("method").and_then(Value::as_str), id) {
            (Some(method), Some(id)) => {
                let answer = answer(method, &message);
                let mut reply = json!({ "jsonrpc": "2.0", "id": id });
                match answer {
                    Some(result) => reply["result"] = result,
                    None => {
                        reply["error"] = json!({ "code": -32601, "message": "not supported" });
                    }
                }
                replies.send(reply).ok();
            }
            (None, Some(id)) => {
                let result = match message.get("error") {
                    Some(error) => Err(anyhow!(
                        "{}",
                        error["message"].as_str().unwrap_or("unknown error")
                    )),
                    None => Ok(message["result"].take()),
                };
                if id == 0 {
                    result?;
                    ready.send(())?;
                } else if let Some(id) = id.as_i64()
                    && let Some(waiting) = lock(pending).as_mut().and_then(|it| it.remove(&id))
                {
                    waiting.send(result).ok();
                }
            }
            // Progress, logs and diagnostics. Ream gets errors from the
            // compilers themselves.
            _ => {}
        }
    }
    Ok(())
}

/// Answers what servers ask of an editor, or `None` if we cannot.
fn answer(method: &str, message: &Value) -> Option<Value> {
    match method {
        // One value for every question; null means the default.
        "workspace/configuration" => {
            let questions = message["params"]["items"].as_array().map_or(0, Vec::len);
            Some(json!(vec![Value::Null; questions]))
        }
        "workspace/workspaceFolders"
        | "client/registerCapability"
        | "client/unregisterCapability"
        | "window/workDoneProgress/create"
        | "window/showMessageRequest" => Some(Value::Null),
        _ => None,
    }
}

fn to_editor_range(text: &str, range: Range) -> Range {
    let [start, end] =
        [range.start, range.end].map(|at| text::to_editor(text, text::from_server(text, at)));
    Range::new(start, end)
}

/// Filters and sorts suggestions, and gives each one an explicit edit.
fn prepare(items: Vec<CompletionItem>, text: &str, offset: usize) -> Vec<CompletionItem> {
    let word = text[..offset]
        .rfind(|it: char| !it.is_alphanumeric() && it != '_')
        .map_or(0, |at| {
            at + text[at..].chars().next().map_or(0, char::len_utf8)
        });
    let mut ranked: Vec<_> = items
        .into_iter()
        .filter_map(|mut item| {
            let (range, new_text) = match item.text_edit.take() {
                Some(CompletionTextEdit::Edit(edit)) => (Some(edit.range), edit.new_text),
                Some(CompletionTextEdit::InsertAndReplace(edit)) => {
                    (Some(edit.insert), edit.new_text)
                }
                None => {
                    let new_text = item.insert_text.take();
                    (None, new_text.unwrap_or_else(|| item.label.clone()))
                }
            };
            let range = range.map_or(word..offset, |range| {
                text::from_server(text, range.start)..text::from_server(text, range.end)
            });
            let typed = text.get(range.start..offset)?;
            let name = item.filter_text.as_deref().unwrap_or(&item.label);
            let rank = text::rank(typed, name)?;
            // The editor would drop them; they come along with the snippet.
            let edits: Vec<_> = item
                .additional_text_edits
                .take()
                .unwrap_or_default()
                .into_iter()
                .map(|edit| {
                    let start = text::from_server(text, edit.range.start);
                    let end = text::from_server(text, edit.range.end);
                    (start..end.max(start), edit.new_text)
                })
                .filter(|(it, _)| it.end <= range.start || it.start >= range.end)
                .collect();
            let mut snippet = if item.insert_text_format == Some(InsertTextFormat::SNIPPET) {
                item.insert_text_format = Some(InsertTextFormat::PLAIN_TEXT);
                let line =
                    &text[text[..range.start].rfind('\n').map_or(0, |it| it + 1)..range.start];
                let indent = &line[..line.len() - line.trim_start().len()];
                Snippet::parse_indented(&new_text, indent)
            } else {
                Snippet {
                    text: new_text,
                    ..Snippet::default()
                }
            };
            snippet.edits = edits;
            snippet.attach(&mut item);
            let new_text = snippet.text;
            item.text_edit = Some(CompletionTextEdit::Edit(TextEdit {
                range: Range::new(
                    text::to_editor(text, range.start),
                    text::to_editor(text, range.end),
                ),
                new_text,
            }));
            Some((rank, item))
        })
        .collect();
    ranked.sort_by(|(rank, item), (other_rank, other)| {
        let key = |item: &CompletionItem| item.sort_text.clone().unwrap_or(item.label.clone());
        rank.cmp(other_rank)
            .then_with(|| key(item).cmp(&key(other)))
    });
    ranked.truncate(MAX_COMPLETIONS);
    ranked.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use std::io::pipe;

    use futures_executor::block_on;
    use lsp_types::Position;

    use super::*;

    /// Runs `serve` as a server that has been initialised.
    fn connect(
        serve: impl FnOnce(&mut dyn FnMut() -> Value, &mut dyn FnMut(Value)) + Send + 'static,
    ) -> Server {
        let (client_input, mut server_output) = pipe().unwrap();
        let (server_input, client_output) = pipe().unwrap();
        thread::spawn(move || {
            let mut input = BufReader::new(server_input);
            let mut receive = || read_message(&mut input).unwrap().unwrap();
            let mut send = |message| write_message(&mut server_output, &message).unwrap();
            assert_eq!(receive()["method"], "initialize");
            send(json!({ "id": 0, "result": { "capabilities": {} } }));
            assert_eq!(receive()["method"], "initialized");
            serve(&mut receive, &mut send);
        });
        let root = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        Server::connect(client_input, client_output, root).unwrap()
    }

    #[cfg(unix)]
    const FILE: &str = "/a b.tex";
    #[cfg(windows)]
    const FILE: &str = "C:\\a b.tex";

    #[test]
    fn completes_with_the_current_text() {
        let server = connect(|receive, send| {
            let open = receive();
            assert_eq!(open["method"], "textDocument/didOpen");
            let uri = open["params"]["textDocument"]["uri"].as_str().unwrap();
            assert!(uri.ends_with("/a%20b.tex"), "{uri}");
            // A question of the server's own must not stall it.
            send(json!({ "id": 7, "method": "workspace/configuration",
                "params": { "items": [{}, {}] } }));
            // Our answer may arrive before, between or after the other two.
            let (answers, mut others): (Vec<_>, Vec<_>) = (0..3)
                .map(|_| receive())
                .partition(|message| message["id"] == 7);
            assert_eq!(answers[0]["result"], json!([null, null]));
            let question = others.remove(1);
            assert_eq!(others[0]["method"], "textDocument/didChange");
            assert_eq!(question["method"], "textDocument/completion");
            assert_eq!(
                question["params"]["position"],
                json!({ "line": 0, "character": 6 })
            );
            let range = json!({ "start": { "line": 0, "character": 3 },
                "end": { "line": 0, "character": 6 } });
            send(
                json!({ "id": question["id"], "result": { "isIncomplete": true, "items": [
                { "label": "unrelated" },
                { "label": "subsection", "textEdit": { "range": range, "newText": "subsection" } },
                { "label": "section", "insertTextFormat": 2,
                  "textEdit": { "range": range, "newText": "section{$1}" } },
            ] } }),
            );
            receive();
        });
        let file = Path::new(FILE);
        // The emoji is two units for the server, but one character.
        let text = "😀\\sec";
        server.sync(file, "latex", "").unwrap();
        server.sync(file, "latex", text).unwrap();
        server.sync(file, "latex", text).unwrap();
        let items = block_on(server.completions(file, text, text.len())).unwrap();
        let edits: Vec<_> = items
            .into_iter()
            .map(|item| match item.text_edit {
                Some(CompletionTextEdit::Edit(edit)) => (edit.new_text, edit.range.start),
                _ => panic!("no edit"),
            })
            .collect();
        let start = Position::new(0, 2);
        assert_eq!(
            edits,
            [("section{}".into(), start), ("subsection".into(), start)]
        );
    }

    #[test]
    fn other_changes_of_a_suggestion_come_along() {
        let text = "#import \"a\"\nfo";
        let edit = |line, from, to, new: &str| {
            json!({ "range": { "start": { "line": line, "character": from },
                "end": { "line": line, "character": to } }, "newText": new })
        };
        let item = json!({ "label": "foo", "additionalTextEdits": [
            edit(0, 0, 0, "#import \"foo\"\n"),
            // Overlaps the suggestion itself, so it cannot be right.
            edit(1, 1, 2, "x"),
        ] });
        let items = prepare(
            vec![serde_json::from_value(item).unwrap()],
            text,
            text.len(),
        );
        let snippet = Snippet::of(&items[0]).unwrap();
        assert_eq!(snippet.text, "foo");
        assert_eq!(snippet.edits, [(0..0, "#import \"foo\"\n".to_string())]);
        assert!(items[0].additional_text_edits.is_none());
    }

    #[test]
    fn a_stopped_server_fails_requests_instead_of_hanging() {
        let server = connect(|receive, _| {
            receive();
        });
        let file = Path::new(FILE);
        assert!(block_on(server.hover(file, "x", 0)).is_err());
        while server.is_running() {
            thread::yield_now();
        }
        assert!(block_on(server.hover(file, "x", 0)).is_err());
    }

    #[test]
    fn errors_and_empty_answers_are_told_apart() {
        let server = connect(|receive, send| {
            let first = receive();
            send(json!({ "id": first["id"], "result": null }));
            let second = receive();
            send(json!({ "id": second["id"], "error": { "code": 1, "message": "oops" } }));
            receive();
        });
        let file = Path::new(FILE);
        assert!(block_on(server.hover(file, "x", 0)).unwrap().is_none());
        let error = block_on(server.hover(file, "x", 0)).unwrap_err();
        assert_eq!(error.to_string(), "oops");
    }
}
