use super::*;

pub fn find_in_expr<T>(
    expr: &IrExpr,
    expr_f: &mut impl FnMut(&IrExpr) -> Option<T>,
) -> Option<T> {
    if let Some(found) = expr_f(expr) {
        return Some(found);
    }
    match &expr.kind {
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
        | IrExprKind::Clone { expr: base }
        | IrExprKind::Print { arg: base }
        | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
        | IrExprKind::StringLen { expr: base }
        | IrExprKind::StringTrim { s: base }
        | IrExprKind::ListLen { expr: base }
        | IrExprKind::SpanStart { expr: base }
        | IrExprKind::SpanLen { expr: base }
        | IrExprKind::ArenaBytesUsed { arena: base }
        | IrExprKind::PtrIsNull { ptr: base }
        | IrExprKind::PtrReadByte { ptr: base }
        | IrExprKind::PtrReadInt { ptr: base }
        | IrExprKind::PtrToString { ptr: base }
        | IrExprKind::IntToString { expr: base }
        | IrExprKind::UIntToString { expr: base }
        | IrExprKind::FloatToString { expr: base }
        | IrExprKind::BoolToString { expr: base }
        | IrExprKind::StringFromByte { byte: base }
        | IrExprKind::FileReadAll { file: base }
        | IrExprKind::FileReadLine { file: base, .. }
        | IrExprKind::FileFlush { file: base }
        | IrExprKind::FileClose { file: base }
        | IrExprKind::ReadFile { path: base, .. }
        | IrExprKind::EnumVariantTagIs { expr: base, .. }
        | IrExprKind::EnumVariantField { expr: base, .. }
        | IrExprKind::ListPop { list: base, .. }
        | IrExprKind::MapLen { expr: base }
        | IrExprKind::MapKeys { map: base, .. }
        | IrExprKind::PoolLen { expr: base }
        | IrExprKind::ThreadJoin { thread: base }
        | IrExprKind::ChannelSender { channel: base, .. }
        | IrExprKind::ChannelReceiver { channel: base, .. }
        | IrExprKind::ChannelRecv { channel: base, .. }
        | IrExprKind::ChannelClose { channel: base }
        | IrExprKind::SenderClose { sender: base }
        | IrExprKind::ReceiverRecv { receiver: base, .. }
        | IrExprKind::SharedDowngrade { expr: base, .. }
        | IrExprKind::SharedStrongCount { expr: base }
        | IrExprKind::SharedWeakCount { expr: base }
        | IrExprKind::WeakUpgrade { weak: base, .. }
        | IrExprKind::SharedNew { val: base, .. }
        | IrExprKind::MutexNew { val: base, .. }
        | IrExprKind::MutexGet { expr: base }
        | IrExprKind::RwLockNew { val: base, .. }
        | IrExprKind::RwLockGet { expr: base }
        | IrExprKind::SharedWith { shared: base, .. }
        | IrExprKind::MutexLock { mutex: base, .. }
        | IrExprKind::RwLockRead { rwlock: base, .. }
        | IrExprKind::RwLockWrite { rwlock: base, .. }
        | IrExprKind::Await { future: base, .. }
        | IrExprKind::BlockOn { future: base, .. }
        | IrExprKind::SpawnTask { future: base, .. }
        | IrExprKind::SleepMs { ms: base, .. }
        | IrExprKind::AtomicIntNew { val: base }
        | IrExprKind::AtomicIntLoad { atom: base }
        | IrExprKind::AtomicBoolNew { val: base }
        | IrExprKind::AtomicBoolLoad { atom: base } => find_in_expr(base, expr_f),

        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::StringTrySlice { s: left, span: right, .. }
        | IrExprKind::ListTryGet { list: left, index: right, .. }
        | IrExprKind::MapTryGet { map: left, key: right, .. }
        | IrExprKind::PoolTryGet { pool: left, handle: right, .. }
        | IrExprKind::StringContains { s: left, arg: right }
        | IrExprKind::StringStartsWith { s: left, arg: right }
        | IrExprKind::StringCompare { s: left, arg: right }
        | IrExprKind::StringEndsWith { s: left, arg: right }
        | IrExprKind::StringSplit { s: left, arg: right, .. }
        | IrExprKind::SpanNew { start: left, len: right }
        | IrExprKind::PtrOffset { ptr: left, bytes: right }
        | IrExprKind::PtrWriteByte { ptr: left, byte: right }
        | IrExprKind::PtrWriteInt { ptr: left, val: right }
        | IrExprKind::PtrToStringLen { ptr: left, len: right }
        | IrExprKind::FileOpen { path: left, mode: right, .. }
        | IrExprKind::FileWriteStr { file: left, s: right, .. }
        | IrExprKind::WriteFile { path: left, contents: right, .. }
        | IrExprKind::Index { base: left, index: right }
        | IrExprKind::ListPush { list: left, item: right }
        | IrExprKind::ArenaAllocStr { arena: left, s: right }
        | IrExprKind::ArenaSlice { arena: left, span: right }
        | IrExprKind::ArenaAlloc { arena: left, val: right, .. }
        | IrExprKind::ArenaGet { arena: left, r: right, .. }
        | IrExprKind::MapContains { map: left, key: right }
        | IrExprKind::MapRemove { map: left, key: right, .. }
        | IrExprKind::PoolInsert { pool: left, val: right, .. }
        | IrExprKind::PoolContains { pool: left, handle: right }
        | IrExprKind::PoolRemove { pool: left, handle: right, .. }
        | IrExprKind::PoolGet { pool: left, handle: right }
        | IrExprKind::ChannelSend { channel: left, val: right }
        | IrExprKind::SenderSend { sender: left, val: right }
        | IrExprKind::JoinFutures { f1: left, f2: right, .. }
        | IrExprKind::SelectFutures { f1: left, f2: right, .. }
        | IrExprKind::AtomicIntStore { atom: left, val: right }
        | IrExprKind::AtomicIntSwap { atom: left, val: right }
        | IrExprKind::AtomicIntFetchAdd { atom: left, delta: right }
        | IrExprKind::AtomicIntFetchSub { atom: left, delta: right }
        | IrExprKind::AtomicBoolStore { atom: left, val: right }
        | IrExprKind::AtomicBoolSwap { atom: left, val: right } => {
            find_in_expr(left, expr_f).or_else(|| find_in_expr(right, expr_f))
        }

        IrExprKind::StringWithCstr { s: a, .. } => find_in_expr(a, expr_f),

        IrExprKind::MapWith { map: a, key: b, .. }
        | IrExprKind::MapWithMut { map: a, key: b, .. }
        | IrExprKind::PoolWith { pool: a, handle: b, .. }
        | IrExprKind::PoolWithMut { pool: a, handle: b, .. }
        | IrExprKind::ArenaWithMut { arena: a, r: b, .. }
        | IrExprKind::ListWithSplitMut { list: a, mid: b, .. } => {
            find_in_expr(a, expr_f).or_else(|| find_in_expr(b, expr_f))
        }

        IrExprKind::ListLit { items, .. }
        | IrExprKind::EnumLit { fields: items, .. }
        | IrExprKind::ExternCall { args: items, .. } => {
            items.iter().find_map(|e| find_in_expr(e, expr_f))
        }

        IrExprKind::StructLit { fields, .. } => {
            fields.iter().find_map(|f| find_in_expr(&f.value, expr_f))
        }

        IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
            args.iter().find_map(|a| match a {
                IrCallArg::Value { expr, .. } => find_in_expr(expr, expr_f),
                _ => None,
            })
        }

        IrExprKind::SpawnThread { captures, .. } => {
            captures.iter().find_map(|c| find_in_expr(&c.value, expr_f))
        }

        IrExprKind::ListSwap { list, i, j }
        | IrExprKind::ListWithPairMut { list, i, j, .. } => find_in_expr(list, expr_f)
            .or_else(|| find_in_expr(i, expr_f))
            .or_else(|| find_in_expr(j, expr_f)),

        IrExprKind::ArenaSet { arena, r, val, .. } => find_in_expr(arena, expr_f)
            .or_else(|| find_in_expr(r, expr_f))
            .or_else(|| find_in_expr(val, expr_f)),

        IrExprKind::MapInsert { map, key, val }
        | IrExprKind::MapUpsert { map, key, default_val: val, .. } => find_in_expr(map, expr_f)
            .or_else(|| find_in_expr(key, expr_f))
            .or_else(|| find_in_expr(val, expr_f)),

        IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => find_in_expr(pool, expr_f)
            .or_else(|| find_in_expr(h1, expr_f))
            .or_else(|| find_in_expr(h2, expr_f)),

        IrExprKind::AtomicIntCmpExch {
            atom,
            expected,
            desired,
        }
        | IrExprKind::AtomicBoolCmpExch {
            atom,
            expected,
            desired,
        } => find_in_expr(atom, expr_f)
            .or_else(|| find_in_expr(expected, expr_f))
            .or_else(|| find_in_expr(desired, expr_f)),

        _ => None,
    }
}

