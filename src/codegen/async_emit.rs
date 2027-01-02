use std::collections::{HashMap, HashSet};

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
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::ListWithCapacity { cap: e, .. }
        | IrExprKind::ListClear { list: e }
        | IrExprKind::ListPop { list: e, .. }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => collect_awaits_in_expr(e, awaits),
        IrExprKind::BuiltinCall { args, .. } => {
            for a in args {
                collect_awaits_in_expr(a, awaits);
            }
        }
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::ListReserve { list: left, additional: right }
        | IrExprKind::ListTruncate { list: left, new_len: right }
        | IrExprKind::ListTryGet { list: left, index: right, .. }
        | IrExprKind::MapTryGet { map: left, key: right, .. }
        | IrExprKind::PoolTryGet { pool: left, handle: right, .. }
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

pub(super) fn emit_all_async_frames_and_decls(
    out: &mut String,
    program: &IrProgram,
    reachable_fns: Option<&HashSet<String>>,
) {
    emit_reactor_runtime(out);

    let mut fn_by_fid: HashMap<FutureId, &IrFunction> = HashMap::new();
    for func in &program.functions {
        if let Some(fid) = func.future_id {
            fn_by_fid.insert(fid, func);
        }
    }

    fn is_future_reachable(
        fid: FutureId,
        program: &IrProgram,
        fn_by_fid: &HashMap<FutureId, &IrFunction>,
        reachable: &HashSet<String>,
    ) -> bool {
        match program.futures[fid.0].kind {
            FutureKind::Yield | FutureKind::Sleep => true,
            FutureKind::User => fn_by_fid
                .get(&fid)
                .is_some_and(|func| reachable.contains(&func.c_name)),
            FutureKind::Join(f1, f2) | FutureKind::Select(f1, f2) => {
                is_future_reachable(f1, program, fn_by_fid, reachable)
                    && is_future_reachable(f2, program, fn_by_fid, reachable)
            }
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
                emit!(out, "struct noor_{fc} {{ int __state; }};
NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}
NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{ if (__f->__state == 0) {{ __f->__state = 1; __noor_yielded = 1; return 0; }} __f->__state = -1; return 1; }}

");
            }
            FutureKind::Sleep => {
                let fc = &fut.c_name;
                emit!(out, "struct noor_{fc} {{ int __state; long long ms; long long deadline_ms; }};
NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}
NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{
    long long now = __noor_now_ms();
    if (__f->__state == 0) {{
        __f->deadline_ms = now + (__f->ms > 0LL ? __f->ms : 0LL);
        __f->__state = 1;
    }}
    if (now >= __f->deadline_ms) {{
        __f->__state = -1;
        return 1;
    }}
    if (__noor_next_wake_ms < 0LL || __f->deadline_ms < __noor_next_wake_ms) __noor_next_wake_ms = __f->deadline_ms;
    return 0;
}}

");
            }
            FutureKind::Join(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1c = &program.futures[f1.0].c_name;
                let f2c = &program.futures[f2.0].c_name;
                emit!(out, "struct noor_{fc} {{ int __state; _Bool d1; _Bool d2; noor_{f1c} s1; noor_{f2c} s2; }};
NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{
    if (!__f || __f->__state < 0) return;
    if (!__f->d1) noor_drop_{f1c}(&__f->s1);
    if (!__f->d2) noor_drop_{f2c}(&__f->s2);
    __f->__state = -1;
}}
NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{
    if (__f->__state < 0) return 1;
    __f->__state = 1;
    if (!__f->d1 && noor_poll_{f1c}(&__f->s1)) {{ __f->d1 = 1; __f->s1.__state = -1; }}
    if (!__f->d2 && noor_poll_{f2c}(&__f->s2)) {{ __f->d2 = 1; __f->s2.__state = -1; }}
    if (__f->d1 && __f->d2) {{ __f->__state = -1; return 1; }}
    return 0;
}}

