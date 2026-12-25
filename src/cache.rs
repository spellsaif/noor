use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{
    self, Block, CallArg, Expr, ExprKind, Function, Pattern, PatternKind, Program, Stmt,
    TypeRef, TypeRefKind,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn hash_str(h: &mut u64, s: &str) {
    fnv1a_update(h, &(s.len() as u64).to_le_bytes());
    fnv1a_update(h, s.as_bytes());
}

fn hash_u8(h: &mut u64, b: u8) {
    fnv1a_update(h, &[b]);
}

/// Per-definition Merkle fingerprint separating public signature from body.
///
/// When a function's `body_hash` changes while its `sig_hash` stays identical,
/// early cutoff stops invalidation from propagating to callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefFingerprint {
    pub name: String,
    pub sig_hash: u64,
    pub body_hash: u64,
    pub deps: Vec<String>,
}

/// Result of comparing previous and current definition fingerprints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefDiff {
    pub total_defs: usize,
    pub cached_defs: usize,
    pub rechecked_defs: Vec<String>,
    pub sig_changed_defs: Vec<String>,
}

fn hash_type_ref(h: &mut u64, ty: &TypeRef, deps: &mut BTreeSet<String>) {
    match &ty.kind {
        TypeRefKind::Named { name, args } => {
            hash_u8(h, 1);
            hash_str(h, name);
            deps.insert(name.clone());
            fnv1a_update(h, &(args.len() as u64).to_le_bytes());
            for a in args {
                hash_type_ref(h, a, deps);
            }
        }
        TypeRefKind::Callback { params, return_type } => {
            hash_u8(h, 2);
            fnv1a_update(h, &(params.len() as u64).to_le_bytes());
            for p in params {
                hash_u8(h, p.mode as u8);
                hash_type_ref(h, &p.ty, deps);
            }
            match return_type {
                Some(rt) => {
                    hash_u8(h, 1);
                    hash_type_ref(h, rt, deps);
                }
                None => hash_u8(h, 0),
            }
        }
        TypeRefKind::DynTrait { name, args } => {
            hash_u8(h, 3);
            hash_str(h, name);
            deps.insert(name.clone());
            fnv1a_update(h, &(args.len() as u64).to_le_bytes());
            for a in args {
                hash_type_ref(h, a, deps);
            }
        }
    }
}

fn hash_pattern(h: &mut u64, pat: &Pattern, deps: &mut BTreeSet<String>) {
    match &pat.kind {
        PatternKind::Wildcard => hash_u8(h, 0),
        PatternKind::Binding { mutable, name } => {
            hash_u8(h, 1);
            hash_u8(h, u8::from(*mutable));
            hash_str(h, name);
        }
        PatternKind::Int(v) => {
            hash_u8(h, 2);
            fnv1a_update(h, &v.to_le_bytes());
        }
        PatternKind::Bool(b) => {
            hash_u8(h, 3);
            hash_u8(h, u8::from(*b));
        }
        PatternKind::String(s) => {
            hash_u8(h, 4);
            hash_str(h, s);
        }
        PatternKind::Or(pats) => {
            hash_u8(h, 5);
            for p in pats {
                hash_pattern(h, p, deps);
            }
        }
        PatternKind::Variant {
            enum_name,
            type_args,
            variant,
            bindings,
        } => {
            hash_u8(h, 6);
            if let Some(en) = enum_name {
                hash_str(h, en);
                deps.insert(en.clone());
            }
            for ta in type_args {
                hash_type_ref(h, ta, deps);
            }
            hash_str(h, variant);
            for b in bindings {
                hash_pattern(h, b, deps);
            }
        }
    }
}

fn hash_call_arg(h: &mut u64, arg: &CallArg, deps: &mut BTreeSet<String>) {
    hash_u8(h, arg.mode as u8);
    hash_expr(h, &arg.expr, deps);
}

