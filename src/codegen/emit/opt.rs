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
    split_view_cbs: HashSet<usize>,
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
            IrStmt::Return { value: Some((e, _)), .. } => walk_expr(e, used, excluded),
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

pub(in crate::codegen) struct SplitViewCbsGuard {
    prev: HashSet<usize>,
}

impl Drop for SplitViewCbsGuard {
    fn drop(&mut self) {
        FAST_CTX.with(|ctx| {
            ctx.borrow_mut().split_view_cbs = std::mem::take(&mut self.prev);
        });
    }
}

pub(in crate::codegen) fn enter_split_view_cbs(cbs: HashSet<usize>) -> SplitViewCbsGuard {
    let prev = FAST_CTX.with(|ctx| std::mem::replace(&mut ctx.borrow_mut().split_view_cbs, cbs));
    SplitViewCbsGuard { prev }
}

pub(in crate::codegen) fn is_split_view_cb(cb_id: usize) -> bool {
    FAST_CTX.with(|ctx| ctx.borrow().split_view_cbs.contains(&cb_id))
}

/// Identifies lifted `List.with_split_mut` callbacks whose two `mut List<T>` parameters
/// (`left` and `right`) can never be resized or replaced, enabling zero-copy,
/// zero-allocation stack sub-slice views instead of heap-allocating and copying both halves.
pub(in crate::codegen) fn compute_non_resizing_split_callbacks(
    program: &IrProgram,
    non_resizing: &HashMap<String, HashSet<String>>,
) -> HashSet<usize> {
    let mut fn_param_info: FnParamInfo<'_> = HashMap::new();
    for func in &program.functions {
        if func.is_async {
            continue;
        }
        let mut pinfo = Vec::with_capacity(func.params.len());
        for p in &func.params {
            match p {
                IrParam::Value {
                    c_name, mode, ty, ..
                } => pinfo.push(Some((c_name.as_str(), *mode, *ty))),
                IrParam::Callback { .. } => pinfo.push(None),
            }
        }
        fn_param_info.insert(func.c_name.as_str(), pinfo);
    }

    let mut result = HashSet::new();
    for cb in &program.callbacks {
        if cb.params.len() != 2 {
            continue;
        }
        let (
            IrParam::Value {
                c_name: p0,
                mode: ParamMode::Mut,
                ty: Type::List(_),
                ..
            },
            IrParam::Value {
                c_name: p1,
                mode: ParamMode::Mut,
                ty: Type::List(_),
                ..
            },
        ) = (&cb.params[0], &cb.params[1])
        else {
            continue;
        };
        if !param_may_resize_in_stmts(&cb.body, p0, &fn_param_info, non_resizing)
            && !param_may_resize_in_stmts(&cb.body, p1, &fn_param_info, non_resizing)
        {
            result.insert(cb.id);
        }
    }
    result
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

#[derive(Clone)]
struct AffineExpr<'a> {
    /// Sum of loop-invariant `(expr, scale)` terms.
    base_terms: Vec<(&'a IrExpr, i64)>,
    /// Multiplicative stride applied to `(j >> shift_r)`. `0` if independent of `j`.
    stride: i64,
    /// Non-negative right shift applied to `j` (in `0..64`).
    shift_r: u32,
    /// Constant displacement added after `base + (j >> shift_r) * stride`.
    const_disp: i64,
}

impl<'a> AffineExpr<'a> {
    fn constant(val: i64) -> Self {
        Self {
            base_terms: Vec::new(),
            stride: 0,
            shift_r: 0,
            const_disp: val,
        }
    }

    fn induction(shift_r: u32) -> Self {
        Self {
            base_terms: Vec::new(),
            stride: 1,
            shift_r,
            const_disp: 0,
        }
    }

    fn invariant(expr: &'a IrExpr) -> Self {
        Self {
            base_terms: vec![(expr, 1)],
            stride: 0,
            shift_r: 0,
            const_disp: 0,
        }
    }

    fn checked_neg(&self) -> Option<Self> {
        let mut base_terms = Vec::with_capacity(self.base_terms.len());
        for &(e, s) in &self.base_terms {
            base_terms.push((e, s.checked_neg()?));
        }
        Some(Self {
            base_terms,
            stride: self.stride.checked_neg()?,
            shift_r: self.shift_r,
            const_disp: self.const_disp.checked_neg()?,
        })
    }

    fn checked_scale(&self, k: i64) -> Option<Self> {
        if k == 0 {
            return Some(Self::constant(0));
        }
        let mut base_terms = Vec::with_capacity(self.base_terms.len());
        for &(e, s) in &self.base_terms {
            base_terms.push((e, s.checked_mul(k)?));
        }
        Some(Self {
            base_terms,
            stride: self.stride.checked_mul(k)?,
            shift_r: self.shift_r,
            const_disp: self.const_disp.checked_mul(k)?,
        })
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let const_disp = self.const_disp.checked_add(other.const_disp)?;
        let (stride, shift_r) = if self.stride == 0 {
            (other.stride, other.shift_r)
        } else if other.stride == 0 {
            (self.stride, self.shift_r)
        } else if self.shift_r == other.shift_r {
            (self.stride.checked_add(other.stride)?, self.shift_r)
        } else {
            return None;
        };
        let mut base_terms = Vec::with_capacity(self.base_terms.len() + other.base_terms.len());
        base_terms.extend_from_slice(&self.base_terms);
        base_terms.extend_from_slice(&other.base_terms);
        Some(Self {
            base_terms,
            stride,
            shift_r,
            const_disp,
        })
    }
}

struct AffineAccess<'a> {
    list_c_name: String,
    list_is_mut_param: bool,
    list_id: ListId,
    index: AffineExpr<'a>,
}

