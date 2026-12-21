use std::collections::HashSet;

use super::{IrCallArg, IrExpr, IrExprKind, IrProgram, IrStmt};
use crate::ast::ParamMode;
use crate::typecheck::{EnumId, StructId, Type};

pub fn verify(program: &IrProgram) -> Result<(), String> {
    for f in &program.functions {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &f.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&f.body, program, &mut declared_flags, f.is_async, &f.name)?;
    }
    for cb in &program.callbacks {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &cb.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&cb.body, program, &mut declared_flags, false, &cb.fn_c_name)?;
    }
    for th in &program.lifted_threads {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &th.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&th.body, program, &mut declared_flags, false, &th.fn_c_name)?;
    }
    for sp in &program.lifted_scope_spawns {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &sp.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&sp.body, program, &mut declared_flags, false, &sp.fn_c_name)?;
    }
    for cl in &program.lifted_closures {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &cl.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&cl.body, program, &mut declared_flags, false, &cl.fn_c_name)?;
    }
    Ok(())
}

/// Returns true if values of `ty` own resources that must be dropped or moved.
pub fn type_needs_drop(ty: Type, program: &IrProgram) -> bool {
    let mut visited_structs = HashSet::new();
    let mut visited_enums = HashSet::new();
    type_needs_drop_rec(ty, program, &mut visited_structs, &mut visited_enums)
}

fn type_needs_drop_rec(
    ty: Type,
    program: &IrProgram,
    visited_structs: &mut HashSet<StructId>,
    visited_enums: &mut HashSet<EnumId>,
) -> bool {
    match ty {
        Type::String
        | Type::Arena
        | Type::File
        | Type::List(_)
        | Type::Map(_)
        | Type::Pool(_)
        | Type::Shared(_)
        | Type::Weak(_)
        | Type::Mutex(_)
        | Type::RwLock(_)
        | Type::Thread(_)
        | Type::Channel(_)
        | Type::Sender(_)
        | Type::Receiver(_)
        | Type::Future(_)
        | Type::BoxDynTrait(_)
        | Type::BoxClosure(_) => true,
        Type::Struct(id) => {
            if !visited_structs.insert(id) {
                return false;
            }
            program
                .structs
                .get(id.0)
                .map(|s| {
                    s.fields.iter().any(|f| {
                        let fty = &f.ty;
                        type_needs_drop_rec(*fty, program, visited_structs, visited_enums)
                    })
                })
                .unwrap_or(false)
        }
        Type::Enum(id) => {
            if !visited_enums.insert(id) {
                return false;
            }
            program
                .enums
                .get(id.0)
                .map(|e| {
                    e.variants.iter().any(|v| {
                        v.fields.iter().any(|fty| {
                            type_needs_drop_rec(*fty, program, visited_structs, visited_enums)
                        })
                    })
                })
                .unwrap_or(false)
        }
        Type::Int
        | Type::Int32
        | Type::Int16
        | Type::Int8
        | Type::UInt64
        | Type::UInt32
        | Type::UInt16
        | Type::UInt8
        | Type::Float
        | Type::Float32
        | Type::Bool
        | Type::Span
        | Type::ArenaRef(_)
        | Type::Handle(_)
        | Type::Ptr
        | Type::AtomicInt
        | Type::AtomicBool
        | Type::DynTrait(_)
        | Type::Void => false,
    }
}

fn verify_type(ty: Type, program: &IrProgram, ctx: &str) -> Result<(), String> {
    let ok = match ty {
        Type::Struct(id) => id.0 < program.structs.len(),
        Type::Enum(id) => id.0 < program.enums.len(),
        Type::List(id) => id.0 < program.lists.len(),
        Type::ArenaRef(id) => id.0 < program.arena_refs.len(),
        Type::Map(id) => id.0 < program.maps.len(),
        Type::Handle(id) => id.0 < program.handles.len(),
        Type::Pool(id) => id.0 < program.pools.len(),
        Type::Shared(id) => id.0 < program.shares.len(),
        Type::Weak(id) => id.0 < program.weaks.len(),
        Type::Mutex(id) => id.0 < program.mutexes.len(),
        Type::RwLock(id) => id.0 < program.rwlocks.len(),
        Type::Thread(id) => id.0 < program.threads.len(),
        Type::Channel(id) => id.0 < program.channels.len(),
        Type::Sender(id) => id.0 < program.senders.len(),
        Type::Receiver(id) => id.0 < program.receivers.len(),
        Type::Future(id) => id.0 < program.futures.len(),
        Type::DynTrait(id) | Type::BoxDynTrait(id) => id.0 < program.dyn_traits.len(),
        Type::BoxClosure(id) => id.0 < program.box_closures.len(),
        Type::Int
        | Type::Int32
        | Type::Int16
        | Type::Int8
        | Type::UInt64
        | Type::UInt32
        | Type::UInt16
        | Type::UInt8
        | Type::Float
        | Type::Float32
        | Type::Bool
        | Type::String
        | Type::Span
        | Type::Arena
        | Type::Ptr
        | Type::File
        | Type::AtomicInt
        | Type::AtomicBool
        | Type::Void => true,
    };
    if !ok {
        return Err(format!(
            "IR verification failed in '{ctx}': invalid type id {ty:?}"
        ));
    }
    Ok(())
}

