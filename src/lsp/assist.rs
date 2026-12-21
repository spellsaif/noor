use crate::{lexer, parser};

use super::json::{Json, json_obj};
use super::lsp_range;
use super::nav::format_type_ref;

fn scan_decl_names(text: &str) -> Vec<(String, &'static str, i64)> {
    let mut out = Vec::new();
    for raw_line in text.lines() {
        for (kw, label, kind) in [
            ("fun ", "function", 3i64),
            ("struct ", "struct", 22i64),
            ("enum ", "enum", 13i64),
        ] {
            let mut rest = raw_line;
            while let Some(pos) = rest.find(kw) {
                let after = &rest[pos + kw.len()..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    out.push((name, label, kind));
                }
                rest = after;
            }
        }
    }
    out
}

fn completion_item(label: &str, kind: i64, detail: Option<&str>) -> Json {
    let mut fields = vec![
        ("label", Json::Str(label.to_string())),
        ("kind", Json::Int(kind)),
    ];
    if let Some(d) = detail {
        fields.push(("detail", Json::Str(d.to_string())));
    }
    json_obj(fields)
}

pub(super) fn compute_completions(text: &str, line: usize, col: usize) -> Json {
    const STD_MODULES: &[&str] = &[
        "std/bytes",
        "std/cli",
        "std/crypto",
        "std/csv",
        "std/env",
        "std/fs",
        "std/http",
        "std/io",
        "std/json",
        "std/log",
        "std/math",
        "std/net",
        "std/path",
        "std/process",
        "std/rand",
        "std/string",
        "std/time",
        "std/tls",
    ];
    const KEYWORDS: &[&str] = &[
        "fun", "task", "struct", "enum", "impl", "let", "mut", "in", "move", "match", "case",
        "if", "else", "while", "for", "return", "break", "continue", "import", "as", "scope",
        "spawn", "wait", "unsafe", "extern", "test", "true", "false",
    ];
    const BUILTIN_TYPES: &[&str] = &[
        "Int", "Float", "Bool", "String", "UInt8", "List", "Map", "Option", "Result", "Channel",
        "Sender", "Receiver", "Arena", "Span", "File", "Ptr", "CStr", "Void",
    ];
    const BUILTIN_FUNCS: &[(&str, &str)] = &[
        ("println", "fun println(in s: String)"),
        ("assert", "fun assert(cond: Bool)"),
        ("read_file", "fun read_file(in path: String) Result<String, String>"),
        ("write_file", "fun write_file(in path: String, in data: String) Result<Int, String>"),
        ("spawn_thread", "fun spawn_thread(body: fun()) Thread"),
    ];
    const COMMON_METHODS: &[(&str, &str)] = &[
        ("len", "Int"),
        ("is_empty", "Bool"),
        ("clone", "Self"),
        ("push", "Void"),
        ("pop", "Option<T>"),
        ("contains", "Bool"),
        ("insert", "Void"),
        ("remove", "Option<V>"),
        ("keys", "List<K>"),
        ("with", "scoped borrow"),
        ("trim", "String"),
        ("slice", "String"),
        ("byte_at", "Int"),
        ("starts_with", "Bool"),
        ("ends_with", "Bool"),
        ("to_string", "String"),
        ("close", "Void"),
    ];

    let cur_line = text.lines().nth(line).unwrap_or("");
    let prefix_line: String = cur_line.chars().take(col).collect();

    // 1. Inside `import "..."`
    if let Some(import_idx) = prefix_line.rfind("import ") {
        let after = &prefix_line[import_idx..];
        if let Some(q_idx) = after.rfind('"') {
            let typed = &after[q_idx + 1..];
            let items: Vec<Json> = STD_MODULES
                .iter()
                .filter(|m| m.starts_with(typed))
                .map(|m| completion_item(m, 9, Some("Noor standard library module")))
                .collect();
            return Json::Array(items);
        }
    }

    // Extract identifier prefix right before cursor
    let ident_start = prefix_line
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map(|i| i + 1)
        .unwrap_or(0);
    let prefix = &prefix_line[ident_start..];
    let is_dot = ident_start > 0 && prefix_line.as_bytes()[ident_start - 1] == b'.';

    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if is_dot {
        // Methods from current document `impl` blocks (AST first, line-scan fallback for incomplete buffers)
        let mut parsed_ok = false;
        if let Ok(tokens) = lexer::tokenize(text)
            && let Ok(prog) = parser::parse(tokens)
        {
            parsed_ok = true;
            for imp in &prog.impls {
                for m in &imp.methods {
                    if m.name.starts_with(prefix) && seen.insert(m.name.clone()) {
                        items.push(completion_item(
                            &m.name,
                            2,
                            Some(&format!("method on {}", format_type_ref(&imp.target))),
                        ));
                    }
                }
            }
        }
        if !parsed_ok {
            for (name, kind_label, kind_code) in scan_decl_names(text) {
                if kind_code == 3 && name.starts_with(prefix) && seen.insert(name.clone()) {
                    items.push(completion_item(&name, 2, Some(kind_label)));
                }
            }
        }
        for (name, ret) in COMMON_METHODS {
            if name.starts_with(prefix) && seen.insert((*name).to_string()) {
                items.push(completion_item(name, 2, Some(ret)));
            }
        }
        return Json::Array(items);
    }

    // Document top-level symbols (AST first, line-scan fallback for incomplete buffers)
    let mut parsed_ok = false;
    if let Ok(tokens) = lexer::tokenize(text)
        && let Ok(prog) = parser::parse(tokens)
    {
        parsed_ok = true;
        for f in &prog.functions {
            if f.name.starts_with(prefix) && seen.insert(f.name.clone()) {
                items.push(completion_item(&f.name, 3, Some("function")));
            }
        }
        for s in &prog.structs {
            if s.name.starts_with(prefix) && seen.insert(s.name.clone()) {
                items.push(completion_item(&s.name, 22, Some("struct")));
            }
        }
        for e in &prog.enums {
            if e.name.starts_with(prefix) && seen.insert(e.name.clone()) {
                items.push(completion_item(&e.name, 13, Some("enum")));
            }
        }
    }
    if !parsed_ok {
        for (name, kind_label, kind_code) in scan_decl_names(text) {
            if name.starts_with(prefix) && seen.insert(name.clone()) {
                items.push(completion_item(&name, kind_code, Some(kind_label)));
            }
        }
    }

    for (name, sig) in BUILTIN_FUNCS {
        if name.starts_with(prefix) && seen.insert((*name).to_string()) {
            items.push(completion_item(name, 3, Some(sig)));
        }
    }
    for ty in BUILTIN_TYPES {
        if ty.starts_with(prefix) && seen.insert((*ty).to_string()) {
            items.push(completion_item(ty, 22, Some("builtin type")));
        }
    }
    for kw in KEYWORDS {
        if kw.starts_with(prefix) && seen.insert((*kw).to_string()) {
            items.push(completion_item(kw, 14, Some("keyword")));
        }
    }

    Json::Array(items)
}


