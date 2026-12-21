mod assist;
mod json;
mod nav;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::diag::{Diagnostic, Severity};
use crate::fmt::format_source;
use crate::ir;
use crate::module::{LoadOptions, load_program_from_source};
use crate::typecheck;

use assist::{compute_code_actions, compute_completions};
use json::{Json, json_obj, parse_json};
use nav::{
    compute_definition, compute_hover, compute_references, compute_rename,
    compute_signature_help, extract_document_symbols,
};

pub fn run_stdio_server(stdlib_dir: Option<PathBuf>) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut server = LspServer::new(stdlib_dir);
    server.serve(&mut reader, &mut writer)
}

pub struct LspServer {
    stdlib_dir: Option<PathBuf>,
    docs: HashMap<String, String>,
    shutdown_requested: bool,
}

impl LspServer {
    pub fn new(stdlib_dir: Option<PathBuf>) -> Self {
        Self {
            stdlib_dir,
            docs: HashMap::new(),
            shutdown_requested: false,
        }
    }

    pub fn serve<R: BufRead, W: Write>(&mut self, reader: &mut R, writer: &mut W) -> Result<(), String> {
        while let Some(raw) = read_lsp_message(reader)? {
            let msg = match parse_json(&raw) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let method = msg.get_str("method").map(str::to_string);
            let id = msg.get("id").cloned();
            let params = msg.get("params").cloned().unwrap_or(Json::Null);

            let Some(method) = method else {
                continue;
            };

            match method.as_str() {
                "initialize" => {
                    if let Some(req_id) = id {
                        let result = json_obj(vec![
                            (
                                "capabilities",
                                json_obj(vec![
                                    ("textDocumentSync", Json::Int(1)),
                                    ("documentFormattingProvider", Json::Bool(true)),
                                    ("documentSymbolProvider", Json::Bool(true)),
                                    ("hoverProvider", Json::Bool(true)),
                                    ("definitionProvider", Json::Bool(true)),
                                    ("referencesProvider", Json::Bool(true)),
                                    ("renameProvider", Json::Bool(true)),
                                    ("codeActionProvider", Json::Bool(true)),
                                    (
                                        "signatureHelpProvider",
                                        json_obj(vec![(
                                            "triggerCharacters",
                                            Json::Array(vec![
                                                Json::Str("(".to_string()),
                                                Json::Str(",".to_string()),
                                            ]),
                                        )]),
                                    ),
                                    (
                                        "completionProvider",
                                        json_obj(vec![(
                                            "triggerCharacters",
                                            Json::Array(vec![
                                                Json::Str(".".to_string()),
                                                Json::Str("/".to_string()),
                                                Json::Str("\"".to_string()),
                                            ]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "serverInfo",
                                json_obj(vec![
                                    ("name", Json::Str("noor-lsp".to_string())),
                                    ("version", Json::Str(env!("CARGO_PKG_VERSION").to_string())),
                                ]),
                            ),
                        ]);
                        write_response(writer, req_id, result)?;
                    }
                }
                "initialized" => {}
                "shutdown" => {
                    self.shutdown_requested = true;
                    if let Some(req_id) = id {
                        write_response(writer, req_id, Json::Null)?;
                    }
                }
                "exit" => {
                    break;
                }
                "textDocument/didOpen" => {
                    if let Some(td) = params.get("textDocument")
                        && let (Some(uri), Some(text)) = (td.get_str("uri"), td.get_str("text"))
                    {
                        let uri_s = uri.to_string();
                        let text_s = text.to_string();
                        self.docs.insert(uri_s.clone(), text_s.clone());
                        self.publish_diagnostics(writer, &uri_s, &text_s)?;
                    }
                }
                "textDocument/didChange" => {
                    if let Some(uri) = params.get("textDocument").and_then(|t| t.get_str("uri"))
                        && let Some(changes) = params.get("contentChanges").and_then(|c| c.as_array())
                        && let Some(last) = changes.last()
                        && let Some(text) = last.get_str("text")
                    {
                        let uri_s = uri.to_string();
                        let text_s = text.to_string();
                        self.docs.insert(uri_s.clone(), text_s.clone());
                        self.publish_diagnostics(writer, &uri_s, &text_s)?;
                    }
                }
                "textDocument/didSave" => {
                    if let Some(uri) = params.get("textDocument").and_then(|t| t.get_str("uri")) {
                        let uri_s = uri.to_string();
                        if let Some(text) = params.get_str("text") {
                            let text_s = text.to_string();
                            self.docs.insert(uri_s.clone(), text_s.clone());
                            self.publish_diagnostics(writer, &uri_s, &text_s)?;
                        } else if let Some(text_s) = self.docs.get(&uri_s).cloned() {
                            self.publish_diagnostics(writer, &uri_s, &text_s)?;
                        }
                    }
                }
                "textDocument/didClose" => {
                    if let Some(uri) = params.get("textDocument").and_then(|t| t.get_str("uri")) {
                        let uri_s = uri.to_string();
                        self.docs.remove(&uri_s);
                        let notif = json_obj(vec![
                            ("jsonrpc", Json::Str("2.0".to_string())),
                            ("method", Json::Str("textDocument/publishDiagnostics".to_string())),
                            (
                                "params",
                                json_obj(vec![
                                    ("uri", Json::Str(uri_s)),
                                    ("diagnostics", Json::Array(Vec::new())),
                                ]),
                            ),
                        ]);
                        write_lsp_message(writer, &notif.to_json_string())?;
                    }
                }
                "textDocument/formatting" => {
                    if let Some(req_id) = id {
                        let uri = params
                            .get("textDocument")
                            .and_then(|t| t.get_str("uri"))
                            .unwrap_or("");
                        let result = if let Some(text) = self.docs.get(uri) {
                            match format_source(text) {
                                Ok(formatted) if formatted != *text => {
                                    let (end_line, end_col) = end_position(text);
                                    Json::Array(vec![json_obj(vec![
                                        ("range", lsp_range(0, 0, end_line, end_col)),
                                        ("newText", Json::Str(formatted)),
                                    ])])
                                }
                                _ => Json::Array(Vec::new()),
                            }
                        } else {
                            Json::Array(Vec::new())
                        };
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/documentSymbol" => {
                    if let Some(req_id) = id {
                        let result = self
                            .doc_text(&params)
                            .map(|(_, text)| Json::Array(extract_document_symbols(text)))
                            .unwrap_or_else(|| Json::Array(Vec::new()));
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/hover" => {
                    if let Some(req_id) = id {
                        let result = self
                            .doc_pos(&params)
                            .and_then(|(uri, text, line, col)| {
                                compute_hover(uri, text, line, col, self.stdlib_dir.as_deref())
                            })
                            .unwrap_or(Json::Null);
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/definition" => {
                    if let Some(req_id) = id {
                        let result = self
                            .doc_pos(&params)
                            .and_then(|(uri, text, line, col)| {
                                compute_definition(uri, text, line, col, self.stdlib_dir.as_deref())
                            })
                            .unwrap_or(Json::Null);
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/completion" => {
                    if let Some(req_id) = id {
                        let stdlib_dir = self.stdlib_dir.as_deref();
                        let result = self
                            .doc_pos(&params)
                            .map(|(uri, text, line, col)| {
                                compute_completions(uri, text, line, col, stdlib_dir)
                            })
                            .unwrap_or_else(|| Json::Array(Vec::new()));
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/signatureHelp" => {
                    if let Some(req_id) = id {
                        let result = self
                            .doc_pos(&params)
                            .and_then(|(uri, text, line, col)| {
                                compute_signature_help(
                                    uri,
                                    text,
                                    line,
                                    col,
                                    self.stdlib_dir.as_deref(),
                                )
                            })
                            .unwrap_or(Json::Null);
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/references" => {
                    if let Some(req_id) = id {
                        let include_decl = params
                            .get("context")
                            .and_then(|c| c.get("includeDeclaration"))
                            .and_then(|v| match v {
                                Json::Bool(b) => Some(*b),
                                _ => None,
                            })
                            .unwrap_or(true);
                        let result = self
                            .doc_pos(&params)
                            .map(|(uri, text, line, col)| {
                                compute_references(uri, text, line, col, include_decl)
                            })
                            .unwrap_or_else(|| Json::Array(Vec::new()));
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/rename" => {
                    if let Some(req_id) = id {
                        let new_name = params.get_str("newName").unwrap_or("");
                        let result = self
                            .doc_pos(&params)
                            .and_then(|(uri, text, line, col)| {
                                compute_rename(uri, text, line, col, new_name)
                            })
                            .unwrap_or(Json::Null);
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/codeAction" => {
                    if let Some(req_id) = id {
                        let context_diags = params
                            .get("context")
                            .and_then(|c| c.get("diagnostics"))
                            .and_then(|d| d.as_array());
                        let result = self
                            .doc_text(&params)
                            .map(|(uri, text)| compute_code_actions(uri, text, context_diags))
                            .unwrap_or_else(|| Json::Array(Vec::new()));
                        write_response(writer, req_id, result)?;
                    }
                }
                _ => {
                    if let Some(req_id) = id {
                        write_error(writer, req_id, -32601, &format!("method not found: {method}"))?;
                    }
                }
            }
        }
        Ok(())
    }

    fn doc_text<'a>(&'a self, params: &'a Json) -> Option<(&'a str, &'a str)> {
        let uri = params.get("textDocument").and_then(|t| t.get_str("uri"))?;
        let text = self.docs.get(uri)?.as_str();
        Some((uri, text))
    }

    fn doc_pos<'a>(&'a self, params: &'a Json) -> Option<(&'a str, &'a str, usize, usize)> {
        let (uri, text) = self.doc_text(params)?;
        let pos = params.get("position");
        let line = pos.and_then(|p| p.get_int("line")).unwrap_or(0) as usize;
        let col = pos.and_then(|p| p.get_int("character")).unwrap_or(0) as usize;
        Some((uri, text, line, col))
    }

    fn publish_diagnostics<W: Write>(
        &self,
        writer: &mut W,
        uri: &str,
        text: &str,
    ) -> Result<(), String> {
        let diags = analyze_document(uri, text, self.stdlib_dir.as_deref());
        let lsp_diags: Vec<Json> = diags
            .into_iter()
            .map(|d| diagnostic_to_lsp(&d, text))
            .collect();
        let notif = json_obj(vec![
            ("jsonrpc", Json::Str("2.0".to_string())),
            (
                "method",
                Json::Str("textDocument/publishDiagnostics".to_string()),
            ),
            (
                "params",
                json_obj(vec![
                    ("uri", Json::Str(uri.to_string())),
                    ("diagnostics", Json::Array(lsp_diags)),
                ]),
            ),
        ]);
        write_lsp_message(writer, &notif.to_json_string())
    }
}

pub fn analyze_document(uri: &str, text: &str, stdlib_dir: Option<&Path>) -> Vec<Diagnostic> {
    let path_opt = uri_to_path(uri);
    let opts = LoadOptions {
        stdlib_dir: stdlib_dir.map(Path::to_path_buf),
        ..LoadOptions::default()
    };

    let program = match load_program_from_source(path_opt.as_deref(), text, &opts) {
        Ok(p) => p,
        Err(e) => return vec![Diagnostic::from_compiler_message(&e, None)],
    };

    let typed = match typecheck::check_all_with_tests(&program) {
        Ok(t) => t,
        Err(errs) => {
            return errs
                .iter()
                .map(|e| Diagnostic::from_compiler_message(e, None))
                .collect();
        }
    };

    let mut out: Vec<Diagnostic> = typed
        .warnings
        .iter()
        .map(|w| Diagnostic::warning_from_message(w, None))
        .collect();

    if let Err(e) = ir::lower_and_check(&typed) {
        out.push(Diagnostic::from_compiler_message(&e, None));
    }
    out
}

fn diagnostic_to_lsp(d: &Diagnostic, text: &str) -> Json {
    let (line, col) = match d.span {
        Some(sp) if sp.line > 0 => (sp.line - 1, sp.col.saturating_sub(1)),
        _ => (0, 0),
    };
    let line_len = text.lines().nth(line).map(|l| l.len()).unwrap_or(0);
    let start_col = col.min(line_len);
    let end_col = if start_col < line_len {
        let rest = &text.lines().nth(line).unwrap_or("")[start_col..];
        let tok_len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .count()
            .max(1);
        (start_col + tok_len).min(line_len)
    } else {
        start_col
    };
    let severity = match d.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
    };
    let mut fields = vec![
        ("range", lsp_range(line, start_col, line, end_col)),
        ("severity", Json::Int(severity)),
        ("source", Json::Str("noor".to_string())),
        ("message", Json::Str(d.message.clone())),
    ];
    if let Some(code) = d.code {
        fields.push(("code", Json::Str(code.to_string())));
    }
    json_obj(fields)
}


fn end_position(text: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://")?;
    let mut out = String::with_capacity(stripped.len());
    let bytes = stripped.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val as char);
            i += 3;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    Some(PathBuf::from(out))
}

fn lsp_range(sl: usize, sc: usize, el: usize, ec: usize) -> Json {
    json_obj(vec![
        (
            "start",
            json_obj(vec![
                ("line", Json::Int(sl as i64)),
                ("character", Json::Int(sc as i64)),
            ]),
        ),
        (
            "end",
            json_obj(vec![
                ("line", Json::Int(el as i64)),
                ("character", Json::Int(ec as i64)),
            ]),
        ),
    ])
}

fn write_response<W: Write>(writer: &mut W, id: Json, result: Json) -> Result<(), String> {
    let resp = json_obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id),
        ("result", result),
    ]);
    write_lsp_message(writer, &resp.to_json_string())
}

fn write_error<W: Write>(writer: &mut W, id: Json, code: i64, msg: &str) -> Result<(), String> {
    let resp = json_obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id),
        (
            "error",
            json_obj(vec![
                ("code", Json::Int(code)),
                ("message", Json::Str(msg.to_string())),
            ]),
        ),
    ]);
    write_lsp_message(writer, &resp.to_json_string())
}

pub fn read_lsp_message<R: BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("LSP read error: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_length = rest.trim().parse::<usize>().ok();
        }
    }
    let Some(len) = content_length else {
        return Ok(None);
    };
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("LSP body read error: {e}"))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| format!("LSP UTF-8 error: {e}"))
}

pub fn write_lsp_message<W: Write>(writer: &mut W, body: &str) -> Result<(), String> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)
        .and_then(|_| writer.flush())
        .map_err(|e| format!("LSP write error: {e}"))
}