fn drop_place_key(local_c_name: &str, path: &[String]) -> String {
    if path.is_empty() {
        local_c_name.to_string()
    } else {
        format!("{local_c_name}.{}", path.join("."))
    }
}

/// Collects all drop-flag names and owned local `c_name`s that are dropped or consumed
/// anywhere within `stmts` (recursing into nested blocks, branches, and return drops).
fn collect_accounted_in_stmts(
    stmts: &[IrStmt],
    dropped_or_moved: &mut HashSet<String>,
    checked_flags: &mut HashSet<String>,
    touched_flags: &mut HashSet<String>,
) {
    for stmt in stmts {
        match stmt {
            IrStmt::DropDirect { local_c_name, .. } => {
                dropped_or_moved.insert(local_c_name.clone());
            }
            IrStmt::DropIfFlag {
                flag_name,
                local_c_name,
                ..
            } => {
                checked_flags.insert(flag_name.clone());
                touched_flags.insert(flag_name.clone());
                dropped_or_moved.insert(local_c_name.clone());
            }
            IrStmt::SetDropFlag { flag_name, .. } => {
                touched_flags.insert(flag_name.clone());
            }
            IrStmt::DropTemp { expr } => {
                collect_consumed_expr(expr, dropped_or_moved);
            }
            IrStmt::Let { value, .. } => {
                collect_consumed_expr(value, dropped_or_moved);
            }
            IrStmt::Assign { target, value, .. } => {
                collect_nested_moves_in_expr(target, dropped_or_moved);
                collect_consumed_expr(value, dropped_or_moved);
            }
            IrStmt::Return { value, drops } => {
                if let Some((e, _)) = value {
                    collect_consumed_expr(e, dropped_or_moved);
                }
                collect_accounted_in_stmts(drops, dropped_or_moved, checked_flags, touched_flags);
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_nested_moves_in_expr(cond, dropped_or_moved);
                collect_accounted_in_stmts(
                    then_body,
                    dropped_or_moved,
                    checked_flags,
                    touched_flags,
                );
                if let Some(eb) = else_body {
                    collect_accounted_in_stmts(eb, dropped_or_moved, checked_flags, touched_flags);
                }
            }
            IrStmt::While { cond, body } => {
                collect_nested_moves_in_expr(cond, dropped_or_moved);
                collect_accounted_in_stmts(body, dropped_or_moved, checked_flags, touched_flags);
            }
            IrStmt::For { iter, body, .. } => {
                collect_nested_moves_in_expr(iter, dropped_or_moved);
                collect_accounted_in_stmts(body, dropped_or_moved, checked_flags, touched_flags);
            }
            IrStmt::ForRange {
                start, end, body, ..
            } => {
                collect_nested_moves_in_expr(start, dropped_or_moved);
                collect_nested_moves_in_expr(end, dropped_or_moved);
                collect_accounted_in_stmts(body, dropped_or_moved, checked_flags, touched_flags);
            }
            IrStmt::Match {
                expr,
                move_scrutinee,
                arms,
                ..
            } => {
                if *move_scrutinee || arms.iter().any(|a| pattern_has_binding(&a.pattern)) {
                    collect_consumed_expr(expr, dropped_or_moved);
                } else {
                    collect_nested_moves_in_expr(expr, dropped_or_moved);
                }
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        collect_nested_moves_in_expr(g, dropped_or_moved);
                    }
                    collect_accounted_in_stmts(
                        &arm.body,
                        dropped_or_moved,
                        checked_flags,
                        touched_flags,
                    );
                }
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                collect_accounted_in_stmts(body, dropped_or_moved, checked_flags, touched_flags);
            }
            IrStmt::AsyncScopeSpawn { .. } => {}
            IrStmt::Expr(expr) => {
                collect_nested_moves_in_expr(expr, dropped_or_moved);
            }
            IrStmt::SyncScopeSpawn { .. }
            | IrStmt::SyncScopeJoin { .. }
            | IrStmt::AsyncScopeJoin { .. }
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::Line(_) => {}
        }
    }
}

