use super::*;

impl<'a> LowerCtx<'a> {
    pub(super) fn extract_root_for_assign(&self, expr: &TypedExpr) -> Option<(LocalId, bool)> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => Some((self.lookup_local(name)?, false)),
            TypedExprKind::FieldAccess { base, .. } => self.extract_root_for_assign(base),
            TypedExprKind::Index { base, .. } => {
                let (root, _) = self.extract_root_for_assign(base)?;
                Some((root, true))
            }
            TypedExprKind::PoolGet { pool, .. } => {
                let (root, _) = self.extract_root_for_assign(pool)?;
                Some((root, true))
            }
            _ => None,
        }
    }

    pub(super) fn lower_place_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
    ) -> Result<IrExpr, String> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => {
                let id = self.lookup_local(name).expect("typechecked variable");
                let meta = &self.locals[id.0];
                Ok(IrExpr {
                    kind: IrExprKind::Var {
                        c_name: meta.c_name.clone(),
                        is_mut_param: meta.is_mut_param,
                    },
                    ty: expr.ty,
                })
            }
            TypedExprKind::FieldAccess { base, field } => {
                let ir_base = self.lower_place_expr(base, pre, post_writes, temp_drops)?;
                Ok(IrExpr {
                    kind: IrExprKind::FieldAccess {
                        base: Box::new(ir_base),
                        field: field.clone(),
                    },
                    ty: expr.ty,
                })
            }
            TypedExprKind::Index { base, index } => {
                let ir_base = self.lower_place_expr(base, pre, post_writes, temp_drops)?;
                let ir_idx = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                Ok(IrExpr {
                    kind: IrExprKind::Index {
                        base: Box::new(ir_base),
                        index: Box::new(ir_idx),
                    },
                    ty: expr.ty,
                })
            }
            _ => unreachable!("expected place expression"),
        }
    }

    pub(super) fn extract_place(&self, expr: &TypedExpr) -> Option<PlaceInfo> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => {
                let id = self.lookup_local(name)?;
                Some(PlaceInfo {
                    local: id,
                    path: Vec::new(),
                    label: name.clone(),
                })
            }
            TypedExprKind::FieldAccess { base, field } => {
                let mut parent = self.extract_place(base)?;
                parent.path.push(field.clone());
                parent.label = format!("{}.{field}", parent.label);
                Some(parent)
            }
            _ => None,
        }
    }

    pub(super) fn ensure_place_readable(&self, place: &PlaceInfo) -> Result<(), String> {
        let meta = &self.locals[place.local.0];
        if meta.is_borrowed_param {
            return Ok(());
        }
        let Some(state) = self.states.get(&place.local) else {
            return Ok(());
        };
        if !path_is_fully_owned(state, &place.path) {
            return Err(format!(
                "{}: use of moved or partially moved value '{}'",
                self.err_prefix(),
                place.label
            ));
        }
        Ok(())
    }

    pub(super) fn move_place(
        &mut self,
        place: &PlaceInfo,
        ty: Type,
        post_writes: &mut Vec<IrStmt>,
    ) -> Result<(), String> {
        if self.active_for_borrows.get(&place.local).copied().unwrap_or(0) > 0 {
            return Err(format!(
                "{}: cannot move '{}' while it is borrowed by a `for` loop",
                self.err_prefix(),
                place.label
            ));
        }
        let meta = &self.locals[place.local.0];
        if meta.is_borrowed_param {
            return Err(format!(
                "{}: cannot move out of borrowed parameter or captured variable '{}' (use `.clone()`)",
                self.err_prefix(),
                place.label
            ));
        }

        // Reject partial move out of a struct that implements custom `drop`.
        if !place.path.is_empty() {
            let mut cur_ty = meta.ty;
            for seg in &place.path {
                if self.has_custom_drop(cur_ty) {
                    return Err(format!(
                        "{}: cannot partially move '{}' because '{}' implements custom `drop`",
                        self.err_prefix(),
                        place.label,
                        meta.name
                    ));
                }
                let Type::Struct(sid) = cur_ty else {
                    break;
                };
                cur_ty = self.structs[sid.0]
                    .fields
                    .iter()
                    .find(|f| f.name == *seg)
                    .unwrap()
                    .ty;
            }
        }

        let state = self
            .states
            .get_mut(&place.local)
            .expect("owned local has init state");

        if !path_is_fully_owned(state, &place.path) {
            return Err(format!(
                "{}: use of moved value '{}'",
                self.err_prefix(),
                place.label
            ));
        }

        mark_path_moved(state, &place.path, meta.ty, self.structs);
        self.emit_set_flags_for_place(place.local, &place.path, ty, false, post_writes);
        Ok(())
    }

    pub(super) fn restore_place_state(&mut self, local: LocalId, path: &[String]) -> Result<(), String> {
        let meta = &self.locals[local.0];
        if meta.is_borrowed_param {
            return Ok(());
        }
        let state = self.states.get_mut(&local).expect("owned local state");
        set_path_owned(state, path, meta.ty, self.structs);
        Ok(())
    }

    pub(super) fn emit_drops_for_locals(&self, locals: &[LocalId]) -> Vec<IrStmt> {
        let mut drops = Vec::new();
        for &id in locals.iter().rev() {
            let meta = &self.locals[id.0];
            if !meta.needs_drop {
                continue;
            }
            let Some(state) = self.states.get(&id) else {
                continue;
            };
            self.emit_drops_for_state(id, &meta.c_name, Vec::new(), meta.ty, state, &mut drops);
        }
        drops
    }

    pub(super) fn emit_drops_for_place_overwrite(
        &self,
        local: LocalId,
        path: &[String],
        ty: Type,
    ) -> Vec<IrStmt> {
        let meta = &self.locals[local.0];
        if meta.is_borrowed_param || !self.type_needs_drop(ty) {
            return Vec::new();
        }
        let Some(root_state) = self.states.get(&local) else {
            return Vec::new();
        };
        let sub_state = get_sub_state(root_state, path);
        let mut drops = Vec::new();
        self.emit_drops_for_state(local, &meta.c_name, path.to_vec(), ty, &sub_state, &mut drops);
        drops
    }

    pub(super) fn emit_drops_for_state(
        &self,
        local: LocalId,
        local_c_name: &str,
        path: Vec<String>,
        ty: Type,
        state: &InitState,
        out: &mut Vec<IrStmt>,
    ) {
        if !self.type_needs_drop(ty) {
            return;
        }
        match state {
            InitState::Moved => {}
            InitState::Owned => {
                out.push(IrStmt::DropDirect {
                    local_c_name: local_c_name.to_string(),
                    path,
                    ty,
                });
            }
            InitState::MaybeMoved => {
                if let Type::Struct(sid) = ty
                    && self.structs[sid.0].drop_fn.is_none() {
                        for f in self.structs[sid.0].fields.iter().rev() {
                            let mut fp = path.clone();
                            fp.push(f.name.clone());
                            self.emit_drops_for_state(
                                local,
                                local_c_name,
                                fp,
                                f.ty,
                                &InitState::MaybeMoved,
                                out,
                            );
                        }
                        return;
                    }
                let flag_name = self.flag_name(local, &path);
                out.push(IrStmt::DropIfFlag {
                    flag_name,
                    local_c_name: local_c_name.to_string(),
                    path,
                    ty,
                });
            }
            InitState::Partial(fields) => {
                let Type::Struct(sid) = ty else {
                    unreachable!("Partial state only on structs");
                };
                for (fname, fstate) in fields.iter().rev() {
                    let fty = self.structs[sid.0]
                        .fields
                        .iter()
                        .find(|f| f.name == *fname)
                        .unwrap()
                        .ty;
                    let mut fp = path.clone();
                    fp.push(fname.clone());
                    self.emit_drops_for_state(local, local_c_name, fp, fty, fstate, out);
                }
            }
        }
    }
}