fn hash_expr(h: &mut u64, expr: &Expr, deps: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Int(v) => {
            hash_u8(h, 1);
            fnv1a_update(h, &v.to_le_bytes());
        }
        ExprKind::Float(v) => {
            hash_u8(h, 2);
            fnv1a_update(h, &v.to_bits().to_le_bytes());
        }
        ExprKind::Bool(b) => {
            hash_u8(h, 3);
            hash_u8(h, u8::from(*b));
        }
        ExprKind::String(s) => {
            hash_u8(h, 4);
            hash_str(h, s);
        }
        ExprKind::FString { parts } => {
            hash_u8(h, 5);
            for p in parts {
                match p {
                    ast::FStringPart::Literal(s) => {
                        hash_u8(h, 0);
                        hash_str(h, s);
                    }
                    ast::FStringPart::Expr(e) => {
                        hash_u8(h, 1);
                        hash_expr(h, e, deps);
                    }
                    ast::FStringPart::Placeholder(_) => hash_u8(h, 2),
                }
            }
        }
        ExprKind::Var(name) => {
            hash_u8(h, 6);
            hash_str(h, name);
            deps.insert(name.clone());
        }
        ExprKind::ListLit { items } => {
            hash_u8(h, 7);
            for e in items {
                hash_expr(h, e, deps);
            }
        }
        ExprKind::FieldAccess { base, field } => {
            hash_u8(h, 8);
            hash_expr(h, base, deps);
            hash_str(h, field);
        }
        ExprKind::Index { base, index } => {
            hash_u8(h, 9);
            hash_expr(h, base, deps);
            hash_expr(h, index, deps);
        }
        ExprKind::StructLit {
            name,
            type_args,
            fields,
        } => {
            hash_u8(h, 10);
            hash_str(h, name);
            deps.insert(name.clone());
            for ta in type_args {
                hash_type_ref(h, ta, deps);
            }
            for f in fields {
                hash_str(h, &f.name);
                hash_expr(h, &f.value, deps);
            }
        }
        ExprKind::Unary { op, expr } => {
            hash_u8(h, 11);
            hash_str(h, &format!("{op:?}"));
            hash_expr(h, expr, deps);
        }
        ExprKind::Cast { expr, target } => {
            hash_u8(h, 12);
            hash_expr(h, expr, deps);
            hash_type_ref(h, target, deps);
        }
        ExprKind::Move { expr } => {
            hash_u8(h, 13);
            hash_expr(h, expr, deps);
        }
        ExprKind::Binary { left, op, right } => {
            hash_u8(h, 14);
            hash_str(h, &format!("{op:?}"));
            hash_expr(h, left, deps);
            hash_expr(h, right, deps);
        }
        ExprKind::NullCoalesce { expr, fallback } => {
            hash_u8(h, 15);
            hash_expr(h, expr, deps);
            hash_expr(h, fallback, deps);
        }
        ExprKind::IfExpr {
            cond,
            then_expr,
            else_expr,
        } => {
            hash_u8(h, 16);
            hash_expr(h, cond, deps);
            hash_expr(h, then_expr, deps);
            hash_expr(h, else_expr, deps);
        }
        ExprKind::MatchExpr { expr, arms } => {
            hash_u8(h, 17);
            hash_expr(h, expr, deps);
            for arm in arms {
                hash_pattern(h, &arm.pattern, deps);
                if let Some(g) = &arm.guard {
                    hash_expr(h, g, deps);
                }
                for st in &arm.stmts {
                    hash_stmt(h, st, deps);
                }
                if let Some(v) = &arm.value {
                    hash_expr(h, v, deps);
                }
            }
        }
        ExprKind::Call {
            callee,
            type_args,
            args,
        } => {
            hash_u8(h, 18);
            hash_str(h, callee);
            deps.insert(callee.clone());
            for ta in type_args {
                hash_type_ref(h, ta, deps);
            }
            for a in args {
                hash_call_arg(h, a, deps);
            }
        }
        ExprKind::MethodCall {
            receiver,
            receiver_type_args,
            method,
            type_args,
            args,
        } => {
            hash_u8(h, 19);
            hash_expr(h, receiver, deps);
            for ta in receiver_type_args {
                hash_type_ref(h, ta, deps);
            }
            hash_str(h, method);
            for ta in type_args {
                hash_type_ref(h, ta, deps);
            }
            for a in args {
                hash_call_arg(h, a, deps);
            }
        }
        ExprKind::Callback {
            params,
            body,
            arrow_expr,
        } => {
            hash_u8(h, 20);
            for p in params {
                hash_str(h, &p.name);
                hash_u8(h, p.mode as u8);
                if let Some(ty) = &p.ty {
                    hash_type_ref(h, ty, deps);
                }
            }
            hash_block(h, body, deps);
            if let Some(ae) = arrow_expr {
                hash_expr(h, ae, deps);
            }
        }
        ExprKind::Closure {
            params,
            return_type,
            body,
            arrow_expr,
        } => {
            hash_u8(h, 21);
            for p in params {
                hash_str(h, &p.name);
                hash_u8(h, p.mode as u8);
                if let Some(ty) = &p.ty {
                    hash_type_ref(h, ty, deps);
                }
            }
            if let Some(rt) = return_type {
                hash_type_ref(h, rt, deps);
            }
            hash_block(h, body, deps);
            if let Some(ae) = arrow_expr {
                hash_expr(h, ae, deps);
            }
        }
        ExprKind::Try { expr } => {
            hash_u8(h, 22);
            hash_expr(h, expr, deps);
        }
        ExprKind::Await { expr } => {
            hash_u8(h, 23);
            hash_expr(h, expr, deps);
        }
        ExprKind::Range { start, end } => {
            hash_u8(h, 24);
            hash_expr(h, start, deps);
            hash_expr(h, end, deps);
        }
    }
}

