use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::ast::*;
use crate::ir::*;
use crate::typecheck::*;

use super::containers::{drop_fn_name, type_needs_drop};
use super::emit::{collect_pattern_checks, emit_expr, emit_place_addr, emit_safe_binary, emit_safe_cast, emit_safe_unary};
use super::{CodegenOptions, c_type};

struct AsyncLeafDrop {
    c_name: String,
    path: Vec<String>,
    ty: Type,
    flag_name: String,
}

struct AsyncFrameInfo {
    fut_c: String,
    out_ty: Type,
    vars: Vec<(String, Type)>,
    var_set: HashSet<String>,
    ptr_vars: HashSet<String>,
    async_scopes: Vec<String>,
    async_scope_joins: usize,
    flags: Vec<String>,
    leaf_drops: Vec<AsyncLeafDrop>,
    awaits: Vec<(usize, FutureId)>,
    for_loops: Vec<(usize, Type, bool)>,
}

fn resolve_field_path_ty(base_ty: Type, path: &[String], program: &IrProgram) -> Type {
    let mut cur = base_ty;
    for seg in path {
        if let Type::Struct(sid) = cur
            && let Some(f) = program.structs[sid.0].fields.iter().find(|f| f.name == *seg) {
                cur = f.ty;
            }
    }
    cur
}

struct FrameCollector<'a> {
    program: &'a IrProgram,
    vars: Vec<(String, Type)>,
    var_set: HashSet<String>,
    local_map: HashMap<LocalId, (String, Type)>,
    async_scopes: Vec<String>,
    async_scope_joins: usize,
    flags: Vec<String>,
    flag_set: HashSet<String>,
    leaf_drops: Vec<AsyncLeafDrop>,
    leaf_drop_set: HashSet<String>,
    awaits: Vec<(usize, FutureId)>,
    for_loops: Vec<(usize, Type, bool)>,
}

impl<'a> FrameCollector<'a> {
    fn register_flag(&mut self, fname: &str) {
        if self.flag_set.insert(fname.to_string()) {
            self.flags.push(fname.to_string());
        }
    }

    fn register_leaf_drop(&mut self, fk: &FlagKey, fname: &str) {
        self.register_flag(fname);
        if self.leaf_drop_set.insert(fname.to_string())
            && let Some((c_name, base_ty)) = self.local_map.get(&fk.local).cloned() {
                let leaf_ty = resolve_field_path_ty(base_ty, &fk.path, self.program);
                self.leaf_drops.push(AsyncLeafDrop {
                    c_name,
                    path: fk.path.clone(),
                    ty: leaf_ty,
                    flag_name: fname.to_string(),
                });
            }
    }

    fn collect_stmts(&mut self, stmts: &[IrStmt]) {
        for stmt in stmts {
            match stmt {
                IrStmt::Let {
                    local,
                    c_name,
                    ty,
                    value,
                    drop_flags,
                } => {
                    collect_awaits_in_expr(value, &mut self.awaits);
                    if self.var_set.insert(c_name.clone()) {
                        self.vars.push((c_name.clone(), *ty));
                    }
                    self.local_map.insert(*local, (c_name.clone(), *ty));
                    for (fk, fname) in drop_flags {
                        self.register_leaf_drop(fk, fname);
                    }
                }
                IrStmt::Assign { target, value, .. } => {
                    collect_awaits_in_expr(target, &mut self.awaits);
                    collect_awaits_in_expr(value, &mut self.awaits);
                }
                IrStmt::Expr(e) | IrStmt::DropTemp { expr: e } => {
                    collect_awaits_in_expr(e, &mut self.awaits);
                }
                IrStmt::Return { value, drops } => {
                    if let Some((v, _)) = value {
                        collect_awaits_in_expr(v, &mut self.awaits);
                    }
                    self.collect_stmts(drops);
                }
                IrStmt::SetDropFlag { flag_name, .. } | IrStmt::DropIfFlag { flag_name, .. } => {
                    self.register_flag(flag_name);
                }
                IrStmt::Scope(body) | IrStmt::SyncScope { body, .. } => {
                    self.collect_stmts(body);
                }
                IrStmt::AsyncScope { scope_var, body } => {
                    self.async_scopes.push(scope_var.clone());
                    self.collect_stmts(body);
                }
                IrStmt::AsyncScopeJoin { .. } => {
                    self.async_scope_joins += 1;
                }
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    collect_awaits_in_expr(cond, &mut self.awaits);
                    self.collect_stmts(then_body);
                    if let Some(eb) = else_body {
                        self.collect_stmts(eb);
                    }
                }
                IrStmt::While { cond, body } => {
                    collect_awaits_in_expr(cond, &mut self.awaits);
                    self.collect_stmts(body);
                }
                IrStmt::ForRange {
                    var_c_name,
                    start,
                    end,
                    body,
                } => {
                    collect_awaits_in_expr(start, &mut self.awaits);
                    collect_awaits_in_expr(end, &mut self.awaits);
                    if self.var_set.insert(var_c_name.clone()) {
                        self.vars.push((var_c_name.clone(), Type::Int));
                    }
                    self.collect_stmts(body);
                }
                IrStmt::For {
                    var_c_name,
                    elem_ty,
                    iter,
                    drop_temp_iter,
                    body,
                    ..
                } => {
                    collect_awaits_in_expr(iter, &mut self.awaits);
                    let lid = self.for_loops.len();
                    self.for_loops.push((lid, iter.ty, *drop_temp_iter));
                    if self.var_set.insert(var_c_name.clone()) {
                        self.vars.push((var_c_name.clone(), *elem_ty));
                    }
                    self.collect_stmts(body);
                }
                IrStmt::Match { expr, arms, .. } => {
                    collect_awaits_in_expr(expr, &mut self.awaits);
                    for arm in arms {
                        self.collect_pattern_vars(&arm.pattern);
                        for (fk, fname) in &arm.arm_drop_flags {
                            self.register_leaf_drop(fk, fname);
                        }
                        if let Some(g) = &arm.guard {
                            collect_awaits_in_expr(g, &mut self.awaits);
                        }
                        self.collect_stmts(&arm.body);
                    }
                }
                IrStmt::DropDirect { .. }
                | IrStmt::Break
                | IrStmt::Continue
                | IrStmt::Line(_)
                | IrStmt::SyncScopeSpawn { .. }
                | IrStmt::SyncScopeJoin { .. }
                | IrStmt::AsyncScopeSpawn { .. } => {}
            }
        }
    }

    fn collect_pattern_vars(&mut self, pat: &IrPattern) {
        match pat {
            IrPattern::Binding { local, c_name, ty, .. } => {
                if self.var_set.insert(c_name.clone()) {
                    self.vars.push((c_name.clone(), *ty));
                }
                self.local_map.insert(*local, (c_name.clone(), *ty));
            }
            IrPattern::Variant { bindings, .. } => {
                for f in bindings {
                    self.collect_pattern_vars(f);
                }
            }
            IrPattern::Or(pats) => {
                if let Some(first) = pats.first() {
                    self.collect_pattern_vars(first);
                }
            }
            IrPattern::Wildcard
            | IrPattern::Int(_)
            | IrPattern::Bool(_)
            | IrPattern::String(_) => {}
        }
    }
}

