use std::fmt::Write;

use super::*;


mod expr;
pub(in crate::codegen) use expr::*;
pub(super) fn emit_cb_fn_ptr_decl(
    var_name: &str,
    sig: &CallbackSig,
    program: &IrProgram,
    opts: CodegenOptions,
) -> String {
    let ret = c_type(sig.return_type, program);
    let mut param_types = vec!["void *".to_string()];
    for p in &sig.params {
        let base = c_type(p.ty, program);
        match p.mode {
            ParamMode::In | ParamMode::Move => param_types.push(base),
            ParamMode::Mut => {
                let qual = mut_ptr_qual(p.ty, program, opts);
                param_types.push(format!("{base} *{qual}").trim_end().to_string());
            }
        }
    }
    format!("{ret} (*{var_name})({})", param_types.join(", "))
}

pub(super) fn emit_callback_signature(
    cb: &IrLiftedCallback,
    program: &IrProgram,
    opts: CodegenOptions,
) -> String {
    let ret = c_type(cb.return_type, program);
    let mut params = vec!["void *__raw_env".to_string()];
    for p in &cb.params {
        if let IrParam::Value { c_name, mode, ty, .. } = p {
            let base = c_type(*ty, program);
            match mode {
                ParamMode::In | ParamMode::Move => params.push(format!("{base} {c_name}")),
                ParamMode::Mut => {
                    let qual = mut_ptr_qual(*ty, program, opts);
                    params.push(format!("{base} *{qual}{c_name}"));
                }
            }
        }
    }
    format!(
        "NOOR_UNUSED static inline {ret} {}({})",
        cb.fn_c_name,
        params.join(", ")
    )
}

pub(super) fn emit_callback_def(
    out: &mut String,
    cb: &IrLiftedCallback,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_callback_signature(cb, program, opts)).unwrap();
    if cb.captures.is_empty() {
        writeln!(out, "    (void)__raw_env;").unwrap();
    } else {
        writeln!(
            out,
            "    {0} *__env = ({0} *)__raw_env;",
            cb.env_c_type
        )
        .unwrap();
    }
    for (_, fname) in &cb.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block(out, &cb.body, 1, program, &mut temp_counter, opts);
    writeln!(out, "}}").unwrap();
}

pub(super) fn emit_lifted_thread_def(
    out: &mut String,
    th: &IrLiftedThread,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    let st_c = &program.threads[th.thread_id.0].c_name;
    writeln!(out, "static void *{}(void *__raw) {{", th.fn_c_name).unwrap();
    writeln!(out, "    {0} *__env = ({0} *)__raw;", th.env_c_type).unwrap();
    writeln!(out, "    noor_{st_c}_State *__st = __env->state;").unwrap();
    if th.return_type == Type::Void {
        writeln!(out, "    (void)__st;").unwrap();
    }
    for (local_c_name, field_name, ty) in &th.captures {
        let ct = c_type(*ty, program);
        writeln!(out, "    {ct} {local_c_name} = __env->{field_name};").unwrap();
    }
    writeln!(out, "    free(__env);").unwrap();
    for (_, fname) in &th.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block_with_thread_ret(
        out,
        &th.body,
        1,
        program,
        &mut temp_counter,
        Some(th.return_type),
        opts,
    );
    writeln!(out, "    return 0;").unwrap();
    writeln!(out, "}}").unwrap();
}

pub(super) fn emit_lifted_scope_spawn_def(
    out: &mut String,
    sp: &IrLiftedScopeSpawn,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    writeln!(out, "static void *{}(void *__raw) {{", sp.fn_c_name).unwrap();
    if sp.captures.is_empty() {
        writeln!(out, "    (void)__raw;").unwrap();
    } else {
        writeln!(out, "    {0} *__env = ({0} *)__raw;", sp.env_c_type).unwrap();
        for (local_c_name, cap) in &sp.captures {
            if let IrCaptureKind::Value { ty, .. } = &cap.kind {
                let ct = c_type(*ty, program);
                writeln!(out, "    {ct} *{local_c_name} = __env->{};", cap.field_name).unwrap();
            }
        }
        writeln!(out, "    free(__env);").unwrap();
    }
    for (_, fname) in &sp.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block_with_thread_ret(
        out,
        &sp.body,
        1,
        program,
        &mut temp_counter,
        Some(Type::Void),
        opts,
    );
    writeln!(out, "    return 0;").unwrap();
    writeln!(out, "}}").unwrap();
}