fn pattern_has_binding(pat: &super::IrPattern) -> bool {
    match pat {
        super::IrPattern::Binding { .. } => true,
        super::IrPattern::Variant { bindings, .. } => !bindings.is_empty(),
        super::IrPattern::Or(pats) => pats.iter().any(pattern_has_binding),
        _ => false,
    }
}

fn collect_consumed_expr(expr: &IrExpr, consumed: &mut HashSet<String>) {
    if let Some(root) = expr_root_var(expr) {
        consumed.insert(root);
    }
    collect_nested_moves_in_expr(expr, consumed);
}

fn expr_root_var(expr: &IrExpr) -> Option<String> {
    match &expr.kind {
        IrExprKind::Var { c_name, .. } => Some(c_name.clone()),
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::EnumVariantField { expr: base, .. } => expr_root_var(base),
        _ => None,
    }
}

/// Walks an expression tree in a non-consuming (borrow) context and records only
/// sub-expressions that appear in move/consuming positions.
fn collect_nested_moves_in_expr(expr: &IrExpr, consumed: &mut HashSet<String>) {
    let _ = super::visit::find_in_expr(expr, &mut |node| {
        match &node.kind {
            IrExprKind::Call { args, .. }
            | IrExprKind::CallbackCall { args, .. }
            | IrExprKind::DynMethodCall { args, .. }
            | IrExprKind::ClosureCall { args, .. } => {
                for a in args {
                    if let IrCallArg::Value {
                        mode: ParamMode::Move,
                        expr,
                    } = a
                        && let Some(root) = expr_root_var(expr)
                    {
                        consumed.insert(root);
                    }
                }
            }
            IrExprKind::StructLit { fields, .. } => {
                for f in fields {
                    if let Some(root) = expr_root_var(&f.value) {
                        consumed.insert(root);
                    }
                }
            }
            IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
                for v in fields {
                    if let Some(root) = expr_root_var(v) {
                        consumed.insert(root);
                    }
                }
            }
            IrExprKind::ListPush { item, .. } => {
                if let Some(root) = expr_root_var(item) {
                    consumed.insert(root);
                }
            }
            IrExprKind::MapInsert { key, val, .. }
            | IrExprKind::MapUpsert { key, default_val: val, .. } => {
                if let Some(root) = expr_root_var(key) {
                    consumed.insert(root);
                }
                if let Some(root) = expr_root_var(val) {
                    consumed.insert(root);
                }
            }
            IrExprKind::PoolInsert { val, .. }
            | IrExprKind::SharedNew { val, .. }
            | IrExprKind::MutexNew { val, .. }
            | IrExprKind::RwLockNew { val, .. }
            | IrExprKind::ChannelSend { val, .. }
            | IrExprKind::SenderSend { val, .. }
            | IrExprKind::BoxDynNew { expr: val, .. } => {
                if let Some(root) = expr_root_var(val) {
                    consumed.insert(root);
                }
            }
            IrExprKind::SpawnThread { captures, .. }
            | IrExprKind::ClosureNew { captures, .. } => {
                for c in captures {
                    if let Some(root) = expr_root_var(&c.value) {
                        consumed.insert(root);
                    }
                }
            }
            IrExprKind::ThreadJoin { thread } => {
                if let Some(root) = expr_root_var(thread) {
                    consumed.insert(root);
                }
            }
            IrExprKind::Await { future, .. }
            | IrExprKind::BlockOn { future, .. }
            | IrExprKind::SpawnTask { future, .. } => {
                if let Some(root) = expr_root_var(future) {
                    consumed.insert(root);
                }
            }
            IrExprKind::JoinFutures { f1, f2, .. }
            | IrExprKind::SelectFutures { f1, f2, .. } => {
                if let Some(root) = expr_root_var(f1) {
                    consumed.insert(root);
                }
                if let Some(root) = expr_root_var(f2) {
                    consumed.insert(root);
                }
            }
            _ => {}
        }
        None::<()>
    });
}