fn hash_stmt(h: &mut u64, stmt: &Stmt, deps: &mut BTreeSet<String>) {
    match stmt {
        Stmt::Let {
            mutable,
            name,
            ty,
            value,
            ..
        } => {
            hash_u8(h, 1);
            hash_u8(h, u8::from(*mutable));
            hash_str(h, name);
            if let Some(t) = ty {
                hash_type_ref(h, t, deps);
            }
            hash_expr(h, value, deps);
        }
        Stmt::Assign {
            target, op, value, ..
        } => {
            hash_u8(h, 2);
            hash_str(h, &format!("{op:?}"));
            hash_expr(h, target, deps);
            hash_expr(h, value, deps);
        }
        Stmt::Return { value, .. } => {
            hash_u8(h, 3);
            if let Some(v) = value {
                hash_expr(h, v, deps);
            }
        }
        Stmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            hash_u8(h, 4);
            hash_expr(h, cond, deps);
            hash_block(h, then_block, deps);
            if let Some(eb) = else_block {
                hash_block(h, eb, deps);
            }
        }
        Stmt::IfLet {
            pattern,
            expr,
            then_block,
            else_block,
            ..
        } => {
            hash_u8(h, 5);
            hash_pattern(h, pattern, deps);
            hash_expr(h, expr, deps);
            hash_block(h, then_block, deps);
            if let Some(eb) = else_block {
                hash_block(h, eb, deps);
            }
        }
        Stmt::While { cond, body, .. } => {
            hash_u8(h, 6);
            hash_expr(h, cond, deps);
            hash_block(h, body, deps);
        }
        Stmt::For {
            mutable,
            var_name,
            iter,
            body,
            ..
        } => {
            hash_u8(h, 7);
            hash_u8(h, u8::from(*mutable));
            hash_str(h, var_name);
            hash_expr(h, iter, deps);
            hash_block(h, body, deps);
        }
        Stmt::Match { expr, arms, .. } => {
            hash_u8(h, 8);
            hash_expr(h, expr, deps);
            for arm in arms {
                hash_pattern(h, &arm.pattern, deps);
                if let Some(g) = &arm.guard {
                    hash_expr(h, g, deps);
                }
                hash_block(h, &arm.body, deps);
            }
        }
        Stmt::With {
            init,
            var_name,
            is_mut,
            body,
            ..
        } => {
            hash_u8(h, 9);
            hash_u8(h, u8::from(*is_mut));
            hash_str(h, var_name);
            hash_expr(h, init, deps);
            hash_block(h, body, deps);
        }
        Stmt::Scope { body, .. } => {
            hash_u8(h, 10);
            hash_block(h, body, deps);
        }
        Stmt::Spawn { body, .. } => {
            hash_u8(h, 11);
            hash_block(h, body, deps);
        }
        Stmt::Unsafe { body, .. } => {
            hash_u8(h, 12);
            hash_block(h, body, deps);
        }
        Stmt::Break { .. } => hash_u8(h, 13),
        Stmt::Continue { .. } => hash_u8(h, 14),
        Stmt::Expr { expr, .. } => {
            hash_u8(h, 15);
            hash_expr(h, expr, deps);
        }
    }
}