pub(super) fn emit_signature(func: &IrFunction, program: &IrProgram, opts: CodegenOptions) -> String {
    let ret = c_type(func.return_type, program);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| match p {
                IrParam::Value {
                    c_name, mode, ty, ..
                } => {
                    let base = c_type(*ty, program);
                    match mode {
                        ParamMode::In | ParamMode::Move => format!("{base} {c_name}"),
                        ParamMode::Mut => {
                            let qual = mut_ptr_qual(*ty, program, opts);
                            format!("{base} *{qual}{c_name}")
                        }
                    }
                }
                IrParam::Callback { c_name, sig, .. } => {
                    let fn_decl = emit_cb_fn_ptr_decl(&format!("{c_name}__fn"), sig, program, opts);
                    format!("void *{c_name}__env, {fn_decl}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("{ret} {}({params})", func.c_name)
}

pub(super) fn emit_function(out: &mut String, func: &IrFunction, program: &IrProgram, opts: CodegenOptions) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_signature(func, program, opts)).unwrap();
    for p in &func.params {
        if let IrParam::Value { c_name, .. } = p
            && c_name.starts_with("noor__") {
                writeln!(out, "    (void){c_name};").unwrap();
            }
    }
    for (_, fname) in &func.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block(out, &func.body, 1, program, &mut temp_counter, opts);
    writeln!(out, "}}").unwrap();
}

pub(super) fn emit_drop_ptr(local_c_name: &str, path: &[String]) -> String {
    if path.is_empty() {
        format!("&{local_c_name}")
    } else {
        let fields = path
            .iter()
            .map(|f| format!("noor_{f}"))
            .collect::<Vec<_>>()
            .join(".");
        format!("&{local_c_name}.{fields}")
    }
}

pub(super) fn emit_block(
    out: &mut String,
    stmts: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    opts: CodegenOptions,
) {
    emit_block_with_thread_ret(out, stmts, indent, program, temp_counter, None, opts);
}

pub(super) fn emit_block_with_thread_ret(
    out: &mut String,
    stmts: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    thread_ret: Option<Type>,
    opts: CodegenOptions,
) {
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
                let c_ty = c_type(*ty, program);
                let val_c = emit_expr(value, program);
                writeln!(out, "{pad}{c_ty} {c_name} = {val_c};").unwrap();
                if c_name.starts_with("noor__") {
                    writeln!(out, "{pad}(void){c_name};").unwrap();
                }
                for (_, fname) in drop_flags {
                    writeln!(out, "{pad}_Bool {fname} = 1;").unwrap();
                }
            }
            IrStmt::Assign {
                target,
                op,
                value,
                drop_old,
            } => {
                let op_c = match op {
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
                if *drop_old {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let elem_c = c_type(target.ty, program);
                    let ptr_c = emit_place_addr(target, program);
                    let val_c = emit_expr(value, program);
                    let helper = drop_fn_name(target.ty, program);
                    writeln!(out, "{pad}{elem_c} *__noor_slot_{tmp_id} = {ptr_c};").unwrap();
                    writeln!(out, "{pad}{elem_c} __noor_new_{tmp_id} = {val_c};").unwrap();
                    writeln!(out, "{pad}{helper}(__noor_slot_{tmp_id});").unwrap();
                    writeln!(out, "{pad}*__noor_slot_{tmp_id} = __noor_new_{tmp_id};").unwrap();
                } else if *op != AssignOp::Assign && target.ty.is_int() {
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
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let elem_c = c_type(target.ty, program);
                    let ptr_c = emit_place_addr(target, program);
                    let val_c = emit_expr(value, program);
                    let res_c = emit_safe_binary(bin_op, target.ty, &format!("*__noor_slot_{tmp_id}"), &val_c);
                    writeln!(out, "{pad}{elem_c} *__noor_slot_{tmp_id} = {ptr_c};").unwrap();
                    writeln!(out, "{pad}*__noor_slot_{tmp_id} = {res_c};").unwrap();
                } else {
                    let target_c = emit_lvalue(target, program);
                    let val_c = emit_expr(value, program);
                    writeln!(out, "{pad}{target_c} {op_c} {val_c};").unwrap();
                }
            }
            IrStmt::SetDropFlag { flag_name, active } => {
                let val = if *active { 1 } else { 0 };
                writeln!(out, "{pad}{flag_name} = {val};").unwrap();
            }
            IrStmt::DropDirect {
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                writeln!(out, "{pad}{helper}({ptr});").unwrap();
            }
            IrStmt::DropIfFlag {
                flag_name,
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                writeln!(out, "{pad}if ({flag_name}) {{").unwrap();
                writeln!(out, "{pad}    {helper}({ptr});").unwrap();
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::DropTemp { expr } => {
                let tmp_id = *temp_counter;
                *temp_counter += 1;
                let c_ty = c_type(expr.ty, program);
                let val_c = emit_expr(expr, program);
                let helper = drop_fn_name(expr.ty, program);
                writeln!(out, "{pad}{c_ty} __noor_tmp_{tmp_id} = {val_c};").unwrap();
                writeln!(out, "{pad}{helper}(&__noor_tmp_{tmp_id});").unwrap();
            }
            IrStmt::Return { value: None, drops } => {
                emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                if thread_ret.is_some() {
                    writeln!(out, "{pad}return 0;").unwrap();
                } else {
                    writeln!(out, "{pad}return;").unwrap();
                }
            }
            IrStmt::Return {
                value: Some((expr, ty)),
                drops,
            } => {
                let val_c = emit_expr(expr, program);
                if thread_ret.is_some() {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    writeln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};").unwrap();
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                    writeln!(out, "{pad}__st->ret = __noor_ret_{tmp_id};").unwrap();
                    writeln!(out, "{pad}__st->has_ret = 1;").unwrap();
                    writeln!(out, "{pad}return 0;").unwrap();
                } else if drops.is_empty() {
                    writeln!(out, "{pad}return {val_c};").unwrap();
                } else {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    writeln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};").unwrap();
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                    writeln!(out, "{pad}return __noor_ret_{tmp_id};").unwrap();
                }
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}if ({cond_c}) {{").unwrap();
                emit_block_with_thread_ret(out, then_body, indent + 1, program, temp_counter, thread_ret, opts);
                if let Some(eb) = else_body {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    emit_block_with_thread_ret(out, eb, indent + 1, program, temp_counter, thread_ret, opts);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::While { cond, body } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::For {
                var_c_name,
                mutable,
                elem_ty,
                iter,
                drop_temp_iter,
                body,
            } => {
                let loop_id = *temp_counter;
                *temp_counter += 1;
                let iter_c_ty = c_type(iter.ty, program);
                let elem_c_ty = c_type(*elem_ty, program);
                let iter_expr_c = emit_expr(iter, program);

                let iter_ref = if *drop_temp_iter {
                    let iter_tmp = format!("__noor_iter_{loop_id}");
                    writeln!(out, "{pad}{iter_c_ty} {iter_tmp} = {iter_expr_c};").unwrap();
                    iter_tmp
                } else {
                    iter_expr_c
                };

                // Counted loop lowering: cache local `len` and `data`/`values` pointers before loop.
                let data_field = if matches!(iter.ty, Type::Pool(_)) {
                    "values"
                } else {
                    "data"
                };
                writeln!(out, "{pad}long long __noor_len_{loop_id} = {iter_ref}.len;").unwrap();
                writeln!(
                    out,
                    "{pad}{elem_c_ty} *__noor_data_{loop_id} = {iter_ref}.{data_field};"
                )
                .unwrap();
                writeln!(
                    out,
                    "{pad}for (long long __noor_i_{loop_id} = 0LL; __noor_i_{loop_id} < __noor_len_{loop_id}; __noor_i_{loop_id}++) {{"
                )
                .unwrap();
                let inner_pad = "    ".repeat(indent + 1);
                if *mutable {
                    writeln!(
                        out,
                        "{inner_pad}{elem_c_ty} *{var_c_name} = &__noor_data_{loop_id}[__noor_i_{loop_id}];"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        out,
                        "{inner_pad}{elem_c_ty} {var_c_name} = __noor_data_{loop_id}[__noor_i_{loop_id}];"
                    )
                    .unwrap();
                }
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                writeln!(out, "{pad}}}").unwrap();
                if *drop_temp_iter {
                    let helper = drop_fn_name(iter.ty, program);
                    writeln!(out, "{pad}{helper}(&{iter_ref});").unwrap();
                }
            }
            IrStmt::ForRange {
                var_c_name,
                start,
                end,
                body,
            } => {
                let loop_id = *temp_counter;
                *temp_counter += 1;
                let start_c = emit_expr(start, program);
                let end_c = emit_expr(end, program);
                writeln!(out, "{pad}long long __noor_end_{loop_id} = {end_c};").unwrap();
                writeln!(
                    out,
                    "{pad}for (long long {var_c_name} = {start_c}; {var_c_name} < __noor_end_{loop_id}; {var_c_name}++) {{"
                )
                .unwrap();
                emit_block_with_thread_ret(
                    out,
                    body,
                    indent + 1,
                    program,
                    temp_counter,
                    thread_ret,
                    opts,
                );
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::Match {
                expr,
                scrutinee_ty,
                move_scrutinee,
                arms,
            } => {
                let tmp_id = *temp_counter;
                *temp_counter += 1;
                let tmp_name = format!("__noor_match_{tmp_id}");
                let scrut_ty = c_type(expr.ty, program);
                let scrut_val = emit_expr(expr, program);
                writeln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_val};").unwrap();

                let has_guards = arms.iter().any(|a| a.guard.is_some());
                if has_guards {
                    let end_label = format!("__noor_match_end_{tmp_id}");
                    for arm in arms {
                        let mut conds = Vec::new();
                        let mut bindings = Vec::new();
                        collect_pattern_checks(
                            &arm.pattern,
                            &tmp_name,
                            program,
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
                        for (var_c_name, var_ty, access_expr) in bindings {
                            let b_ty = c_type(var_ty, program);
                            writeln!(out, "{inner_pad}{b_ty} {var_c_name} = {access_expr};")
                                .unwrap();
                        }
                        if let Some(guard) = &arm.guard {
                            let g_c = emit_expr(guard, program);
                            writeln!(out, "{inner_pad}if ({g_c}) {{").unwrap();
                            let body_pad = "    ".repeat(indent + 2);
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{body_pad}_Bool {fname} = 1;").unwrap();
                            }
                            emit_block_with_thread_ret(
                                out,
                                &arm.body,
                                indent + 2,
                                program,
                                temp_counter,
                                thread_ret,
                                opts,
                            );
                            writeln!(out, "{body_pad}goto {end_label};").unwrap();
                            writeln!(out, "{inner_pad}}}").unwrap();
                        } else {
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{inner_pad}_Bool {fname} = 1;").unwrap();
                            }
                            emit_block_with_thread_ret(
                                out,
                                &arm.body,
                                indent + 1,
                                program,
                                temp_counter,
                                thread_ret,
                                opts,
                            );
                            writeln!(out, "{inner_pad}goto {end_label};").unwrap();
                        }
                        writeln!(out, "{pad}}}").unwrap();
                    }
                    writeln!(out, "{pad}abort(); __builtin_unreachable();").unwrap();
                    writeln!(out, "{end_label}: (void)0;").unwrap();
                } else {
                    let last_idx = arms.len().saturating_sub(1);
                    for (idx, arm) in arms.iter().enumerate() {
                        let mut conds = Vec::new();
                        let mut bindings = Vec::new();
                        collect_pattern_checks(
                            &arm.pattern,
                            &tmp_name,
                            program,
                            &mut conds,
                            &mut bindings,
                        );

                        if arms.len() == 1 {
                            writeln!(out, "{pad}{{").unwrap();
                        } else if idx == 0 {
                            let cond_str = if conds.is_empty() {
                                "1".to_string()
                            } else {
                                conds.join(" && ")
                            };
                            writeln!(out, "{pad}if ({cond_str}) {{").unwrap();
                        } else if idx == last_idx {
                            writeln!(out, "{pad}}} else {{").unwrap();
                        } else {
                            let cond_str = if conds.is_empty() {
                                "1".to_string()
                            } else {
                                conds.join(" && ")
                            };
                            writeln!(out, "{pad}}} else if ({cond_str}) {{").unwrap();
                        }

                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, var_ty, access_expr) in bindings {
                            let b_ty = c_type(var_ty, program);
                            writeln!(out, "{inner_pad}{b_ty} {var_c_name} = {access_expr};")
                                .unwrap();
                        }
                        for (_, fname) in &arm.arm_drop_flags {
                            writeln!(out, "{inner_pad}_Bool {fname} = 1;").unwrap();
                        }
                        emit_block_with_thread_ret(
                            out,
                            &arm.body,
                            indent + 1,
                            program,
                            temp_counter,
                            thread_ret,
                            opts,
                        );
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }

                if *move_scrutinee && type_needs_drop(*scrutinee_ty, program) {
                    let helper = drop_fn_name(*scrutinee_ty, program);
                    writeln!(out, "{pad}{helper}(&{tmp_name});").unwrap();
                }
            }
            IrStmt::Break => {
                writeln!(out, "{pad}break;").unwrap();
            }
            IrStmt::Continue => {
                writeln!(out, "{pad}continue;").unwrap();
            }
            IrStmt::Scope(body) => {
                writeln!(out, "{pad}{{").unwrap();
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::SyncScope { scope_var, body } => {
                writeln!(out, "{pad}NoorSyncScope {scope_var};").unwrap();
                writeln!(out, "{pad}noor_sync_scope_init(&{scope_var});").unwrap();
                writeln!(out, "{pad}{{").unwrap();
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::SyncScopeSpawn {
                scope_var,
                lifted_id,
                captures,
            } => {
                let sp = &program.lifted_scope_spawns[*lifted_id];
                if captures.is_empty() {
                    writeln!(out, "{pad}noor_sync_scope_spawn(&{scope_var}, {}, 0);", sp.fn_c_name).unwrap();
                } else {
                    let env_t = &sp.env_c_type;
                    let env_var = format!("__noor_senv_{}", *temp_counter);
                    *temp_counter += 1;
                    writeln!(out, "{pad}{env_t} *{env_var} = ({env_t} *)malloc(sizeof({env_t}));").unwrap();
                    writeln!(out, "{pad}if (NOOR_UNLIKELY(!{env_var})) noor_panic(\"out of memory\");").unwrap();
                    for cap in captures {
                        let addr = if cap.outer_is_mut_param {
                            cap.outer_c_name.clone()
                        } else {
                            format!("&{}", cap.outer_c_name)
                        };
                        writeln!(out, "{pad}{env_var}->{} = {addr};", cap.field_name).unwrap();
                    }
                    writeln!(out, "{pad}noor_sync_scope_spawn(&{scope_var}, {}, {env_var});", sp.fn_c_name).unwrap();
                }
            }
            IrStmt::SyncScopeJoin { scope_var } => {
                writeln!(out, "{pad}noor_sync_scope_join(&{scope_var});").unwrap();
            }
            IrStmt::AsyncScope { .. }
            | IrStmt::AsyncScopeSpawn { .. }
            | IrStmt::AsyncScopeJoin { .. } => {
                unreachable!("async scope statements only occur in task fun")
            }
            IrStmt::Expr(expr) => {
                let expr_c = emit_expr(expr, program);
                if expr.ty == Type::Void {
                    writeln!(out, "{pad}{expr_c};").unwrap();
                } else {
                    writeln!(out, "{pad}(void){expr_c};").unwrap();
                }
            }
            IrStmt::Line(span) => {
                if opts.debug_info && span.line > 0 {
                    let src_name = program.source_file.as_deref().unwrap_or("main.noor");
                    writeln!(out, "#line {} {}", span.line, emit_c_string_literal(src_name)).unwrap();
                }
            }
        }
    }
}

pub(super) fn strip_outer_parens(s: &str) -> &str {
    if !(s.starts_with('(') && s.ends_with(')')) {
        return s;
    }
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return if idx == s.len() - 1 {
                        &s[1..s.len() - 1]
                    } else {
                        s
                    };
                }
            }
            _ => {}
        }
    }
    s
}

