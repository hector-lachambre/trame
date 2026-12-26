//! A language server: the diagnostics, the completions and the preview of an editor.
//!
//! Everything it answers comes from the words of the source and takes no time. Only a preview composes the diagram, on a
//! thread of its own.

// An `Uri` has a cache inside, which does not change its hash.
#![allow(clippy::mutable_key_type)]

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use d6s::diagnostic::{Severity, Span};
use d6s::editor::{self, Category, Symbol};
use d6s::{Diagnostic, Options};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::notification::{self, Notification as _};
use lsp_types::request::{self, Request as _};
use lsp_types::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// While someone is typing, a preview waits for this long without a change.
const PAUSE: Duration = Duration::from_millis(120);

/// Asks for the drawing of a source, now and after each change, or for no more of them.
#[derive(Debug, Serialize, Deserialize)]
struct Preview {
    uri: Uri,
    open: bool,
}

/// The answer to [`Preview`]: a drawing, or none while the source has a mistake.
#[derive(Debug, Serialize, Deserialize)]
struct Drawing {
    uri: Uri,
    svg: Option<String>,
}

impl notification::Notification for Preview {
    type Params = Self;
    const METHOD: &'static str = "d6s/preview";
}

impl notification::Notification for Drawing {
    type Params = Self;
    const METHOD: &'static str = "d6s/drawing";
}

#[derive(Debug, Default)]
struct Document {
    text: String,
    version: i32,
    is_previewed: bool,
}

/// What the drawing thread is told.
enum Order {
    Draw {
        uri: Uri,
        version: i32,
        text: String,
    },
    /// Something changed on the disk: the locks and the themes have to be read again.
    Forget,
}

struct Server {
    connection: Connection,
    documents: HashMap<Uri, Document>,
    orders: Sender<Order>,
}

pub fn run() -> Result<()> {
    let (connection, threads) = Connection::stdio();
    let capabilities = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncKind::FULL.into()),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(["[", ",", " ", ">"].map(str::to_owned).to_vec()),
            ..CompletionOptions::default()
        }),
        hover_provider: Some(true.into()),
        definition_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        document_highlight_provider: Some(OneOf::Left(true)),
        document_symbol_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Left(true)),
        ..ServerCapabilities::default()
    };
    connection.initialize(serde_json::to_value(capabilities)?)?;
    let (orders, received) = mpsc::channel();
    let sender = connection.sender.clone();
    let drawing = std::thread::spawn(move || draw(&received, |message| sender.send(message).is_ok()));
    let mut server = Server { connection, documents: HashMap::new(), orders };
    server.serve()?;
    // Both threads stop once nothing can reach them.
    drop(server);
    drawing.join().map_err(|_| "the drawing thread failed")?;
    threads.join()?;
    Ok(())
}

impl Server {
    fn serve(&mut self) -> Result<()> {
        while let Ok(message) = self.connection.receiver.recv() {
            match message {
                Message::Request(request) if self.connection.handle_shutdown(&request)? => return Ok(()),
                Message::Request(request) => {
                    let response = self.answer(request);
                    self.connection.sender.send(response.into())?;
                }
                Message::Notification(notification) => self.hear(notification)?,
                Message::Response(_) => {}
            }
        }
        Ok(())
    }

    fn hear(&mut self, Notification { method, params }: Notification) -> Result<()> {
        match method.as_str() {
            notification::DidOpenTextDocument::METHOD => {
                let TextDocumentItem { uri, version, text, .. } =
                    read::<notification::DidOpenTextDocument>(params)?.text_document;
                self.change(uri, version, text)
            }
            notification::DidChangeTextDocument::METHOD => {
                let DidChangeTextDocumentParams { text_document, content_changes } =
                    read::<notification::DidChangeTextDocument>(params)?;
                // Each change holds the whole text.
                content_changes
                    .into_iter()
                    .last()
                    .map_or(Ok(()), |change| self.change(text_document.uri, text_document.version, change.text))
            }
            notification::DidCloseTextDocument::METHOD => {
                let uri = read::<notification::DidCloseTextDocument>(params)?.text_document.uri;
                self.documents.remove(&uri);
                self.publish(uri, None, Vec::new())
            }
            notification::DidChangeWatchedFiles::METHOD => {
                self.orders.send(Order::Forget)?;
                self.documents.keys().try_for_each(|uri| self.order(uri))
            }
            Preview::METHOD => {
                let Preview { uri, open } = read::<Preview>(params)?;
                if let Some(document) = self.documents.get_mut(&uri) {
                    document.is_previewed = open;
                }
                self.order(&uri)
            }
            _ => Ok(()),
        }
    }