fn verify_stmts(
    stmts: &[IrStmt],
    program: &IrProgram,
    declared_flags: &mut HashSet<String>,
    is_async: bool,
    ctx: &str,
) -> Result<(), String> {
    let mut owned_lets: Vec<(String, Vec<String>)> = Vec::new();
    let mut direct_dropped: HashSet<String> = HashSet::new();

    for stmt in stmts {
        match stmt {
            IrStmt::Line(_) | IrStmt::Break | IrStmt::Continue => {}
            IrStmt::Let {
                c_name,
                ty,
                value,
                drop_flags,
                ..
            } => {
                verify_type(*ty, program, ctx)?;
                verify_expr(value, program, ctx)?;
                direct_dropped.remove(c_name);
                let mut fnames = Vec::new();
                for (_, fname) in drop_flags {
                    declared_flags.insert(fname.clone());
                    fnames.push(fname.clone());
                }
                if type_needs_drop(*ty, program) {
                    owned_lets.push((c_name.clone(), fnames));
                }
            }
            IrStmt::Assign { target, value, .. } => {
                verify_expr(target, program, ctx)?;
                verify_expr(value, program, ctx)?;
                if let Some(root) = expr_root_var(target) {
                    direct_dropped.retain(|k| k != &root && !k.starts_with(&format!("{root}.")));
                }
            }
            IrStmt::SetDropFlag { flag_name, .. } | IrStmt::DropIfFlag { flag_name, .. } => {
                if !declared_flags.contains(flag_name) {
                    return Err(format!(
                        "IR verification failed in '{ctx}': undeclared drop flag '{flag_name}'"
                    ));
                }
                if let IrStmt::DropIfFlag { ty, .. } = stmt {
                    verify_type(*ty, program, ctx)?;
                }
            }
            IrStmt::DropDirect {
                local_c_name,
                path,
                ty,
            } => {
                verify_type(*ty, program, ctx)?;
                let key = drop_place_key(local_c_name, path);
                if !direct_dropped.insert(key.clone()) {
                    return Err(format!(
                        "IR verification failed in '{ctx}': duplicate DropDirect on '{key}'"
                    ));
                }
            }
            IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => {
                verify_expr(expr, program, ctx)?;
            }
            IrStmt::Return { value, drops } => {
                if let Some((e, ty)) = value {
                    verify_type(*ty, program, ctx)?;
                    verify_expr(e, program, ctx)?;
                }
                verify_stmts(drops, program, declared_flags, is_async, ctx)?;
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                verify_expr(cond, program, ctx)?;
                verify_stmts(then_body, program, declared_flags, is_async, ctx)?;
                if let Some(eb) = else_body {
                    verify_stmts(eb, program, declared_flags, is_async, ctx)?;
                }
            }
            IrStmt::While { cond, body } => {
                verify_expr(cond, program, ctx)?;
                verify_stmts(body, program, declared_flags, is_async, ctx)?;
            }
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => {
                verify_type(*elem_ty, program, ctx)?;
                verify_expr(iter, program, ctx)?;
                verify_stmts(body, program, declared_flags, is_async, ctx)?;
            }
            IrStmt::ForRange {
                start,
                end,
                body,
                ..
            } => {
                verify_expr(start, program, ctx)?;
                verify_expr(end, program, ctx)?;
                verify_stmts(body, program, declared_flags, is_async, ctx)?;
            }
            IrStmt::Match {
                expr,
                scrutinee_ty,
                arms,
                ..
            } => {
                verify_type(*scrutinee_ty, program, ctx)?;
                verify_expr(expr, program, ctx)?;
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        verify_expr(g, program, ctx)?;
                    }
                    for (_, fname) in &arm.arm_drop_flags {
                        declared_flags.insert(fname.clone());
                    }
                    verify_stmts(&arm.body, program, declared_flags, is_async, ctx)?;
                }
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                verify_stmts(body, program, declared_flags, is_async, ctx)?;
            }
            IrStmt::SyncScopeSpawn { lifted_id, .. } => {
                if *lifted_id >= program.lifted_scope_spawns.len() {
                    return Err(format!(
                        "IR verify ({ctx}): invalid scope spawn id {lifted_id}"
                    ));
                }
            }
            IrStmt::AsyncScopeSpawn { future_id, .. } => {
                if future_id.0 >= program.futures.len() {
                    return Err(format!(
                        "IR verify ({ctx}): invalid async scope future id {}",
                        future_id.0
                    ));
                }
            }
            IrStmt::SyncScopeJoin { .. } | IrStmt::AsyncScopeJoin { .. } => {}
        }
    }

    // Ownership & drop completeness audit for owned locals declared in this block.
    if !owned_lets.is_empty() {
        let mut dropped_or_moved = HashSet::new();
        let mut checked_flags = HashSet::new();
        let mut touched_flags = HashSet::new();
        collect_accounted_in_stmts(
            stmts,
            &mut dropped_or_moved,
            &mut checked_flags,
            &mut touched_flags,
        );
        for (c_name, fnames) in &owned_lets {
            if fnames.is_empty() {
                if !dropped_or_moved.contains(c_name) {
                    return Err(format!(
                        "IR verification failed in '{ctx}': owned local '{c_name}' is neither dropped nor moved in its scope (potential leak)"
                    ));
                }
            } else if !is_async {
                for fname in fnames {
                    if !checked_flags.contains(fname) {
                        return Err(format!(
                            "IR verification failed in '{ctx}': drop flag '{fname}' for owned local '{c_name}' is never checked by DropIfFlag"
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}

fn verify_expr(expr: &IrExpr, program: &IrProgram, ctx: &str) -> Result<(), String> {
    verify_type(expr.ty, program, ctx)?;
    match &expr.kind {
        IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
            for a in args {
                match a {
                    IrCallArg::Value { expr, .. } => verify_expr(expr, program, ctx)?,
                    IrCallArg::CallbackLiteral { cb_id, .. } => {
                        if *cb_id >= program.callbacks.len() {
                            return Err(format!(
                                "IR verification failed in '{ctx}': invalid callback id {cb_id}"
                            ));
                        }
                    }
                    IrCallArg::CallbackParam { .. } => {}
                }
            }
        }
        IrExprKind::SpawnThread { lifted_id, .. } => {
            if *lifted_id >= program.lifted_threads.len() {
                return Err(format!(
                    "IR verification failed in '{ctx}': invalid thread id {lifted_id}"
                ));
            }
        }
        IrExprKind::ClosureNew { lifted_id, .. } => {
            if *lifted_id >= program.lifted_closures.len() {
                return Err(format!(
                    "IR verification failed in '{ctx}': invalid closure id {lifted_id}"
                ));
            }
        }
        IrExprKind::DynCoerce { expr, .. }
        | IrExprKind::BoxDynNew { expr, .. } => verify_expr(expr, program, ctx)?,
        IrExprKind::DynMethodCall { receiver, args, .. } => {
            verify_expr(receiver, program, ctx)?;
            for a in args {
                if let IrCallArg::Value { expr, .. } = a {
                    verify_expr(expr, program, ctx)?;
                }
            }
        }
        IrExprKind::ClosureCall { callee, args, .. } => {
            verify_expr(callee, program, ctx)?;
            for a in args {
                if let IrCallArg::Value { expr, .. } = a {
                    verify_expr(expr, program, ctx)?;
                }
            }
        }
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
        | IrExprKind::Clone { expr: base }
        | IrExprKind::Print { arg: base }
        | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
        | IrExprKind::ListLen { expr: base } => verify_expr(base, program, ctx)?,
        IrExprKind::Await { future, future_id }
        | IrExprKind::BlockOn { future, future_id }
        | IrExprKind::SpawnTask { future, future_id } => {
            if future_id.0 >= program.futures.len() {
                return Err(format!(
                    "IR verification failed in '{ctx}': invalid future id {}",
                    future_id.0
                ));
            }
            verify_expr(future, program, ctx)?;
        }
        IrExprKind::SleepMs { ms, future_id } => {
            if future_id.0 >= program.futures.len() {
                return Err(format!(
                    "IR verification failed in '{ctx}': invalid future id {}",
                    future_id.0
                ));
            }
            verify_expr(ms, program, ctx)?;
        }
        IrExprKind::JoinFutures {
            f1,
            f2,
            f1_id,
            f2_id,
            future_id,
        }
        | IrExprKind::SelectFutures {
            f1,
            f2,
            f1_id,
            f2_id,
            future_id,
        } => {
            if f1_id.0 >= program.futures.len()
                || f2_id.0 >= program.futures.len()
                || future_id.0 >= program.futures.len()
            {
                return Err(format!(
                    "IR verification failed in '{ctx}': invalid join future id"
                ));
            }
            verify_expr(f1, program, ctx)?;
            verify_expr(f2, program, ctx)?;
        }
        IrExprKind::BuiltinCall { args, .. } => {
            for a in args {
                verify_expr(a, program, ctx)?;
            }
        }
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::ListTryGet {
            list: left,
            index: right,
            ..
        }
        | IrExprKind::MapTryGet {
            map: left,
            key: right,
            ..
        }
        | IrExprKind::PoolTryGet {
            pool: left,
            handle: right,
            ..
        }
        | IrExprKind::Index {
            base: left,
            index: right,
        } => {
            verify_expr(left, program, ctx)?;
            verify_expr(right, program, ctx)?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{IrFunction, LocalId};

    fn empty_program(body: Vec<IrStmt>) -> IrProgram {
        IrProgram {
            source_file: None,
            externs: Vec::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            lists: Vec::new(),
            arena_refs: Vec::new(),
            maps: Vec::new(),
            handles: Vec::new(),
            pools: Vec::new(),
            shares: Vec::new(),
            weaks: Vec::new(),
            mutexes: Vec::new(),
            rwlocks: Vec::new(),
            threads: Vec::new(),
            channels: Vec::new(),
            senders: Vec::new(),
            receivers: Vec::new(),
            futures: Vec::new(),
            dyn_traits: Vec::new(),
            vtables: Vec::new(),
            box_closures: Vec::new(),
            decl_order: Vec::new(),
            callbacks: Vec::new(),
            lifted_threads: Vec::new(),
            lifted_scope_spawns: Vec::new(),
            lifted_closures: Vec::new(),
            functions: vec![IrFunction {
                name: "test_fn".to_string(),
                c_name: "noor_fn_test_fn".to_string(),
                is_async: false,
                future_id: None,
                params: Vec::new(),
                return_type: Type::Void,
                body,
                param_drop_flags: Vec::new(),
            }],
        }
    }

    #[test]
    fn rejects_leaked_owned_local_in_scope() {
        let prog = empty_program(vec![
            IrStmt::Let {
                local: LocalId(0),
                c_name: "v_s".to_string(),
                ty: Type::String,
                value: IrExpr {
                    kind: IrExprKind::StringLit("long_heap_string_that_must_be_dropped".into()),
                    ty: Type::String,
                },
                drop_flags: Vec::new(),
            },
            IrStmt::Expr(IrExpr {
                kind: IrExprKind::Println {
                    arg: Box::new(IrExpr {
                        kind: IrExprKind::Var {
                            c_name: "v_s".to_string(),
                            is_mut_param: false,
                        },
                        ty: Type::String,
                    }),
                },
                ty: Type::Void,
            }),
        ]);
        let err = verify(&prog).expect_err("leaked owned local must fail IR verification");
        assert!(err.contains("neither dropped nor moved"), "got: {err}");
    }

    #[test]
    fn rejects_duplicate_drop_direct() {
        let prog = empty_program(vec![
            IrStmt::Let {
                local: LocalId(0),
                c_name: "v_s".to_string(),
                ty: Type::String,
                value: IrExpr {
                    kind: IrExprKind::StringLit("hello".into()),
                    ty: Type::String,
                },
                drop_flags: Vec::new(),
            },
            IrStmt::DropDirect {
                local_c_name: "v_s".to_string(),
                path: Vec::new(),
                ty: Type::String,
            },
            IrStmt::DropDirect {
                local_c_name: "v_s".to_string(),
                path: Vec::new(),
                ty: Type::String,
            },
        ]);
        let err = verify(&prog).expect_err("double DropDirect must fail IR verification");
        assert!(err.contains("duplicate DropDirect"), "got: {err}");
    }

    #[test]
    fn rejects_unchecked_drop_flag() {
        let prog = empty_program(vec![IrStmt::Let {
            local: LocalId(0),
            c_name: "v_s".to_string(),
            ty: Type::String,
            value: IrExpr {
                kind: IrExprKind::StringLit("hello".into()),
                ty: Type::String,
            },
            drop_flags: vec![(
                crate::ir::FlagKey {
                    local: LocalId(0),
                    path: Vec::new(),
                },
                "__drop_v_s".to_string(),
            )],
        }]);
        let err = verify(&prog).expect_err("unchecked drop flag must fail IR verification");
        assert!(err.contains("never checked by DropIfFlag"), "got: {err}");
    }
}