pub(super) fn collect_pattern_checks(
    pat: &IrPattern,
    access: &str,
    program: &IrProgram,
    conds: &mut Vec<String>,
    bindings: &mut Vec<(String, Type, String)>,
) {
    match pat {
        IrPattern::Wildcard => {}
        IrPattern::Binding { c_name, ty, .. } => {
            bindings.push((c_name.clone(), *ty, access.to_string()));
        }
        IrPattern::Int(n) => {
            conds.push(format!("{access} == {n}LL"));
        }
        IrPattern::Bool(b) => {
            let b_val = if *b { 1 } else { 0 };
            conds.push(format!("{access} == {b_val}"));
        }
        IrPattern::String(s) => {
            let escaped = emit_c_string_literal(s);
            let len = s.len();
            conds.push(format!("noor_str_eq_lit({access}, {escaped}, {len}ULL)"));
        }
        IrPattern::Or(alts) => {
            let mut alt_cond_strs = Vec::with_capacity(alts.len());
            let mut alt_bind_lists = Vec::with_capacity(alts.len());
            for alt in alts {
                let mut sub_conds = Vec::new();
                let mut sub_bindings = Vec::new();
                collect_pattern_checks(alt, access, program, &mut sub_conds, &mut sub_bindings);
                let cs = if sub_conds.is_empty() {
                    "1".to_string()
                } else {
                    format!("({})", sub_conds.join(" && "))
                };
                alt_cond_strs.push(cs);
                alt_bind_lists.push(sub_bindings);
            }
            conds.push(format!("({})", alt_cond_strs.join(" || ")));
            if let Some(first_binds) = alt_bind_lists.first() {
                for (b_idx, (c_name, var_ty, _)) in first_binds.iter().enumerate() {
                    let mut expr = alt_bind_lists
                        .last()
                        .and_then(|v| v.get(b_idx))
                        .map(|(_, _, e)| e.clone())
                        .unwrap_or_default();
                    for i in (0..alt_bind_lists.len().saturating_sub(1)).rev() {
                        if let Some((_, _, alt_e)) = alt_bind_lists[i].get(b_idx) {
                            expr = format!("({} ? ({alt_e}) : ({expr}))", alt_cond_strs[i]);
                        }
                    }
                    bindings.push((c_name.clone(), *var_ty, expr));
                }
            }
        }
        IrPattern::Variant {
            enum_id,
            variant_idx,
            bindings: sub,
        } => {
            let e = &program.enums[enum_id.0];
            let v = &e.variants[*variant_idx];
            if let Some(handle_ty) = is_handle_niche_option(e) {
                if v.name == "Some" {
                    conds.push(format!("{access}.gen != 0U"));
                    if let Some(sub_pat) = sub.first() {
                        let hc = c_type(handle_ty, program);
                        let sub_access = format!(
                            "((({hc}){{ .idx = ({access}).idx, .gen = ({access}).gen }}))"
                        );
                        collect_pattern_checks(sub_pat, &sub_access, program, conds, bindings);
                    }
                } else {
                    conds.push(format!("{access}.gen == 0U"));
                }
                return;
            }
            conds.push(format!("{access}.tag == noor_{}_Tag_{}", e.c_name, v.name));
            for (i, sub_pat) in sub.iter().enumerate() {
                let sub_access = format!("{access}.payload.v_{}.f{i}", v.name);
                collect_pattern_checks(sub_pat, &sub_access, program, conds, bindings);
            }
        }
    }
}