struct CoalescedCheck<'a> {
    list_c_name: String,
    list_is_mut_param: bool,
    base_terms: Vec<(&'a IrExpr, String, i64)>,
    stride: i64,
    shift_r: u32,
    d_min: i64,
    d_max: i64,
}

fn fmt_i64_c(n: i64) -> String {
    if n == i64::MIN {
        "(-9223372036854775807LL - 1LL)".to_string()
    } else {
        format!("{n}LL")
    }
}

fn int_bit_width(ty: Type) -> Option<u32> {
    match ty {
        Type::Int | Type::UInt64 => Some(64),
        Type::Int32 | Type::UInt32 => Some(32),
        Type::Int16 | Type::UInt16 => Some(16),
        Type::Int8 | Type::UInt8 => Some(8),
        _ => None,
    }
}

fn parse_const_int(expr: &IrExpr) -> Option<i64> {
    match &expr.kind {
        IrExprKind::Int(n) => Some(*n),
        IrExprKind::Unary {
            op: crate::ast::UnaryOp::Neg,
            expr: inner,
        } => parse_const_int(inner)?.checked_neg(),
        IrExprKind::Cast {
            expr: inner,
            target_ty,
        } if target_ty.is_int() && inner.ty.is_int() => {
            let val = parse_const_int(inner)?;
            match target_ty {
                Type::Int => Some(val),
                Type::Int32 => i32::try_from(val).ok().map(i64::from),
                Type::Int16 => i16::try_from(val).ok().map(i64::from),
                Type::Int8 => i8::try_from(val).ok().map(i64::from),
                Type::UInt64 => Some(val).filter(|&v| v >= 0),
                Type::UInt32 => u32::try_from(val).ok().map(i64::from),
                Type::UInt16 => u16::try_from(val).ok().map(i64::from),
                Type::UInt8 => u8::try_from(val).ok().map(i64::from),
                _ => None,
            }
        }
        _ => None,
    }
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
    // 1. Match `j < limit` or `j <= limit` where `j` is a local Int variable (`is_mut_param: false`).
    let (inclusive, left, limit_expr) = match &cond.kind {
        IrExprKind::Binary {
            op: BinaryOp::Lt,
            left,
            right,
        } => (false, left.as_ref(), right.as_ref()),
        IrExprKind::Binary {
            op: BinaryOp::Lte,
            left,
            right,
        } => (true, left.as_ref(), right.as_ref()),
        _ => return false,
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

    // 2. Match trailing `j += step` (where step is Int constant 1 or a loop-invariant Int expr).
    let Some(last) = body.last() else {
        return false;
    };
    if body.len() < 2 {
        return false;
    }
    let step_expr: Option<&IrExpr> = match last {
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
            value,
            ..
        } if c_name == j_name && value.ty == Type::Int => {
            if matches!(value.kind, IrExprKind::Int(1)) {
                None
            } else {
                Some(value)
            }
        }
        _ => return false,
    };

    let core_body = &body[..body.len() - 1];
    emit_hoisted_counted_loop(
        out,
        j_name,
        None,
        limit_expr,
        inclusive,
        step_expr,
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
        false,
        None,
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
    inclusive: bool,
    step_expr: Option<&IrExpr>,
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
    let mut reassigned_vars: HashSet<String> = HashSet::new();
    let mut affine_env: HashMap<String, AffineExpr<'_>> = HashMap::new();
    let mut accesses: Vec<AffineAccess<'_>> = Vec::new();
    if !analyze_hoistable_stmts(
        core_body,
        j_name,
        &mut modified_vars,
        &mut reassigned_vars,
        &mut affine_env,
        &mut accesses,
    ) {
        return false;
    }
    if accesses.is_empty() {
        return false;
    }
    // `j` itself must not be modified in `core_body`.
    if modified_vars.contains(j_name) {
        return false;
    }
    // `limit_expr` and optional `step_expr` must be pure & loop-invariant.
    if !is_pure_invariant(limit_expr, j_name, &modified_vars) {
        return false;
    }
    if let Some(st) = step_expr
        && !is_pure_invariant(st, j_name, &modified_vars)
    {
        return false;
    }
    // Every base term in `accesses` must be pure & loop-invariant with respect to the
    // complete set of variables modified anywhere in `core_body`.
    for acc in &accesses {
        for &(bt_expr, _) in &acc.index.base_terms {
            if !is_pure_invariant(bt_expr, j_name, &modified_vars) {
                return false;
            }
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

    // 3. Coalesce accesses that share `(list_c_name, base_terms, stride, shift_r)` into
    //    a single range check covering `[d_min, d_max]`.
    type CheckKey = (String, Vec<(String, i64)>, i64, u32);
    let mut check_groups: Vec<CoalescedCheck<'_>> = Vec::new();
    let mut check_index: HashMap<CheckKey, usize> = HashMap::new();
    for acc in &accesses {
        let base_terms: Vec<(&IrExpr, String, i64)> = acc
            .index
            .base_terms
            .iter()
            .map(|&(e, scale)| (e, emit_expr(e, program), scale))
            .collect();
        let key = (
            acc.list_c_name.clone(),
            base_terms
                .iter()
                .map(|(_, c, scale)| (c.clone(), *scale))
                .collect::<Vec<_>>(),
            acc.index.stride,
            acc.index.shift_r,
        );
        if let Some(&idx) = check_index.get(&key) {
            let group = &mut check_groups[idx];
            group.d_min = group.d_min.min(acc.index.const_disp);
            group.d_max = group.d_max.max(acc.index.const_disp);
        } else {
            let idx = check_groups.len();
            check_index.insert(key, idx);
            check_groups.push(CoalescedCheck {
                list_c_name: acc.list_c_name.clone(),
                list_is_mut_param: acc.list_is_mut_param,
                base_terms,
                stride: acc.index.stride,
                shift_r: acc.index.shift_r,
                d_min: acc.index.const_disp,
                d_max: acc.index.const_disp,
            });
        }
    }

    let loop_id = *temp_counter;
    *temp_counter += 1;
    let pad = "    ".repeat(indent);
    let pad1 = "    ".repeat(indent + 1);
    let pad2 = "    ".repeat(indent + 2);
    let pad3 = "    ".repeat(indent + 3);
    let restrict_kw = if opts.emit_restrict { "restrict " } else { "" };

    let lim_var = format!("__noor_lim_{loop_id}");
    let lim_excl_var = format!("__noor_lim_excl_{loop_id}");
    let step_var = format!("__noor_step_{loop_id}");
    let ok_var = format!("__noor_ok_{loop_id}");
    let limit_c = emit_expr(limit_expr, program);

    emitln!(out, "{pad}{{");
    if let Some(start) = start_expr {
        let start_c = emit_expr(start, program);
        emitln!(out, "{pad1}long long {j_name} = {start_c};");
    }
    emitln!(out, "{pad1}long long {lim_var} = {limit_c};");
    if let Some(st) = step_expr {
        let step_c = emit_expr(st, program);
        emitln!(out, "{pad1}long long {step_var} = {step_c};");
    }
    let cmp_op = if inclusive { "<=" } else { "<" };
    emitln!(out, "{pad1}if ({j_name} {cmp_op} {lim_var}) {{");
    emitln!(out, "{pad1}int {ok_var} = 0;");
    // Zero-iteration, non-negative, and overflow-safe induction guard.
    let exec_cond = match (inclusive, step_expr.is_some()) {
        (false, false) => format!("{j_name} >= 0LL && {j_name} < {lim_var}"),
        (true, false) => format!("{j_name} >= 0LL && {j_name} <= {lim_var} && {lim_var} < 9223372036854775807LL"),
        (false, true) => format!("{step_var} > 0LL && {j_name} >= 0LL && {j_name} < {lim_var} && {lim_var} <= 9223372036854775807LL - {step_var}"),
        (true, true) => format!("{step_var} > 0LL && {j_name} >= 0LL && {j_name} <= {lim_var} && {lim_var} < 9223372036854775807LL && {lim_var} <= 9223372036854775807LL - {step_var}"),
    };
    emitln!(out, "{pad1}if ({exec_cond}) {{");
    if inclusive {
        emitln!(out, "{pad2}long long {lim_excl_var} = {lim_var} + 1LL;");
    } else {
        emitln!(out, "{pad2}long long {lim_excl_var} = {lim_var};");
    }
    emitln!(out, "{pad2}{ok_var} = 1;");

    for (g_idx, group) in check_groups.iter().enumerate() {
        let len_expr = if group.list_is_mut_param {
            if is_cached_slice(&group.list_c_name) {
                format!("{}__len", group.list_c_name)
            } else {
                format!("{}->len", group.list_c_name)
            }
        } else {
            format!("{}.len", group.list_c_name)
        };
        let is_trivial_stride1 = group.base_terms.is_empty()
            && group.stride == 1
            && group.shift_r == 0
            && group.d_min == 0
            && group.d_max == 0;
        if is_trivial_stride1 {
            emitln!(
                out,
                "{pad2}if ({ok_var}) {ok_var} = ((unsigned long long)({lim_excl_var} - 1LL) < (unsigned long long){len_expr});"
            );
            continue;
        }
        emitln!(out, "{pad2}if ({ok_var}) {{");
        let base_var = format!("__noor_base_{loop_id}_{g_idx}");
        if group.base_terms.is_empty() {
            emitln!(out, "{pad3}long long {base_var} = 0LL;");
        } else if group.base_terms.len() == 1 && group.base_terms[0].2 == 1 {
            let expr_c = &group.base_terms[0].1;
            emitln!(out, "{pad3}long long {base_var} = {expr_c};");
        } else {
            emitln!(out, "{pad3}long long {base_var} = 0LL;");
            for (t_idx, (_, expr_c, scale)) in group.base_terms.iter().enumerate() {
                let term_var = format!("__noor_bt_{loop_id}_{g_idx}_{t_idx}");
                emitln!(out, "{pad3}long long {term_var} = {expr_c};");
                if *scale != 1 {
                    let scale_c = fmt_i64_c(*scale);
                    emitln!(
                        out,
                        "{pad3}if ({ok_var} && !noor_checked_mul_i64({term_var}, {scale_c}, &{term_var})) {ok_var} = 0;"
                    );
                }
                emitln!(
                    out,
                    "{pad3}if ({ok_var} && !noor_checked_add_i64({base_var}, {term_var}, &{base_var})) {ok_var} = 0;"
                );
            }
        }
        let stride_c = fmt_i64_c(group.stride);
        let d_min_c = fmt_i64_c(group.d_min);
        let d_max_c = fmt_i64_c(group.d_max);
        emitln!(
            out,
            "{pad3}if ({ok_var}) {ok_var} = noor_bce_range_ok({base_var}, {j_name}, {lim_excl_var}, {stride_c}, {}U, {d_min_c}, {d_max_c}, {len_expr});",
            group.shift_r
        );
        emitln!(out, "{pad2}}}");
    }
    emitln!(out, "{pad1}}}");

    emitln!(out, "{pad1}if (NOOR_LIKELY({ok_var})) {{");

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
    if step_expr.is_some() {
        emitln!(
            out,
            "{pad2}for (; {j_name} {cmp_op} {lim_var}; {j_name} += {step_var}) {{"
        );
    } else {
        emitln!(
            out,
            "{pad2}for (; {j_name} {cmp_op} {lim_var}; {j_name}++) {{"
        );
    }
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
    emitln!(out, "{pad1}}}");
    emitln!(out, "{pad}}}");
    true
}

fn analyze_hoistable_stmts<'a>(
    stmts: &'a [IrStmt],
    j_name: &str,
    modified_vars: &mut HashSet<String>,
    reassigned_vars: &mut HashSet<String>,
    affine_env: &mut HashMap<String, AffineExpr<'a>>,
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
                if !analyze_hoistable_expr(value, j_name, modified_vars, affine_env, accesses) {
                    return false;
                }
                if value.ty == Type::Int
                    && !reassigned_vars.contains(c_name)
                    && let Some(aff) = parse_affine_expr(value, j_name, modified_vars, affine_env)
                {
                    affine_env.insert(c_name.clone(), aff);
                } else {
                    affine_env.remove(c_name);
                }
                modified_vars.insert(c_name.clone());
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
                        reassigned_vars.insert(c_name.clone());
                        affine_env.remove(c_name);
                    }
                    IrExprKind::Index { .. } | IrExprKind::FieldAccess { .. } => {
                        let mut root = target;
                        while let IrExprKind::FieldAccess { base, .. } = &root.kind {
                            root = base;
                        }
                        match &root.kind {
                            IrExprKind::Var { c_name, .. } => {
                                modified_vars.insert(c_name.clone());
                                reassigned_vars.insert(c_name.clone());
                                affine_env.remove(c_name);
                            }
                            IrExprKind::Index { .. } => {
                                if !analyze_hoistable_expr(
                                    target,
                                    j_name,
                                    modified_vars,
                                    affine_env,
                                    accesses,
                                ) {
                                    return false;
                                }
                            }
                            _ => return false,
                        }
                    }
                    _ => return false,
                }
                if !analyze_hoistable_expr(value, j_name, modified_vars, affine_env, accesses) {
                    return false;
                }
            }
            IrStmt::Line(_) => {}
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                if !analyze_hoistable_expr(cond, j_name, modified_vars, affine_env, accesses) {
                    return false;
                }
                let mut then_env = affine_env.clone();
                if !analyze_hoistable_stmts(
                    then_body,
                    j_name,
                    modified_vars,
                    reassigned_vars,
                    &mut then_env,
                    accesses,
                ) {
                    return false;
                }
                if let Some(eb) = else_body {
                    let mut else_env = affine_env.clone();
                    if !analyze_hoistable_stmts(
                        eb,
                        j_name,
                        modified_vars,
                        reassigned_vars,
                        &mut else_env,
                        accesses,
                    ) {
                        return false;
                    }
                }
                affine_env.retain(|k, _| !reassigned_vars.contains(k));
            }
            _ => return false,
        }
    }
    true
}