fn collect_awaits_in_expr(expr: &IrExpr, awaits: &mut Vec<(usize, FutureId)>) {
    match &expr.kind {
        IrExprKind::Await { future, future_id } => {
            collect_awaits_in_expr(future, awaits);
            let k = awaits.len() + 1;
            awaits.push((k, *future_id));
        }
        IrExprKind::BlockOn { future, .. } | IrExprKind::SpawnTask { future, .. } => {
            collect_awaits_in_expr(future, awaits)
        }
        IrExprKind::SleepMs { ms, .. } => collect_awaits_in_expr(ms, awaits),
        IrExprKind::JoinFutures { f1, f2, .. } | IrExprKind::SelectFutures { f1, f2, .. } => {
            collect_awaits_in_expr(f1, awaits);
            collect_awaits_in_expr(f2, awaits);
        }
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Cast { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Print { arg: e }
        | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
        | IrExprKind::StringLen { expr: e }
        | IrExprKind::StringTrim { s: e }
        | IrExprKind::IntToString { expr: e }
        | IrExprKind::UIntToString { expr: e }
        | IrExprKind::FloatToString { expr: e }
        | IrExprKind::BoolToString { expr: e }
        | IrExprKind::StringFromByte { byte: e }
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::ListPop { list: e, .. }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => collect_awaits_in_expr(e, awaits),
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
        | IrExprKind::Index { base: left, index: right } => {
            collect_awaits_in_expr(left, awaits);
            collect_awaits_in_expr(right, awaits);
        }
        IrExprKind::Call { args, .. } => {
            for a in args {
                if let IrCallArg::Value { expr, .. } = a {
                    collect_awaits_in_expr(expr, awaits);
                }
            }
        }
        IrExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_awaits_in_expr(&f.value, awaits);
            }
        }
        IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
            for f in fields {
                collect_awaits_in_expr(f, awaits);
            }
        }
        _ => {}
    }
}

fn build_frame_info(func: &IrFunction, program: &IrProgram) -> AsyncFrameInfo {
    let fid = func.future_id.expect("async function has future_id");
    let fut = &program.futures[fid.0];
    let mut ptr_vars = HashSet::new();
    let mut col = FrameCollector {
        program,
        vars: Vec::new(),
        var_set: HashSet::new(),
        local_map: HashMap::new(),
        async_scopes: Vec::new(),
        async_scope_joins: 0,
        flags: Vec::new(),
        flag_set: HashSet::new(),
        leaf_drops: Vec::new(),
        leaf_drop_set: HashSet::new(),
        awaits: Vec::new(),
        for_loops: Vec::new(),
    };

    for p in &func.params {
        if let IrParam::Value {
            local,
            mode,
            c_name,
            ty,
        } = p
        {
            if col.var_set.insert(c_name.clone()) {
                col.vars.push((c_name.clone(), *ty));
            }
            col.local_map.insert(*local, (c_name.clone(), *ty));
            if *mode == ParamMode::Mut {
                ptr_vars.insert(c_name.clone());
            }
        }
    }
    for (fk, fname) in &func.param_drop_flags {
        col.register_leaf_drop(fk, fname);
    }
    col.collect_stmts(&func.body);

    AsyncFrameInfo {
        fut_c: fut.c_name.clone(),
        out_ty: fut.out_ty,
        vars: col.vars,
        var_set: col.var_set,
        ptr_vars,
        async_scopes: col.async_scopes,
        async_scope_joins: col.async_scope_joins,
        flags: col.flags,
        leaf_drops: col.leaf_drops,
        awaits: col.awaits,
        for_loops: col.for_loops,
    }
}

fn emit_reactor_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/async_reactor.c"));
    out.push('\n');
}