fn hash_block(h: &mut u64, block: &Block, deps: &mut BTreeSet<String>) {
    fnv1a_update(h, &(block.statements.len() as u64).to_le_bytes());
    for stmt in &block.statements {
        hash_stmt(h, stmt, deps);
    }
}

fn fingerprint_function(prefix: &str, f: &Function) -> DefFingerprint {
    let name = if prefix.is_empty() {
        f.name.clone()
    } else {
        format!("{prefix}::{}", f.name)
    };
    let mut deps = BTreeSet::new();
    let mut sig_h = FNV_OFFSET_BASIS;
    hash_str(&mut sig_h, &name);
    hash_u8(&mut sig_h, u8::from(f.is_async));
    for gp in &f.generic_params {
        hash_str(&mut sig_h, &gp.name);
        for b in &gp.bounds {
            hash_str(&mut sig_h, b);
            deps.insert(b.clone());
        }
    }
    for p in &f.params {
        hash_u8(&mut sig_h, p.mode as u8);
        hash_str(&mut sig_h, &p.name);
        if let Some(ty) = &p.ty {
            hash_u8(&mut sig_h, 1);
            hash_type_ref(&mut sig_h, ty, &mut deps);
        } else {
            hash_u8(&mut sig_h, 0);
        }
    }
    match &f.return_type {
        Some(rt) => {
            hash_u8(&mut sig_h, 1);
            hash_type_ref(&mut sig_h, rt, &mut deps);
        }
        None => hash_u8(&mut sig_h, 0),
    }

    let mut body_h = FNV_OFFSET_BASIS;
    hash_block(&mut body_h, &f.body, &mut deps);
    deps.remove(&f.name);
    deps.remove(&name);

    DefFingerprint {
        name,
        sig_hash: sig_h,
        body_hash: body_h,
        deps: deps.into_iter().collect(),
    }
}

