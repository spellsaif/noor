use std::collections::HashSet;

use super::{IrCallArg, IrExpr, IrExprKind, IrProgram, IrStmt};
use crate::typecheck::Type;

pub fn verify(program: &IrProgram) -> Result<(), String> {
    for f in &program.functions {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &f.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&f.body, program, &mut declared_flags, &f.name)?;
    }
    for cb in &program.callbacks {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &cb.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&cb.body, program, &mut declared_flags, &cb.fn_c_name)?;
    }
    for th in &program.lifted_threads {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &th.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&th.body, program, &mut declared_flags, &th.fn_c_name)?;
    }
    for sp in &program.lifted_scope_spawns {
        let mut declared_flags = HashSet::new();
        for (_, fname) in &sp.param_drop_flags {
            declared_flags.insert(fname.clone());
        }
        verify_stmts(&sp.body, program, &mut declared_flags, &sp.fn_c_name)?;
    }
    Ok(())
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
        return Err(format!("IR verification failed in '{ctx}': invalid type id {ty:?}"));
    }
    Ok(())
}

fn verify_stmts(
    stmts: &[IrStmt],
    program: &IrProgram,
    declared_flags: &mut HashSet<String>,
    ctx: &str,
) -> Result<(), String> {
    for stmt in stmts {
        match stmt {
            IrStmt::Line(_) | IrStmt::Break | IrStmt::Continue => {}
            IrStmt::Let {
                ty,
                value,
                drop_flags,
                ..
            } => {
                verify_type(*ty, program, ctx)?;
                verify_expr(value, program, ctx)?;
                for (_, fname) in drop_flags {
                    declared_flags.insert(fname.clone());
                }
            }
            IrStmt::Assign { target, value, .. } => {
                verify_expr(target, program, ctx)?;
                verify_expr(value, program, ctx)?;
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
            IrStmt::DropDirect { ty, .. } => {
                verify_type(*ty, program, ctx)?;
            }
            IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => {
                verify_expr(expr, program, ctx)?;
            }
            IrStmt::Return { value, drops } => {
                if let Some((e, ty)) = value {
                    verify_type(*ty, program, ctx)?;
                    verify_expr(e, program, ctx)?;
                }
                verify_stmts(drops, program, declared_flags, ctx)?;
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                verify_expr(cond, program, ctx)?;
                verify_stmts(then_body, program, declared_flags, ctx)?;
                if let Some(eb) = else_body {
                    verify_stmts(eb, program, declared_flags, ctx)?;
                }
            }
            IrStmt::While { cond, body } => {
                verify_expr(cond, program, ctx)?;
                verify_stmts(body, program, declared_flags, ctx)?;
            }
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => {
                verify_type(*elem_ty, program, ctx)?;
                verify_expr(iter, program, ctx)?;
                verify_stmts(body, program, declared_flags, ctx)?;
            }
            IrStmt::ForRange {
                start,
                end,
                body,
                ..
            } => {
                verify_expr(start, program, ctx)?;
                verify_expr(end, program, ctx)?;
                verify_stmts(body, program, declared_flags, ctx)?;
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
                    verify_stmts(&arm.body, program, declared_flags, ctx)?;
                }
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                verify_stmts(body, program, declared_flags, ctx)?;
            }
            IrStmt::SyncScopeSpawn { lifted_id, .. } => {
                if *lifted_id >= program.lifted_scope_spawns.len() {
                    return Err(format!("IR verify ({ctx}): invalid scope spawn id {lifted_id}"));
                }
            }
            IrStmt::AsyncScopeSpawn { future_id, .. } => {
                if future_id.0 >= program.futures.len() {
                    return Err(format!("IR verify ({ctx}): invalid async scope future id {}", future_id.0));
                }
            }
            IrStmt::SyncScopeJoin { .. } | IrStmt::AsyncScopeJoin { .. } => {}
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
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
        | IrExprKind::Clone { expr: base }
        | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
        | IrExprKind::StringLen { expr: base }
        | IrExprKind::StringTrim { s: base }
        | IrExprKind::IntToString { expr: base }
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
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::StringContains { s: left, arg: right }
        | IrExprKind::StringStartsWith { s: left, arg: right }
        | IrExprKind::StringEndsWith { s: left, arg: right }
        | IrExprKind::StringSplit { s: left, arg: right, .. }
        | IrExprKind::Index { base: left, index: right }
        | IrExprKind::PtrOffset { ptr: left, bytes: right }
        | IrExprKind::PtrWriteByte { ptr: left, byte: right }
        | IrExprKind::PtrWriteInt { ptr: left, val: right }
        | IrExprKind::PtrToStringLen { ptr: left, len: right } => {
            verify_expr(left, program, ctx)?;
            verify_expr(right, program, ctx)?;
        }
        _ => {}
    }
    Ok(())
}