fn extract_did_you_mean(msg: &str) -> Option<&str> {
    let (_, rest) = msg.split_once("did you mean '")?;
    let (suggestion, _) = rest.split_once("'?")?;
    if suggestion.is_empty() {
        None
    } else {
        Some(suggestion)
    }
}

fn make_quickfix_action(title: String, uri: &str, range: Json, new_text: String) -> Json {
    json_obj(vec![
        ("title", Json::Str(title)),
        ("kind", Json::Str("quickfix".to_string())),
        (
            "edit",
            json_obj(vec![(
                "changes",
                json_obj(vec![(
                    uri,
                    Json::Array(vec![json_obj(vec![
                        ("range", range),
                        ("newText", Json::Str(new_text)),
                    ])]),
                )]),
            )]),
        ),
    ])
}

pub(super) fn compute_code_actions(uri: &str, text: &str, context_diags: Option<&[Json]>) -> Json {
    let mut actions = Vec::new();
    let Some(diags) = context_diags else {
        return Json::Array(actions);
    };

    for diag in diags {
        let Some(msg) = diag.get_str("message") else {
            continue;
        };
        let Some(range) = diag.get("range").cloned() else {
            continue;
        };

        // 1. Typo suggestion quick fix: `...; did you mean 'X'?`
        if let Some(suggestion) = extract_did_you_mean(msg) {
            actions.push(make_quickfix_action(
                format!("Replace with '{suggestion}'"),
                uri,
                range.clone(),
                suggestion.to_string(),
            ));
        }

        // 2. Missing entry point quick fix
        if msg.contains("missing entry point") {
            let last_line = text.lines().count();
            let prefix = if text.ends_with('\n') || text.is_empty() {
                "\nfun main() {\n}\n"
            } else {
                "\n\nfun main() {\n}\n"
            };
            actions.push(make_quickfix_action(
                "Add 'fun main()' entry point".to_string(),
                uri,
                lsp_range(last_line, 0, last_line, 0),
                prefix.to_string(),
            ));
        }

        // 3. Immutable variable assignment quick fix
        if msg.contains("immutable variable '")
            && let Some((_, rest)) = msg.split_once("immutable variable '")
            && let Some((var_name, _)) = rest.split_once('\'')
        {
            let needle = format!("let {var_name}");
            for (idx, line_str) in text.lines().enumerate() {
                if let Some(pos) = line_str.find(&needle) {
                    actions.push(make_quickfix_action(
                        format!("Make '{var_name}' mutable"),
                        uri,
                        lsp_range(idx, pos, idx, pos + 3),
                        "mut".to_string(),
                    ));
                    break;
                }
            }
        }

        // 4. Unused variable warning quick fix
        if msg.contains("unused variable '")
            && let Some((_, rest)) = msg.split_once("unused variable '")
            && let Some((var_name, _)) = rest.split_once('\'')
            && !var_name.starts_with('_')
        {
            actions.push(make_quickfix_action(
                format!("Prefix '{var_name}' with '_'"),
                uri,
                range,
                format!("_{var_name}"),
            ));
        }
    }

    Json::Array(actions)
}

