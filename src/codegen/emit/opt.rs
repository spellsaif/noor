use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::*;
use crate::ast::{AssignOp, BinaryOp, ParamMode};

#[derive(Default)]
struct EmitFastCtx {
    cached_slices: HashSet<String>,
    fast_lists: HashMap<String, String>,
    fast_strings: HashMap<String, (String, String)>,
    slice_abi: HashMap<String, HashSet<usize>>,
}

thread_local! {
    static FAST_CTX: RefCell<EmitFastCtx> = RefCell::new(EmitFastCtx::default());
}

pub(in crate::codegen) struct CachedSlicesGuard {
    prev: HashSet<String>,
}

impl Drop for CachedSlicesGuard {
    fn drop(&mut self) {
        FAST_CTX.with(|ctx| {
            ctx.borrow_mut().cached_slices = std::mem::take(&mut self.prev);
        });
    }
}

pub(in crate::codegen) fn enter_cached_slices(slices: HashSet<String>) -> CachedSlicesGuard {
    let prev = FAST_CTX.with(|ctx| std::mem::replace(&mut ctx.borrow_mut().cached_slices, slices));
    CachedSlicesGuard { prev }
}

pub(in crate::codegen) struct FastListsGuard {
    prev: HashMap<String, String>,
}

impl Drop for FastListsGuard {
    fn drop(&mut self) {
        FAST_CTX.with(|ctx| {
            ctx.borrow_mut().fast_lists = std::mem::take(&mut self.prev);
        });
    }
}

pub(in crate::codegen) fn enter_fast_lists(lists: HashMap<String, String>) -> FastListsGuard {
    let prev = FAST_CTX.with(|ctx| std::mem::replace(&mut ctx.borrow_mut().fast_lists, lists));
    FastListsGuard { prev }
}

pub(in crate::codegen) fn is_cached_slice(c_name: &str) -> bool {
    FAST_CTX.with(|ctx| ctx.borrow().cached_slices.contains(c_name))
}

pub(in crate::codegen) fn fast_list_ptr(c_name: &str) -> Option<String> {
    FAST_CTX.with(|ctx| ctx.borrow().fast_lists.get(c_name).cloned())
}

pub(in crate::codegen) struct FastStringsGuard {
    prev: HashMap<String, (String, String)>,
}

impl Drop for FastStringsGuard {
    fn drop(&mut self) {
        FAST_CTX.with(|ctx| {
            ctx.borrow_mut().fast_strings = std::mem::take(&mut self.prev);
        });
    }
}

pub(in crate::codegen) fn enter_fast_strings(
    strings: HashMap<String, (String, String)>,
) -> FastStringsGuard {
    let prev = FAST_CTX.with(|ctx| {
        let mut guard = ctx.borrow_mut();
        let old = guard.fast_strings.clone();
        guard.fast_strings.extend(strings);
        old
    });
    FastStringsGuard { prev }
}

pub(in crate::codegen) fn fast_string_view(c_name: &str) -> Option<(String, String)> {
    FAST_CTX.with(|ctx| ctx.borrow().fast_strings.get(c_name).cloned())
}

/// Collects local `String` variables used with `StringByteAt` inside `body` that are
/// declared outside `body` and never reassigned or passed by `mut`/`move` in `body`.
pub(in crate::codegen) fn collect_hoistable_strings(body: &[IrStmt]) -> Vec<String> {
    let mut used = std::collections::BTreeSet::new();
    let mut excluded = HashSet::new();
    fn walk_expr(e: &IrExpr, used: &mut std::collections::BTreeSet<String>, excluded: &mut HashSet<String>) {
        match &e.kind {
            IrExprKind::BuiltinCall { op, args } => {
                if *op == BuiltinOp::StringByteAt
                    && let Some(first) = args.first()
                    && let IrExprKind::Var { c_name, is_mut_param: false } = &first.kind
                {
                    used.insert(c_name.clone());
                }
                for a in args {
                    walk_expr(a, used, excluded);
                }
            }
            IrExprKind::Call { args, .. } => {
                for a in args {
                    if let IrCallArg::Value { mode, expr } = a {
                        if matches!(mode, ParamMode::Mut | ParamMode::Move)
                            && let IrExprKind::Var { c_name, .. } = &expr.kind
                        {
                            excluded.insert(c_name.clone());
                        }
                        walk_expr(expr, used, excluded);
                    }
                }
            }
            IrExprKind::Binary { left, right, .. } => {
                walk_expr(left, used, excluded);
                walk_expr(right, used, excluded);
            }
            IrExprKind::Unary { expr, .. } | IrExprKind::Cast { expr, .. } => {
                walk_expr(expr, used, excluded);
            }
            IrExprKind::FieldAccess { base, .. } => walk_expr(base, used, excluded),
            IrExprKind::Index { base, index } => {
                walk_expr(base, used, excluded);
                walk_expr(index, used, excluded);
            }
            _ => {}
        }
    }
    fn walk_stmt(s: &IrStmt, used: &mut std::collections::BTreeSet<String>, excluded: &mut HashSet<String>) {
        match s {
            IrStmt::Let { c_name, value, .. } => {
                excluded.insert(c_name.clone());
                walk_expr(value, used, excluded);
            }
            IrStmt::Assign { target, value, .. } => {
                if let IrExprKind::Var { c_name, .. } = &target.kind {
                    excluded.insert(c_name.clone());
                }
                walk_expr(target, used, excluded);
                walk_expr(value, used, excluded);
            }
            IrStmt::Expr(e) => walk_expr(e, used, excluded),
            IrStmt::Return { value, .. } => {
                if let Some((e, _)) = value {
                    walk_expr(e, used, excluded);
                }
            }
            IrStmt::If { cond, then_body, else_body } => {
                walk_expr(cond, used, excluded);
                for st in then_body {
                    walk_stmt(st, used, excluded);
                }
                if let Some(eb) = else_body {
                    for st in eb {
                        walk_stmt(st, used, excluded);
                    }
                }
            }
            IrStmt::While { cond, body } => {
                walk_expr(cond, used, excluded);
                for st in body {
                    walk_stmt(st, used, excluded);
                }
            }
            IrStmt::For { var_c_name, iter, body, .. } => {
                excluded.insert(var_c_name.clone());
                walk_expr(iter, used, excluded);
                for st in body {
                    walk_stmt(st, used, excluded);
                }
            }
            IrStmt::DropDirect { local_c_name, .. }
            | IrStmt::DropIfFlag { local_c_name, .. } => {
                excluded.insert(local_c_name.clone());
            }
            _ => {}
        }
    }
    for st in body {
        walk_stmt(st, &mut used, &mut excluded);
    }
    used.into_iter().filter(|s| !excluded.contains(s)).collect()
}