fn analyze_hoistable_expr<'a>(
    expr: &'a IrExpr,
    j_name: &str,
    modified_vars: &HashSet<String>,
    affine_env: &HashMap<String, AffineExpr<'a>>,
    accesses: &mut Vec<AffineAccess<'a>>,
) -> bool {
    match &expr.kind {
        IrExprKind::Int(_)
        | IrExprKind::Float(_)
        | IrExprKind::Bool(_)
        | IrExprKind::Var { .. } => true,
        IrExprKind::Unary { expr: inner, .. } | IrExprKind::Cast { expr: inner, .. } => {
            analyze_hoistable_expr(inner, j_name, modified_vars, affine_env, accesses)
        }
        IrExprKind::FieldAccess { base, .. } => {
            analyze_hoistable_expr(base, j_name, modified_vars, affine_env, accesses)
        }
        IrExprKind::Call { c_callee, args } if is_pure_math_callee(c_callee) => {
            args.iter().all(|a| match a {
                IrCallArg::Value { mode: ParamMode::In, expr } => {
                    analyze_hoistable_expr(expr, j_name, modified_vars, affine_env, accesses)
                }
                _ => false,
            })
        }
        IrExprKind::Binary { left, right, .. } => {
            analyze_hoistable_expr(left, j_name, modified_vars, affine_env, accesses)
                && analyze_hoistable_expr(right, j_name, modified_vars, affine_env, accesses)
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
            let Some(affine_idx) = parse_affine_expr(index, j_name, modified_vars, affine_env)
            else {
                return false;
            };
            accesses.push(AffineAccess {
                list_c_name: c_name.clone(),
                list_is_mut_param: *is_mut_param,
                list_id: lid,
                index: affine_idx,
            });
            true
        }
        _ => false,
    }
}