pub(super) fn pattern_binds_non_copy(pat: &TypedPattern) -> bool {
    match pat {
        TypedPattern::Binding { ty, .. } => !ty.is_copy(),
        TypedPattern::Variant { bindings, .. } => bindings.iter().any(pattern_binds_non_copy),
        _ => false,
    }
}

pub(super) fn path_is_fully_owned(state: &InitState, path: &[String]) -> bool {
    if path.is_empty() {
        return match state {
            InitState::Owned => true,
            InitState::Moved | InitState::MaybeMoved => false,
            InitState::Partial(fields) => {
                fields.iter().all(|(_, s)| path_is_fully_owned(s, &[]))
            }
        };
    }

    match state {
        InitState::Owned => true,
        InitState::Moved | InitState::MaybeMoved => false,
        InitState::Partial(fields) => {
            let Some((_, sub)) = fields.iter().find(|(n, _)| n == &path[0]) else {
                return false;
            };
            path_is_fully_owned(sub, &path[1..])
        }
    }
}

pub(super) fn get_sub_state(state: &InitState, path: &[String]) -> InitState {
    if path.is_empty() {
        return state.clone();
    }
    match state {
        InitState::Owned => InitState::Owned,
        InitState::Moved => InitState::Moved,
        InitState::MaybeMoved => InitState::MaybeMoved,
        InitState::Partial(fields) => {
            let (_, sub) = fields.iter().find(|(n, _)| n == &path[0]).unwrap();
            get_sub_state(sub, &path[1..])
        }
    }
}

