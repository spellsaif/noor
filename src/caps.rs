use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::ast::{Block, Expr, ExprKind, Program, Stmt};

/// Ambient capabilities inferred automatically by walking calls, method calls,
/// `extern` FFI bindings, and `unsafe` blocks.
///
/// Unlike explicit effect systems that require annotating every intermediate function,
/// Noor infers capabilities transitively across the call graph and can enforce
/// compile-time capability budgets via `--deny-caps`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    Fs,
    Net,
    Clock,
    Env,
    Process,
    Rand,
    Io,
    Crypto,
    Tls,
    Ffi,
    Unsafe,
}

impl Capability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fs => "Fs",
            Self::Net => "Net",
            Self::Clock => "Clock",
            Self::Env => "Env",
            Self::Process => "Process",
            Self::Rand => "Rand",
            Self::Io => "Io",
            Self::Crypto => "Crypto",
            Self::Tls => "Tls",
            Self::Ffi => "Ffi",
            Self::Unsafe => "Unsafe",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fs" => Ok(Self::Fs),
            "net" => Ok(Self::Net),
            "clock" | "time" => Ok(Self::Clock),
            "env" => Ok(Self::Env),
            "process" | "proc" => Ok(Self::Process),
            "rand" | "random" => Ok(Self::Rand),
            "io" => Ok(Self::Io),
            "crypto" => Ok(Self::Crypto),
            "tls" => Ok(Self::Tls),
            "ffi" => Ok(Self::Ffi),
            "unsafe" => Ok(Self::Unsafe),
            other => Err(format!(
                "unknown capability '{other}' (expected one of: Fs, Net, Clock, Env, Process, Rand, Io, Crypto, Tls, Ffi, Unsafe)"
            )),
        }
    }
}

/// Parses a comma-separated capability specification such as `"Net,Process,Unsafe"`.
pub fn parse_cap_list(spec: &str) -> Result<Vec<Capability>, String> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cap = Capability::parse(trimmed)?;
        if !out.contains(&cap) {
            out.push(cap);
        }
    }
    if out.is_empty() {
        return Err("expected at least one capability name after '--deny-caps'".to_string());
    }
    Ok(out)
}

fn capability_for_callee(name: &str, ffi_externs: &HashSet<String>) -> Option<Capability> {
    if name.starts_with("noor_fs_") || name.contains("__fs_") || name == "open_file" {
        Some(Capability::Fs)
    } else if name.starts_with("noor_net_") || name.contains("__net_") {
        Some(Capability::Net)
    } else if name.starts_with("noor_time_") || name.contains("__time_") {
        Some(Capability::Clock)
    } else if name.starts_with("noor_env_") || name.contains("__env_") {
        Some(Capability::Env)
    } else if name.starts_with("noor_process_")
        || name.starts_with("noor_proc_")
        || name.contains("__process_")
    {
        Some(Capability::Process)
    } else if name.starts_with("noor_rand_") || name.contains("__rand_") {
        Some(Capability::Rand)
    } else if name.starts_with("noor_io_")
        || name == "print"
        || name == "println"
        || name == "eprint"
        || name == "eprintln"
        || name == "read_line"
    {
        Some(Capability::Io)
    } else if name.starts_with("noor_crypto_") || name.contains("__crypto_") {
        Some(Capability::Crypto)
    } else if name.starts_with("noor_tls_") || name.contains("__tls_") {
        Some(Capability::Tls)
    } else if ffi_externs.contains(name) {
        Some(Capability::Ffi)
    } else {
        None
    }
}

fn capability_for_receiver_method(receiver: &Expr, method: &str) -> Option<Capability> {
    if let ExprKind::Var(base) = &receiver.kind {
        match base.as_str() {
            "fs" | "File" | "Path" => return Some(Capability::Fs),
            "net" | "TcpStream" | "TcpListener" | "UdpSocket" | "Http" => {
                return Some(Capability::Net);
            }
            "time" | "Clock" | "Instant" => return Some(Capability::Clock),
            "env" => return Some(Capability::Env),
            "process" | "Command" => return Some(Capability::Process),
            "rand" | "Rng" => return Some(Capability::Rand),
            "io" | "Stdin" | "Stdout" | "Stderr" => return Some(Capability::Io),
            "crypto" => return Some(Capability::Crypto),
            "tls" | "TlsStream" => return Some(Capability::Tls),
            _ => {}
        }
    }
    match method {
        "open_file" | "read_file" | "write_file" | "remove_file" | "create_dir" => {
            Some(Capability::Fs)
        }
        "tcp_connect" | "tcp_bind" | "udp_bind" => Some(Capability::Net),
        "spawn_process" | "exec_command" => Some(Capability::Process),
        _ => None,
    }
}