fn parse_affine_expr<'a>(
    expr: &'a IrExpr,
    j_name: &str,
    modified_vars: &HashSet<String>,
    affine_env: &HashMap<String, AffineExpr<'a>>,
) -> Option<AffineExpr<'a>> {
    if expr.ty != Type::Int {
        return None;
    }
    if let Some(c) = parse_const_int(expr) {
        return Some(AffineExpr::constant(c));
    }
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } if c_name == j_name => Some(AffineExpr::induction(0)),
        IrExprKind::Var { c_name, .. } => {
            if let Some(aff) = affine_env.get(c_name) {
                return Some(aff.clone());
            }
            if !modified_vars.contains(c_name) {
                return Some(AffineExpr::invariant(expr));
            }
            None
        }
        IrExprKind::Unary {
            op: crate::ast::UnaryOp::Neg,
            expr: inner,
        } => parse_affine_expr(inner, j_name, modified_vars, affine_env)?.checked_neg(),
        IrExprKind::Cast {
            expr: inner,
            target_ty: Type::Int,
        } if inner.ty == Type::Int => {
            parse_affine_expr(inner, j_name, modified_vars, affine_env)
        }
        IrExprKind::Binary { op, left, right } => match op {
            BinaryOp::Add => {
                let l = parse_affine_expr(left, j_name, modified_vars, affine_env)?;
                let r = parse_affine_expr(right, j_name, modified_vars, affine_env)?;
                l.checked_add(&r)
            }
            BinaryOp::Sub => {
                let l = parse_affine_expr(left, j_name, modified_vars, affine_env)?;
                let r = parse_affine_expr(right, j_name, modified_vars, affine_env)?.checked_neg()?;
                l.checked_add(&r)
            }
            BinaryOp::Mul => {
                if let Some(k) = parse_const_int(right) {
                    parse_affine_expr(left, j_name, modified_vars, affine_env)?.checked_scale(k)
                } else if let Some(k) = parse_const_int(left) {
                    parse_affine_expr(right, j_name, modified_vars, affine_env)?.checked_scale(k)
                } else if is_pure_invariant(expr, j_name, modified_vars) {
                    Some(AffineExpr::invariant(expr))
                } else {
                    None
                }
            }
            BinaryOp::Shr => {
                let sh = parse_const_int(right)?;
                if !(0..64).contains(&sh) {
                    return None;
                }
                let lhs = parse_affine_expr(left, j_name, modified_vars, affine_env)?;
                if lhs.base_terms.is_empty() && lhs.const_disp == 0 && lhs.stride == 1 {
                    let total_sh = lhs.shift_r.checked_add(sh as u32)?;
                    if total_sh < 64 {
                        return Some(AffineExpr::induction(total_sh));
                    }
                    return None;
                }
                if is_pure_invariant(expr, j_name, modified_vars) {
                    return Some(AffineExpr::invariant(expr));
                }
                None
            }
            _ => {
                if is_pure_invariant(expr, j_name, modified_vars) {
                    Some(AffineExpr::invariant(expr))
                } else {
                    None
                }
            }
        },
        _ => None,
    }
}

