use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::{Block, Expr, ExprKind, Program, Stmt};

/// Ambient capabilities inferred automatically by walking calls and `unsafe` blocks.
///
/// Unlike explicit effect systems that require annotating every intermediate function,
/// Noor infers capabilities transitively across the call graph.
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
            Self::Unsafe => "Unsafe",
        }
    }
}

fn capability_for_callee(name: &str) -> Option<Capability> {
    if name.starts_with("noor_fs_") || name.contains("__fs_") || name == "open_file" {
        Some(Capability::Fs)
    } else if name.starts_with("noor_net_") || name.contains("__net_") {
        Some(Capability::Net)
    } else if name.starts_with("noor_time_") || name.contains("__time_") {
        Some(Capability::Clock)
    } else if name.starts_with("noor_env_") || name.contains("__env_") {
        Some(Capability::Env)
    } else if name.starts_with("noor_process_") || name.contains("__process_") {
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
    } else {
        None
    }
}

fn collect_expr(
    expr: &Expr,
    caps: &mut BTreeSet<Capability>,
    callees: &mut BTreeSet<String>,
) {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if let Some(cap) = capability_for_callee(callee) {
                caps.insert(cap);
            }
            callees.insert(callee.clone());
            for a in args {
                collect_expr(&a.expr, caps, callees);
            }
        }
        ExprKind::MethodCall {
            receiver, args, ..
        } => {
            collect_expr(receiver, caps, callees);
            for a in args {
                collect_expr(&a.expr, caps, callees);
            }
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::Cast { expr, .. }
        | ExprKind::Move { expr }
        | ExprKind::Try { expr }
        | ExprKind::Await { expr } => collect_expr(expr, caps, callees),
        ExprKind::Binary { left, right, .. } => {
            collect_expr(left, caps, callees);
            collect_expr(right, caps, callees);
        }
        ExprKind::NullCoalesce { expr, fallback } => {
            collect_expr(expr, caps, callees);
            collect_expr(fallback, caps, callees);
        }
        ExprKind::IfExpr {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr(cond, caps, callees);
            collect_expr(then_expr, caps, callees);
            collect_expr(else_expr, caps, callees);
        }
        ExprKind::MatchExpr { expr, arms } => {
            collect_expr(expr, caps, callees);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    collect_expr(g, caps, callees);
                }
                collect_block(
                    &Block {
                        statements: arm.stmts.clone(),
                    },
                    caps,
                    callees,
                );
                if let Some(v) = &arm.value {
                    collect_expr(v, caps, callees);
                }
            }
        }
        ExprKind::FieldAccess { base, .. } => collect_expr(base, caps, callees),
        ExprKind::Index { base, index } => {
            collect_expr(base, caps, callees);
            collect_expr(index, caps, callees);
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_expr(&f.value, caps, callees);
            }
        }
        ExprKind::ListLit { items } => {
            for a in items {
                collect_expr(a, caps, callees);
            }
        }
        ExprKind::Callback {
            body, arrow_expr, ..
        }
        | ExprKind::Closure {
            body, arrow_expr, ..
        } => {
            collect_block(body, caps, callees);
            if let Some(ae) = arrow_expr {
                collect_expr(ae, caps, callees);
            }
        }
        ExprKind::FString { parts } => {
            for p in parts {
                if let crate::ast::FStringPart::Expr(e) = p {
                    collect_expr(e, caps, callees);
                }
            }
        }
        ExprKind::Range { start, end } => {
            collect_expr(start, caps, callees);
            collect_expr(end, caps, callees);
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
    caps: &mut BTreeSet<Capability>,
    callees: &mut BTreeSet<String>,
) {
    for stmt in &block.statements {
        match stmt {
            Stmt::Let { value, .. } => collect_expr(value, caps, callees),
            Stmt::Assign { target, value, .. } => {
                collect_expr(target, caps, callees);
                collect_expr(value, caps, callees);
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                collect_expr(cond, caps, callees);
                collect_block(then_block, caps, callees);
                if let Some(eb) = else_block {
                    collect_block(eb, caps, callees);
                }
            }
            Stmt::IfLet {
                expr,
                then_block,
                else_block,
                ..
            } => {
                collect_expr(expr, caps, callees);
                collect_block(then_block, caps, callees);
                if let Some(eb) = else_block {
                    collect_block(eb, caps, callees);
                }
            }
            Stmt::While { cond, body, .. } => {
                collect_expr(cond, caps, callees);
                collect_block(body, caps, callees);
            }
            Stmt::For { iter, body, .. } => {
                collect_expr(iter, caps, callees);
                collect_block(body, caps, callees);
            }
            Stmt::Match { expr, arms, .. } => {
                collect_expr(expr, caps, callees);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        collect_expr(g, caps, callees);
                    }
                    collect_block(&arm.body, caps, callees);
                }
            }
            Stmt::With { init, body, .. } => {
                collect_expr(init, caps, callees);
                collect_block(body, caps, callees);
            }
            Stmt::Unsafe { body, .. } => {
                caps.insert(Capability::Unsafe);
                collect_block(body, caps, callees);
            }
            Stmt::Return { value: Some(v), .. } => collect_expr(v, caps, callees),
            Stmt::Expr { expr, .. } => collect_expr(expr, caps, callees),
            Stmt::Scope { body, .. } | Stmt::Spawn { body, .. } => {
                collect_block(body, caps, callees)
            }
            Stmt::Return { value: None, .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {}
        }
    }
}

/// Infers transitive ambient capabilities for every top-level function in `program`.
pub fn infer_capabilities(program: &Program) -> BTreeMap<String, BTreeSet<Capability>> {
    let mut direct_caps: BTreeMap<String, BTreeSet<Capability>> = BTreeMap::new();
    let mut call_graph: HashMap<String, BTreeSet<String>> = HashMap::new();

    for f in &program.functions {
        let mut caps = BTreeSet::new();
        let mut callees = BTreeSet::new();
        collect_block(&f.body, &mut caps, &mut callees);
        direct_caps.insert(f.name.clone(), caps);
        call_graph.insert(f.name.clone(), callees);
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
}