pub fn find_in_stmts<T>(
    stmts: &[IrStmt],
    stmt_f: &mut impl FnMut(&IrStmt) -> Option<T>,
    expr_f: &mut impl FnMut(&IrExpr) -> Option<T>,
) -> Option<T> {
    for stmt in stmts {
        if let Some(found) = stmt_f(stmt) {
            return Some(found);
        }
        let found = match stmt {
            IrStmt::Let { value, .. }
            | IrStmt::DropTemp { expr: value }
            | IrStmt::Expr(value) => find_in_expr(value, expr_f),
            IrStmt::Assign { target, value, .. } => {
                find_in_expr(target, expr_f).or_else(|| find_in_expr(value, expr_f))
            }
            IrStmt::Return { value, drops } => value
                .as_ref()
                .and_then(|(e, _)| find_in_expr(e, expr_f))
                .or_else(|| find_in_stmts(drops, stmt_f, expr_f)),
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => find_in_expr(cond, expr_f)
                .or_else(|| find_in_stmts(then_body, stmt_f, expr_f))
                .or_else(|| {
                    else_body
                        .as_deref()
                        .and_then(|b| find_in_stmts(b, stmt_f, expr_f))
                }),
            IrStmt::While { cond, body } => find_in_expr(cond, expr_f)
                .or_else(|| find_in_stmts(body, stmt_f, expr_f)),
            IrStmt::For { iter, body, .. } => find_in_expr(iter, expr_f)
                .or_else(|| find_in_stmts(body, stmt_f, expr_f)),
            IrStmt::ForRange {
                start, end, body, ..
            } => find_in_expr(start, expr_f)
                .or_else(|| find_in_expr(end, expr_f))
                .or_else(|| find_in_stmts(body, stmt_f, expr_f)),
            IrStmt::Match { expr, arms, .. } => find_in_expr(expr, expr_f).or_else(|| {
                arms.iter().find_map(|a| {
                    a.guard
                        .as_ref()
                        .and_then(|g| find_in_expr(g, expr_f))
                        .or_else(|| find_in_stmts(&a.body, stmt_f, expr_f))
                })
            }),
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => find_in_stmts(body, stmt_f, expr_f),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn find_in_program<T>(
    program: &IrProgram,
    stmt_f: &mut impl FnMut(&IrStmt) -> Option<T>,
    expr_f: &mut impl FnMut(&IrExpr) -> Option<T>,
) -> Option<T> {
    program
        .callbacks
        .iter()
        .find_map(|cb| find_in_stmts(&cb.body, stmt_f, expr_f))
        .or_else(|| {
            program
                .lifted_threads
                .iter()
                .find_map(|th| find_in_stmts(&th.body, stmt_f, expr_f))
        })
        .or_else(|| {
            program
                .lifted_scope_spawns
                .iter()
                .find_map(|sp| find_in_stmts(&sp.body, stmt_f, expr_f))
        })
        .or_else(|| {
            program
                .functions
                .iter()
                .find_map(|f| find_in_stmts(&f.body, stmt_f, expr_f))
        })
}

pub fn any_in_stmts(stmts: &[IrStmt], pred: &mut impl FnMut(&IrExpr) -> bool) -> bool {
    find_in_stmts(stmts, &mut |_| None::<()>, &mut |e| pred(e).then_some(())).is_some()
}

pub fn any_in_program(program: &IrProgram, pred: &mut impl FnMut(&IrExpr) -> bool) -> bool {
    find_in_program(program, &mut |_| None::<()>, &mut |e| pred(e).then_some(())).is_some()
}