/// Extracts span-independent per-definition `(sig_hash, body_hash, deps)` records.
pub fn extract_def_fingerprints(program: &Program) -> Vec<DefFingerprint> {
    let mut out = Vec::new();
    let mut known_defs: BTreeSet<String> = BTreeSet::new();

    for c in &program.consts {
        known_defs.insert(c.name.clone());
    }
    for s in &program.structs {
        known_defs.insert(s.name.clone());
    }
    for e in &program.enums {
        known_defs.insert(e.name.clone());
    }
    for t in &program.traits {
        known_defs.insert(t.name.clone());
    }
    for f in &program.functions {
        known_defs.insert(f.name.clone());
    }

    for c in &program.consts {
        let mut deps = BTreeSet::new();
        let mut sig_h = FNV_OFFSET_BASIS;
        hash_str(&mut sig_h, &c.name);
        if let Some(ty) = &c.ty {
            hash_type_ref(&mut sig_h, ty, &mut deps);
        }
        let mut body_h = FNV_OFFSET_BASIS;
        hash_expr(&mut body_h, &c.value, &mut deps);
        deps.retain(|d| d != &c.name && known_defs.contains(d));
        out.push(DefFingerprint {
            name: c.name.clone(),
            sig_hash: sig_h,
            body_hash: body_h,
            deps: deps.into_iter().collect(),
        });
    }

    for s in &program.structs {
        let mut deps = BTreeSet::new();
        let mut sig_h = FNV_OFFSET_BASIS;
        hash_str(&mut sig_h, &s.name);
        for d in &s.derives {
            hash_str(&mut sig_h, d);
        }
        for gp in &s.generic_params {
            hash_str(&mut sig_h, &gp.name);
        }
        for f in &s.fields {
            hash_str(&mut sig_h, &f.name);
            hash_type_ref(&mut sig_h, &f.ty, &mut deps);
        }
        deps.retain(|d| d != &s.name && known_defs.contains(d));
        out.push(DefFingerprint {
            name: s.name.clone(),
            sig_hash: sig_h,
            body_hash: sig_h,
            deps: deps.into_iter().collect(),
        });
    }

    for e in &program.enums {
        let mut deps = BTreeSet::new();
        let mut sig_h = FNV_OFFSET_BASIS;
        hash_str(&mut sig_h, &e.name);
        for d in &e.derives {
            hash_str(&mut sig_h, d);
        }
        for v in &e.variants {
            hash_str(&mut sig_h, &v.name);
            for fty in &v.fields {
                hash_type_ref(&mut sig_h, fty, &mut deps);
            }
        }
        deps.retain(|d| d != &e.name && known_defs.contains(d));
        out.push(DefFingerprint {
            name: e.name.clone(),
            sig_hash: sig_h,
            body_hash: sig_h,
            deps: deps.into_iter().collect(),
        });
    }

    for t in &program.traits {
        let mut deps = BTreeSet::new();
        let mut sig_h = FNV_OFFSET_BASIS;
        hash_str(&mut sig_h, &t.name);
        for m in &t.methods {
            hash_str(&mut sig_h, &m.name);
            for p in &m.params {
                hash_u8(&mut sig_h, p.mode as u8);
                if let Some(ty) = &p.ty {
                    hash_u8(&mut sig_h, 1);
                    hash_type_ref(&mut sig_h, ty, &mut deps);
                } else {
                    hash_u8(&mut sig_h, 0);
                }
            }
            if let Some(rt) = &m.return_type {
                hash_type_ref(&mut sig_h, rt, &mut deps);
            }
        }
        deps.retain(|d| d != &t.name && known_defs.contains(d));
        out.push(DefFingerprint {
            name: t.name.clone(),
            sig_hash: sig_h,
            body_hash: sig_h,
            deps: deps.into_iter().collect(),
        });
    }

    for f in &program.functions {
        let mut fp = fingerprint_function("", f);
        fp.deps.retain(|d| known_defs.contains(d));
        out.push(fp);
    }

    for imp in &program.impls {
        let target_name = match &imp.target.kind {
            TypeRefKind::Named { name, .. } => name.clone(),
            _ => "impl".to_string(),
        };
        let prefix = match &imp.trait_name {
            Some(tr) => format!("{target_name}:{tr}"),
            None => target_name,
        };
        for m in &imp.methods {
            let mut fp = fingerprint_function(&prefix, m);
            fp.deps.retain(|d| known_defs.contains(d));
            out.push(fp);
        }
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Computes the minimal set of definitions requiring rechecking using early cutoff.
///
/// If a definition's `sig_hash` is unchanged, dependents are NOT invalidated even if
/// its `body_hash` changed.
pub fn compute_def_diff(prev: &[DefFingerprint], curr: &[DefFingerprint]) -> DefDiff {
    let prev_map: HashMap<&str, &DefFingerprint> =
        prev.iter().map(|d| (d.name.as_str(), d)).collect();
    let curr_map: HashMap<&str, &DefFingerprint> =
        curr.iter().map(|d| (d.name.as_str(), d)).collect();

    let mut reverse_deps: HashMap<&str, Vec<&str>> = HashMap::new();
    for d in curr {
        for dep in &d.deps {
            reverse_deps
                .entry(dep.as_str())
                .or_default()
                .push(d.name.as_str());
        }
    }

    let mut sig_changed: BTreeSet<String> = BTreeSet::new();
    let mut rechecked: BTreeSet<String> = BTreeSet::new();

    // Removed definitions count as signature-changed for any dependent still referencing them.
    for old in prev {
        if !curr_map.contains_key(old.name.as_str()) {
            sig_changed.insert(old.name.clone());
        }
    }

    for cur in curr {
        match prev_map.get(cur.name.as_str()) {
            None => {
                sig_changed.insert(cur.name.clone());
                rechecked.insert(cur.name.clone());
            }
            Some(old) => {
                if old.sig_hash != cur.sig_hash {
                    sig_changed.insert(cur.name.clone());
                    rechecked.insert(cur.name.clone());
                } else if old.body_hash != cur.body_hash {
                    // Early cutoff: body changed, signature unchanged -> recheck only this def.
                    rechecked.insert(cur.name.clone());
                }
            }
        }
    }

    // Transitively invalidate dependents only when a dependency's signature changed.
    let mut queue: VecDeque<String> = sig_changed.iter().cloned().collect();
    let mut seen_sig: BTreeSet<String> = sig_changed.clone();
    while let Some(changed) = queue.pop_front() {
        if let Some(users) = reverse_deps.get(changed.as_str()) {
            for &user in users {
                rechecked.insert(user.to_string());
                if seen_sig.insert(user.to_string()) {
                    queue.push_back(user.to_string());
                }
            }
        }
    }

    let cached_defs = curr.len().saturating_sub(rechecked.len());
    DefDiff {
        total_defs: curr.len(),
        cached_defs,
        rechecked_defs: rechecked.into_iter().collect(),
        sig_changed_defs: sig_changed.into_iter().collect(),
    }
}

/// Computes a deterministic fingerprint over compiler version, build configuration,
/// and all loaded module/C-dependency files.
pub fn compute_fingerprint(
    kind: &str,
    entry_path: &Path,
    module_files: &[String],
    extra_c_sources: &[PathBuf],
    extra_flags: &str,
) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    fnv1a_update(&mut h, env!("CARGO_PKG_VERSION").as_bytes());
    fnv1a_update(&mut h, b"\0");
    if let Ok(exe) = std::env::current_exe()
        && let Ok(meta) = fs::metadata(&exe)
    {
        fnv1a_update(&mut h, &meta.len().to_le_bytes());
        if let Ok(mtime) = meta.modified()
            && let Ok(dur) = mtime.duration_since(std::time::UNIX_EPOCH)
        {
            fnv1a_update(&mut h, &dur.as_secs().to_le_bytes());
            fnv1a_update(&mut h, &dur.subsec_nanos().to_le_bytes());
        }
    }
    fnv1a_update(&mut h, kind.as_bytes());
    fnv1a_update(&mut h, b"\0");
    fnv1a_update(&mut h, extra_flags.as_bytes());
    fnv1a_update(&mut h, b"\0");
    fnv1a_update(&mut h, entry_path.to_string_lossy().as_bytes());
    fnv1a_update(&mut h, b"\0");
    if let Ok(bytes) = fs::read(entry_path) {
        fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
        fnv1a_update(&mut h, &bytes);
    }
    let mut sorted_mods: Vec<&str> = module_files.iter().map(String::as_str).collect();
    sorted_mods.sort_unstable();
    for mf in sorted_mods {
        fnv1a_update(&mut h, mf.as_bytes());
        fnv1a_update(&mut h, b"\0");
        if let Ok(bytes) = fs::read(mf) {
            fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
            fnv1a_update(&mut h, &bytes);
        }
    }
    let mut sorted_c: Vec<String> = extra_c_sources
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    sorted_c.sort_unstable();
    for cf in sorted_c {
        fnv1a_update(&mut h, cf.as_bytes());
        fnv1a_update(&mut h, b"\0");
        if let Ok(bytes) = fs::read(&cf) {
            fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
            fnv1a_update(&mut h, &bytes);
        }
    }
    h
}

pub fn cache_enabled() -> bool {
    std::env::var("NOOR_NO_CACHE")
        .map(|v| v != "1" && !v.eq_ignore_ascii_case("true"))
        .unwrap_or(true)
}

pub struct IncrementalCache {
    dir: PathBuf,
}

impl IncrementalCache {
    pub fn default_dir() -> Self {
        Self {
            dir: PathBuf::from("build/.noor_cache"),
        }
    }

    pub fn default_check_dir() -> Self {
        if Path::new("build").is_dir() {
            Self::default_dir()
        } else {
            Self {
                dir: std::env::temp_dir().join("noor_check_cache"),
            }
        }
    }

    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn check_stamp_path(&self, key: u64) -> PathBuf {
        self.dir.join(format!("check_{key:016x}.ok"))
    }

    fn build_stamp_path(&self, artifact: &Path) -> PathBuf {
        let mut h = FNV_OFFSET_BASIS;
        fnv1a_update(&mut h, artifact.to_string_lossy().as_bytes());
        self.dir.join(format!("artifact_{h:016x}.stamp"))
    }

    fn def_cache_path(&self, entry_path: &Path) -> PathBuf {
        let mut h = FNV_OFFSET_BASIS;
        fnv1a_update(&mut h, entry_path.to_string_lossy().as_bytes());
        self.dir.join(format!("defs_{h:016x}.cache"))
    }

    pub fn is_check_cached(&self, key: u64) -> bool {
        cache_enabled() && self.check_stamp_path(key).is_file()
    }

    pub fn record_check_ok(&self, key: u64) {
        if !cache_enabled() {
            return;
        }
        if fs::create_dir_all(&self.dir).is_ok() {
            let _ = fs::write(self.check_stamp_path(key), b"ok\n");
        }
    }

    pub fn is_build_cached(&self, key: u64, artifact: &Path) -> bool {
        if !cache_enabled() || !artifact.is_file() {
            return false;
        }
        let stamp = self.build_stamp_path(artifact);
        if let Ok(recorded) = fs::read_to_string(stamp) {
            recorded.trim() == format!("{key:016x}")
        } else {
            false
        }
    }

    pub fn record_build_ok(&self, key: u64, artifact: &Path) {
        if !cache_enabled() {
            return;
        }
        if fs::create_dir_all(&self.dir).is_ok() {
            let _ = fs::write(self.build_stamp_path(artifact), format!("{key:016x}\n"));
        }
    }

    pub fn load_def_fingerprints(&self, entry_path: &Path) -> Vec<DefFingerprint> {
        if !cache_enabled() {
            return Vec::new();
        }
        let Ok(text) = fs::read_to_string(self.def_cache_path(entry_path)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(4, '\t');
            let Some(name) = parts.next() else { continue };
            let Some(sig_s) = parts.next() else { continue };
            let Some(body_s) = parts.next() else { continue };
            let deps_s = parts.next().unwrap_or("");
            let (Ok(sig_hash), Ok(body_hash)) = (
                u64::from_str_radix(sig_s, 16),
                u64::from_str_radix(body_s, 16),
            ) else {
                continue;
            };
            let deps = if deps_s.is_empty() {
                Vec::new()
            } else {
                deps_s.split(',').map(str::to_string).collect()
            };
            out.push(DefFingerprint {
                name: name.to_string(),
                sig_hash,
                body_hash,
                deps,
            });
        }
        out
    }

    pub fn save_def_fingerprints(&self, entry_path: &Path, defs: &[DefFingerprint]) {
        if !cache_enabled() {
            return;
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let mut buf = String::new();
        let map: BTreeMap<&str, &DefFingerprint> =
            defs.iter().map(|d| (d.name.as_str(), d)).collect();
        for d in map.values() {
            use std::fmt::Write as _;
            let _ = writeln!(
                buf,
                "{}\t{:016x}\t{:016x}\t{}",
                d.name,
                d.sig_hash,
                d.body_hash,
                d.deps.join(",")
            );
        }
        let _ = fs::write(self.def_cache_path(entry_path), buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser};

    fn parse_src(src: &str) -> Program {
        let toks = lexer::tokenize(src).unwrap();
        parser::parse(toks).unwrap()
    }

    #[test]
    fn fingerprint_changes_with_flags_and_content() {
        let dir = std::env::temp_dir().join(format!("noor_cache_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let f = dir.join("main.noor");
        fs::write(&f, "fun main() { println(1); }\n").unwrap();

        let h1 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        let h2 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        let h3 = compute_fingerprint("check", &f, &[], &[], "debug=true");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);

        fs::write(&f, "fun main() { println(2); }\n").unwrap();
        let h4 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        assert_ne!(h1, h4);

        let cache = IncrementalCache::at(dir.join("cache"));
        assert!(!cache.is_check_cached(h4));
        cache.record_check_ok(h4);
        assert!(cache.is_check_cached(h4));

        assert!(!cache.is_build_cached(h4, &f));
        cache.record_build_ok(h4, &f);
        assert!(cache.is_build_cached(h4, &f));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn early_cutoff_skips_dependents_on_body_only_change() {
        let base = parse_src(
            "fun helper(x: Int) Int { return x + 1; }\n\
             fun unrelated() Int { return 42; }\n\
             fun main() { println(helper(5)); }\n",
        );
        let d_base = extract_def_fingerprints(&base);

        // 1. Whitespace-only edit -> 0 rechecked defs
        let ws = parse_src(
            "\n\nfun helper(x: Int) Int {\n    return x + 1;\n}\n\
             fun unrelated() Int { return 42; }\n\
             fun main() {   println(helper(5)); }\n",
        );
        let diff_ws = compute_def_diff(&d_base, &extract_def_fingerprints(&ws));
        assert!(diff_ws.rechecked_defs.is_empty());
        assert_eq!(diff_ws.cached_defs, 3);

        // 2. Body-only edit to helper -> early cutoff! Only helper rechecked, main stays cached.
        let body_edit = parse_src(
            "fun helper(x: Int) Int { return x + 2; }\n\
             fun unrelated() Int { return 42; }\n\
             fun main() { println(helper(5)); }\n",
        );
        let diff_body = compute_def_diff(&d_base, &extract_def_fingerprints(&body_edit));
        assert_eq!(diff_body.rechecked_defs, vec!["helper".to_string()]);
        assert!(diff_body.sig_changed_defs.is_empty());
        assert_eq!(diff_body.cached_defs, 2);

        // 3. Signature edit to helper -> helper and dependent main rechecked; unrelated stays cached.
        let sig_edit = parse_src(
            "fun helper(x: Int, y: Int) Int { return x + y; }\n\
             fun unrelated() Int { return 42; }\n\
             fun main() { println(helper(5)); }\n",
        );
        let diff_sig = compute_def_diff(&d_base, &extract_def_fingerprints(&sig_edit));
        assert_eq!(diff_sig.sig_changed_defs, vec!["helper".to_string()]);
        assert_eq!(
            diff_sig.rechecked_defs,
            vec!["helper".to_string(), "main".to_string()]
        );
        assert_eq!(diff_sig.cached_defs, 1);

        // 4. Persistence round-trip
        let dir = std::env::temp_dir().join(format!("noor_def_cache_{}", std::process::id()));
        let cache = IncrementalCache::at(dir.clone());
        let entry = dir.join("entry.noor");
        cache.save_def_fingerprints(&entry, &d_base);
        let loaded = cache.load_def_fingerprints(&entry);
        assert_eq!(loaded, d_base);
        let _ = fs::remove_dir_all(&dir);
    }
}