pub(super) fn expand_partial(ty: Type, base: &InitState, structs: &[MonoStructDef]) -> Vec<(String, InitState)> {
    let Type::Struct(sid) = ty else {
        unreachable!("expand_partial on non-struct");
    };
    let fill = match base {
        InitState::Owned => InitState::Owned,
        InitState::Moved => InitState::Moved,
        InitState::MaybeMoved => InitState::MaybeMoved,
        InitState::Partial(existing) => return existing.clone(),
    };
    structs[sid.0]
        .fields
        .iter()
        .map(|f| (f.name.clone(), fill.clone()))
        .collect()
}

pub(super) fn mark_path_moved(
    state: &mut InitState,
    path: &[String],
    ty: Type,
    structs: &[MonoStructDef],
) {
    if path.is_empty() {
        *state = InitState::Moved;
        return;
    }
    let mut fields = expand_partial(ty, state, structs);
    let Type::Struct(sid) = ty else {
        unreachable!();
    };
    let field_ty = structs[sid.0]
        .fields
        .iter()
        .find(|f| f.name == path[0])
        .unwrap()
        .ty;
    let (_, sub) = fields.iter_mut().find(|(n, _)| n == &path[0]).unwrap();
    mark_path_moved(sub, &path[1..], field_ty, structs);

    if fields.iter().all(|(_, s)| *s == InitState::Moved) {
        *state = InitState::Moved;
    } else {
        *state = InitState::Partial(fields);
    }
}

pub(super) fn set_path_owned(
    state: &mut InitState,
    path: &[String],
    ty: Type,
    structs: &[MonoStructDef],
) {
    if path.is_empty() {
        *state = InitState::Owned;
        return;
    }
    let mut fields = expand_partial(ty, state, structs);
    let Type::Struct(sid) = ty else {
        unreachable!();
    };
    let field_ty = structs[sid.0]
        .fields
        .iter()
        .find(|f| f.name == path[0])
        .unwrap()
        .ty;
    let (_, sub) = fields.iter_mut().find(|(n, _)| n == &path[0]).unwrap();
    set_path_owned(sub, &path[1..], field_ty, structs);

    if fields.iter().all(|(_, s)| *s == InitState::Owned) {
        *state = InitState::Owned;
    } else {
        *state = InitState::Partial(fields);
    }
}

pub(super) fn merge_init_states(a: &InitState, b: &InitState) -> InitState {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (InitState::Partial(fa), _) => {
            let merged = fa
                .iter()
                .map(|(n, sa)| {
                    let sb = match b {
                        InitState::Partial(fb) => fb.iter().find(|(nb, _)| nb == n).unwrap().1.clone(),
                        other => other.clone(),
                    };
                    (n.clone(), merge_init_states(sa, &sb))
                })
                .collect();
            InitState::Partial(merged)
        }
        (_, InitState::Partial(fb)) => {
            let merged = fb
                .iter()
                .map(|(n, sb)| (n.clone(), merge_init_states(a, sb)))
                .collect();
            InitState::Partial(merged)
        }
        _ => InitState::MaybeMoved,
    }
}

pub(super) fn merge_state_maps(
    a: &HashMap<LocalId, InitState>,
    b: &HashMap<LocalId, InitState>,
    _structs: &[MonoStructDef],
) -> HashMap<LocalId, InitState> {
    let mut out = HashMap::new();
    for (id, sa) in a {
        if let Some(sb) = b.get(id) {
            out.insert(*id, merge_init_states(sa, sb));
        }
    }
    out
}