    fn change(&mut self, uri: Uri, version: i32, text: String) -> Result<()> {
        let diagnostics = d6s::check(&text, &folder(&uri));
        self.publish(uri.clone(), Some(version), convert(&diagnostics, &text))?;
        let document = self.documents.entry(uri.clone()).or_default();
        (document.text, document.version) = (text, version);
        self.order(&uri)
    }

    /// Asks for a new drawing of a document that has a preview.
    fn order(&self, uri: &Uri) -> Result<()> {
        if let Some(Document { text, version, is_previewed: true }) = self.documents.get(uri) {
            self.orders.send(Order::Draw { uri: uri.clone(), version: *version, text: text.clone() })?;
        }
        Ok(())
    }

    fn publish(&self, uri: Uri, version: Option<i32>, diagnostics: Vec<lsp_types::Diagnostic>) -> Result<()> {
        let message =
            notify::<notification::PublishDiagnostics>(PublishDiagnosticsParams { uri, diagnostics, version });
        Ok(self.connection.sender.send(message)?)
    }

    fn answer(&self, Request { id, method, params }: Request) -> Response {
        let result = match method.as_str() {
            request::Completion::METHOD => self.reply::<request::Completion>(params, Self::complete),
            request::HoverRequest::METHOD => self.reply::<request::HoverRequest>(params, Self::describe),
            request::GotoDefinition::METHOD => self.reply::<request::GotoDefinition>(params, Self::define),
            request::References::METHOD => self.reply::<request::References>(params, Self::refer),
            request::DocumentHighlightRequest::METHOD => {
                self.reply::<request::DocumentHighlightRequest>(params, Self::highlight)
            }
            request::DocumentSymbolRequest::METHOD => {
                self.reply::<request::DocumentSymbolRequest>(params, Self::outline)
            }
            request::Rename::METHOD => self.reply::<request::Rename>(params, Self::rename),
            _ => {
                return Response::new_err(id, ErrorCode::MethodNotFound as i32, format!("`{method}` is not supported"));
            }
        };
        match result {
            Ok(value) => Response::new_ok(id, value),
            Err(error) => Response::new_err(id, ErrorCode::InvalidParams as i32, error.to_string()),
        }
    }

    fn reply<R: request::Request>(
        &self,
        params: serde_json::Value,
        answer: impl FnOnce(&Self, R::Params) -> Option<R::Result>,
    ) -> Result<serde_json::Value> {
        let answer = answer(self, serde_json::from_value(params)?);
        Ok(answer.map_or(Ok(serde_json::Value::Null), serde_json::to_value)?)
    }

    fn text(&self, uri: &Uri) -> Option<&str> {
        self.documents.get(uri).map(|document| document.text.as_str())
    }

    fn complete(&self, params: CompletionParams) -> Option<Option<CompletionResponse>> {
        let TextDocumentPositionParams { text_document, position } = params.text_document_position;
        let text = self.text(&text_document.uri)?;
        let at = from_lsp(position, text);
        let (start, completions) = editor::complete(text, at);
        let range = Range { start: to_lsp(at.line, start, text), end: position };
        let item = |(rank, completion): (usize, editor::Completion)| CompletionItem {
            kind: Some(match completion.category {
                Category::Kind => CompletionItemKind::MODULE,
                Category::Statement => CompletionItemKind::KEYWORD,
                Category::Name => CompletionItemKind::VARIABLE,
                Category::Option => CompletionItemKind::PROPERTY,
                Category::Value => CompletionItemKind::VALUE,
            }),
            detail: Some(completion.detail),
            documentation: (!completion.help.is_empty())
                .then(|| Documentation::MarkupContent(markdown(completion.help))),
            // In the order of the language, not of the alphabet.
            sort_text: Some(format!("{rank:04}")),
            insert_text_format: Some(InsertTextFormat::SNIPPET),
            text_edit: Some(TextEdit { range, new_text: completion.snippet }.into()),
            label: completion.label,
            ..CompletionItem::default()
        };
        Some(Some(completions.into_iter().enumerate().map(item).collect::<Vec<_>>().into()))
    }