pub(super) fn emit_all_async_frames_and_decls(out: &mut String, program: &IrProgram) {
    emit_reactor_runtime(out);

    let mut fn_by_fid: HashMap<FutureId, &IrFunction> = HashMap::new();
    for func in &program.functions {
        if let Some(fid) = func.future_id {
            fn_by_fid.insert(fid, func);
        }
    }

    let mut emitted = vec![false; program.futures.len()];
    let mut visiting = vec![false; program.futures.len()];

    fn emit_one(
        fid: FutureId,
        program: &IrProgram,
        fn_by_fid: &HashMap<FutureId, &IrFunction>,
        emitted: &mut [bool],
        visiting: &mut [bool],
        out: &mut String,
    ) {
        if emitted[fid.0] || visiting[fid.0] {
            return;
        }
        visiting[fid.0] = true;
        let fut = &program.futures[fid.0];
        match fut.kind {
            FutureKind::Yield => {
                let fc = &fut.c_name;
                writeln!(out, "struct noor_{fc} {{ int __state; }};").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{ if (__f->__state == 0) {{ __f->__state = 1; __noor_yielded = 1; return 0; }} __f->__state = -1; return 1; }}"
                )
                .unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Sleep => {
                let fc = &fut.c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; long long ms; long long deadline_ms; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    long long now = __noor_now_ms();").unwrap();
                writeln!(out, "    if (__f->__state == 0) {{").unwrap();
                writeln!(
                    out,
                    "        __f->deadline_ms = now + (__f->ms > 0LL ? __f->ms : 0LL);"
                )
                .unwrap();
                writeln!(out, "        __f->__state = 1;").unwrap();
                writeln!(out, "    }}").unwrap();
                writeln!(out, "    if (now >= __f->deadline_ms) {{").unwrap();
                writeln!(out, "        __f->__state = -1;").unwrap();
                writeln!(out, "        return 1;").unwrap();
                writeln!(out, "    }}").unwrap();
                writeln!(
                    out,
                    "    if (__noor_next_wake_ms < 0LL || __f->deadline_ms < __noor_next_wake_ms) __noor_next_wake_ms = __f->deadline_ms;"
                )
                .unwrap();
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Join(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1c = &program.futures[f1.0].c_name;
                let f2c = &program.futures[f2.0].c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; _Bool d1; _Bool d2; noor_{f1c} s1; noor_{f2c} s2; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
                writeln!(out, "    if (!__f->d1) noor_drop_{f1c}(&__f->s1);").unwrap();
                writeln!(out, "    if (!__f->d2) noor_drop_{f2c}(&__f->s2);").unwrap();
                writeln!(out, "    __f->__state = -1;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (__f->__state < 0) return 1;").unwrap();
                writeln!(out, "    __f->__state = 1;").unwrap();
                writeln!(
                    out,
                    "    if (!__f->d1 && noor_poll_{f1c}(&__f->s1)) {{ __f->d1 = 1; __f->s1.__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "    if (!__f->d2 && noor_poll_{f2c}(&__f->s2)) {{ __f->d2 = 1; __f->s2.__state = -1; }}"
                )
                .unwrap();
                writeln!(out, "    if (__f->d1 && __f->d2) {{ __f->__state = -1; return 1; }}").unwrap();
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Select(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1_fut = &program.futures[f1.0];
                let f2_fut = &program.futures[f2.0];
                let f1c = &f1_fut.c_name;
                let f2c = &f2_fut.c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; noor_{f1c} s1; noor_{f2c} s2; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
                writeln!(out, "    noor_drop_{f1c}(&__f->s1);").unwrap();
                writeln!(out, "    noor_drop_{f2c}(&__f->s2);").unwrap();
                writeln!(out, "    __f->__state = -1;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f, long long *__noor_out) {{"
                )
                .unwrap();
                writeln!(out, "    if (__f->__state < 0) return 1;").unwrap();
                writeln!(out, "    __f->__state = 1;").unwrap();
                if f1_fut.out_ty == Type::Void {
                    writeln!(
                        out,
                        "    if (noor_poll_{f1c}(&__f->s1)) {{ __f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }}"
                    )
                    .unwrap();
                } else {
                    let o1c = c_type(f1_fut.out_ty, program);
                    let drop_r1 = if type_needs_drop(f1_fut.out_ty, program) {
                        format!("{}(&__r1); ", drop_fn_name(f1_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    writeln!(
                        out,
                        "    {{ {o1c} __r1; if (noor_poll_{f1c}(&__f->s1, &__r1)) {{ {drop_r1}__f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }} }}"
                    )
                    .unwrap();
                }
                if f2_fut.out_ty == Type::Void {
                    writeln!(
                        out,
                        "    if (noor_poll_{f2c}(&__f->s2)) {{ __f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }}"
                    )
                    .unwrap();
                } else {
                    let o2c = c_type(f2_fut.out_ty, program);
                    let drop_r2 = if type_needs_drop(f2_fut.out_ty, program) {
                        format!("{}(&__r2); ", drop_fn_name(f2_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    writeln!(
                        out,
                        "    {{ {o2c} __r2; if (noor_poll_{f2c}(&__f->s2, &__r2)) {{ {drop_r2}__f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }} }}"
                    )
                    .unwrap();
                }
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::User => {
                let func = fn_by_fid[&fid];
                let info = build_frame_info(func, program);
                for (_, sub_fid) in &info.awaits {
                    emit_one(*sub_fid, program, fn_by_fid, emitted, visiting, out);
                }
                emit_async_frame_struct(out, &info, program);
                emit_async_drop_and_poll_decl(out, &info, program);
            }
        }
        visiting[fid.0] = false;
        emitted[fid.0] = true;
        if fut.out_ty == Type::Void {
            let fc = &fut.c_name;
            writeln!(
                out,
                "NOOR_UNUSED static int __noor_task_poll_{fc}(void *__p) {{ return noor_poll_{fc}((noor_{fc} *)__p); }}"
            )
            .unwrap();
            writeln!(
                out,
                "NOOR_UNUSED static void __noor_task_drop_{fc}(void *__p) {{ noor_drop_{fc}((noor_{fc} *)__p); }}"
            )
            .unwrap();
            writeln!(
                out,
                "NOOR_UNUSED static inline void __noor_spawn_{fc}(noor_{fc} __fut) {{ noor_{fc} *__h = (noor_{fc} *)malloc(sizeof(noor_{fc})); *__h = __fut; __noor_spawn_task(__h, __noor_task_poll_{fc}, __noor_task_drop_{fc}); }}"
            )
            .unwrap();
            writeln!(out).unwrap();
        }
    }

    for i in 0..program.futures.len() {
        emit_one(
            FutureId(i),
            program,
            &fn_by_fid,
            &mut emitted,
            &mut visiting,
            out,
        );
    }
}

fn emit_async_frame_struct(out: &mut String, info: &AsyncFrameInfo, program: &IrProgram) {
    let fut_c = &info.fut_c;

    writeln!(out, "struct noor_{fut_c} {{").unwrap();
    writeln!(out, "    int __state;").unwrap();
    for (v_c, v_ty) in &info.vars {
        let ct = c_type(*v_ty, program);
        if info.ptr_vars.contains(v_c) {
            writeln!(out, "    {ct} *{v_c};").unwrap();
        } else {
            writeln!(out, "    {ct} {v_c};").unwrap();
        }
    }
    for scope_var in &info.async_scopes {
        writeln!(out, "    __NoorAsyncScope {scope_var};").unwrap();
    }
    for fname in &info.flags {
        writeln!(out, "    _Bool {fname};").unwrap();
    }
    for (lid, iter_ty, drop_temp) in &info.for_loops {
        writeln!(out, "    long long __fl_i_{lid};").unwrap();
        writeln!(out, "    long long __fl_len_{lid};").unwrap();
        if *drop_temp {
            let it_c = c_type(*iter_ty, program);
            writeln!(out, "    {it_c} __fl_iter_{lid};").unwrap();
            writeln!(out, "    _Bool __fl_init_{lid};").unwrap();
        }
    }
    for (k, sub_fid) in &info.awaits {
        let sub = &program.futures[sub_fid.0];
        writeln!(out, "    noor_{} __sub_{k};", sub.c_name).unwrap();
        if sub.out_ty != Type::Void {
            let sub_out_c = c_type(sub.out_ty, program);
            writeln!(out, "    {sub_out_c} __ares_{k};").unwrap();
        }
    }
    writeln!(out, "}};").unwrap();
    writeln!(out).unwrap();
}

fn emit_async_drop_and_poll_decl(out: &mut String, info: &AsyncFrameInfo, program: &IrProgram) {
    let fut_c = &info.fut_c;

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{fut_c}(noor_{fut_c} *__f) {{"
    )
    .unwrap();
    writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
    if !info.awaits.is_empty() {
        writeln!(out, "    switch (__f->__state) {{").unwrap();
        for (k, sub_fid) in &info.awaits {
            let sub_c = &program.futures[sub_fid.0].c_name;
            writeln!(
                out,
                "        case {k}: noor_drop_{sub_c}(&__f->__sub_{k}); break;"
            )
            .unwrap();
        }
        writeln!(out, "        default: break;").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    for (lid, iter_ty, drop_temp) in info.for_loops.iter().rev() {
        if *drop_temp {
            let df = drop_fn_name(*iter_ty, program);
            writeln!(
                out,
                "    if (__f->__fl_init_{lid}) {{ {df}(&__f->__fl_iter_{lid}); __f->__fl_init_{lid} = 0; }}"
            )
            .unwrap();
        }
    }
    for scope_var in info.async_scopes.iter().rev() {
        writeln!(out, "    __noor_async_scope_drop(&__f->{scope_var});").unwrap();
    }
    for ld in info.leaf_drops.iter().rev() {
        let df = drop_fn_name(ld.ty, program);
        let target = if ld.path.is_empty() {
            format!("__f->{}", ld.c_name)
        } else {
            let fp = ld
                .path
                .iter()
                .map(|f| format!("noor_{f}"))
                .collect::<Vec<_>>()
                .join(".");
            format!("__f->{}.{fp}", ld.c_name)
        };
        writeln!(
            out,
            "    if (__f->{}) {{ {df}(&{target}); __f->{} = 0; }}",
            ld.flag_name, ld.flag_name
        )
        .unwrap();
    }
    writeln!(out, "    __f->__state = -1;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__noor_out", c_type(info.out_ty, program))
    };
    writeln!(
        out,
        "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param});"
    )
    .unwrap();
}

struct PollEmitter<'a> {
    info: &'a AsyncFrameInfo,
    program: &'a IrProgram,
    await_counter: usize,
    scope_join_counter: usize,
    for_counter: usize,
    temp_counter: usize,
}

impl<'a> PollEmitter<'a> {
    fn rewrite_expr_vars(&self, expr: &IrExpr) -> IrExpr {
        let mut cloned = expr.clone();
        self.rewrite_expr_in_place(&mut cloned);
        cloned
    }

    fn rewrite_call_arg_in_place(&self, arg: &mut IrCallArg) {
        match arg {
            IrCallArg::Value { expr, .. } => self.rewrite_expr_in_place(expr),
            IrCallArg::CallbackLiteral { captures, .. } => {
                for cap in captures {
                    if self.info.var_set.contains(&cap.outer_c_name) {
                        cap.outer_c_name = format!("__f->{}", cap.outer_c_name);
                    }
                }
            }
            IrCallArg::CallbackParam { .. } => {}
        }
    }

    fn rewrite_expr_in_place(&self, expr: &mut IrExpr) {
        match &mut expr.kind {
            IrExprKind::Var { c_name, .. } => {
                if self.info.var_set.contains(c_name) {
                    *c_name = format!("__f->{c_name}");
                }
            }
            IrExprKind::Unary { expr: e, .. }
            | IrExprKind::Cast { expr: e, .. }
            | IrExprKind::Clone { expr: e }
            | IrExprKind::FieldAccess { base: e, .. }
            | IrExprKind::Print { arg: e }
        | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
            | IrExprKind::StringLen { expr: e }
        | IrExprKind::StringTrim { s: e }
            | IrExprKind::IntToString { expr: e }
        | IrExprKind::UIntToString { expr: e }
        | IrExprKind::FloatToString { expr: e }
        | IrExprKind::BoolToString { expr: e }
        | IrExprKind::StringFromByte { byte: e }
            | IrExprKind::ListLen { expr: e }
            | IrExprKind::ListPop { list: e, .. }
            | IrExprKind::Await { future: e, .. }
            | IrExprKind::BlockOn { future: e, .. }
            | IrExprKind::SpawnTask { future: e, .. }
            | IrExprKind::SleepMs { ms: e, .. }
            | IrExprKind::EnumVariantTagIs { expr: e, .. }
            | IrExprKind::EnumVariantField { expr: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. }
            | IrExprKind::MapLen { expr: e }
            | IrExprKind::PoolLen { expr: e }
            | IrExprKind::SharedGet { expr: e }
            | IrExprKind::SharedDowngrade { expr: e, .. }
            | IrExprKind::SharedWeakCount { expr: e }
            | IrExprKind::SharedStrongCount { expr: e }
            | IrExprKind::WeakUpgrade { weak: e, .. }
            | IrExprKind::WeakStrongCount { expr: e }
            | IrExprKind::WeakWeakCount { expr: e }
            | IrExprKind::SpanStart { expr: e }
            | IrExprKind::SpanLen { expr: e }
            | IrExprKind::ArenaBytesUsed { arena: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::PtrIsNull { ptr: e }
            | IrExprKind::PtrReadByte { ptr: e }
            | IrExprKind::PtrReadInt { ptr: e }
            | IrExprKind::PtrToString { ptr: e }
            | IrExprKind::FileReadAll { file: e }
            | IrExprKind::FileReadLine { file: e, .. }
            | IrExprKind::FileFlush { file: e }
            | IrExprKind::FileClose { file: e }
            | IrExprKind::ReadFile { path: e, .. }
            | IrExprKind::ChannelBounded { cap: e, .. }
            | IrExprKind::SharedNew { val: e, .. }
            | IrExprKind::MutexNew { val: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockNew { val: e, .. }
            | IrExprKind::RwLockGet { expr: e }
            | IrExprKind::AtomicIntNew { val: e }
            | IrExprKind::AtomicIntLoad { atom: e }
            | IrExprKind::AtomicBoolNew { val: e }
            | IrExprKind::AtomicBoolLoad { atom: e } => self.rewrite_expr_in_place(e),
            IrExprKind::StringWithCstr { s: e, callback }
            | IrExprKind::SharedWith { shared: e, callback }
            | IrExprKind::MutexLock { mutex: e, callback }
            | IrExprKind::RwLockRead { rwlock: e, callback }
            | IrExprKind::RwLockWrite { rwlock: e, callback } => {
                self.rewrite_expr_in_place(e);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::JoinFutures { f1, f2, .. }
            | IrExprKind::SelectFutures { f1, f2, .. }
            | IrExprKind::ChannelSend {
                channel: f1,
                val: f2,
            }
            | IrExprKind::SenderSend {
                sender: f1,
                val: f2,
            }
            | IrExprKind::ListPush { list: f1, item: f2 }
            | IrExprKind::MapContains { map: f1, key: f2 }
            | IrExprKind::PoolInsert {
                pool: f1,
                val: f2,
                ..
            }
            | IrExprKind::PoolContains {
                pool: f1,
                handle: f2,
            }
            | IrExprKind::PoolRemove {
                pool: f1,
                handle: f2,
                ..
            }
            | IrExprKind::AtomicIntStore { atom: f1, val: f2 }
            | IrExprKind::AtomicIntSwap { atom: f1, val: f2 }
            | IrExprKind::AtomicIntFetchAdd { atom: f1, delta: f2 }
            | IrExprKind::AtomicIntFetchSub { atom: f1, delta: f2 }
            | IrExprKind::AtomicBoolStore { atom: f1, val: f2 }
            | IrExprKind::AtomicBoolSwap { atom: f1, val: f2 } => {
                self.rewrite_expr_in_place(f1);
                self.rewrite_expr_in_place(f2);
            }
            IrExprKind::AtomicIntCmpExch {
                atom: a,
                expected: b,
                desired: c,
            }
            | IrExprKind::AtomicBoolCmpExch {
                atom: a,
                expected: b,
                desired: c,
            } => {
                self.rewrite_expr_in_place(a);
                self.rewrite_expr_in_place(b);
                self.rewrite_expr_in_place(c);
            }
            IrExprKind::ListSwap { list, i, j } => {
                self.rewrite_expr_in_place(list);
                self.rewrite_expr_in_place(i);
                self.rewrite_expr_in_place(j);
            }
            IrExprKind::MapInsert { map, key, val } => {
                self.rewrite_expr_in_place(map);
                self.rewrite_expr_in_place(key);
                self.rewrite_expr_in_place(val);
            }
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
            | IrExprKind::Index { base: left, index: right }
            | IrExprKind::SpanNew { start: left, len: right }
            | IrExprKind::ArenaAllocStr { arena: left, s: right }
            | IrExprKind::ArenaSlice { arena: left, span: right }
            | IrExprKind::ArenaAlloc { arena: left, val: right, .. }
            | IrExprKind::ArenaGet { arena: left, r: right, .. }
            | IrExprKind::MapRemove { map: left, key: right, .. }
            | IrExprKind::PoolGet { pool: left, handle: right }
            | IrExprKind::PtrOffset { ptr: left, bytes: right }
            | IrExprKind::PtrWriteByte { ptr: left, byte: right }
            | IrExprKind::PtrWriteInt { ptr: left, val: right }
            | IrExprKind::PtrToStringLen { ptr: left, len: right }
            | IrExprKind::FileOpen { path: left, mode: right, .. }
            | IrExprKind::FileWriteStr { file: left, s: right, .. }
            | IrExprKind::WriteFile { path: left, contents: right, .. } => {
                self.rewrite_expr_in_place(left);
                self.rewrite_expr_in_place(right);
            }
            IrExprKind::MapWith { map: left, key: right, callback }
            | IrExprKind::MapWithMut { map: left, key: right, callback }
            | IrExprKind::PoolWith { pool: left, handle: right, callback }
            | IrExprKind::PoolWithMut { pool: left, handle: right, callback }
            | IrExprKind::ArenaWithMut { arena: left, r: right, callback, .. } => {
                self.rewrite_expr_in_place(left);
                self.rewrite_expr_in_place(right);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::MapUpsert { map, key, default_val, callback } => {
                self.rewrite_expr_in_place(map);
                self.rewrite_expr_in_place(key);
                self.rewrite_expr_in_place(default_val);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, callback } => {
                self.rewrite_expr_in_place(pool);
                self.rewrite_expr_in_place(h1);
                self.rewrite_expr_in_place(h2);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::ListWithPairMut { list, i, j, callback, .. } => {
                self.rewrite_expr_in_place(list);
                self.rewrite_expr_in_place(i);
                self.rewrite_expr_in_place(j);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::ListWithSplitMut { list, mid, callback, .. } => {
                self.rewrite_expr_in_place(list);
                self.rewrite_expr_in_place(mid);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                self.rewrite_expr_in_place(arena);
                self.rewrite_expr_in_place(r);
                self.rewrite_expr_in_place(val);
            }
            IrExprKind::ExternCall { args, .. } => {
                for a in args {
                    self.rewrite_expr_in_place(a);
                }
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                for a in args {
                    self.rewrite_call_arg_in_place(a);
                }
            }
            IrExprKind::StructLit { fields, .. } => {
                for f in fields {
                    self.rewrite_expr_in_place(&mut f.value);
                }
            }
            IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
                for f in fields {
                    self.rewrite_expr_in_place(f);
                }
            }
            _ => {}
        }
    }

    fn emit_expr_hoisting_awaits(
        &mut self,
        out: &mut String,
        expr: &IrExpr,
        pad: &str,
    ) -> String {
        match &expr.kind {
            IrExprKind::Await { future, future_id } => {
                let fut_c = self.emit_expr_hoisting_awaits(out, future, pad);
                self.await_counter += 1;
                let k = self.await_counter;
                let sub = &self.program.futures[future_id.0];
                let sub_c = &sub.c_name;
                writeln!(out, "{pad}__f->__sub_{k} = {fut_c};").unwrap();
                writeln!(out, "{pad}__f->__state = {k};").unwrap();
                writeln!(out, "__noor_await_{k}:").unwrap();
                let res_arg = if sub.out_ty == Type::Void {
                    String::new()
                } else {
                    format!(", &__f->__ares_{k}")
                };
                writeln!(
                    out,
                    "{pad}if (!noor_poll_{sub_c}(&__f->__sub_{k}{res_arg})) return 0;"
                )
                .unwrap();
                writeln!(out, "{pad}__f->__sub_{k}.__state = -1;").unwrap();
                if sub.out_ty == Type::Void {
                    "((void)0)".to_string()
                } else {
                    format!("__f->__ares_{k}")
                }
            }
            _ if !expr_has_await(expr) => {
                let rw = self.rewrite_expr_vars(expr);
                emit_expr(&rw, self.program)
            }
            IrExprKind::Binary { left, op, right } => {
                let l = self.emit_expr_hoisting_awaits(out, left, pad);
                let r = self.emit_expr_hoisting_awaits(out, right, pad);
                let tmp = format!("__await_tmp_{}", self.next_tmp());
                let ct = c_type(expr.ty, self.program);
                let res_c = emit_safe_binary(*op, left.ty, &l, &r);
                writeln!(out, "{pad}{ct} {tmp} = {res_c};").unwrap();
                tmp
            }
            IrExprKind::Unary { op, expr: inner } => {
                let e = self.emit_expr_hoisting_awaits(out, inner, pad);
                emit_safe_unary(*op, inner.ty, &e)
            }
            IrExprKind::Cast {
                expr: inner,
                target_ty,
            } => {
                let e = self.emit_expr_hoisting_awaits(out, inner, pad);
                emit_safe_cast(inner.ty, *target_ty, &e, self.program)
            }
            IrExprKind::StringConcat { left, right } => {
                let l = self.emit_expr_hoisting_awaits(out, left, pad);
                let r = self.emit_expr_hoisting_awaits(out, right, pad);
                format!("noor_str_concat({l}, {r})")
            }
            IrExprKind::Call { c_callee, args } => {
                let mut arg_strs = Vec::new();
                for a in args {
                    if let IrCallArg::Value { mode, expr: ae } = a {
                        if *mode == ParamMode::Mut {
                            let rw = self.rewrite_expr_vars(ae);
                            arg_strs.push(emit_place_addr(&rw, self.program));
                        } else {
                            arg_strs.push(self.emit_expr_hoisting_awaits(out, ae, pad));
                        }
                    }
                }
                format!("{c_callee}({})", arg_strs.join(", "))
            }
            IrExprKind::StructLit { struct_id, fields } => {
                let sc = &self.program.structs[struct_id.0].c_name;
                let mut inits = Vec::with_capacity(fields.len());
                for f in fields {
                    let v_c = self.emit_expr_hoisting_awaits(out, &f.value, pad);
                    inits.push(format!(".noor_{} = {v_c}", f.name));
                }
                format!("((noor_{sc}){{ {} }})", inits.join(", "))
            }
            IrExprKind::EnumLit {
                enum_id,
                variant_idx,
                fields,
            } => {
                let ec = &self.program.enums[enum_id.0].c_name;
                let vname = &self.program.enums[enum_id.0].variants[*variant_idx].name;
                if fields.is_empty() {
                    format!("((noor_{ec}){{ .tag = noor_{ec}_Tag_{vname} }})")
                } else {
                    let mut inits = Vec::with_capacity(fields.len());
                    for (i, f) in fields.iter().enumerate() {
                        let fc = self.emit_expr_hoisting_awaits(out, f, pad);
                        inits.push(format!(".f{i} = {fc}"));
                    }
                    format!(
                        "((noor_{ec}){{ .tag = noor_{ec}_Tag_{vname}, .payload = {{ .v_{vname} = {{ {} }} }} }})",
                        inits.join(", ")
                    )
                }
            }
            IrExprKind::ListLit { list_id, items } => {
                let lc = &self.program.lists[list_id.0].c_name;
                let tmp = format!("__await_list_{}", self.next_tmp());
                writeln!(out, "{pad}noor_{lc} {tmp} = noor_list_new_{lc}();").unwrap();
                for item in items {
                    let ic = self.emit_expr_hoisting_awaits(out, item, pad);
                    writeln!(out, "{pad}noor_list_push_{lc}(&{tmp}, {ic});").unwrap();
                }
                tmp
            }
            IrExprKind::JoinFutures {
                f1,
                f2,
                future_id,
                ..
            } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let f1_c = self.emit_expr_hoisting_awaits(out, f1, pad);
                let f2_c = self.emit_expr_hoisting_awaits(out, f2, pad);
                format!(
                    "((noor_{fc}){{ .__state = 0, .d1 = 0, .d2 = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
                )
            }
            IrExprKind::SelectFutures {
                f1,
                f2,
                future_id,
                ..
            } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let f1_c = self.emit_expr_hoisting_awaits(out, f1, pad);
                let f2_c = self.emit_expr_hoisting_awaits(out, f2, pad);
                format!(
                    "((noor_{fc}){{ .__state = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
                )
            }
            IrExprKind::SpawnTask { future, future_id } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let fut_c = self.emit_expr_hoisting_awaits(out, future, pad);
                format!("__noor_spawn_{fc}({fut_c})")
            }
            IrExprKind::SleepMs { ms, future_id } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let ms_c = self.emit_expr_hoisting_awaits(out, ms, pad);
                format!("((noor_{fc}){{ .__state = 0, .ms = ({ms_c}), .deadline_ms = 0LL }})")
            }
            _ => {
                let rw = self.rewrite_expr_vars(expr);
                emit_expr(&rw, self.program)
            }
        }
    }

    fn next_tmp(&mut self) -> usize {
        let id = self.temp_counter;
        self.temp_counter += 1;
        id
    }

    fn emit_stmts(&mut self, out: &mut String, stmts: &[IrStmt], indent: usize) {
        let pad = "    ".repeat(indent);
        for stmt in stmts {
            match stmt {
                IrStmt::Let {
                    c_name,
                    ty,
                    value,
                    drop_flags,
                    ..
                } => {
                    let val_c = self.emit_expr_hoisting_awaits(out, value, &pad);
                    let _ = ty;
                    writeln!(out, "{pad}__f->{c_name} = {val_c};").unwrap();
                    for (_, fname) in drop_flags {
                        writeln!(out, "{pad}__f->{fname} = 1;").unwrap();
                    }
                }
                IrStmt::Assign {
                    target,
                    op,
                    value,
                    drop_old,
                } => {
                    let rw_target = self.rewrite_expr_vars(target);
                    let target_ptr = emit_place_addr(&rw_target, self.program);
                    let val_c = self.emit_expr_hoisting_awaits(out, value, &pad);
                    if *drop_old && type_needs_drop(target.ty, self.program) {
                        let df = drop_fn_name(target.ty, self.program);
                        writeln!(out, "{pad}{df}({target_ptr});").unwrap();
                    }
                    if *op != AssignOp::Assign && target.ty.is_int() {
                        let bin_op = match op {
                            AssignOp::AddAssign => BinaryOp::Add,
                            AssignOp::SubAssign => BinaryOp::Sub,
                            AssignOp::MulAssign => BinaryOp::Mul,
                            AssignOp::DivAssign => BinaryOp::Div,
                            AssignOp::ModAssign => BinaryOp::Mod,
                            AssignOp::BitAndAssign => BinaryOp::BitAnd,
                            AssignOp::BitOrAssign => BinaryOp::BitOr,
                            AssignOp::BitXorAssign => BinaryOp::BitXor,
                            AssignOp::ShlAssign => BinaryOp::Shl,
                            AssignOp::ShrAssign => BinaryOp::Shr,
                            AssignOp::Assign => unreachable!(),
                        };
                        let tmp = format!("__await_slot_{}", self.next_tmp());
                        let elem_c = c_type(target.ty, self.program);
                        let res_c = emit_safe_binary(bin_op, target.ty, &format!("*{tmp}"), &val_c);
                        writeln!(out, "{pad}{elem_c} *{tmp} = {target_ptr};").unwrap();
                        writeln!(out, "{pad}*{tmp} = {res_c};").unwrap();
                    } else {
                        let op_str = match op {
                            AssignOp::Assign => "=",
                            AssignOp::AddAssign => "+=",
                            AssignOp::SubAssign => "-=",
                            AssignOp::MulAssign => "*=",
                            AssignOp::DivAssign => "/=",
                            AssignOp::ModAssign => "%=",
                            AssignOp::BitAndAssign => "&=",
                            AssignOp::BitOrAssign => "|=",
                            AssignOp::BitXorAssign => "^=",
                            AssignOp::ShlAssign => "<<=",
                            AssignOp::ShrAssign => ">>=",
                        };
                        writeln!(out, "{pad}*({target_ptr}) {op_str} {val_c};").unwrap();
                    }
                }
                IrStmt::Expr(e) => {
                    let e_c = self.emit_expr_hoisting_awaits(out, e, &pad);
                    if !matches!(e.kind, IrExprKind::Await { .. }) {
                        if e.ty != Type::Void {
                            writeln!(out, "{pad}(void){e_c};").unwrap();
                        } else {
                            writeln!(out, "{pad}{e_c};").unwrap();
                        }
                    }
                }
                IrStmt::Return { value, drops } => {
                    if let Some((v, _)) = value {
                        let val_c = self.emit_expr_hoisting_awaits(out, v, &pad);
                        writeln!(out, "{pad}*__noor_out = {val_c};").unwrap();
                    }
                    self.emit_stmts(out, drops, indent);
                    writeln!(out, "{pad}__f->__state = -1;").unwrap();
                    writeln!(out, "{pad}return 1;").unwrap();
                }
                IrStmt::DropDirect {
                    local_c_name,
                    path,
                    ty,
                } => {
                    let df = drop_fn_name(*ty, self.program);
                    if path.is_empty() {
                        writeln!(out, "{pad}{df}(&__f->{local_c_name});").unwrap();
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        writeln!(out, "{pad}{df}(&__f->{local_c_name}.{field_path});").unwrap();
                    }
                    for ld in &self.info.leaf_drops {
                        if ld.c_name == *local_c_name && ld.path.starts_with(path) {
                            writeln!(out, "{pad}__f->{} = 0;", ld.flag_name).unwrap();
                        }
                    }
                }
                IrStmt::DropIfFlag {
                    flag_name,
                    local_c_name,
                    path,
                    ty,
                } => {
                    let df = drop_fn_name(*ty, self.program);
                    if path.is_empty() {
                        writeln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}); __f->{flag_name} = 0; }}"
                        )
                        .unwrap();
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        writeln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}.{field_path}); __f->{flag_name} = 0; }}"
                        )
                        .unwrap();
                    }
                }
                IrStmt::DropTemp { expr } => {
                    let rw = self.rewrite_expr_vars(expr);
                    let df = drop_fn_name(expr.ty, self.program);
                    let ptr = emit_place_addr(&rw, self.program);
                    writeln!(out, "{pad}{df}({ptr});").unwrap();
                }
                IrStmt::SetDropFlag { flag_name, active } => {
                    let v = if *active { 1 } else { 0 };
                    writeln!(out, "{pad}__f->{flag_name} = {v};").unwrap();
                }
                IrStmt::Scope(body) => {
                    writeln!(out, "{pad}{{").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::AsyncScope { scope_var, body } => {
                    writeln!(out, "{pad}__noor_async_scope_init(&__f->{scope_var});").unwrap();
                    writeln!(out, "{pad}{{").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::AsyncScopeSpawn {
                    scope_var,
                    future_id,
                    fn_c_name,
                    captures,
                } => {
                    let fc = &self.program.futures[future_id.0].c_name;
                    let args_c = captures
                        .iter()
                        .map(|cap| {
                            let base = if self.info.var_set.contains(&cap.outer_c_name) {
                                format!("__f->{}", cap.outer_c_name)
                            } else {
                                cap.outer_c_name.clone()
                            };
                            if cap.outer_is_mut_param {
                                base
                            } else {
                                format!("&{base}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let tmp_sp = format!("__noor_asp_{}", self.next_tmp());
                    writeln!(out, "{pad}noor_{fc} *{tmp_sp} = (noor_{fc} *)malloc(sizeof(noor_{fc}));").unwrap();
                    writeln!(out, "{pad}if (NOOR_UNLIKELY(!{tmp_sp})) abort();").unwrap();
                    writeln!(out, "{pad}*{tmp_sp} = {fn_c_name}({args_c});").unwrap();
                    writeln!(
                        out,
                        "{pad}__noor_async_scope_push(&__f->{scope_var}, {tmp_sp}, __noor_task_poll_{fc}, __noor_task_drop_{fc});"
                    )
                    .unwrap();
                }
                IrStmt::AsyncScopeJoin { scope_var } => {
                    self.scope_join_counter += 1;
                    let join_idx = self.scope_join_counter;
                    let state_id = self.info.awaits.len() + join_idx;
                    writeln!(out, "{pad}__f->__state = {state_id};").unwrap();
                    writeln!(out, "__noor_ascope_join_{join_idx}:").unwrap();
                    writeln!(
                        out,
                        "{pad}if (!__noor_async_scope_poll(&__f->{scope_var})) return 0;"
                    )
                    .unwrap();
                }
                IrStmt::SyncScope { .. }
                | IrStmt::SyncScopeSpawn { .. }
                | IrStmt::SyncScopeJoin { .. } => {
                    unreachable!("sync scope statements do not occur in task fun")
                }
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let cond_c = self.emit_expr_hoisting_awaits(out, cond, &pad);
                    writeln!(out, "{pad}if (!!({cond_c})) {{").unwrap();
                    self.emit_stmts(out, then_body, indent + 1);
                    if let Some(eb) = else_body {
                        writeln!(out, "{pad}}} else {{").unwrap();
                        self.emit_stmts(out, eb, indent + 1);
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::While { cond, body } => {
                    writeln!(out, "{pad}while (1) {{").unwrap();
                    let inner_pad = "    ".repeat(indent + 1);
                    let cond_c = self.emit_expr_hoisting_awaits(out, cond, &inner_pad);
                    writeln!(out, "{inner_pad}if (!({cond_c})) break;").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::ForRange {
                    var_c_name,
                    start,
                    end,
                    body,
                } => {
                    let s_c = self.emit_expr_hoisting_awaits(out, start, &pad);
                    let e_c = self.emit_expr_hoisting_awaits(out, end, &pad);
                    writeln!(
                        out,
                        "{pad}for (__f->{var_c_name} = {s_c}; __f->{var_c_name} < {e_c}; __f->{var_c_name}++) {{"
                    )
                    .unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::For {
                    var_c_name,
                    iter,
                    drop_temp_iter,
                    body,
                    ..
                } => {
                    let lid = self.for_counter;
                    self.for_counter += 1;
                    let iter_c = self.emit_expr_hoisting_awaits(out, iter, &pad);
                    let iter_ref = if *drop_temp_iter {
                        writeln!(out, "{pad}__f->__fl_iter_{lid} = {iter_c};").unwrap();
                        writeln!(out, "{pad}__f->__fl_init_{lid} = 1;").unwrap();
                        format!("__f->__fl_iter_{lid}")
                    } else {
                        iter_c
                    };
                    let data_field = if matches!(iter.ty, Type::Pool(_)) {
                        "values"
                    } else {
                        "data"
                    };
                    writeln!(out, "{pad}__f->__fl_len_{lid} = ({iter_ref}).len;").unwrap();
                    writeln!(
                        out,
                        "{pad}for (__f->__fl_i_{lid} = 0LL; __f->__fl_i_{lid} < __f->__fl_len_{lid}; __f->__fl_i_{lid}++) {{"
                    )
                    .unwrap();
                    let inner_pad = "    ".repeat(indent + 1);
                    writeln!(
                        out,
                        "{inner_pad}__f->{var_c_name} = ({iter_ref}).{data_field}[__f->__fl_i_{lid}];"
                    )
                    .unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                    if *drop_temp_iter {
                        let df = drop_fn_name(iter.ty, self.program);
                        writeln!(out, "{pad}{df}(&__f->__fl_iter_{lid});").unwrap();
                        writeln!(out, "{pad}__f->__fl_init_{lid} = 0;").unwrap();
                    }
                }
                IrStmt::Break => writeln!(out, "{pad}break;").unwrap(),
                IrStmt::Continue => writeln!(out, "{pad}continue;").unwrap(),
                IrStmt::Match { expr, arms, .. } => {
                    let scrut_c = self.emit_expr_hoisting_awaits(out, expr, &pad);
                    let tmp_id = self.next_tmp();
                    let tmp_name = format!("__noor_amatch_{tmp_id}");
                    let scrut_ty = c_type(expr.ty, self.program);
                    writeln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_c};").unwrap();
                    let end_label = format!("__noor_amatch_end_{tmp_id}");
                    for arm in arms {
                        let mut conds = Vec::new();
                        let mut bindings = Vec::new();
                        collect_pattern_checks(
                            &arm.pattern,
                            &tmp_name,
                            self.program,
                            &mut conds,
                            &mut bindings,
                        );
                        let cond_str = if conds.is_empty() {
                            "1".to_string()
                        } else {
                            conds.join(" && ")
                        };
                        writeln!(out, "{pad}if ({cond_str}) {{").unwrap();
                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, _, access_expr) in bindings {
                            writeln!(out, "{inner_pad}__f->{var_c_name} = {access_expr};").unwrap();
                        }
                        if let Some(guard) = &arm.guard {
                            let g_c = self.emit_expr_hoisting_awaits(out, guard, &inner_pad);
                            writeln!(out, "{inner_pad}if ({g_c}) {{").unwrap();
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{inner_pad}    __f->{fname} = 1;").unwrap();
                            }
                            self.emit_stmts(out, &arm.body, indent + 2);
                            writeln!(out, "{inner_pad}    goto {end_label};").unwrap();
                            writeln!(out, "{inner_pad}}}").unwrap();
                        } else {
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{inner_pad}__f->{fname} = 1;").unwrap();
                            }
                            self.emit_stmts(out, &arm.body, indent + 1);
                            writeln!(out, "{inner_pad}goto {end_label};").unwrap();
                        }
                        writeln!(out, "{pad}}}").unwrap();
                    }
                    writeln!(out, "{pad}abort(); __builtin_unreachable();").unwrap();
                    writeln!(out, "{end_label}: (void)0;").unwrap();
                }
                IrStmt::Line(_) => {}
            }
        }
    }
}

fn expr_has_await(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Await { .. } => true,
        IrExprKind::BlockOn { future, .. } | IrExprKind::SpawnTask { future, .. } => {
            expr_has_await(future)
        }
        IrExprKind::SleepMs { ms, .. } => expr_has_await(ms),
        IrExprKind::JoinFutures { f1, f2, .. } | IrExprKind::SelectFutures { f1, f2, .. } => {
            expr_has_await(f1) || expr_has_await(f2)
        }
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Cast { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Print { arg: e }
        | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
        | IrExprKind::StringLen { expr: e }
        | IrExprKind::StringTrim { s: e }
        | IrExprKind::IntToString { expr: e }
        | IrExprKind::UIntToString { expr: e }
        | IrExprKind::FloatToString { expr: e }
        | IrExprKind::BoolToString { expr: e }
        | IrExprKind::StringFromByte { byte: e }
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => expr_has_await(e),
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::StringContains { s: left, arg: right }
        | IrExprKind::StringStartsWith { s: left, arg: right }
        | IrExprKind::StringCompare { s: left, arg: right }
        | IrExprKind::StringEndsWith { s: left, arg: right }
        | IrExprKind::StringSplit { s: left, arg: right, .. }
        | IrExprKind::Index { base: left, index: right } => {
            expr_has_await(left) || expr_has_await(right)
        }
        IrExprKind::Call { args, .. } => args
            .iter()
            .any(|a| matches!(a, IrCallArg::Value { expr, .. } if expr_has_await(expr))),
        IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_has_await(&f.value)),
        IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
            fields.iter().any(expr_has_await)
        }
        _ => false,
    }
}

pub(super) fn emit_async_function(
    out: &mut String,
    func: &IrFunction,
    program: &IrProgram,
    _opts: CodegenOptions,
) {
    let info = build_frame_info(func, program);
    let fut_c = &info.fut_c;

    let mut param_strs = Vec::new();
    for p in &func.params {
        if let IrParam::Value { mode, c_name, ty, .. } = p {
            if *mode == ParamMode::Mut {
                param_strs.push(format!("{} *{c_name}", c_type(*ty, program)));
            } else {
                param_strs.push(format!("{} {c_name}", c_type(*ty, program)));
            }
        }
    }
    let sig_params = if param_strs.is_empty() {
        "void".to_string()
    } else {
        param_strs.join(", ")
    };
    writeln!(out, "noor_{fut_c} {}({sig_params}) {{", func.c_name).unwrap();
    writeln!(out, "    noor_{fut_c} __f = {{0}};").unwrap();
    writeln!(out, "    __f.__state = 0;").unwrap();
    for p in &func.params {
        if let IrParam::Value { c_name, .. } = p {
            writeln!(out, "    __f.{c_name} = {c_name};").unwrap();
        }
    }
    for (_, fname) in &func.param_drop_flags {
        writeln!(out, "    __f.{fname} = 1;").unwrap();
    }
    writeln!(out, "    return __f;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__noor_out", c_type(info.out_ty, program))
    };
    writeln!(
        out,
        "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param}) {{"
    )
    .unwrap();
    writeln!(out, "    switch (__f->__state) {{").unwrap();
    writeln!(out, "        case 0: break;").unwrap();
    for (k, _) in &info.awaits {
        writeln!(out, "        case {k}: goto __noor_await_{k};").unwrap();
    }
    for join_idx in 1..=info.async_scope_joins {
        let state_id = info.awaits.len() + join_idx;
        writeln!(out, "        case {state_id}: goto __noor_ascope_join_{join_idx};").unwrap();
    }
    writeln!(out, "        default: return 1;").unwrap();
    writeln!(out, "    }}").unwrap();

    let mut emitter = PollEmitter {
        info: &info,
        program,
        await_counter: 0,
        scope_join_counter: 0,
        for_counter: 0,
        temp_counter: 0,
    };
    emitter.emit_stmts(out, &func.body, 1);

    writeln!(out, "    __f->__state = -1;").unwrap();
    writeln!(out, "    return 1;").unwrap();
    writeln!(out, "}}").unwrap();
}
