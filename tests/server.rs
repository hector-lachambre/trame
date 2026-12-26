//! A conversation between an editor and the language server.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const URI: &str = "file:///tmp/an%20example.d6s";
const SOURCE: &str = "architecture \"Shop\"\nservice api \"API\"\nstore orders\napi -> orders \"writes\"\n";

struct Editor {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Editor {
    fn start() -> Self {
        let mut server = Command::new(env!("CARGO_BIN_EXE_d6s"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (server.stdin.take().unwrap(), BufReader::new(server.stdout.take().unwrap()));
        let mut editor = Self { server, input, output };
        editor.ask("initialize", json!({ "capabilities": {} }));
        editor.tell("initialized", json!({}));
        editor
    }

    fn send(&mut self, message: &Value) {
        let message = message.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{message}", message.len()).unwrap();
        self.input.flush().unwrap();
    }

    fn tell(&mut self, method: &str, params: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
        self.wait(|message| message.get("id").is_some())["result"].take()
    }

    /// The parameters of the next notification of this kind.
    fn hear(&mut self, method: &str) -> Value {
        self.wait(|message| message["method"] == method)["params"].take()
    }

    fn wait(&mut self, is_wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            let mut header = String::new();
            self.output.read_line(&mut header).unwrap();
            let length: usize = header.trim().strip_prefix("Content-Length: ").expect("a header").parse().unwrap();
            let mut content = vec![0; length + 2];
            self.output.read_exact(&mut content).unwrap();
            let message = serde_json::from_slice(&content).unwrap();
            if is_wanted(&message) {
                return message;
            }
        }
    }

    fn open(&mut self, text: &str) {
        let document = json!({ "uri": URI, "languageId": "d6s", "version": 1, "text": text });
        self.tell("textDocument/didOpen", json!({ "textDocument": document }));
    }

    fn change(&mut self, version: i32, text: &str) {
        let document = json!({ "uri": URI, "version": version });
        self.tell("textDocument/didChange", json!({ "textDocument": document, "contentChanges": [{ "text": text }] }));
    }

    fn stop(mut self) {
        self.ask("shutdown", Value::Null);
        self.tell("exit", Value::Null);
        assert!(self.server.wait().unwrap().success());
    }
}

fn at(line: usize, character: usize) -> Value {
    json!({ "textDocument": { "uri": URI }, "position": { "line": line, "character": character } })
}

#[test]
fn mistakes_come_and_go() {
    let mut editor = Editor::start();
    // The emoji counts twice in an address of the protocol, and the font does not have it.
    editor.open(&SOURCE.replace("\"API\"", "\"é🙂\""));
    let mistakes = editor.hear("textDocument/publishDiagnostics")["diagnostics"].take();
    let range = json!({ "start": { "line": 1, "character": 12 }, "end": { "line": 1, "character": 17 } });
    assert_eq!(mistakes[0]["range"], range, "{mistakes}");
    editor.change(2, &SOURCE.replace("\"API\"", "\"é\" [ico: x]"));
    let mistakes = editor.hear("textDocument/publishDiagnostics")["diagnostics"].take();
    assert_eq!(mistakes[0]["range"]["start"], json!({ "line": 1, "character": 17 }), "{mistakes}");
    assert_eq!(mistakes[0]["severity"], 1);
    editor.change(3, SOURCE);
    assert_eq!(editor.hear("textDocument/publishDiagnostics")["diagnostics"], json!([]));
    editor.stop();
}

#[test]
fn a_preview_follows_the_source() {
    let mut editor = Editor::start();
    editor.open(SOURCE);
    editor.tell("d6s/preview", json!({ "uri": URI, "open": true }));
    let drawing = editor.hear("d6s/drawing");
    assert_eq!(drawing["uri"], URI);
    assert!(drawing["svg"].as_str().unwrap().starts_with("<svg"));
    editor.change(2, &format!("{SOURCE}api ->"));
    assert_eq!(editor.hear("d6s/drawing")["svg"], Value::Null);
    editor.change(3, &SOURCE.replace("writes", "reads"));
    assert!(editor.hear("d6s/drawing")["svg"].as_str().unwrap().contains("reads"));
    editor.stop();
}

#[test]
fn names_can_be_followed_and_changed() {
    let mut editor = Editor::start();
    editor.open(SOURCE);
    let definition = editor.ask("textDocument/definition", at(3, 1));
    assert_eq!(definition["range"]["start"], json!({ "line": 1, "character": 8 }));
    let mut rename = at(3, 1);
    rename["newName"] = json!("gateway");
    let edits = editor.ask("textDocument/rename", rename)["changes"][URI].take();
    assert_eq!(edits.as_array().unwrap().len(), 2);
    let completions = editor.ask("textDocument/completion", at(3, 9));
    let labels: Vec<_> = completions.as_array().unwrap().iter().map(|item| item["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["api", "orders"]);
    assert_eq!(completions[1]["textEdit"]["range"]["start"], json!({ "line": 3, "character": 7 }));
    editor.stop();
}

#[test]
fn an_option_is_explained() {
    let mut editor = Editor::start();
    editor.open(&SOURCE.replace("\"API\"", "\"API\" [highlight]"));
    let hover = editor.ask("textDocument/hover", at(1, 20));
    let text = hover["contents"]["value"].as_str().unwrap();
    assert!(text.starts_with("```d6s\nhighlight\n```\n\nThe one thing"), "{text}");
    assert_eq!(hover["range"]["start"], json!({ "line": 1, "character": 19 }));
    let statement = editor.ask("textDocument/hover", at(1, 0));
    let text = statement["contents"]["value"].as_str().unwrap();
    assert!(text.ends_with("Options: `description`, `icon`, `highlight`"), "{text}");
    assert_eq!(editor.ask("textDocument/hover", at(1, 14)), Value::Null);
    let completions = editor.ask("textDocument/completion", at(2, 0));
    assert!(completions[0]["documentation"]["value"].as_str().is_some_and(|text| !text.is_empty()));
    editor.stop();
}

#[test]
fn an_unknown_request_is_refused() {
    let mut editor = Editor::start();
    editor.send(&json!({ "jsonrpc": "2.0", "id": 1, "method": "textDocument/formatting", "params": {} }));
    let answer = editor.wait(|message| message.get("id").is_some());
    assert_eq!(answer["error"]["code"], -32601);
    editor.stop();
}

#[test]
fn a_source_can_be_wrong_at_every_key() {
    let mut editor = Editor::start();
    editor.open(SOURCE);
    // As typed, letter after letter, with a cursor that is sometimes ahead of the text the server knows.
    for (version, (end, _)) in SOURCE.char_indices().enumerate() {
        editor.change(version as i32 + 2, &SOURCE[..end]);
        let line = SOURCE[..end].matches('\n').count();
        for (line, character) in [(line, 0), (line, 500), (line + 40, 3)] {
            editor.ask("textDocument/completion", at(line, character));
            editor.ask("textDocument/documentHighlight", at(line, character));
        }
    }
    editor.stop();
}

#[test]
fn a_name_and_an_outline_can_be_looked_up() {
    let mut editor = Editor::start();
    editor.open("architecture \"Shop\"\ngroup back \"Back office\" {\n  service api\n}\nservice web\nweb -> api\n");
    let mut references = at(5, 8);
    references["context"] = json!({ "includeDeclaration": false });
    let used = editor.ask("textDocument/references", references.clone());
    assert_eq!(used.as_array().unwrap().len(), 1, "{used}");
    assert_eq!(used[0]["range"]["start"], json!({ "line": 5, "character": 7 }));
    references["context"] = json!({ "includeDeclaration": true });
    assert_eq!(editor.ask("textDocument/references", references).as_array().unwrap().len(), 2);
    let outline = editor.ask("textDocument/documentSymbol", json!({ "textDocument": { "uri": URI } }));
    let names = |symbols: &Value| -> Vec<String> {
        symbols.as_array().unwrap().iter().map(|symbol| symbol["name"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(&outline), ["Back office", "web"]);
    assert_eq!(names(&outline[0]["children"]), ["api"]);
    assert_eq!((&outline[0]["range"]["start"]["line"], &outline[0]["range"]["end"]["line"]), (&json!(1), &json!(3)));
    editor.stop();
}

#[test]
fn a_closed_source_has_no_mistake_left() {
    let mut editor = Editor::start();
    editor.open("sankey \"T\"\nnode a\nnode b\nnode c\na -> b 5\nb -> c 4");
    let warnings = editor.hear("textDocument/publishDiagnostics")["diagnostics"].take();
    assert_eq!(warnings[0]["severity"], 2, "{warnings}");
    editor.tell("textDocument/didClose", json!({ "textDocument": { "uri": URI } }));
    assert_eq!(editor.hear("textDocument/publishDiagnostics")["diagnostics"], json!([]));
    editor.stop();
}

#[test]
fn a_file_that_changes_refreshes_the_preview() {
    let mut editor = Editor::start();
    editor.open(SOURCE);
    editor.tell("d6s/preview", json!({ "uri": URI, "open": true }));
    let drawing = editor.hear("d6s/drawing");
    editor.tell("workspace/didChangeWatchedFiles", json!({ "changes": [] }));
    assert_eq!(editor.hear("d6s/drawing"), drawing);
    editor.stop();
}

#[test]
fn a_request_without_its_parameters_is_refused() {
    let mut editor = Editor::start();
    editor.send(&json!({ "jsonrpc": "2.0", "id": 1, "method": "textDocument/definition", "params": {} }));
    let answer = editor.wait(|message| message.get("id").is_some());
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
    editor.stop();
}
