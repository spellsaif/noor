use std::path::{Path, PathBuf};

use crate::ast::{
    Expr, ExprKind, Function, ImportBinding, ImportDecl, Param, ParamMode, Program, Span, Stmt,
    TypeRef, TypeRefKind,
};
use crate::{lexer, parser};

use super::json::{Json, json_obj};
use super::{lsp_range, uri_to_path};

fn parse_single_file(text: &str) -> Option<Program> {
    let tokens = lexer::tokenize(text).ok()?;
    parser::parse(tokens).ok()
}

pub(super) fn extract_document_symbols(text: &str) -> Vec<Json> {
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

pub(super) fn word_at(text: &str, line: usize, col: usize) -> Option<String> {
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

pub(super) fn compute_hover(
    uri: &str,
    text: &str,
    line: usize,
    col: usize,
    stdlib_dir: Option<&Path>,
) -> Option<Json> {
    let ident = word_at(text, line, col)?;
    let prog = parse_single_file(text);

    // 1. Cross-module qualified access `alias.member`
    let mut doc = if let Some(ref p) = prog {
        if let Some(qual) = qualifier_before_word(text, line, col) {
            resolve_imported_symbol_hover(uri, p, &qual, &ident, stdlib_dir)
        } else {
            None
        }
    } else {
        None
    };

    // 2. Local parameter or `let`/`mut` variable in enclosing function/method/test
    if doc.is_none()
        && let Some(ref p) = prog
    {
        doc = find_local_hover(p, line, &ident);
    }

    // 3. Top-level or method symbol in current file
    if doc.is_none()
        && let Some(ref p) = prog
    {
        doc = find_ast_hover(p, &ident);
    }

    // 4. Named import (`import { sym } from "..."`)
    if doc.is_none()
        && let Some(ref p) = prog
    {
        doc = resolve_named_import_hover(uri, p, &ident, stdlib_dir);
    }

    // 5. Built-in types / primitives
    let doc = doc.or_else(|| builtin_hover(&ident).map(str::to_string))?;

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

pub(super) fn compute_definition(
    uri: &str,
    text: &str,
    line: usize,
    col: usize,
    stdlib_dir: Option<&Path>,
) -> Option<Json> {
    // 1. Cursor inside an `import "..."` string -> jump to the imported file.
    if let Some(imp_str) = import_string_at(text, line, col)
        && let Some(target_path) = resolve_import_path(uri, &imp_str, stdlib_dir)
    {
        return Some(json_obj(vec![
            ("uri", Json::Str(path_to_uri(&target_path))),
            ("range", lsp_range(0, 0, 0, 0)),
        ]));
    }

    let ident = word_at(text, line, col)?;
    let prog = parse_single_file(text)?;

    // 2. Qualified `alias.symbol` -> jump to symbol in imported module.
    if let Some(qual) = qualifier_before_word(text, line, col)
        && let Some(loc) = resolve_imported_symbol_def(uri, &prog, &qual, &ident, stdlib_dir)
    {
        return Some(loc);
    }

    // 3. Local parameter or `let`/`mut` variable in enclosing function/method/test.
    if let Some(span) = find_local_definition_span(&prog, line, &ident) {
        let l = span.line.saturating_sub(1);
        let c = span.col.saturating_sub(1);
        return Some(json_obj(vec![
            ("uri", Json::Str(uri.to_string())),
            ("range", lsp_range(l, c, l, c + ident.len())),
        ]));
    }

    // 4. Current-file top-level or impl method symbol.
    if let Some(span) = find_ast_definition_span(&prog, &ident) {
        let l = span.line.saturating_sub(1);
        let c = span.col.saturating_sub(1);
        return Some(json_obj(vec![
            ("uri", Json::Str(uri.to_string())),
            ("range", lsp_range(l, c, l, c + ident.len())),
        ]));
    }

    // 5. Named import (`import { sym } from "..."`) -> jump to imported module.
    resolve_named_import_def(uri, &prog, &ident, stdlib_dir)
}

pub(super) fn path_to_uri(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = abs.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

fn import_default_alias(path: &str) -> &str {
    let trimmed = path.strip_suffix(".noor").unwrap_or(path);
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

pub(super) fn resolve_import_path(uri: &str, imp_path: &str, stdlib_dir: Option<&Path>) -> Option<PathBuf> {
    let rel_noor = if imp_path.ends_with(".noor") {
        imp_path.to_string()
    } else {
        format!("{imp_path}.noor")
    };
    if let Some(rest) = rel_noor.strip_prefix("std/") {
        if let Some(sd) = stdlib_dir {
            let p = sd.join(rest);
            if p.is_file() {
                return Some(p);
            }
        }
        // Fallback: look for `std/` next to the document or cwd.
        if let Some(doc_path) = uri_to_path(uri) {
            for anc in doc_path.ancestors().skip(1) {
                let cand = anc.join("std").join(rest);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        let cwd_cand = PathBuf::from("std").join(rest);
        if cwd_cand.is_file() {
            return Some(cwd_cand);
        }
        return None;
    }
    let base_dir = uri_to_path(uri).and_then(|p| p.parent().map(Path::to_path_buf))?;
    let cand = base_dir.join(&rel_noor);
    if cand.is_file() {
        Some(cand)
    } else {
        None
    }
}

fn import_string_at(text: &str, line: usize, col: usize) -> Option<String> {
    let line_str = text.lines().nth(line)?;
    if !line_str.trim_start().starts_with("import") {
        return None;
    }
    let first_q = line_str.find('"')?;
    let rest = &line_str[first_q + 1..];
    let rel_end = rest.find('"')?;
    let end_q = first_q + 1 + rel_end;
    if col >= first_q && col <= end_q {
        Some(line_str[first_q + 1..end_q].to_string())
    } else {
        None
    }
}

fn qualifier_before_word(text: &str, line: usize, col: usize) -> Option<String> {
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
    if start < 2 || bytes[start - 1] != b'.' {
        return None;
    }
    let q_end = start - 1;
    let mut q_start = q_end;
    while q_start > 0 && (bytes[q_start - 1].is_ascii_alphanumeric() || bytes[q_start - 1] == b'_')
    {
        q_start -= 1;
    }
    if q_start == q_end {
        return None;
    }
    Some(line_str[q_start..q_end].to_string())
}

fn find_import_for_alias<'a>(prog: &'a Program, alias: &str) -> Option<&'a ImportDecl> {
    for imp in &prog.imports {
        match &imp.binding {
            ImportBinding::Alias(a) if a == alias => return Some(imp),
            ImportBinding::Default if import_default_alias(&imp.path) == alias => return Some(imp),
            _ => {}
        }
    }
    None
}

fn load_imported_program(
    uri: &str,
    imp_path: &str,
    stdlib_dir: Option<&Path>,
) -> Option<(PathBuf, Program)> {
    let target = resolve_import_path(uri, imp_path, stdlib_dir)?;
    let src = std::fs::read_to_string(&target).ok()?;
    let prog = parse_single_file(&src)?;
    Some((target, prog))
}

fn resolve_imported_symbol_hover(
    uri: &str,
    prog: &Program,
    qual: &str,
    ident: &str,
    stdlib_dir: Option<&Path>,
) -> Option<String> {
    let imp = find_import_for_alias(prog, qual)?;
    let (_, imp_prog) = load_imported_program(uri, &imp.path, stdlib_dir)?;
    let body = find_ast_hover(&imp_prog, ident)?;
    Some(format!("*from `{}`*

{body}", imp.path))
}

fn resolve_named_import_hover(
    uri: &str,
    prog: &Program,
    ident: &str,
    stdlib_dir: Option<&Path>,
) -> Option<String> {
    for imp in &prog.imports {
        if let ImportBinding::Items(items) = &imp.binding
            && items.iter().any(|it| it == ident)
            && let Some((_, imp_prog)) = load_imported_program(uri, &imp.path, stdlib_dir)
            && let Some(body) = find_ast_hover(&imp_prog, ident)
        {
            return Some(format!("*from `{}`*

{body}", imp.path));
        }
    }
    None
}

fn resolve_imported_symbol_def(
    uri: &str,
    prog: &Program,
    qual: &str,
    ident: &str,
    stdlib_dir: Option<&Path>,
) -> Option<Json> {
    let imp = find_import_for_alias(prog, qual)?;
    let (target_path, imp_prog) = load_imported_program(uri, &imp.path, stdlib_dir)?;
    let span = find_ast_definition_span(&imp_prog, ident)?;
    let l = span.line.saturating_sub(1);
    let c = span.col.saturating_sub(1);
    Some(json_obj(vec![
        ("uri", Json::Str(path_to_uri(&target_path))),
        ("range", lsp_range(l, c, l, c + ident.len())),
    ]))
}

fn resolve_named_import_def(
    uri: &str,
    prog: &Program,
    ident: &str,
    stdlib_dir: Option<&Path>,
) -> Option<Json> {
    for imp in &prog.imports {
        if let ImportBinding::Items(items) = &imp.binding
            && items.iter().any(|it| it == ident)
            && let Some((target_path, imp_prog)) = load_imported_program(uri, &imp.path, stdlib_dir)
            && let Some(span) = find_ast_definition_span(&imp_prog, ident)
        {
            let l = span.line.saturating_sub(1);
            let c = span.col.saturating_sub(1);
            return Some(json_obj(vec![
                ("uri", Json::Str(path_to_uri(&target_path))),
                ("range", lsp_range(l, c, l, c + ident.len())),
            ]));
        }
    }
    None
}

// --- Local parameter & variable hover / go-to-definition ---

type EnclosingBody<'a> = (Option<&'a [Param]>, &'a [Stmt]);

fn enclosing_body_for_line<'a>(prog: &'a Program, line0: usize) -> Option<EnclosingBody<'a>> {
    let line1 = line0 + 1;
    let mut best: Option<(usize, EnclosingBody<'a>)> = None;

    let mut consider = |start_line: usize, params: Option<&'a [Param]>, body: &'a [Stmt]| {
        if start_line <= line1
            && best.as_ref().is_none_or(|(b_line, _)| start_line >= *b_line)
        {
            best = Some((start_line, (params, body)));
        }
    };

    for f in &prog.functions {
        consider(f.span.line, Some(&f.params), &f.body.statements);
    }
    for imp in &prog.impls {
        for m in &imp.methods {
            consider(m.span.line, Some(&m.params), &m.body.statements);
        }
    }
    for tb in &prog.tests {
        consider(tb.span.line, None, &tb.body.statements);
    }

    best.map(|(_, body)| body)
}

fn infer_expr_type_hint(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Int(_) => Some("Int".to_string()),
        ExprKind::Float(_) => Some("Float".to_string()),
        ExprKind::Bool(_) => Some("Bool".to_string()),
        ExprKind::String(_) | ExprKind::FString { .. } => Some("String".to_string()),
        ExprKind::StructLit { name, .. } => Some(name.clone()),
        ExprKind::ListLit { .. } => Some("List<_>".to_string()),
        _ => None,
    }
}

fn collect_local_let_before(
    stmts: &[Stmt],
    line1: usize,
    ident: &str,
    out: &mut Option<(bool, Option<String>, Span)>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Let {
                mutable,
                name,
                ty,
                value,
                span,
            } => {
                if name == ident && span.line <= line1 {
                    let ty_str = ty
                        .as_ref()
                        .map(format_type_ref)
                        .or_else(|| infer_expr_type_hint(value));
                    *out = Some((*mutable, ty_str, *span));
                }
            }
            Stmt::If {
                then_block,
                else_block,
                ..
            }
            | Stmt::IfLet {
                then_block,
                else_block,
                ..
            } => {
                collect_local_let_before(&then_block.statements, line1, ident, out);
                if let Some(eb) = else_block {
                    collect_local_let_before(&eb.statements, line1, ident, out);
                }
            }
            Stmt::While { body, .. }
            | Stmt::For { body, .. }
            | Stmt::Scope { body, .. }
            | Stmt::With { body, .. }
            | Stmt::Unsafe { body, .. } => {
                collect_local_let_before(&body.statements, line1, ident, out);
            }
            Stmt::Match { arms, .. } => {
                for arm in arms {
                    collect_local_let_before(&arm.body.statements, line1, ident, out);
                }
            }
            _ => {}
        }
    }
}

fn find_local_hover(prog: &Program, line0: usize, ident: &str) -> Option<String> {
    let (params, body) = enclosing_body_for_line(prog, line0)?;
    let mut found_let = None;
    collect_local_let_before(body, line0 + 1, ident, &mut found_let);
    if let Some((mutable, ty_str, _)) = found_let {
        let kw = if mutable { "mut" } else { "let" };
        return Some(match ty_str {
            Some(t) => format!("```noor
(local) {kw} {ident}: {t}
```"),
            None => format!("```noor
(local) {kw} {ident}
```"),
        });
    }
    if let Some(ps) = params {
        for p in ps {
            if p.name == ident {
                let mode = match p.mode {
                    ParamMode::In => "in ",
                    ParamMode::Mut => "mut ",
                    ParamMode::Move => "move ",
                };
                let ty = p
                    .ty
                    .as_ref()
                    .map(|t| format!(": {}", format_type_ref(t)))
                    .unwrap_or_default();
                return Some(format!("```noor
(param) {mode}{}{ty}
```", p.name));
            }
        }
    }
    None
}

fn find_local_definition_span(prog: &Program, line0: usize, ident: &str) -> Option<Span> {
    let (params, body) = enclosing_body_for_line(prog, line0)?;
    let mut found_let = None;
    collect_local_let_before(body, line0 + 1, ident, &mut found_let);
    if let Some((_, _, span)) = found_let {
        return Some(span);
    }
    if let Some(ps) = params {
        for p in ps {
            if p.name == ident {
                return Some(p.span);
            }
        }
    }
    None
}

// --- Signature Help (`textDocument/signatureHelp`) ---

pub(super) fn compute_signature_help(
    uri: &str,
    text: &str,
    line: usize,
    col: usize,
    stdlib_dir: Option<&Path>,
) -> Option<Json> {
    let line_str = text.lines().nth(line)?;
    let prefix = &line_str[..col.min(line_str.len())];
    let bytes = prefix.as_bytes();

    // Walk backward to find the enclosing unclosed `(` and count top-level commas.
    let mut depth = 0i32;
    let mut commas = 0usize;
    let mut open_idx = None;
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' => {
                if depth == 0 {
                    open_idx = Some(i);
                    break;
                }
                depth -= 1;
            }
            b'[' | b'{' => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            b',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    let open_pos = open_idx?;

    // Extract callee identifier (and optional `qualifier.` before it).
    let mut end = open_pos;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    if start == end {
        return None;
    }
    let callee = &prefix[start..end];
    let qualifier = if start >= 2 && bytes[start - 1] == b'.' {
        let q_end = start - 1;
        let mut q_start = q_end;
        while q_start > 0
            && (bytes[q_start - 1].is_ascii_alphanumeric() || bytes[q_start - 1] == b'_')
        {
            q_start -= 1;
        }
        if q_start < q_end {
            Some(&prefix[q_start..q_end])
        } else {
            None
        }
    } else {
        None
    };

    let prog = parse_single_file(text)?;
    let sig_fn: Option<Function> = if let Some(qual) = qualifier {
        if let Some(imp) = find_import_for_alias(&prog, qual)
            && let Some((_, imp_prog)) = load_imported_program(uri, &imp.path, stdlib_dir)
        {
            imp_prog.functions.into_iter().find(|f| f.name == callee)
        } else {
            prog.impls
                .iter()
                .flat_map(|imp| imp.methods.iter())
                .find(|m| m.name == callee)
                .cloned()
        }
    } else {
        prog.functions
            .iter()
            .find(|f| f.name == callee)
            .cloned()
            .or_else(|| {
                for imp in &prog.imports {
                    if let ImportBinding::Items(items) = &imp.binding
                        && items.iter().any(|it| it == callee)
                        && let Some((_, imp_prog)) =
                            load_imported_program(uri, &imp.path, stdlib_dir)
                        && let Some(f) = imp_prog.functions.into_iter().find(|f| f.name == callee)
                    {
                        return Some(f);
                    }
                }
                None
            })
    };

    let f = sig_fn?;
    let non_self_params: Vec<Json> = f
        .params
        .iter()
        .filter(|p| !p.is_self)
        .map(|p| {
            let mode = match p.mode {
                ParamMode::In => "",
                ParamMode::Mut => "mut ",
                ParamMode::Move => "move ",
            };
            let ty = p
                .ty
                .as_ref()
                .map(|t| format!(": {}", format_type_ref(t)))
                .unwrap_or_default();
            json_obj(vec![("label", Json::Str(format!("{mode}{}{ty}", p.name)))])
        })
        .collect();

    let active_param = if non_self_params.is_empty() {
        0
    } else {
        commas.min(non_self_params.len().saturating_sub(1))
    };

    Some(json_obj(vec![
        (
            "signatures",
            Json::Array(vec![json_obj(vec![
                ("label", Json::Str(format_fn_sig(&f))),
                ("parameters", Json::Array(non_self_params)),
            ])]),
        ),
        ("activeSignature", Json::Int(0)),
        ("activeParameter", Json::Int(active_param as i64)),
    ]))
}

// --- Find References (`textDocument/references`) & Rename (`textDocument/rename`) ---

fn ident_token_ranges(text: &str, ident: &str) -> Vec<(usize, usize, usize, usize)> {
    let Ok(tokens) = lexer::tokenize(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for tok in tokens {
        if let lexer::TokenKind::Ident(ref name) = tok.kind
            && name == ident
        {
            let l = tok.line.saturating_sub(1);
            let c = tok.col.saturating_sub(1);
            out.push((l, c, l, c + ident.len()));
        }
    }
    out
}

pub(super) fn compute_references(
    uri: &str,
    text: &str,
    line: usize,
    col: usize,
    include_decl: bool,
) -> Json {
    let Some(ident) = word_at(text, line, col) else {
        return Json::Array(Vec::new());
    };
    let decl_pos = if !include_decl {
        parse_single_file(text)
            .and_then(|prog| {
                find_local_definition_span(&prog, line, &ident)
                    .or_else(|| find_ast_definition_span(&prog, &ident))
            })
            .map(|sp| (sp.line.saturating_sub(1), sp.col.saturating_sub(1)))
    } else {
        None
    };

    let locs: Vec<Json> = ident_token_ranges(text, &ident)
        .into_iter()
        .filter(|(sl, sc, _, _)| decl_pos.is_none_or(|(dl, dc)| *sl != dl || *sc != dc))
        .map(|(sl, sc, el, ec)| {
            json_obj(vec![
                ("uri", Json::Str(uri.to_string())),
                ("range", lsp_range(sl, sc, el, ec)),
            ])
        })
        .collect();
    Json::Array(locs)
}

fn is_valid_noor_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !matches!(
        name,
        "fun"
            | "let"
            | "mut"
            | "in"
            | "move"
            | "struct"
            | "enum"
            | "trait"
            | "impl"
            | "if"
            | "else"
            | "while"
            | "for"
            | "match"
            | "case"
            | "return"
            | "break"
            | "continue"
            | "import"
            | "from"
            | "as"
            | "const"
            | "true"
            | "false"
            | "extern"
            | "unsafe"
            | "with"
            | "scope"
            | "spawn"
            | "task"
            | "wait"
            | "test"
    )
}

pub(super) fn compute_rename(
    uri: &str,
    text: &str,
    line: usize,
    col: usize,
    new_name: &str,
) -> Option<Json> {
    if !is_valid_noor_ident(new_name) {
        return None;
    }
    let ident = word_at(text, line, col)?;
    let ranges = ident_token_ranges(text, &ident);
    if ranges.is_empty() {
        return None;
    }
    let edits: Vec<Json> = ranges
        .into_iter()
        .map(|(sl, sc, el, ec)| {
            json_obj(vec![
                ("range", lsp_range(sl, sc, el, ec)),
                ("newText", Json::Str(new_name.to_string())),
            ])
        })
        .collect();
    Some(json_obj(vec![(
        "changes",
        json_obj(vec![(uri, Json::Array(edits))]),
    )]))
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

pub(super) fn format_type_ref(t: &TypeRef) -> String {
    match &t.kind {
        TypeRefKind::Named { name, args } => {
            if args.is_empty() {
                name.clone()
            } else {
                let inner: Vec<String> = args.iter().map(format_type_ref).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
        TypeRefKind::DynTrait { name, args } => {
            if args.is_empty() {
                format!("dyn {name}")
            } else {
                let inner: Vec<String> = args.iter().map(format_type_ref).collect();
                format!("dyn {name}<{}>", inner.join(", "))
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