");
            }
            FutureKind::Select(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1_fut = &program.futures[f1.0];
                let f2_fut = &program.futures[f2.0];
                let f1c = &f1_fut.c_name;
                let f2c = &f2_fut.c_name;
                emit!(out, "struct noor_{fc} {{ int __state; noor_{f1c} s1; noor_{f2c} s2; }};
NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{
    if (!__f || __f->__state < 0) return;
    noor_drop_{f1c}(&__f->s1);
    noor_drop_{f2c}(&__f->s2);
    __f->__state = -1;
}}
NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f, long long *__noor_out) {{
    if (__f->__state < 0) return 1;
    __f->__state = 1;
");
                if f1_fut.out_ty == Type::Void {
                    emitln!(
                        out,
                        "    if (noor_poll_{f1c}(&__f->s1)) {{ __f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }}"
                    );
                } else {
                    let o1c = c_type(f1_fut.out_ty, program);
                    let drop_r1 = if type_needs_drop(f1_fut.out_ty, program) {
                        format!("{}(&__r1); ", drop_fn_name(f1_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    emitln!(
                        out,
                        "    {{ {o1c} __r1; if (noor_poll_{f1c}(&__f->s1, &__r1)) {{ {drop_r1}__f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }} }}"
                    );
                }
                if f2_fut.out_ty == Type::Void {
                    emitln!(
                        out,
                        "    if (noor_poll_{f2c}(&__f->s2)) {{ __f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }}"
                    );
                } else {
                    let o2c = c_type(f2_fut.out_ty, program);
                    let drop_r2 = if type_needs_drop(f2_fut.out_ty, program) {
                        format!("{}(&__r2); ", drop_fn_name(f2_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    emitln!(
                        out,
                        "    {{ {o2c} __r2; if (noor_poll_{f2c}(&__f->s2, &__r2)) {{ {drop_r2}__f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }} }}"
                    );
                }
                emit!(out, "    return 0;
}}

");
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
            emit!(out, "NOOR_UNUSED static int __noor_task_poll_{fc}(void *__p) {{ return noor_poll_{fc}((noor_{fc} *)__p); }}
NOOR_UNUSED static void __noor_task_drop_{fc}(void *__p) {{ noor_drop_{fc}((noor_{fc} *)__p); }}
NOOR_UNUSED static inline void __noor_spawn_{fc}(noor_{fc} __fut) {{ noor_{fc} *__h = (noor_{fc} *)malloc(sizeof(noor_{fc})); *__h = __fut; __noor_spawn_task(__h, __noor_task_poll_{fc}, __noor_task_drop_{fc}); }}

");
        }
    }

    for i in 0..program.futures.len() {
        let fid = FutureId(i);
        if let Some(rf) = reachable_fns
            && !is_future_reachable(fid, program, &fn_by_fid, rf)
        {
            continue;
        }
        emit_one(
            fid,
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

    emitln!(out, "struct noor_{fut_c} {{");
    emitln!(out, "    int __state;");
    for (v_c, v_ty) in &info.vars {
        let ct = c_type(*v_ty, program);
        if info.ptr_vars.contains(v_c) {
            emitln!(out, "    {ct} *{v_c};");
        } else {
            emitln!(out, "    {ct} {v_c};");
        }
    }
    for scope_var in &info.async_scopes {
        emitln!(out, "    __NoorAsyncScope {scope_var};");
    }
    for fname in &info.flags {
        emitln!(out, "    _Bool {fname};");
    }
    for (lid, iter_ty, drop_temp) in &info.for_loops {
        emitln!(out, "    long long __fl_i_{lid};");
        emitln!(out, "    long long __fl_len_{lid};");
        if *drop_temp {
            let it_c = c_type(*iter_ty, program);
            emitln!(out, "    {it_c} __fl_iter_{lid};");
            emitln!(out, "    _Bool __fl_init_{lid};");
        }
    }
    for (k, sub_fid) in &info.awaits {
        let sub = &program.futures[sub_fid.0];
        emitln!(out, "    noor_{} __sub_{k};", sub.c_name);
        if sub.out_ty != Type::Void {
            let sub_out_c = c_type(sub.out_ty, program);
            emitln!(out, "    {sub_out_c} __ares_{k};");
        }
    }
    emitln!(out, "}};");
    emitln!(out);
}

fn emit_async_drop_and_poll_decl(out: &mut String, info: &AsyncFrameInfo, program: &IrProgram) {
    let fut_c = &info.fut_c;

    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{fut_c}(noor_{fut_c} *__f) {{"
    );
    emitln!(out, "    if (!__f || __f->__state < 0) return;");
    if !info.awaits.is_empty() {
        emitln!(out, "    switch (__f->__state) {{");
        for (k, sub_fid) in &info.awaits {
            let sub_c = &program.futures[sub_fid.0].c_name;
            emitln!(
                out,
                "        case {k}: noor_drop_{sub_c}(&__f->__sub_{k}); break;"
            );
        }
        emitln!(out, "        default: break;");
        emitln!(out, "    }}");
    }
    for (lid, iter_ty, drop_temp) in info.for_loops.iter().rev() {
        if *drop_temp {
            let df = drop_fn_name(*iter_ty, program);
            emitln!(
                out,
                "    if (__f->__fl_init_{lid}) {{ {df}(&__f->__fl_iter_{lid}); __f->__fl_init_{lid} = 0; }}"
            );
        }
    }
    for scope_var in info.async_scopes.iter().rev() {
        emitln!(out, "    __noor_async_scope_drop(&__f->{scope_var});");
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
        emitln!(
            out,
            "    if (__f->{}) {{ {df}(&{target}); __f->{} = 0; }}",
            ld.flag_name, ld.flag_name
        );
    }
    emit!(out, "    __f->__state = -1;
}}

");

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__noor_out", c_type(info.out_ty, program))
    };
    emitln!(
        out,
        "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param});"
    );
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
            | IrExprKind::ListLen { expr: e }
            | IrExprKind::ListWithCapacity { cap: e, .. }
            | IrExprKind::ListClear { list: e }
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
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::ChannelBounded { cap: e, .. }
            | IrExprKind::SharedNew { val: e, .. }
            | IrExprKind::MutexNew { val: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockNew { val: e, .. }
            | IrExprKind::RwLockGet { expr: e } => self.rewrite_expr_in_place(e),
            IrExprKind::BuiltinCall { args, .. } => {
                for a in args {
                    self.rewrite_expr_in_place(a);
                }
            }
            IrExprKind::StringWithCstr { s: e, callback }
            | IrExprKind::StringWithBytes { s: e, callback, .. }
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
            | IrExprKind::ListReserve { list: f1, additional: f2 }
            | IrExprKind::ListTruncate { list: f1, new_len: f2 }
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
            => {
                self.rewrite_expr_in_place(f1);
                self.rewrite_expr_in_place(f2);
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
            | IrExprKind::ListTryGet { list: left, index: right, .. }
            | IrExprKind::MapTryGet { map: left, key: right, .. }
            | IrExprKind::PoolTryGet { pool: left, handle: right, .. }
            | IrExprKind::Index { base: left, index: right }
            | IrExprKind::ArenaAlloc { arena: left, val: right, .. }
            | IrExprKind::ArenaGet { arena: left, r: right, .. }
            | IrExprKind::MapRemove { map: left, key: right, .. }
            | IrExprKind::PoolGet { pool: left, handle: right } => {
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
                emit!(out, "{pad}__f->__sub_{k} = {fut_c};
{pad}__f->__state = {k};
__noor_await_{k}:
");
                let res_arg = if sub.out_ty == Type::Void {
                    String::new()
                } else {
                    format!(", &__f->__ares_{k}")
                };
                emitln!(
                    out,
                    "{pad}if (!noor_poll_{sub_c}(&__f->__sub_{k}{res_arg})) return 0;"
                );
                emitln!(out, "{pad}__f->__sub_{k}.__state = -1;");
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
                emitln!(out, "{pad}{ct} {tmp} = {res_c};");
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
            IrExprKind::BuiltinCall { op: BuiltinOp::StringConcat, args } => {
                let l = self.emit_expr_hoisting_awaits(out, &args[0], pad);
                let r = self.emit_expr_hoisting_awaits(out, &args[1], pad);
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
                emitln!(out, "{pad}noor_{lc} {tmp} = noor_list_new_{lc}();");
                for item in items {
                    let ic = self.emit_expr_hoisting_awaits(out, item, pad);
                    emitln!(out, "{pad}noor_list_push_{lc}(&{tmp}, {ic});");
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
                    emitln!(out, "{pad}__f->{c_name} = {val_c};");
                    for (_, fname) in drop_flags {
                        emitln!(out, "{pad}__f->{fname} = 1;");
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
                        emitln!(out, "{pad}{df}({target_ptr});");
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
                        emitln!(out, "{pad}{elem_c} *{tmp} = {target_ptr};");
                        emitln!(out, "{pad}*{tmp} = {res_c};");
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
                        emitln!(out, "{pad}*({target_ptr}) {op_str} {val_c};");
                    }
                }
                IrStmt::Expr(e) => {
                    let e_c = self.emit_expr_hoisting_awaits(out, e, &pad);
                    if !matches!(e.kind, IrExprKind::Await { .. }) {
                        if e.ty != Type::Void {
                            emitln!(out, "{pad}(void){e_c};");
                        } else {
                            emitln!(out, "{pad}{e_c};");
                        }
                    }
                }
                IrStmt::Return { value, drops } => {
                    if let Some((v, _)) = value {
                        let val_c = self.emit_expr_hoisting_awaits(out, v, &pad);
                        emitln!(out, "{pad}*__noor_out = {val_c};");
                    }
                    self.emit_stmts(out, drops, indent);
                    emitln!(out, "{pad}__f->__state = -1;");
                    emitln!(out, "{pad}return 1;");
                }
                IrStmt::DropDirect {
                    local_c_name,
                    path,
                    ty,
                } => {
                    let df = drop_fn_name(*ty, self.program);
                    if path.is_empty() {
                        emitln!(out, "{pad}{df}(&__f->{local_c_name});");
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        emitln!(out, "{pad}{df}(&__f->{local_c_name}.{field_path});");
                    }
                    for ld in &self.info.leaf_drops {
                        if ld.c_name == *local_c_name && ld.path.starts_with(path) {
                            emitln!(out, "{pad}__f->{} = 0;", ld.flag_name);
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
                        emitln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}); __f->{flag_name} = 0; }}"
                        );
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        emitln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}.{field_path}); __f->{flag_name} = 0; }}"
                        );
                    }
                }
                IrStmt::DropTemp { expr } => {
                    let rw = self.rewrite_expr_vars(expr);
                    let df = drop_fn_name(expr.ty, self.program);
                    let ptr = emit_place_addr(&rw, self.program);
                    emitln!(out, "{pad}{df}({ptr});");
                }
                IrStmt::SetDropFlag { flag_name, active } => {
                    let v = if *active { 1 } else { 0 };
                    emitln!(out, "{pad}__f->{flag_name} = {v};");
                }
                IrStmt::Scope(body) => {
                    emitln!(out, "{pad}{{");
                    self.emit_stmts(out, body, indent + 1);
                    emitln!(out, "{pad}}}");
                }
                IrStmt::AsyncScope { scope_var, body } => {
                    emitln!(out, "{pad}__noor_async_scope_init(&__f->{scope_var});");
                    emitln!(out, "{pad}{{");
                    self.emit_stmts(out, body, indent + 1);
                    emitln!(out, "{pad}}}");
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
                    emit!(out, "{pad}noor_{fc} *{tmp_sp} = (noor_{fc} *)malloc(sizeof(noor_{fc}));
{pad}if (NOOR_UNLIKELY(!{tmp_sp})) abort();
{pad}*{tmp_sp} = {fn_c_name}({args_c});
{pad}__noor_async_scope_push(&__f->{scope_var}, {tmp_sp}, __noor_task_poll_{fc}, __noor_task_drop_{fc});
");
                }
                IrStmt::AsyncScopeJoin { scope_var } => {
                    self.scope_join_counter += 1;
                    let join_idx = self.scope_join_counter;
                    let state_id = self.info.awaits.len() + join_idx;
                    emit!(out, "{pad}__f->__state = {state_id};
__noor_ascope_join_{join_idx}:
{pad}if (!__noor_async_scope_poll(&__f->{scope_var})) return 0;
");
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
                    emitln!(out, "{pad}if (!!({cond_c})) {{");
                    self.emit_stmts(out, then_body, indent + 1);
                    if let Some(eb) = else_body {
                        emitln!(out, "{pad}}} else {{");
                        self.emit_stmts(out, eb, indent + 1);
                    }
                    emitln!(out, "{pad}}}");
                }
                IrStmt::While { cond, body } => {
                    emitln!(out, "{pad}while (1) {{");
                    let inner_pad = "    ".repeat(indent + 1);
                    let cond_c = self.emit_expr_hoisting_awaits(out, cond, &inner_pad);
                    emitln!(out, "{inner_pad}if (!({cond_c})) break;");
                    self.emit_stmts(out, body, indent + 1);
                    emitln!(out, "{pad}}}");
                }
                IrStmt::ForRange {
                    var_c_name,
                    start,
                    end,
                    body,
                } => {
                    let s_c = self.emit_expr_hoisting_awaits(out, start, &pad);
                    let e_c = self.emit_expr_hoisting_awaits(out, end, &pad);
                    emitln!(
                        out,
                        "{pad}for (__f->{var_c_name} = {s_c}; __f->{var_c_name} < {e_c}; __f->{var_c_name}++) {{"
                    );
                    self.emit_stmts(out, body, indent + 1);
                    emitln!(out, "{pad}}}");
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
                        emitln!(out, "{pad}__f->__fl_iter_{lid} = {iter_c};");
                        emitln!(out, "{pad}__f->__fl_init_{lid} = 1;");
                        format!("__f->__fl_iter_{lid}")
                    } else {
                        iter_c
                    };
                    let data_field = if matches!(iter.ty, Type::Pool(_)) {
                        "values"
                    } else {
                        "data"
                    };
                    emitln!(out, "{pad}__f->__fl_len_{lid} = ({iter_ref}).len;");
                    emitln!(
                        out,
                        "{pad}for (__f->__fl_i_{lid} = 0LL; __f->__fl_i_{lid} < __f->__fl_len_{lid}; __f->__fl_i_{lid}++) {{"
                    );
                    let inner_pad = "    ".repeat(indent + 1);
                    emitln!(
                        out,
                        "{inner_pad}__f->{var_c_name} = ({iter_ref}).{data_field}[__f->__fl_i_{lid}];"
                    );
                    self.emit_stmts(out, body, indent + 1);
                    emitln!(out, "{pad}}}");
                    if *drop_temp_iter {
                        let df = drop_fn_name(iter.ty, self.program);
                        emitln!(out, "{pad}{df}(&__f->__fl_iter_{lid});");
                        emitln!(out, "{pad}__f->__fl_init_{lid} = 0;");
                    }
                }
                IrStmt::Break => emitln!(out, "{pad}break;"),
                IrStmt::Continue => emitln!(out, "{pad}continue;"),
                IrStmt::Match { expr, arms, .. } => {
                    let scrut_c = self.emit_expr_hoisting_awaits(out, expr, &pad);
                    let tmp_id = self.next_tmp();
                    let tmp_name = format!("__noor_amatch_{tmp_id}");
                    let scrut_ty = c_type(expr.ty, self.program);
                    emitln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_c};");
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
                        emitln!(out, "{pad}if ({cond_str}) {{");
                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, _, access_expr) in bindings {
                            emitln!(out, "{inner_pad}__f->{var_c_name} = {access_expr};");
                        }
                        if let Some(guard) = &arm.guard {
                            let g_c = self.emit_expr_hoisting_awaits(out, guard, &inner_pad);
                            emitln!(out, "{inner_pad}if ({g_c}) {{");
                            for (_, fname) in &arm.arm_drop_flags {
                                emitln!(out, "{inner_pad}    __f->{fname} = 1;");
                            }
                            self.emit_stmts(out, &arm.body, indent + 2);
                            emitln!(out, "{inner_pad}    goto {end_label};");
                            emitln!(out, "{inner_pad}}}");
                        } else {
                            for (_, fname) in &arm.arm_drop_flags {
                                emitln!(out, "{inner_pad}__f->{fname} = 1;");
                            }
                            self.emit_stmts(out, &arm.body, indent + 1);
                            emitln!(out, "{inner_pad}goto {end_label};");
                        }
                        emitln!(out, "{pad}}}");
                    }
                    emitln!(out, "{pad}abort(); __builtin_unreachable();");
                    emitln!(out, "{end_label}: (void)0;");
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
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => expr_has_await(e),
        IrExprKind::BuiltinCall { args, .. } => args.iter().any(expr_has_await),
        IrExprKind::Binary { left, right, .. }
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
    emitln!(out, "noor_{fut_c} {}({sig_params}) {{", func.c_name);
    emitln!(out, "    noor_{fut_c} __f = {{0}};");
    emitln!(out, "    __f.__state = 0;");
    for p in &func.params {
        if let IrParam::Value { c_name, .. } = p {
            emitln!(out, "    __f.{c_name} = {c_name};");
        }
    }
    for (_, fname) in &func.param_drop_flags {
        emitln!(out, "    __f.{fname} = 1;");
    }
    emit!(out, "    return __f;
}}

");

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__noor_out", c_type(info.out_ty, program))
    };
    emit!(out, "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param}) {{
    switch (__f->__state) {{
        case 0: break;
");
    for (k, _) in &info.awaits {
        emitln!(out, "        case {k}: goto __noor_await_{k};");
    }
    for join_idx in 1..=info.async_scope_joins {
        let state_id = info.awaits.len() + join_idx;
        emitln!(out, "        case {state_id}: goto __noor_ascope_join_{join_idx};");
    }
    emitln!(out, "        default: return 1;");
    emitln!(out, "    }}");

    let mut emitter = PollEmitter {
        info: &info,
        program,
        await_counter: 0,
        scope_join_counter: 0,
        for_counter: 0,
        temp_counter: 0,
    };
    emitter.emit_stmts(out, &func.body, 1);

    emit!(out, "    __f->__state = -1;
    return 1;
}}
");
}