fn is_pure_invariant(expr: &IrExpr, j_name: &str, modified_vars: &HashSet<String>) -> bool {
    match &expr.kind {
        IrExprKind::Int(_) | IrExprKind::Float(_) | IrExprKind::Bool(_) => true,
        IrExprKind::Var { c_name, .. } => c_name != j_name && !modified_vars.contains(c_name),
        IrExprKind::Unary { expr: inner, .. } | IrExprKind::Cast { expr: inner, .. } => {
            is_pure_invariant(inner, j_name, modified_vars)
        }
        IrExprKind::Binary { op, left, right } => {
            if !is_pure_invariant(left, j_name, modified_vars)
                || !is_pure_invariant(right, j_name, modified_vars)
            {
                return false;
            }
            match op {
                BinaryOp::Div | BinaryOp::Mod => false,
                BinaryOp::Shl | BinaryOp::Shr => {
                    let bits = int_bit_width(left.ty);
                    bits.is_some_and(|bw| {
                        parse_const_int(right).is_some_and(|c| c >= 0 && (c as u64) < (bw as u64))
                    })
                }
                _ => true,
            }
        }
        _ => false,
    }
}


fn is_pure_math_callee(c_callee: &str) -> bool {
    const PURE_SUFFIXES: &[&str] = &[
        "_sqrt", "_floor", "_ceil", "_round", "_trunc", "_abs", "_fabs",
        "_sin", "_cos", "_tan", "_asin", "_acos", "_atan", "_atan2",
        "_exp", "_log", "_log2", "_log10", "_pow", "_hypot", "_min", "_max",
        "_abs_int", "_min_int", "_max_int", "_clamp_int",
    ];
    (c_callee.starts_with("noor___noor_m") || c_callee.starts_with("noor_math_"))
        && PURE_SUFFIXES.iter().any(|suf| c_callee.ends_with(suf))
}