    fn describe(&self, params: HoverParams) -> Option<Option<Hover>> {
        let TextDocumentPositionParams { text_document, position } = params.text_document_position_params;
        let text = self.text(&text_document.uri)?;
        let description = editor::describe(text, from_lsp(position, text))?;
        let mut content = format!("```d6s\n{}\n```\n\n{}", description.code, description.help);
        if !description.options.is_empty() {
            let options: Vec<_> = description.options.iter().map(|name| format!("`{name}`")).collect();
            content.push_str(&format!("\n\nOptions: {}", options.join(", ")));
        }
        let contents = HoverContents::Markup(markdown(content.trim_end()));
        Some(Some(Hover { contents, range: Some(range(description.span, text)) }))
    }

    /// The places where the name under the cursor is written, and whether each one declares it.
    fn occurrences(&self, params: &TextDocumentPositionParams) -> Option<Vec<(Range, bool)>> {
        let text = self.text(&params.text_document.uri)?;
        let found = editor::occurrences(text, from_lsp(params.position, text));
        Some(found.iter().map(|occurrence| (range(occurrence.span, text), occurrence.is_declaration)).collect())
    }

    fn define(&self, params: GotoDefinitionParams) -> Option<Option<GotoDefinitionResponse>> {
        let at = params.text_document_position_params;
        let (range, _) = self.occurrences(&at)?.into_iter().find(|(_, is_declaration)| *is_declaration)?;
        Some(Some(Location { uri: at.text_document.uri, range }.into()))
    }

    fn refer(&self, params: ReferenceParams) -> Option<Option<Vec<Location>>> {
        let at = params.text_document_position;
        let is_wanted = |is_declaration: bool| !is_declaration || params.context.include_declaration;
        let found = self.occurrences(&at)?.into_iter().filter(|(_, is_declaration)| is_wanted(*is_declaration));
        Some(Some(found.map(|(range, _)| Location { uri: at.text_document.uri.clone(), range }).collect()))
    }

    fn highlight(&self, params: DocumentHighlightParams) -> Option<Option<Vec<DocumentHighlight>>> {
        let found = self.occurrences(&params.text_document_position_params)?.into_iter();
        Some(Some(found.map(|(range, _)| DocumentHighlight { range, kind: None }).collect()))
    }

    fn rename(&self, params: RenameParams) -> Option<Option<WorkspaceEdit>> {
        let at = params.text_document_position;
        let edit = |(range, _)| TextEdit { range, new_text: params.new_name.clone() };
        let edits = self.occurrences(&at)?.into_iter().map(edit).collect();
        Some(Some(WorkspaceEdit::new([(at.text_document.uri, edits)].into_iter().collect())))
    }

    fn outline(&self, params: DocumentSymbolParams) -> Option<Option<DocumentSymbolResponse>> {
        let text = self.text(&params.text_document.uri)?;
        let symbols: Vec<_> = editor::symbols(text).into_iter().map(|symbol| outline(symbol, text)).collect();
        Some(Some(symbols.into()))
    }
}

#[allow(deprecated)]
fn outline(symbol: Symbol, text: &str) -> DocumentSymbol {
    let selection_range = range(symbol.span, text);
    DocumentSymbol {
        name: symbol.title,
        detail: Some(symbol.word),
        kind: if symbol.children.is_empty() { SymbolKind::OBJECT } else { SymbolKind::NAMESPACE },
        range: Range { start: to_lsp(symbol.span.line, 1, text), end: to_lsp(symbol.last_line, usize::MAX, text) },
        selection_range,
        children: Some(symbol.children.into_iter().map(|child| outline(child, text)).collect()),
        tags: None,
        deprecated: None,
    }
}