pub(in crate::codegen) struct SliceAbiGuard {
    prev: HashMap<String, HashSet<usize>>,
}

impl Drop for SliceAbiGuard {
    fn drop(&mut self) {
        FAST_CTX.with(|ctx| {
            ctx.borrow_mut().slice_abi = std::mem::take(&mut self.prev);
        });
    }
}

pub(in crate::codegen) fn enter_slice_abi(
    abi: HashMap<String, HashSet<usize>>,
) -> SliceAbiGuard {
    let prev = FAST_CTX.with(|ctx| std::mem::replace(&mut ctx.borrow_mut().slice_abi, abi));
    SliceAbiGuard { prev }
}

pub(in crate::codegen) fn is_slice_abi_param(fn_c_name: &str, param_idx: usize) -> bool {
    FAST_CTX.with(|ctx| {
        ctx.borrow()
            .slice_abi
            .get(fn_c_name)
            .is_some_and(|set| set.contains(&param_idx))
    })
}

/// Whole-program fixed-point refinement of `non_resizing`: identifies internal
/// Noor function `mut List<T>` parameters that never need the `noor_List__T *`
/// struct header at all (only `Index`, `ListLen`, `ListSwap`, or forwarding to
/// another slice-ABI parameter), so they can be passed directly as
/// `(ElemT *restrict data, long long len)` in CPU registers.
pub(in crate::codegen) fn compute_slice_abi_params(
    program: &IrProgram,
    non_resizing: &HashMap<String, HashSet<String>>,
) -> HashMap<String, HashSet<usize>> {
    let mut abi: HashMap<String, HashSet<usize>> = HashMap::new();
    for func in &program.functions {
        if func.is_async || func.c_name == "noor_main" {
            continue;
        }
        let Some(nr_set) = non_resizing.get(&func.c_name) else {
            continue;
        };
        let mut idxs = HashSet::new();
        for (i, p) in func.params.iter().enumerate() {
            if let IrParam::Value {
                c_name,
                mode: ParamMode::Mut,
                ty: Type::List(_),
                ..
            } = p
                && nr_set.contains(c_name)
            {
                idxs.insert(i);
            }
        }
        if !idxs.is_empty() {
            abi.insert(func.c_name.clone(), idxs);
        }
    }

    loop {
        let mut changed = false;
        for func in &program.functions {
            let Some(idxs) = abi.get(&func.c_name).cloned() else {
                continue;
            };
            let mut to_remove = Vec::new();
            for idx in idxs {
                if let IrParam::Value { c_name, .. } = &func.params[idx]
                    && param_needs_list_header_in_stmts(&func.body, c_name, &abi)
                {
                    to_remove.push(idx);
                }
            }
            if !to_remove.is_empty() {
                changed = true;
                if let Some(entry) = abi.get_mut(&func.c_name) {
                    for r in to_remove {
                        entry.remove(&r);
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    abi.retain(|_, v| !v.is_empty());
    abi
}

fn param_needs_list_header_in_stmts(
    stmts: &[IrStmt],
    p_name: &str,
    abi: &HashMap<String, HashSet<usize>>,
) -> bool {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { value, .. } | IrStmt::Expr(value) | IrStmt::DropTemp { expr: value } => {
                if param_needs_list_header_in_expr(value, p_name, abi) {
                    return true;
                }
            }
            IrStmt::Assign { target, value, .. } => {
                if is_mut_param_var(target, p_name)
                    || param_needs_list_header_in_expr(target, p_name, abi)
                    || param_needs_list_header_in_expr(value, p_name, abi)
                {
                    return true;
                }
            }
            IrStmt::Return { value, drops } => {
                if let Some((e, _)) = value
                    && param_needs_list_header_in_expr(e, p_name, abi)
                {
                    return true;
                }
                if param_needs_list_header_in_stmts(drops, p_name, abi) {
                    return true;
                }
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                if param_needs_list_header_in_expr(cond, p_name, abi)
                    || param_needs_list_header_in_stmts(then_body, p_name, abi)
                    || else_body
                        .as_deref()
                        .is_some_and(|eb| param_needs_list_header_in_stmts(eb, p_name, abi))
                {
                    return true;
                }
            }
            IrStmt::While { cond, body } => {
                if param_needs_list_header_in_expr(cond, p_name, abi)
                    || param_needs_list_header_in_stmts(body, p_name, abi)
                {
                    return true;
                }
            }
            IrStmt::For { iter, body, .. } => {
                // `For` reads `iter.len` / `iter.data` directly on the struct header.
                if is_mut_param_var(iter, p_name)
                    || param_needs_list_header_in_expr(iter, p_name, abi)
                    || param_needs_list_header_in_stmts(body, p_name, abi)
                {
                    return true;
                }
            }
            IrStmt::ForRange {
                start, end, body, ..
            } => {
                if param_needs_list_header_in_expr(start, p_name, abi)
                    || param_needs_list_header_in_expr(end, p_name, abi)
                    || param_needs_list_header_in_stmts(body, p_name, abi)
                {
                    return true;
                }
            }
            IrStmt::Match { expr, arms, .. } => {
                if param_needs_list_header_in_expr(expr, p_name, abi) {
                    return true;
                }
                for arm in arms {
                    if arm
                        .guard
                        .as_ref()
                        .is_some_and(|g| param_needs_list_header_in_expr(g, p_name, abi))
                        || param_needs_list_header_in_stmts(&arm.body, p_name, abi)
                    {
                        return true;
                    }
                }
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                if param_needs_list_header_in_stmts(body, p_name, abi) {
                    return true;
                }
            }
            IrStmt::SyncScopeSpawn { captures, .. } | IrStmt::AsyncScopeSpawn { captures, .. } => {
                if captures.iter().any(|c| c.outer_c_name == p_name) {
                    return true;
                }
            }
            IrStmt::SetDropFlag { .. }
            | IrStmt::DropDirect { .. }
            | IrStmt::DropIfFlag { .. }
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::SyncScopeJoin { .. }
            | IrStmt::AsyncScopeJoin { .. }
            | IrStmt::Line(_) => {}
        }
    }
    false
}

fn param_needs_list_header_in_expr(
    expr: &IrExpr,
    p_name: &str,
    abi: &HashMap<String, HashSet<usize>>,
) -> bool {
    if is_mut_param_var(expr, p_name) {
        return true;
    }
    match &expr.kind {
        IrExprKind::Index { base, index } => {
            let base_bad =
                !is_mut_param_var(base, p_name) && param_needs_list_header_in_expr(base, p_name, abi);
            base_bad || param_needs_list_header_in_expr(index, p_name, abi)
        }
        IrExprKind::ListLen { expr: inner } => {
            !is_mut_param_var(inner, p_name) && param_needs_list_header_in_expr(inner, p_name, abi)
        }
        IrExprKind::ListSwap { list, i, j } => {
            let list_bad =
                !is_mut_param_var(list, p_name) && param_needs_list_header_in_expr(list, p_name, abi);
            list_bad
                || param_needs_list_header_in_expr(i, p_name, abi)
                || param_needs_list_header_in_expr(j, p_name, abi)
        }
        IrExprKind::Call { c_callee, args } => {
            for (idx, arg) in args.iter().enumerate() {
                match arg {
                    IrCallArg::Value { expr: a_expr, mode } => {
                        if is_mut_param_var(a_expr, p_name) {
                            let is_abi = *mode == ParamMode::Mut
                                && abi.get(c_callee).is_some_and(|set| set.contains(&idx));
                            if !is_abi {
                                return true;
                            }
                        } else if param_needs_list_header_in_expr(a_expr, p_name, abi) {
                            return true;
                        }
                    }
                    IrCallArg::CallbackLiteral { captures, .. } => {
                        if captures.iter().any(|c| c.outer_c_name == p_name) {
                            return true;
                        }
                    }
                    IrCallArg::CallbackParam { .. } => {}
                }
            }
            false
        }
        _ => {
            let mut found = false;
            let _ = crate::ir::visit::find_in_expr(expr, &mut |sub| {
                if std::ptr::eq(sub, expr) {
                    return None;
                }
                if is_mut_param_var(sub, p_name) {
                    found = true;
                    return Some(());
                }
                None
            });
            if !found {
                return false;
            }
            match &expr.kind {
                IrExprKind::Binary { left, right, .. } => {
                    param_needs_list_header_in_expr(left, p_name, abi)
                        || param_needs_list_header_in_expr(right, p_name, abi)
                }
                IrExprKind::Unary { expr: inner, .. }
                | IrExprKind::Cast { expr: inner, .. }
                | IrExprKind::Clone { expr: inner }
                | IrExprKind::FieldAccess { base: inner, .. }
                | IrExprKind::Print { arg: inner }
                | IrExprKind::Println { arg: inner }
                | IrExprKind::Assert { cond: inner, .. }
                => param_needs_list_header_in_expr(inner, p_name, abi),
                IrExprKind::BuiltinCall { op, args } if op.is_to_string() => args
                    .iter()
                    .any(|e| param_needs_list_header_in_expr(e, p_name, abi)),
                IrExprKind::StructLit { fields, .. } => fields
                    .iter()
                    .any(|f| param_needs_list_header_in_expr(&f.value, p_name, abi)),
                IrExprKind::EnumLit { fields, .. } => fields
                    .iter()
                    .any(|e| param_needs_list_header_in_expr(e, p_name, abi)),
                IrExprKind::ListLit { items, .. } => items
                    .iter()
                    .any(|e| param_needs_list_header_in_expr(e, p_name, abi)),
                _ => true,
            }
        }
    }
}

// ============================================================================
// Optimization 1: Non-resizing `mut List<T>` parameter (data, len) caching
// ============================================================================

/// Whole-program fixed-point analysis: returns for each function `c_name` the set
/// of `mut List<T>` parameter `c_name`s whose backing buffer (`data`, `len`) can
/// never be resized during the function's execution (including across recursive
/// or non-resizing callee calls).
type FnParamInfo<'a> = HashMap<&'a str, Vec<Option<(&'a str, ParamMode, Type)>>>;

pub(in crate::codegen) fn compute_non_resizing_list_params(
    program: &IrProgram,
) -> HashMap<String, HashSet<String>> {
    // Map callee c_name -> list of (param_c_name, mode, ty) for Value params.
    let mut fn_param_info: FnParamInfo<'_> = HashMap::new();
    let mut candidates: HashMap<String, HashSet<String>> = HashMap::new();

    for func in &program.functions {
        if func.is_async {
            continue;
        }
        let mut pinfo = Vec::with_capacity(func.params.len());
        let mut set = HashSet::new();
        for p in &func.params {
            match p {
                IrParam::Value {
                    c_name, mode, ty, ..
                } => {
                    pinfo.push(Some((c_name.as_str(), *mode, *ty)));
                    if *mode == ParamMode::Mut
                        && matches!(ty, Type::List(_))
                        && !c_name.starts_with("noor__")
                    {
                        set.insert(c_name.clone());
                    }
                }
                IrParam::Callback { .. } => {
                    pinfo.push(None);
                }
            }
        }
        fn_param_info.insert(func.c_name.as_str(), pinfo);
        if !set.is_empty() {
            candidates.insert(func.c_name.clone(), set);
        }
    }

    // Iterate to fixed point: remove any candidate param used in a potentially
    // resizing or escaping way.
    loop {
        let mut changed = false;
        for func in &program.functions {
            if func.is_async {
                continue;
            }
            let Some(cand_set) = candidates.get(&func.c_name).cloned() else {
                continue;
            };
            let mut to_remove = Vec::new();
            for p_name in &cand_set {
                if param_may_resize_in_stmts(&func.body, p_name, &fn_param_info, &candidates) {
                    to_remove.push(p_name.clone());
                }
            }
            if !to_remove.is_empty() {
                changed = true;
                if let Some(entry) = candidates.get_mut(&func.c_name) {
                    for r in to_remove {
                        entry.remove(&r);
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    candidates.retain(|_, v| !v.is_empty());
    candidates
}

fn is_mut_param_var(expr: &IrExpr, p_name: &str) -> bool {
    matches!(
        &expr.kind,
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } if c_name == p_name
    )
}

fn param_may_resize_in_stmts(
    stmts: &[IrStmt],
    p_name: &str,
    fn_param_info: &FnParamInfo<'_>,
    candidates: &HashMap<String, HashSet<String>>,
) -> bool {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { value, .. } | IrStmt::Expr(value) | IrStmt::DropTemp { expr: value } => {
                if param_may_resize_in_expr(value, p_name, fn_param_info, candidates) {
                    return true;
                }
            }
            IrStmt::Assign { target, value, .. } => {
                // Reassigning the whole List parameter itself resizes/replaces it.
                if is_mut_param_var(target, p_name) {
                    return true;
                }
                if param_may_resize_in_expr(target, p_name, fn_param_info, candidates)
                    || param_may_resize_in_expr(value, p_name, fn_param_info, candidates)
                {
                    return true;
                }
            }
            IrStmt::Return { value, drops } => {
                if let Some((e, _)) = value
                    && param_may_resize_in_expr(e, p_name, fn_param_info, candidates)
                {
                    return true;
                }
                if param_may_resize_in_stmts(drops, p_name, fn_param_info, candidates) {
                    return true;
                }
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                if param_may_resize_in_expr(cond, p_name, fn_param_info, candidates)
                    || param_may_resize_in_stmts(then_body, p_name, fn_param_info, candidates)
                    || else_body.as_deref().is_some_and(|eb| {
                        param_may_resize_in_stmts(eb, p_name, fn_param_info, candidates)
                    })
                {
                    return true;
                }
            }
            IrStmt::While { cond, body } => {
                if param_may_resize_in_expr(cond, p_name, fn_param_info, candidates)
                    || param_may_resize_in_stmts(body, p_name, fn_param_info, candidates)
                {
                    return true;
                }
            }
            IrStmt::For { iter, body, .. } => {
                // Iterating over `p` does not resize `p`; still check body.
                let iter_ok = is_mut_param_var(iter, p_name)
                    || !param_may_resize_in_expr(iter, p_name, fn_param_info, candidates);
                if !iter_ok || param_may_resize_in_stmts(body, p_name, fn_param_info, candidates) {
                    return true;
                }
            }
            IrStmt::ForRange {
                start, end, body, ..
            } => {
                if param_may_resize_in_expr(start, p_name, fn_param_info, candidates)
                    || param_may_resize_in_expr(end, p_name, fn_param_info, candidates)
                    || param_may_resize_in_stmts(body, p_name, fn_param_info, candidates)
                {
                    return true;
                }
            }
            IrStmt::Match { expr, arms, .. } => {
                if param_may_resize_in_expr(expr, p_name, fn_param_info, candidates) {
                    return true;
                }
                for arm in arms {
                    if arm.guard.as_ref().is_some_and(|g| {
                        param_may_resize_in_expr(g, p_name, fn_param_info, candidates)
                    }) || param_may_resize_in_stmts(
                        &arm.body,
                        p_name,
                        fn_param_info,
                        candidates,
                    ) {
                        return true;
                    }
                }
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                if param_may_resize_in_stmts(body, p_name, fn_param_info, candidates) {
                    return true;
                }
            }
            IrStmt::SyncScopeSpawn { captures, .. } | IrStmt::AsyncScopeSpawn { captures, .. } => {
                if captures.iter().any(|c| c.outer_c_name == p_name) {
                    return true;
                }
            }
            IrStmt::SetDropFlag { .. }
            | IrStmt::DropDirect { .. }
            | IrStmt::DropIfFlag { .. }
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::SyncScopeJoin { .. }
            | IrStmt::AsyncScopeJoin { .. }
            | IrStmt::Line(_) => {}
        }
    }
    false
}

fn param_may_resize_in_expr(
    expr: &IrExpr,
    p_name: &str,
    fn_param_info: &FnParamInfo<'_>,
    candidates: &HashMap<String, HashSet<String>>,
) -> bool {
    // If `p_name` appears directly as a bare Var in any unhandled context, conservatively reject.
    if is_mut_param_var(expr, p_name) {
        return true;
    }

    match &expr.kind {
        // Safe non-resizing List operations on `p`:
        IrExprKind::Index { base, index } => {
            let base_bad = !is_mut_param_var(base, p_name)
                && param_may_resize_in_expr(base, p_name, fn_param_info, candidates);
            base_bad || param_may_resize_in_expr(index, p_name, fn_param_info, candidates)
        }
        IrExprKind::ListLen { expr: inner } => {
            !is_mut_param_var(inner, p_name)
                && param_may_resize_in_expr(inner, p_name, fn_param_info, candidates)
        }
        IrExprKind::ListTryGet { list, index, .. } => {
            let list_bad = !is_mut_param_var(list, p_name)
                && param_may_resize_in_expr(list, p_name, fn_param_info, candidates);
            list_bad || param_may_resize_in_expr(index, p_name, fn_param_info, candidates)
        }
        IrExprKind::ListSwap { list, i, j } => {
            let list_bad = !is_mut_param_var(list, p_name)
                && param_may_resize_in_expr(list, p_name, fn_param_info, candidates);
            list_bad
                || param_may_resize_in_expr(i, p_name, fn_param_info, candidates)
                || param_may_resize_in_expr(j, p_name, fn_param_info, candidates)
        }
        IrExprKind::Call { c_callee, args } => {
            let callee_params = fn_param_info.get(c_callee.as_str());
            for (idx, arg) in args.iter().enumerate() {
                match arg {
                    IrCallArg::Value { expr: a_expr, mode } => {
                        if is_mut_param_var(a_expr, p_name) {
                            match mode {
                                ParamMode::In => {
                                    // Immutable borrow cannot resize.
                                }
                                ParamMode::Mut => {
                                    // Safe iff callee's corresponding param is still non-resizing.
                                    let safe_callee = callee_params
                                        .and_then(|ps| ps.get(idx))
                                        .and_then(|opt| *opt)
                                        .is_some_and(|(cp_name, _, _)| {
                                            candidates
                                                .get(c_callee)
                                                .is_some_and(|set| set.contains(cp_name))
                                        });
                                    if !safe_callee {
                                        return true;
                                    }
                                }
                                ParamMode::Move => return true,
                            }
                        } else if param_may_resize_in_expr(
                            a_expr,
                            p_name,
                            fn_param_info,
                            candidates,
                        ) {
                            return true;
                        }
                    }
                    IrCallArg::CallbackLiteral { captures, .. } => {
                        if captures.iter().any(|c| c.outer_c_name == p_name) {
                            return true;
                        }
                    }
                    IrCallArg::CallbackParam { .. } => {}
                }
            }
            false
        }
        // Any other expression: recursively check sub-expressions; if `p` appears anywhere
        // inside (e.g. ListPush, ListPop, ListWithSplitMut, CallbackCall, etc.), it will
        // hit `is_mut_param_var` and return true.
        _ => {
            let mut found = false;
            let _ = crate::ir::visit::find_in_expr(expr, &mut |sub| {
                if std::ptr::eq(sub, expr) {
                    return None;
                }
                if is_mut_param_var(sub, p_name) {
                    found = true;
                    return Some(());
                }
                None
            });
            // If `p` does not appear anywhere inside `expr`, we're definitely safe.
            if !found {
                return false;
            }
            // If `p` appears inside a compound expression like Binary/Unary/Cast/FieldAccess/etc.,
            // check children carefully so nested `p[i]` inside `a + p[i]` is allowed!
            match &expr.kind {
                IrExprKind::Binary { left, right, .. } => {
                    param_may_resize_in_expr(left, p_name, fn_param_info, candidates)
                        || param_may_resize_in_expr(right, p_name, fn_param_info, candidates)
                }
                IrExprKind::Unary { expr: inner, .. }
                | IrExprKind::Cast { expr: inner, .. }
                | IrExprKind::Clone { expr: inner }
                | IrExprKind::FieldAccess { base: inner, .. }
                | IrExprKind::Print { arg: inner }
                | IrExprKind::Println { arg: inner }
                | IrExprKind::Assert { cond: inner, .. }
                => param_may_resize_in_expr(inner, p_name, fn_param_info, candidates),
                IrExprKind::BuiltinCall { op, args } if op.is_to_string() => args
                    .iter()
                    .any(|e| param_may_resize_in_expr(e, p_name, fn_param_info, candidates)),
                IrExprKind::StructLit { fields, .. } => fields
                    .iter()
                    .any(|f| param_may_resize_in_expr(&f.value, p_name, fn_param_info, candidates)),
                IrExprKind::EnumLit { fields, .. } => fields
                    .iter()
                    .any(|e| param_may_resize_in_expr(e, p_name, fn_param_info, candidates)),
                IrExprKind::ListLit { items, .. } => items
                    .iter()
                    .any(|e| param_may_resize_in_expr(e, p_name, fn_param_info, candidates)),
                _ => true,
            }
        }
    }
}

// ============================================================================
// Optimization 2: Counted-loop bounds-check hoisting with `restrict` fast path
// ============================================================================

struct AffineAccess<'a> {
    list_c_name: String,
    list_is_mut_param: bool,
    list_id: ListId,
    offset_expr: Option<&'a IrExpr>,
}

/// Attempts to emit a counted `while (j < limit) { ...; j += 1; }` loop with a
/// pre-loop bounds-checked `restrict` fast path (enabling GCC/Clang SIMD vectorization)
/// and an exact checked fallback loop (preserving exact panic semantics).
#[allow(clippy::too_many_arguments)]
pub(super) fn try_emit_hoisted_while(
    out: &mut String,
    cond: &IrExpr,
    body: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    thread_ret: Option<Type>,
    opts: CodegenOptions,
) -> bool {
    // 1. Match `j < limit` where `j` is a local Int variable (`is_mut_param: false`).
    let IrExprKind::Binary {
        op: BinaryOp::Lt,
        left,
        right: limit_expr,
    } = &cond.kind
    else {
        return false;
    };
    let IrExprKind::Var {
        c_name: j_name,
        is_mut_param: false,
    } = &left.kind
    else {
        return false;
    };
    if left.ty != Type::Int || limit_expr.ty != Type::Int {
        return false;
    }

    // 2. Match trailing `j += 1` (or `j = j + 1`) at the end of `body`.
    let Some(last) = body.last() else {
        return false;
    };
    if body.len() < 2 {
        return false;
    }
    let is_j_inc = matches!(
        last,
        IrStmt::Assign {
            target:
                IrExpr {
                    kind:
                        IrExprKind::Var {
                            c_name,
                            is_mut_param: false,
                        },
                    ..
                },
            op: AssignOp::AddAssign,
            value:
                IrExpr {
                    kind: IrExprKind::Int(1),
                    ..
                },
            ..
        } if c_name == j_name
    );
    if !is_j_inc {
        return false;
    }

    let core_body = &body[..body.len() - 1];
    emit_hoisted_counted_loop(
        out,
        j_name,
        None,
        limit_expr,
        core_body,
        Some((cond, body)),
        indent,
        program,
        temp_counter,
        thread_ret,
        opts,
    )
}

/// Attempts to emit a `for j in start..end { ... }` loop with a pre-loop bounds-checked
/// `restrict` fast path and exact checked fallback.
#[allow(clippy::too_many_arguments)]
pub(super) fn try_emit_hoisted_for_range(
    out: &mut String,
    var_c_name: &str,
    start: &IrExpr,
    end: &IrExpr,
    body: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    thread_ret: Option<Type>,
    opts: CodegenOptions,
) -> bool {
    if body.is_empty() || start.ty != Type::Int || end.ty != Type::Int {
        return false;
    }
    emit_hoisted_counted_loop(
        out,
        var_c_name,
        Some(start),
        end,
        body,
        None,
        indent,
        program,
        temp_counter,
        thread_ret,
        opts,
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_hoisted_counted_loop(
    out: &mut String,
    j_name: &str,
    start_expr: Option<&IrExpr>,
    limit_expr: &IrExpr,
    core_body: &[IrStmt],
    fallback_while: Option<(&IrExpr, &[IrStmt])>,
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    thread_ret: Option<Type>,
    opts: CodegenOptions,
) -> bool {
    // 1. Collect all scalar vars modified in `core_body`, and ensure `core_body` is
    //    pure/straight-line (no calls, no early exits, no resizing, no nested loops).
    let mut modified_vars: HashSet<String> = HashSet::new();
    let mut accesses: Vec<AffineAccess<'_>> = Vec::new();
    if !analyze_hoistable_stmts(core_body, j_name, &mut modified_vars, &mut accesses) {
        return false;
    }
    if accesses.is_empty() {
        return false;
    }
    // `j` itself must not be modified in `core_body`.
    if modified_vars.contains(j_name) {
        return false;
    }
    // `limit_expr` must be pure & loop-invariant.
    if !is_pure_invariant(limit_expr, j_name, &modified_vars) {
        return false;
    }
    // Every offset expression in `accesses` must be pure & loop-invariant.
    for acc in &accesses {
        if let Some(off) = acc.offset_expr
            && !is_pure_invariant(off, j_name, &modified_vars)
        {
            return false;
        }
        // The list variable itself must not be reassigned in `core_body`.
        if modified_vars.contains(&acc.list_c_name) {
            return false;
        }
    }

    // 2. Deduplicate lists for `restrict` pointer bindings.
    let mut unique_lists: Vec<(String, bool, ListId)> = Vec::new();
    let mut seen_lists: HashSet<String> = HashSet::new();
    for acc in &accesses {
        if seen_lists.insert(acc.list_c_name.clone()) {
            unique_lists.push((acc.list_c_name.clone(), acc.list_is_mut_param, acc.list_id));
        }
    }

    let loop_id = *temp_counter;
    *temp_counter += 1;
    let pad = "    ".repeat(indent);
    let pad1 = "    ".repeat(indent + 1);
    let pad2 = "    ".repeat(indent + 2);
    let restrict_kw = if opts.emit_restrict { "restrict " } else { "" };

    let lim_var = format!("__noor_lim_{loop_id}");
    let limit_c = emit_expr(limit_expr, program);

    emitln!(out, "{pad}{{");
    if let Some(start) = start_expr {
        let start_c = emit_expr(start, program);
        emitln!(out, "{pad1}long long {j_name} = {start_c};");
    }
    emitln!(out, "{pad1}long long {lim_var} = {limit_c};");

    // Emit pre-loop invariant offset temps and build the mathematically airtight range check.
    let mut checks: Vec<String> = vec![format!("{j_name} >= 0LL"), format!("{j_name} < {lim_var}")];
    let mut seen_checks: HashSet<(String, Option<String>)> = HashSet::new();
    for (idx, acc) in accesses.iter().enumerate() {
        let len_expr = if acc.list_is_mut_param {
            if is_cached_slice(&acc.list_c_name) {
                format!("{}__len", acc.list_c_name)
            } else {
                format!("{}->len", acc.list_c_name)
            }
        } else {
            format!("{}.len", acc.list_c_name)
        };
        let off_c = acc.offset_expr.map(|e| emit_expr(e, program));
        if !seen_checks.insert((acc.list_c_name.clone(), off_c.clone())) {
            continue;
        }
        if let Some(off_str) = off_c {
            let off_var = format!("__noor_off_{loop_id}_{idx}");
            emitln!(out, "{pad1}long long {off_var} = {off_str};");
            checks.push(format!("{off_var} >= 0LL"));
            checks.push(format!(
                "((unsigned long long){off_var} + (unsigned long long)({lim_var} - 1LL)) < (unsigned long long){len_expr}"
            ));
        } else {
            checks.push(format!(
                "(unsigned long long)({lim_var} - 1LL) < (unsigned long long){len_expr}"
            ));
        }
    }

    emitln!(out, "{pad1}if (NOOR_LIKELY({})) {{", checks.join(" && "));

    // Bind `restrict` data pointers for each unique list.
    let mut fast_map: HashMap<String, String> = HashMap::new();
    for (idx, (l_name, is_mut_param, lid)) in unique_lists.iter().enumerate() {
        let elem_c = c_type(program.lists[lid.0].elem_ty, program);
        let fast_var = format!("__noor_fast_{loop_id}_{idx}");
        let data_expr = if let Some(existing) = fast_list_ptr(l_name) {
            existing
        } else if *is_mut_param {
            if is_cached_slice(l_name) {
                format!("{l_name}__data")
            } else {
                format!("{l_name}->data")
            }
        } else {
            format!("{l_name}.data")
        };
        emitln!(
            out,
            "{pad2}{elem_c} *{restrict_kw}{fast_var} = {data_expr};"
        );
        fast_map.insert(l_name.clone(), fast_var);
    }

    // Fast path loop: clean signed induction, zero inner bounds checks.
    emitln!(
        out,
        "{pad2}for (; {j_name} < {lim_var}; {j_name}++) {{"
    );
    {
        let _guard = enter_fast_lists(fast_map);
        emit_block_with_thread_ret(
            out,
            core_body,
            indent + 3,
            program,
            temp_counter,
            thread_ret,
            opts,
        );
    }
    emitln!(out, "{pad2}}}");

    // Exact checked fallback path.
    emitln!(out, "{pad1}}} else {{");
    if let Some((orig_cond, orig_body)) = fallback_while {
        let cond_c = strip_outer_parens(&emit_expr(orig_cond, program)).to_string();
        emitln!(out, "{pad2}while ({cond_c}) {{");
        emit_block_with_thread_ret(
            out,
            orig_body,
            indent + 3,
            program,
            temp_counter,
            thread_ret,
            opts,
        );
        emitln!(out, "{pad2}}}");
    } else {
        emitln!(
            out,
            "{pad2}for (; {j_name} < {lim_var}; {j_name}++) {{"
        );
        emit_block_with_thread_ret(
            out,
            core_body,
            indent + 3,
            program,
            temp_counter,
            thread_ret,
            opts,
        );
        emitln!(out, "{pad2}}}");
    }
    emitln!(out, "{pad1}}}");
    emitln!(out, "{pad}}}");
    true
}

fn analyze_hoistable_stmts<'a>(
    stmts: &'a [IrStmt],
    j_name: &str,
    modified_vars: &mut HashSet<String>,
    accesses: &mut Vec<AffineAccess<'a>>,
) -> bool {
    for stmt in stmts {
        match stmt {
            IrStmt::Let {
                c_name,
                value,
                drop_flags,
                ..
            } => {
                if !drop_flags.is_empty() {
                    return false;
                }
                modified_vars.insert(c_name.clone());
                if !analyze_hoistable_expr(value, j_name, accesses) {
                    return false;
                }
            }
            IrStmt::Assign {
                target,
                value,
                drop_old,
                ..
            } => {
                if *drop_old {
                    return false;
                }
                match &target.kind {
                    IrExprKind::Var { c_name, .. } => {
                        modified_vars.insert(c_name.clone());
                    }
                    IrExprKind::Index { .. } => {
                        if !analyze_hoistable_expr(target, j_name, accesses) {
                            return false;
                        }
                    }
                    _ => return false,
                }
                if !analyze_hoistable_expr(value, j_name, accesses) {
                    return false;
                }
            }
            IrStmt::Line(_) => {}
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                if !analyze_hoistable_expr(cond, j_name, accesses) {
                    return false;
                }
                if !analyze_hoistable_stmts(then_body, j_name, modified_vars, accesses) {
                    return false;
                }
                if let Some(eb) = else_body
                    && !analyze_hoistable_stmts(eb, j_name, modified_vars, accesses)
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn analyze_hoistable_expr<'a>(
    expr: &'a IrExpr,
    j_name: &str,
    accesses: &mut Vec<AffineAccess<'a>>,
) -> bool {
    match &expr.kind {
        IrExprKind::Int(_)
        | IrExprKind::Float(_)
        | IrExprKind::Bool(_)
        | IrExprKind::Var { .. } => true,
        IrExprKind::Unary { expr: inner, .. } | IrExprKind::Cast { expr: inner, .. } => {
            analyze_hoistable_expr(inner, j_name, accesses)
        }
        IrExprKind::Binary { left, right, .. } => {
            analyze_hoistable_expr(left, j_name, accesses)
                && analyze_hoistable_expr(right, j_name, accesses)
        }
        IrExprKind::Index { base, index } => {
            let Type::List(lid) = base.ty else {
                return false;
            };
            let IrExprKind::Var {
                c_name,
                is_mut_param,
            } = &base.kind
            else {
                return false;
            };
            // Match `j` or `base_off + j` or `j + base_off`.
            let offset_expr = match &index.kind {
                IrExprKind::Var {
                    c_name: idx_name,
                    is_mut_param: false,
                } if idx_name == j_name => None,
                IrExprKind::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                } => {
                    if matches!(
                        &right.kind,
                        IrExprKind::Var {
                            c_name: idx_name,
                            is_mut_param: false,
                        } if idx_name == j_name
                    ) {
                        Some(left.as_ref())
                    } else if matches!(
                        &left.kind,
                        IrExprKind::Var {
                            c_name: idx_name,
                            is_mut_param: false,
                        } if idx_name == j_name
                    ) {
                        Some(right.as_ref())
                    } else {
                        return false;
                    }
                }
                _ => return false,
            };
            accesses.push(AffineAccess {
                list_c_name: c_name.clone(),
                list_is_mut_param: *is_mut_param,
                list_id: lid,
                offset_expr,
            });
            true
        }
        _ => false,
    }
}

fn is_pure_invariant(expr: &IrExpr, j_name: &str, modified_vars: &HashSet<String>) -> bool {
    match &expr.kind {
        IrExprKind::Int(_) | IrExprKind::Float(_) | IrExprKind::Bool(_) => true,
        IrExprKind::Var { c_name, .. } => c_name != j_name && !modified_vars.contains(c_name),
        IrExprKind::Unary { expr: inner, .. } | IrExprKind::Cast { expr: inner, .. } => {
            is_pure_invariant(inner, j_name, modified_vars)
        }
        IrExprKind::Binary { left, right, .. } => {
            is_pure_invariant(left, j_name, modified_vars)
                && is_pure_invariant(right, j_name, modified_vars)
        }
        _ => false,
    }
}
