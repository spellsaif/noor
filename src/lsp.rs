use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::ast::{Function, Param, ParamMode, Program, Span, TypeRef, TypeRefKind};
use crate::diag::{Diagnostic, Severity};
use crate::fmt::format_source;
use crate::module::{LoadOptions, load_program_from_source};
use crate::{ir, lexer, parser, typecheck};

/// Run the Noor Language Server over stdin/stdout (LSP 3.17 subset, zero external dependencies).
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
                        let uri = params
                            .get("textDocument")
                            .and_then(|t| t.get_str("uri"))
                            .unwrap_or("");
                        let result = if let Some(text) = self.docs.get(uri) {
                            Json::Array(extract_document_symbols(text))
                        } else {
                            Json::Array(Vec::new())
                        };
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/hover" => {
                    if let Some(req_id) = id {
                        let uri = params
                            .get("textDocument")
                            .and_then(|t| t.get_str("uri"))
                            .unwrap_or("");
                        let line = params
                            .get("position")
                            .and_then(|p| p.get_int("line"))
                            .unwrap_or(0) as usize;
                        let col = params
                            .get("position")
                            .and_then(|p| p.get_int("character"))
                            .unwrap_or(0) as usize;
                        let result = self
                            .docs
                            .get(uri)
                            .and_then(|text| compute_hover(text, line, col))
                            .unwrap_or(Json::Null);
                        write_response(writer, req_id, result)?;
                    }
                }
                "textDocument/definition" => {
                    if let Some(req_id) = id {
                        let uri = params
                            .get("textDocument")
                            .and_then(|t| t.get_str("uri"))
                            .unwrap_or("");
                        let line = params
                            .get("position")
                            .and_then(|p| p.get_int("line"))
                            .unwrap_or(0) as usize;
                        let col = params
                            .get("position")
                            .and_then(|p| p.get_int("character"))
                            .unwrap_or(0) as usize;
                        let result = self
                            .docs
                            .get(uri)
                            .and_then(|text| compute_definition(uri, text, line, col))
                            .unwrap_or(Json::Null);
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

    let typed = match typecheck::check(&program) {
        Ok(t) => t,
        Err(e) => return vec![Diagnostic::from_compiler_message(&e, None)],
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
    json_obj(vec![
        ("range", lsp_range(line, start_col, line, end_col)),
        ("severity", Json::Int(severity)),
        ("source", Json::Str("noor".to_string())),
        ("message", Json::Str(d.message.clone())),
    ])
}

fn parse_single_file(text: &str) -> Option<Program> {
    let tokens = lexer::tokenize(text).ok()?;
    parser::parse(tokens).ok()
}

fn extract_document_symbols(text: &str) -> Vec<Json> {
    let Some(prog) = parse_single_file(text) else {
        return Vec::new();
    };
    let mut syms = Vec::new();

    for c in &prog.consts {
        syms.push(symbol_item(&c.name, 14, c.span, None, Vec::new()));
    }
    for s in &prog.structs {
        let children: Vec<Json> = s
            .fields
            .iter()
            .map(|f| symbol_item(&f.name, 8, f.span, Some(format_type_ref(&f.ty)), Vec::new()))
            .collect();
        syms.push(symbol_item(&s.name, 23, s.span, None, children));
    }
    for e in &prog.enums {
        let children: Vec<Json> = e
            .variants
            .iter()
            .map(|v| symbol_item(&v.name, 22, v.span, None, Vec::new()))
            .collect();
        syms.push(symbol_item(&e.name, 10, e.span, None, children));
    }
    for t in &prog.traits {
        let children: Vec<Json> = t
            .methods
            .iter()
            .map(|m| symbol_item(&m.name, 6, m.span, None, Vec::new()))
            .collect();
        syms.push(symbol_item(&t.name, 11, t.span, None, children));
    }
    for imp in &prog.impls {
        let label = match &imp.trait_name {
            Some(tr) => format!("impl {tr} for {}", format_type_ref(&imp.target)),
            None => format!("impl {}", format_type_ref(&imp.target)),
        };
        let children: Vec<Json> = imp
            .methods
            .iter()
            .map(|m| {
                symbol_item(
                    &m.name,
                    6,
                    m.span,
                    Some(format_fn_sig(m)),
                    Vec::new(),
                )
            })
            .collect();
        syms.push(symbol_item(&label, 5, imp.span, None, children));
    }
    for f in &prog.functions {
        syms.push(symbol_item(
            &f.name,
            12,
            f.span,
            Some(format_fn_sig(f)),
            Vec::new(),
        ));
    }
    for tb in &prog.tests {
        syms.push(symbol_item(
            &format!("test \"{}\"", tb.name),
            12,
            tb.span,
            None,
            Vec::new(),
        ));
    }
    syms
}

fn symbol_item(name: &str, kind: i64, span: Span, detail: Option<String>, children: Vec<Json>) -> Json {
    let line = span.line.saturating_sub(1);
    let col = span.col.saturating_sub(1);
    let r = lsp_range(line, col, line, col + name.len().max(1));
    let mut fields = vec![
        ("name", Json::Str(name.to_string())),
        ("kind", Json::Int(kind)),
        ("range", r.clone()),
        ("selectionRange", r),
    ];
    if let Some(d) = detail {
        fields.push(("detail", Json::Str(d)));
    }
    if !children.is_empty() {
        fields.push(("children", Json::Array(children)));
    }
    json_obj(fields)
}

fn word_at(text: &str, line: usize, col: usize) -> Option<String> {
    let line_str = text.lines().nth(line)?;
    let bytes = line_str.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = col.min(bytes.len().saturating_sub(1));
    if !(bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
        if pos > 0 && (bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_') {
            pos -= 1;
        } else {
            return None;
        }
    }
    let mut start = pos;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    let mut end = pos + 1;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    Some(line_str[start..end].to_string())
}

fn compute_hover(text: &str, line: usize, col: usize) -> Option<Json> {
    let ident = word_at(text, line, col)?;
    let doc = if let Some(prog) = parse_single_file(text) {
        find_ast_hover(&prog, &ident)
    } else {
        None
    }
    .or_else(|| builtin_hover(&ident).map(str::to_string))?;

    Some(json_obj(vec![(
        "contents",
        json_obj(vec![
            ("kind", Json::Str("markdown".to_string())),
            ("value", Json::Str(doc)),
        ]),
    )]))
}

fn find_ast_hover(prog: &Program, ident: &str) -> Option<String> {
    for f in &prog.functions {
        if f.name == ident {
            return Some(format!("```noor\n{}\n```", format_fn_sig(f)));
        }
    }
    for s in &prog.structs {
        if s.name == ident {
            let fields: Vec<String> = s
                .fields
                .iter()
                .map(|f| format!("    {}: {},", f.name, format_type_ref(&f.ty)))
                .collect();
            return Some(format!(
                "```noor\nstruct {} {{\n{}\n}}\n```",
                s.name,
                fields.join("\n")
            ));
        }
    }
    for e in &prog.enums {
        if e.name == ident {
            let vars: Vec<String> = e
                .variants
                .iter()
                .map(|v| {
                    if v.fields.is_empty() {
                        format!("    {},", v.name)
                    } else {
                        let tys: Vec<String> = v.fields.iter().map(format_type_ref).collect();
                        format!("    {}({}),", v.name, tys.join(", "))
                    }
                })
                .collect();
            return Some(format!(
                "```noor\nenum {} {{\n{}\n}}\n```",
                e.name,
                vars.join("\n")
            ));
        }
    }
    for t in &prog.traits {
        if t.name == ident {
            return Some(format!("```noor\ntrait {} ({} methods)\n```", t.name, t.methods.len()));
        }
    }
    for c in &prog.consts {
        if c.name == ident {
            let ty = c
                .ty
                .as_ref()
                .map(|t| format!(": {}", format_type_ref(t)))
                .unwrap_or_default();
            return Some(format!("```noor\nconst {}{ty}\n```", c.name));
        }
    }
    for imp in &prog.impls {
        for m in &imp.methods {
            if m.name == ident {
                return Some(format!(
                    "```noor\n// on {}\n{}\n```",
                    format_type_ref(&imp.target),
                    format_fn_sig(m)
                ));
            }
        }
    }
    None
}

fn compute_definition(uri: &str, text: &str, line: usize, col: usize) -> Option<Json> {
    let ident = word_at(text, line, col)?;
    let prog = parse_single_file(text)?;
    let span = find_ast_definition_span(&prog, &ident)?;
    let l = span.line.saturating_sub(1);
    let c = span.col.saturating_sub(1);
    Some(json_obj(vec![
        ("uri", Json::Str(uri.to_string())),
        ("range", lsp_range(l, c, l, c + ident.len())),
    ]))
}

fn find_ast_definition_span(prog: &Program, ident: &str) -> Option<Span> {
    for f in &prog.functions {
        if f.name == ident {
            return Some(f.span);
        }
    }
    for s in &prog.structs {
        if s.name == ident {
            return Some(s.span);
        }
    }
    for e in &prog.enums {
        if e.name == ident {
            return Some(e.span);
        }
    }
    for t in &prog.traits {
        if t.name == ident {
            return Some(t.span);
        }
    }
    for c in &prog.consts {
        if c.name == ident {
            return Some(c.span);
        }
    }
    for imp in &prog.impls {
        for m in &imp.methods {
            if m.name == ident {
                return Some(m.span);
            }
        }
    }
    None
}

fn builtin_hover(ident: &str) -> Option<&'static str> {
    match ident {
        "Int" => Some("`Int` — 64-bit signed integer (`Int64`, wrapping arithmetic, `Copy`)."),
        "Float" => Some("`Float` — 64-bit IEEE-754 floating-point number (`Float64`, `Copy`)."),
        "Bool" => Some("`Bool` — boolean value (`true` / `false`, `Copy`)."),
        "String" => Some("`String` — owned UTF-8 string with 23-byte Small String Optimization (SSO)."),
        "List" => Some("`List<T>` — owned growable array. Methods: `.push`, `.pop`, `.len`, `.is_empty`, `.swap`, `.with_pair_mut`."),
        "Map" => Some("`Map<K, V>` — flat open-addressing Robin Hood hash map. Methods: `.insert`, `.contains`, `.remove`, `.with`, `.with_mut`, `.upsert`, `.keys`, `.len`, `.is_empty`."),
        "Pool" => Some("`Pool<T>` — 3-array generational SlotMap indexed by `Handle<T>`. Safe O(1) insert/remove without lifetimes."),
        "Handle" => Some("`Handle<T>` — 64-bit generational index into a `Pool<T>` (`Option<Handle<T>>` niche-packs to 8 bytes)."),
        "Arena" => Some("`Arena` — lexical bump allocator (`with arena = Arena.new() { ... }`), bulk-freed on scope exit."),
        "Span" => Some("`Span` — offset + length slice descriptor (`Span.new(start, len)`), zero lifetime annotations."),
        "Shared" => Some("`Shared<T>` — atomic reference-counted handle (`Arc`-like). Use `.with(fun(v) { ... })` to access."),
        "Mutex" => Some("`Mutex<T>` — mutual exclusion lock. Access via `.lock(fun(mut v) { ... })`."),
        "RwLock" => Some("`RwLock<T>` — reader-writer lock. Access via `.read(fun(v) { ... })` or `.write(fun(mut v) { ... })`."),
        "Channel" => Some("`Channel<T>` — MPMC thread-safe channel (`Channel<T>.new()` / `.bounded(cap)`). Use `.try_recv()` inside `task fun`."),
        "Task" => Some("`Task` — cooperative async runtime (`Task.run`, `Task.spawn`, `Task.join`, `Task.select`, `Task.sleep_ms`, `Task.yield_now`)."),
        "Option" => Some("`Option<T>` — `Option.Some(T)` or `Option.None`."),
        "Result" => Some("`Result<T, E>` — `Result.Ok(T)` or `Result.Err(E)`. Supports `?` propagation."),
        "in" => Some("`in` — immutable borrow parameter mode (default)."),
        "mut" => Some("`mut` — exclusive mutable borrow (emits C `restrict` pointer when aliasing is verified)."),
        "move" => Some("`move` — explicit ownership transfer; prevents use-after-move at compile time."),
        _ => None,
    }
}

fn format_fn_sig(f: &Function) -> String {
    let prefix = if f.is_async { "task fun" } else { "fun" };
    let params: Vec<String> = f.params.iter().map(format_param).collect();
    let ret = f
        .return_type
        .as_ref()
        .map(|t| format!(" {}", format_type_ref(t)))
        .unwrap_or_default();
    format!("{prefix} {}({}){ret}", f.name, params.join(", "))
}

fn format_param(p: &Param) -> String {
    let mode = match p.mode {
        ParamMode::In => "in ",
        ParamMode::Mut => "mut ",
        ParamMode::Move => "move ",
    };
    match &p.ty {
        Some(ty) => format!("{mode}{}: {}", p.name, format_type_ref(ty)),
        None => format!("{mode}{}", p.name),
    }
}

fn format_type_ref(t: &TypeRef) -> String {
    match &t.kind {
        TypeRefKind::Named { name, args } => {
            if args.is_empty() {
                name.clone()
            } else {
                let inner: Vec<String> = args.iter().map(format_type_ref).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
        TypeRefKind::Callback {
            params,
            return_type,
        } => {
            let ps: Vec<String> = params
                .iter()
                .map(|p| {
                    let m = match p.mode {
                        ParamMode::In => "in ",
                        ParamMode::Mut => "mut ",
                        ParamMode::Move => "move ",
                    };
                    format!("{m}{}", format_type_ref(&p.ty))
                })
                .collect();
            let ret = return_type
                .as_ref()
                .map(|r| format!(" {}", format_type_ref(r)))
                .unwrap_or_default();
            format!("fun({}){ret}", ps.join(", "))
        }
    }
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

// --- Minimal zero-dependency JSON parser & serializer ---

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn json_obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Object(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Object(entries) = self {
            entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }

    fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Json::Str(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    fn get_int(&self, key: &str) -> Option<i64> {
        match self.get(key) {
            Some(Json::Int(n)) => Some(*n),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => out.push_str(&n.to_string()),
            Json::Float(f) => out.push_str(&f.to_string()),
            Json::Str(s) => {
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 => {
                            out.push_str(&format!("\\u{:04x}", c as u32));
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            Json::Object(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    Json::Str(k.clone()).write_json(out);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

fn parse_json(input: &str) -> Result<Json, String> {
    let mut p = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    p.skip_ws();
    let v = p.parse_value()?;
    Ok(v)
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => {
                self.expect_bytes(b"true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.expect_bytes(b"false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.expect_bytes(b"null")?;
                Ok(Json::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            _ => Err("unexpected JSON token".to_string()),
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err("invalid JSON literal".to_string())
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_ws();
            let k = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("expected ':' in JSON object".to_string());
            }
            self.pos += 1;
            let v = self.parse_value()?;
            entries.push((k, v));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(entries));
                }
                _ => return Err("expected ',' or '}' in JSON object".to_string()),
            }
        }
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err("expected ',' or ']' in JSON array".to_string()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("expected '\"'".to_string());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or("unterminated escape")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("short \\u escape".to_string());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| "invalid utf8")?;
                        let code = u32::from_str_radix(hex, 16).map_err(|_| "invalid \\u hex")?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return Err("invalid JSON escape".to_string()),
                }
            } else {
                let s = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "invalid utf8 in string")?;
                let ch = s.chars().next().ok_or("unexpected EOF")?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "bad number")?;
        if is_float {
            slice
                .parse::<f64>()
                .map(Json::Float)
                .map_err(|_| "bad float".to_string())
        } else {
            slice
                .parse::<i64>()
                .map(Json::Int)
                .map_err(|_| "bad int".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(body: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
    }

    #[test]
    fn lsp_initialize_diagnostics_hover_definition_symbols_and_format() {
        let sample = "struct Point { x: Int, y: Int }\nfun add(a: Int, b: Int) Int { return a+b; }\nfun main() { let p = Point { x: 1, y: 2 }; println(add(p.x, p.y)); }\n";
        let broken = "fun main() { let x: Int = \"oops\"; }\n";

        let mut input = String::new();
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        ));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///test.noor","languageId":"noor","version":1,"text":{}}}}}}}"#,
            Json::Str(sample.to_string()).to_json_string()
        )));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///test.noor"}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///test.noor"},"position":{"line":2,"character":52}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///test.noor"},"position":{"line":2,"character":22}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///test.noor"}}}"#,
        ));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///test.noor","version":2}},"contentChanges":[{{"text":{}}}]}}}}"#,
            Json::Str(broken.to_string()).to_json_string()
        )));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":6,"method":"shutdown","params":null}"#,
        ));
        input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

        let mut reader = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        let mut server = LspServer::new(None);
        server.serve(&mut reader, &mut output).unwrap();

        let out_str = String::from_utf8(output).unwrap();
        let mut out_reader = Cursor::new(out_str.into_bytes());
        let mut msgs = Vec::new();
        while let Some(m) = read_lsp_message(&mut out_reader).unwrap() {
            msgs.push(m);
        }

        assert!(msgs.iter().any(|m| m.contains("\"noor-lsp\"")));
        // Clean sample publishes empty diagnostics
        assert!(msgs.iter().any(|m| m.contains("\"diagnostics\":[]")));
        // Document symbols include Point, add, main
        assert!(msgs.iter().any(|m| m.contains("\"id\":2") && m.contains("\"Point\"") && m.contains("\"add\"")));
        // Hover on `add` shows signature
        assert!(msgs.iter().any(|m| m.contains("\"id\":3") && m.contains("fun add(in a: Int, in b: Int) Int")));
        // Definition on `Point` jumps to line 0
        assert!(msgs.iter().any(|m| m.contains("\"id\":4") && m.contains("\"line\":0")));
        // Formatting returns a TextEdit
        assert!(msgs.iter().any(|m| m.contains("\"id\":5") && m.contains("\"newText\"")));
        // Broken didChange publishes a type error diagnostic
        assert!(msgs.iter().any(|m| m.contains("publishDiagnostics") && m.contains("String")));
    }
}