/// Draws what it is asked to, the last version of each source only, until nothing can ask any more.
fn draw(orders: &Receiver<Order>, send: impl Fn(Message) -> bool) {
    // The last composition of each source, so that a change of wording is drawn at once.
    let mut locks: HashMap<Uri, String> = HashMap::new();
    while let Ok(first) = orders.recv() {
        let mut wanted: HashMap<Uri, (i32, String)> = HashMap::new();
        let mut next = Some(first);
        while let Some(order) = next {
            match order {
                Order::Draw { uri, version, text } => drop(wanted.insert(uri, (version, text))),
                Order::Forget => locks.clear(),
            }
            next = orders.recv_timeout(PAUSE).ok();
        }
        for (uri, (version, text)) in wanted {
            let lock = locks.get(&uri).cloned().or_else(|| std::fs::read_to_string(crate::lock_path(&path(&uri))).ok());
            let base = folder(&uri);
            let (svg, diagnostics) = match d6s::compile(&text, &base, &Options { theme: None, lock }) {
                Ok(compiled) => {
                    locks.extend(compiled.lock.map(|lock| (uri.clone(), lock)));
                    (Some(compiled.svg), compiled.warnings)
                }
                Err(error) => (None, vec![error]),
            };
            let diagnostics = convert(&diagnostics, &text);
            let diagnostics = PublishDiagnosticsParams { uri: uri.clone(), diagnostics, version: Some(version) };
            let is_heard = send(notify::<notification::PublishDiagnostics>(diagnostics))
                && send(notify::<Drawing>(Drawing { uri, svg }));
            if !is_heard {
                return;
            }
        }
    }
}

fn notify<N: notification::Notification>(params: N::Params) -> Message {
    Notification::new(N::METHOD.to_owned(), params).into()
}

fn read<N: notification::Notification<Params: DeserializeOwned>>(params: serde_json::Value) -> Result<N::Params> {
    Ok(serde_json::from_value(params)?)
}

fn convert(diagnostics: &[Diagnostic], text: &str) -> Vec<lsp_types::Diagnostic> {
    let start = Span { line: 1, column: 1, length: 1 };
    let convert = |diagnostic: &Diagnostic| lsp_types::Diagnostic {
        range: range(diagnostic.span.unwrap_or(start), text),
        severity: Some(match diagnostic.severity {
            Severity::Error => DiagnosticSeverity::ERROR,
            Severity::Warning => DiagnosticSeverity::WARNING,
        }),
        source: Some("d6s".to_owned()),
        message: match &diagnostic.help {
            Some(help) => format!("{}\n{help}", diagnostic.message),
            None => diagnostic.message.clone(),
        },
        ..lsp_types::Diagnostic::default()
    };
    diagnostics.iter().map(convert).collect()
}

fn markdown(text: &str) -> MarkupContent {
    MarkupContent { kind: MarkupKind::Markdown, value: text.to_owned() }
}

fn range(span: Span, text: &str) -> Range {
    let end = span.column + span.length.max(1);
    Range { start: to_lsp(span.line, span.column, text), end: to_lsp(span.line, end, text) }
}

/// A line and a column that start at 1, to a position that starts at 0 and counts in UTF-16.
fn to_lsp(line: usize, column: usize, text: &str) -> Position {
    let content = text.lines().nth(line - 1).unwrap_or_default();
    let character: usize = content.chars().take(column - 1).map(char::len_utf16).sum();
    Position::new(line as u32 - 1, character as u32)
}

fn from_lsp(position: Position, text: &str) -> editor::Position {
    let content = text.lines().nth(position.line as usize).unwrap_or_default();
    let mut units = 0;
    let before = content.chars().take_while(|c| {
        units += c.len_utf16();
        units <= position.character as usize
    });
    editor::Position { line: position.line as usize + 1, column: before.count() + 1 }
}

/// The file of a document. One that was never saved has none, and is read from the current folder.
fn path(uri: &Uri) -> PathBuf {
    let is_file = uri.scheme().is_some_and(|scheme| scheme.as_str() == "file");
    let decoded = uri.path().as_estr().decode().into_string_lossy();
    // `/c:/diagrams/a.d6s` on Windows.
    let is_drive = cfg!(windows) && decoded.get(2..3) == Some(":");
    if is_file { PathBuf::from(if is_drive { &decoded[1..] } else { &*decoded }) } else { PathBuf::new() }
}

fn folder(uri: &Uri) -> PathBuf {
    path(uri).parent().unwrap_or(Path::new("")).to_owned()
}