pub(super) fn collect_active_flags(stmts: &[IrStmt], flags: &mut HashSet<String>) {
    for stmt in stmts {
        match stmt {
            IrStmt::DropIfFlag { flag_name, .. } => {
                flags.insert(flag_name.clone());
            }
            IrStmt::Return { drops, .. } => collect_active_flags(drops, flags),
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                collect_active_flags(then_body, flags);
                if let Some(eb) = else_body {
                    collect_active_flags(eb, flags);
                }
            }
            IrStmt::While { body, .. }
            | IrStmt::For { body, .. }
            | IrStmt::ForRange { body, .. }
            | IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                collect_active_flags(body, flags);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms {
                    collect_active_flags(&arm.body, flags);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn prune_unused_flags(stmts: &mut Vec<IrStmt>, active: &HashSet<String>) {
    stmts.retain(|s| match s {
        IrStmt::SetDropFlag { flag_name, .. } => active.contains(flag_name),
        _ => true,
    });
    for stmt in stmts.iter_mut() {
        match stmt {
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                prune_unused_flags(then_body, active);
                if let Some(eb) = else_body {
                    prune_unused_flags(eb, active);
                }
            }
            IrStmt::While { body, .. }
            | IrStmt::For { body, .. }
            | IrStmt::ForRange { body, .. }
            | IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                prune_unused_flags(body, active);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms.iter_mut() {
                    prune_unused_flags(&mut arm.body, active);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn typed_expr_has_try(expr: &TypedExpr) -> bool {
    match &expr.kind {
        TypedExprKind::TryResult { .. } | TypedExprKind::TryOption { .. } => true,
        TypedExprKind::ListLit { items, .. } => items.iter().any(typed_expr_has_try),
        TypedExprKind::Index { base, index } => {
            typed_expr_has_try(base) || typed_expr_has_try(index)
        }
        TypedExprKind::IfExpr {
            cond,
            then_expr,
            else_expr,
        } => {
            typed_expr_has_try(cond)
                || typed_expr_has_try(then_expr)
                || typed_expr_has_try(else_expr)
        }
        TypedExprKind::MatchExpr { expr, arms } => {
            typed_expr_has_try(expr)
                || arms.iter().any(|a| {
                    a.guard.as_ref().is_some_and(typed_expr_has_try)
                        || a.value.as_ref().is_some_and(typed_expr_has_try)
                        || !a.stmts.is_empty()
                })
        }
        TypedExprKind::StringConcat { left, right }
        | TypedExprKind::Binary { left, right, .. }
        | TypedExprKind::NullCoalesce {
            expr: left,
            fallback: right,
            ..
        } => {
            typed_expr_has_try(left) || typed_expr_has_try(right)
        }
        TypedExprKind::StringLen { expr: e }
        | TypedExprKind::StringTrim { s: e }
        | TypedExprKind::ListLen { expr: e }
        | TypedExprKind::ListPop { list: e, .. }
        | TypedExprKind::FieldAccess { base: e, .. }
        | TypedExprKind::Unary { expr: e, .. }
        | TypedExprKind::Cast { expr: e, .. }
        | TypedExprKind::Move { expr: e }
        | TypedExprKind::Clone { expr: e }
        | TypedExprKind::SpanStart { expr: e }
        | TypedExprKind::SpanLen { expr: e }
        | TypedExprKind::ArenaBytesUsed { arena: e }
        | TypedExprKind::PtrIsNull { ptr: e }
        | TypedExprKind::PtrReadByte { ptr: e }
        | TypedExprKind::PtrReadInt { ptr: e }
        | TypedExprKind::PtrToString { ptr: e }
        | TypedExprKind::IntToString { expr: e }
        | TypedExprKind::UIntToString { expr: e }
        | TypedExprKind::FloatToString { expr: e }
        | TypedExprKind::BoolToString { expr: e }
        | TypedExprKind::StringFromByte { byte: e }
        | TypedExprKind::FileReadAll { file: e }
        | TypedExprKind::FileReadLine { file: e, .. }
        | TypedExprKind::FileFlush { file: e }
        | TypedExprKind::FileClose { file: e }
        | TypedExprKind::ReadFile { path: e, .. }
        | TypedExprKind::Await { future: e, .. }
        | TypedExprKind::BlockOn { future: e, .. }
        | TypedExprKind::SpawnTask { future: e, .. }
        | TypedExprKind::SleepMs { ms: e, .. }
        | TypedExprKind::Print { arg: e }
        | TypedExprKind::Println { arg: e }
        | TypedExprKind::Assert { cond: e, .. }
        | TypedExprKind::AtomicIntNew { val: e }
        | TypedExprKind::AtomicIntLoad { atom: e }
        | TypedExprKind::AtomicBoolNew { val: e }
        | TypedExprKind::AtomicBoolLoad { atom: e } => typed_expr_has_try(e),
        TypedExprKind::StringByteAt { s: a, index: b }
        | TypedExprKind::StringWithCstr { s: a, callback: b }
        | TypedExprKind::PtrOffset { ptr: a, bytes: b }
        | TypedExprKind::PtrWriteByte { ptr: a, byte: b }
        | TypedExprKind::PtrWriteInt { ptr: a, val: b }
        | TypedExprKind::PtrToStringLen { ptr: a, len: b }
        | TypedExprKind::FileOpen { path: a, mode: b, .. }
        | TypedExprKind::WriteFile { path: a, contents: b, .. }
        | TypedExprKind::SpanNew { start: a, len: b }
        | TypedExprKind::JoinFutures { f1: a, f2: b, .. }
        | TypedExprKind::SelectFutures { f1: a, f2: b, .. }
        | TypedExprKind::StringSlice { s: a, span: b }
        | TypedExprKind::StringTrySlice { s: a, span: b, .. }
        | TypedExprKind::ListTryGet { list: a, index: b, .. }
        | TypedExprKind::MapTryGet { map: a, key: b, .. }
        | TypedExprKind::PoolTryGet { pool: a, handle: b, .. }
        | TypedExprKind::StringContains { s: a, arg: b }
        | TypedExprKind::StringStartsWith { s: a, arg: b }
        | TypedExprKind::StringCompare { s: a, arg: b }
        | TypedExprKind::StringEndsWith { s: a, arg: b }
        | TypedExprKind::StringSplit { s: a, arg: b, .. }
        | TypedExprKind::AtomicIntStore { atom: a, val: b }
        | TypedExprKind::AtomicIntSwap { atom: a, val: b }
        | TypedExprKind::AtomicIntFetchAdd { atom: a, delta: b }
        | TypedExprKind::AtomicIntFetchSub { atom: a, delta: b }
        | TypedExprKind::AtomicBoolStore { atom: a, val: b }
        | TypedExprKind::AtomicBoolSwap { atom: a, val: b }
        | TypedExprKind::ListWithSplitMut { list: a, mid: b, .. } => {
            typed_expr_has_try(a) || typed_expr_has_try(b)
        }
        TypedExprKind::AtomicIntCmpExch {
            atom: a,
            expected: b,
            desired: c,
        }
        | TypedExprKind::AtomicBoolCmpExch {
            atom: a,
            expected: b,
            desired: c,
        } => typed_expr_has_try(a) || typed_expr_has_try(b) || typed_expr_has_try(c),
        TypedExprKind::FileWriteStr { file: a, s: b, .. } => {
            typed_expr_has_try(a) || typed_expr_has_try(b)
        }
        TypedExprKind::Call { args, .. } | TypedExprKind::CallbackCall { args, .. } => args
            .iter()
            .any(|a| matches!(a, TypedCallArg::Value { expr, .. } if typed_expr_has_try(expr))),
        TypedExprKind::ExternCall { args, .. } | TypedExprKind::EnumLit { fields: args, .. } => {
            args.iter().any(typed_expr_has_try)
        }
        TypedExprKind::StructLit { fields, .. } => fields.iter().any(|f| typed_expr_has_try(&f.value)),
        _ => false,
    }
}

pub(super) fn attach_let_and_arm_flags(
    stmts: &mut [IrStmt],
    ctx: &LowerCtx<'_>,
    active: &HashSet<String>,
) {
    for stmt in stmts.iter_mut() {
        match stmt {
            IrStmt::Let {
                local, drop_flags, ..
            } => {
                if local.0 < ctx.locals.len() {
                    for (fk, fname) in ctx.all_flag_decls_for_local(*local) {
                        if active.contains(&fname) {
                            drop_flags.push((fk, fname));
                        }
                    }
                }
            }
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                attach_let_and_arm_flags(then_body, ctx, active);
                if let Some(eb) = else_body {
                    attach_let_and_arm_flags(eb, ctx, active);
                }
            }
            IrStmt::While { body, .. }
            | IrStmt::For { body, .. }
            | IrStmt::ForRange { body, .. }
            | IrStmt::Scope(body) => {
                attach_let_and_arm_flags(body, ctx, active);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms.iter_mut() {
                    let mut locals = Vec::new();
                    collect_pattern_moved_locals(&arm.pattern, &mut locals);
                    for lid in locals {
                        for (fk, fname) in ctx.all_flag_decls_for_local(lid) {
                            if active.contains(&fname) {
                                arm.arm_drop_flags.push((fk, fname));
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut arm.body, ctx, active);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn collect_pattern_moved_locals(pat: &IrPattern, out: &mut Vec<LocalId>) {
    match pat {
        IrPattern::Binding {
            local, moved_in, ..
        } => {
            if *moved_in {
                out.push(*local);
            }
        }
        IrPattern::Variant { bindings, .. } | IrPattern::Or(bindings) => {
            for b in bindings {
                collect_pattern_moved_locals(b, out);
            }
        }
        _ => {}
    }
}