fn collect_expr(
    expr: &Expr,
    ffi_externs: &HashSet<String>,
    method_targets: &HashMap<String, Vec<String>>,
    caps: &mut BTreeSet<Capability>,
    callees: &mut BTreeSet<String>,
) {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if let Some(cap) = capability_for_callee(callee, ffi_externs) {
                caps.insert(cap);
            }
            callees.insert(callee.clone());
            for a in args {
                collect_expr(&a.expr, ffi_externs, method_targets, caps, callees);
            }
        }
        ExprKind::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            if let Some(cap) = capability_for_receiver_method(receiver, method) {
                caps.insert(cap);
            }
            if let Some(targets) = method_targets.get(method) {
                for t in targets {
                    callees.insert(t.clone());
                }
            }
            collect_expr(receiver, ffi_externs, method_targets, caps, callees);
            for a in args {
                collect_expr(&a.expr, ffi_externs, method_targets, caps, callees);
            }
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::Cast { expr, .. }
        | ExprKind::Move { expr }
        | ExprKind::Try { expr }
        | ExprKind::Await { expr } => {
            collect_expr(expr, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_expr(left, ffi_externs, method_targets, caps, callees);
            collect_expr(right, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::NullCoalesce { expr, fallback } => {
            collect_expr(expr, ffi_externs, method_targets, caps, callees);
            collect_expr(fallback, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::IfExpr {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr(cond, ffi_externs, method_targets, caps, callees);
            collect_expr(then_expr, ffi_externs, method_targets, caps, callees);
            collect_expr(else_expr, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::MatchExpr { expr, arms } => {
            collect_expr(expr, ffi_externs, method_targets, caps, callees);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    collect_expr(g, ffi_externs, method_targets, caps, callees);
                }
                collect_block(
                    &Block {
                        statements: arm.stmts.clone(),
                    },
                    ffi_externs,
                    method_targets,
                    caps,
                    callees,
                );
                if let Some(v) = &arm.value {
                    collect_expr(v, ffi_externs, method_targets, caps, callees);
                }
            }
        }
        ExprKind::FieldAccess { base, .. } => {
            collect_expr(base, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::Index { base, index } => {
            collect_expr(base, ffi_externs, method_targets, caps, callees);
            collect_expr(index, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_expr(&f.value, ffi_externs, method_targets, caps, callees);
            }
        }
        ExprKind::ListLit { items } => {
            for a in items {
                collect_expr(a, ffi_externs, method_targets, caps, callees);
            }
        }
        ExprKind::Callback {
            body, arrow_expr, ..
        }
        | ExprKind::Closure {
            body, arrow_expr, ..
        } => {
            collect_block(body, ffi_externs, method_targets, caps, callees);
            if let Some(ae) = arrow_expr {
                collect_expr(ae, ffi_externs, method_targets, caps, callees);
            }
        }
        ExprKind::FString { parts } => {
            for p in parts {
                if let crate::ast::FStringPart::Expr(e) = p {
                    collect_expr(e, ffi_externs, method_targets, caps, callees);
                }
            }
        }
        ExprKind::Range { start, end } => {
            collect_expr(start, ffi_externs, method_targets, caps, callees);
            collect_expr(end, ffi_externs, method_targets, caps, callees);
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Var(_) => {}
    }
}

fn collect_block(
    block: &Block,
    ffi_externs: &HashSet<String>,
    method_targets: &HashMap<String, Vec<String>>,
    caps: &mut BTreeSet<Capability>,
    callees: &mut BTreeSet<String>,
) {
    for stmt in &block.statements {
        match stmt {
            Stmt::Let { value, .. } => {
                collect_expr(value, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Assign { target, value, .. } => {
                collect_expr(target, ffi_externs, method_targets, caps, callees);
                collect_expr(value, ffi_externs, method_targets, caps, callees);
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                collect_expr(cond, ffi_externs, method_targets, caps, callees);
                collect_block(then_block, ffi_externs, method_targets, caps, callees);
                if let Some(eb) = else_block {
                    collect_block(eb, ffi_externs, method_targets, caps, callees);
                }
            }
            Stmt::IfLet {
                expr,
                then_block,
                else_block,
                ..
            } => {
                collect_expr(expr, ffi_externs, method_targets, caps, callees);
                collect_block(then_block, ffi_externs, method_targets, caps, callees);
                if let Some(eb) = else_block {
                    collect_block(eb, ffi_externs, method_targets, caps, callees);
                }
            }
            Stmt::While { cond, body, .. } => {
                collect_expr(cond, ffi_externs, method_targets, caps, callees);
                collect_block(body, ffi_externs, method_targets, caps, callees);
            }
            Stmt::For { iter, body, .. } => {
                collect_expr(iter, ffi_externs, method_targets, caps, callees);
                collect_block(body, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Match { expr, arms, .. } => {
                collect_expr(expr, ffi_externs, method_targets, caps, callees);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        collect_expr(g, ffi_externs, method_targets, caps, callees);
                    }
                    collect_block(&arm.body, ffi_externs, method_targets, caps, callees);
                }
            }
            Stmt::With { init, body, .. } => {
                collect_expr(init, ffi_externs, method_targets, caps, callees);
                collect_block(body, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Unsafe { body, .. } => {
                caps.insert(Capability::Unsafe);
                collect_block(body, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Return { value: Some(v), .. } => {
                collect_expr(v, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Expr { expr, .. } => {
                collect_expr(expr, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Scope { body, .. } | Stmt::Spawn { body, .. } => {
                collect_block(body, ffi_externs, method_targets, caps, callees);
            }
            Stmt::Return { value: None, .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {}
        }
    }
}

fn target_type_name(tr: &crate::ast::TypeRef) -> &str {
    match &tr.kind {
        crate::ast::TypeRefKind::Named { name, .. }
        | crate::ast::TypeRefKind::DynTrait { name, .. } => name.as_str(),
        _ => "<impl>",
    }
}

/// Infers transitive ambient capabilities for every top-level function and impl method in `program`.
pub fn infer_capabilities(program: &Program) -> BTreeMap<String, BTreeSet<Capability>> {
    let ffi_externs: HashSet<String> = program
        .externs
        .iter()
        .filter(|e| !e.name.starts_with("noor_"))
        .map(|e| e.name.clone())
        .collect();

    let mut method_targets: HashMap<String, Vec<String>> = HashMap::new();
    for imp in &program.impls {
        for m in &imp.methods {
            let qualified = format!("{}::{}", target_type_name(&imp.target), m.name);
            method_targets
                .entry(m.name.clone())
                .or_default()
                .push(qualified);
        }
    }

    let mut direct_caps: BTreeMap<String, BTreeSet<Capability>> = BTreeMap::new();
    let mut call_graph: HashMap<String, BTreeSet<String>> = HashMap::new();

    for f in &program.functions {
        let mut caps = BTreeSet::new();
        let mut callees = BTreeSet::new();
        collect_block(&f.body, &ffi_externs, &method_targets, &mut caps, &mut callees);
        direct_caps.insert(f.name.clone(), caps);
        call_graph.insert(f.name.clone(), callees);
    }

    for imp in &program.impls {
        for m in &imp.methods {
            let qualified = format!("{}::{}", target_type_name(&imp.target), m.name);
            let mut caps = BTreeSet::new();
            let mut callees = BTreeSet::new();
            collect_block(&m.body, &ffi_externs, &method_targets, &mut caps, &mut callees);
            direct_caps.insert(qualified.clone(), caps);
            call_graph.insert(qualified, callees);
        }
    }

    // Fixed-point propagation across call edges.
    let names: Vec<String> = direct_caps.keys().cloned().collect();
    loop {
        let mut changed = false;
        for name in &names {
            let mut to_add = Vec::new();
            if let Some(callees) = call_graph.get(name) {
                for callee in callees {
                    if let Some(c_caps) = direct_caps.get(callee) {
                        for &cap in c_caps {
                            to_add.push(cap);
                        }
                    }
                }
            }
            if let Some(entry) = direct_caps.get_mut(name) {
                for cap in to_add {
                    if entry.insert(cap) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    direct_caps
}

/// Checks inferred capabilities against a denied set, returning `(function_name, violated_caps)`.
pub fn check_denied_capabilities(
    caps: &BTreeMap<String, BTreeSet<Capability>>,
    denied: &[Capability],
) -> Vec<(String, Vec<Capability>)> {
    if denied.is_empty() {
        return Vec::new();
    }
    let denied_set: BTreeSet<Capability> = denied.iter().copied().collect();
    let mut violations = Vec::new();
    for (name, fn_caps) in caps {
        let hit: Vec<Capability> = fn_caps
            .iter()
            .copied()
            .filter(|c| denied_set.contains(c))
            .collect();
        if !hit.is_empty() {
            violations.push((name.clone(), hit));
        }
    }
    violations
}

/// Formats a human-readable capability summary for `noor check --caps`.
pub fn format_capability_report(caps: &BTreeMap<String, BTreeSet<Capability>>) -> String {
    let mut out = String::new();
    for (name, set) in caps {
        use std::fmt::Write as _;
        if set.is_empty() {
            let _ = writeln!(out, "  {name}: pure");
        } else {
            let list: Vec<&str> = set.iter().map(|c| c.as_str()).collect();
            let _ = writeln!(out, "  {name}: [{}]", list.join(", "));
        }
    }
    out
}

/// Formats inferred capabilities as a JSON object string for `noor check --caps --json`.
pub fn format_capability_json(caps: &BTreeMap<String, BTreeSet<Capability>>) -> String {
    let mut parts = Vec::with_capacity(caps.len());
    for (name, set) in caps {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        let items: Vec<String> = set.iter().map(|c| format!("\"{}\"", c.as_str())).collect();
        parts.push(format!("\"{escaped}\":[{}]", items.join(",")));
    }
    format!("{{{}}}", parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser};

    #[test]
    fn infers_direct_and_transitive_capabilities() {
        let src = r#"
            fun pure_add(a: Int, b: Int) Int {
                return a + b;
            }
            fun read_cfg() {
                unsafe {
                    noor_fs_exists(0);
                }
            }
            fun boot() {
                read_cfg();
                println(pure_add(1, 2));
            }
        "#;
        let prog = parser::parse(lexer::tokenize(src).unwrap()).unwrap();
        let caps = infer_capabilities(&prog);

        assert!(caps["pure_add"].is_empty());
        assert!(caps["read_cfg"].contains(&Capability::Fs));
        assert!(caps["read_cfg"].contains(&Capability::Unsafe));
        assert!(caps["boot"].contains(&Capability::Fs));
        assert!(caps["boot"].contains(&Capability::Unsafe));
        assert!(caps["boot"].contains(&Capability::Io));
    }

    #[test]
    fn infers_method_call_and_ffi_capabilities_and_enforces_deny_caps() {
        let src = r#"
            extern fun c_custom_syscall(x: Int) Int;
            struct Client { id: Int }
            impl Client {
                fun fetch(self) {
                    net.connect("example.com");
                }
            }
            fun worker(c: Client) {
                c.fetch();
                c_custom_syscall(1);
            }
        "#;
        let prog = parser::parse(lexer::tokenize(src).unwrap()).unwrap();
        let caps = infer_capabilities(&prog);

        assert!(caps["Client::fetch"].contains(&Capability::Net));
        assert!(caps["worker"].contains(&Capability::Net));
        assert!(caps["worker"].contains(&Capability::Ffi));

        let denied = parse_cap_list("Net,Ffi").unwrap();
        let violations = check_denied_capabilities(&caps, &denied);
        assert_eq!(violations.len(), 2);
        assert_eq!(violations[0].0, "Client::fetch");
        assert_eq!(violations[1].0, "worker");

        let json = format_capability_json(&caps);
        assert!(json.contains("\"worker\":[\"Net\",\"Ffi\"]"));
    }
}
