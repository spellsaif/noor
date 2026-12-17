use std::fmt::Write;

use super::*;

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
        if let IrParam::Value { c_name, .. } = p {
            if c_name.starts_with("noor__") {
                writeln!(out, "    (void){c_name};").unwrap();
            }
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
                writeln!(out, "{pad}NoorSyncScope {scope_var} = noor_sync_scope_init();").unwrap();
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

pub(super) fn emit_lvalue(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } => c_name.clone(),
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => format!("(*{c_name})"),
        IrExprKind::FieldAccess { base, field } => {
            if let IrExprKind::Var {
                c_name,
                is_mut_param: true,
            } = &base.kind
            {
                format!("{c_name}->noor_{field}")
            } else if matches!(
                base.kind,
                IrExprKind::Var { .. } | IrExprKind::FieldAccess { .. } | IrExprKind::Index { .. }
            ) {
                format!("{}.noor_{field}", emit_lvalue(base, program))
            } else {
                format!("({}).noor_{field}", emit_expr(base, program))
            }
        }
        IrExprKind::Index { base, index } => {
            let Type::List(lid) = base.ty else {
                unreachable!("index base must be List");
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
            format!("(*noor_list_at_{lc}({ptr_c}, {idx_c}))")
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

pub(super) fn emit_place_addr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => c_name.clone(),
        IrExprKind::Index { base, index } => {
            let Type::List(lid) = base.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
            format!("noor_list_at_{lc}({ptr_c}, {idx_c})")
        }
        _ => format!("&{}", emit_lvalue(expr, program)),
    }
}

pub(super) fn emit_place_or_temp_addr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var { .. } | IrExprKind::FieldAccess { .. } | IrExprKind::Index { .. } => {
            emit_place_addr(expr, program)
        }
        _ => {
            let c_ty = c_type(expr.ty, program);
            let val_c = emit_expr(expr, program);
            format!("&({c_ty}){{ {val_c} }}")
        }
    }
}

pub(super) fn emit_c_string_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(b as char),
            other => {
                write!(out, "\\x{other:02x}").unwrap();
            }
        }
    }
    out.push('"');
    out
}

pub(super) fn emit_expr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Int(n) => match expr.ty {
            Type::UInt64 => format!("{n}ULL"),
            Type::UInt32 => format!("((unsigned int){n}ULL)"),
            Type::UInt16 => format!("((unsigned short){n}ULL)"),
            Type::UInt8 => format!("((unsigned char){n}ULL)"),
            Type::Int32 => format!("((int){n}LL)"),
            Type::Int16 => format!("((short){n}LL)"),
            Type::Int8 => format!("((signed char){n}LL)"),
            _ => format!("{n}LL"),
        },
        IrExprKind::Float(f) => match expr.ty {
            Type::Float32 => format!("((float){f:?})"),
            _ => format!("{f:?}"),
        },
        IrExprKind::Bool(true) => "1".to_string(),
        IrExprKind::Bool(false) => "0".to_string(),
        IrExprKind::StringLit(s) => {
            let escaped = emit_c_string_literal(s);
            let len = s.len();
            format!("noor_str_from_bytes({escaped}, {len}ULL)")
        }
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } => c_name.clone(),
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => format!("(*{c_name})"),
        IrExprKind::FieldAccess { .. } => emit_lvalue(expr, program),
        IrExprKind::Index { .. } => emit_lvalue(expr, program),
        IrExprKind::ListNew { list_id } => {
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_list_new_{lc}()")
        }
        IrExprKind::ListLit { list_id, items } => {
            let l = &program.lists[list_id.0];
            if items.is_empty() {
                return format!("noor_list_new_{}()", l.c_name);
            }
            let elem_c = c_type(l.elem_ty, program);
            let n = items.len();
            let elems_c = items
                .iter()
                .map(|it| emit_expr(it, program))
                .collect::<Vec<_>>()
                .join(", ");
            // GCC/Clang statement expression cleanly builds and initializes a heap-backed List<T>.
            format!(
                "(__extension__ ({{ noor_{lc} __l = {{ ({elem_c} *)malloc({n}ULL * sizeof({elem_c})), {n}LL, {n}LL }}; if (NOOR_UNLIKELY(!__l.data)) noor_panic(\"out of memory\"); {elem_c} __init[{n}] = {{ {elems_c} }}; memcpy(__l.data, __init, {n}ULL * sizeof({elem_c})); __l; }}))",
                lc = l.c_name
            )
        }
        IrExprKind::StringConcat { left, right } => {
            format!(
                "noor_str_concat({}, {})",
                emit_expr(left, program),
                emit_expr(right, program)
            )
        }
        IrExprKind::StringLen { expr: inner } => {
            let ptr = emit_place_or_temp_addr(inner, program);
            format!("noor_str_len({ptr})")
        }
        IrExprKind::ListLen { expr: inner } => {
            let inner_c = emit_expr(inner, program);
            format!("({inner_c}).len")
        }
        IrExprKind::ListPush { list, item } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let item_c = emit_expr(item, program);
            format!("noor_list_push_{lc}({ptr}, {item_c})")
        }
        IrExprKind::ListPop { list, .. } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            format!("noor_list_pop_{lc}({ptr})")
        }
        IrExprKind::ListSwap { list, i, j } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            format!("noor_list_swap_{lc}({ptr}, {i_c}, {j_c})")
        }
        IrExprKind::ListWithPairMut {
            list,
            i,
            j,
            callback,
            ..
        } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_list_with_pair_mut_{lc}({ptr}, {i_c}, {j_c}, {cb_c})")
        }
        IrExprKind::SpanNew { start, len } => {
            format!(
                "noor_span_new({}, {})",
                emit_expr(start, program),
                emit_expr(len, program)
            )
        }
        IrExprKind::SpanStart { expr } => {
            format!("((long long)({}).start)", emit_expr(expr, program))
        }
        IrExprKind::SpanLen { expr } => {
            format!("((long long)({}).len)", emit_expr(expr, program))
        }
        IrExprKind::StringSlice { s, span } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let sp_c = emit_expr(span, program);
            format!("noor_str_slice({ptr}, {sp_c})")
        }
        IrExprKind::ArenaNew => "noor_arena_new()".to_string(),
        IrExprKind::ArenaAllocStr { arena, s } => {
            let a_c = emit_expr(arena, program);
            let ptr = emit_place_or_temp_addr(s, program);
            format!("noor_arena_alloc_str({a_c}, {ptr})")
        }
        IrExprKind::ArenaSlice { arena, span } => {
            let a_c = emit_expr(arena, program);
            let sp_c = emit_expr(span, program);
            format!("noor_arena_slice({a_c}, {sp_c})")
        }
        IrExprKind::ArenaBytesUsed { arena } => {
            format!("noor_arena_bytes_used({})", emit_expr(arena, program))
        }
        IrExprKind::ArenaAlloc {
            arena,
            ref_id,
            val,
            ..
        } => {
            let rc = &program.arena_refs[ref_id.0].c_name;
            let a_c = emit_expr(arena, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_alloc_{rc}({a_c}, {val_c})")
        }
        IrExprKind::ArenaGet { arena, r, .. } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            format!("(*noor_arena_ptr_{rc}({a_c}, {r_c}))")
        }
        IrExprKind::ArenaSet { arena, r, val, .. } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_set_{rc}({a_c}, {r_c}, {val_c})")
        }
        IrExprKind::ArenaWithMut {
            arena, r, callback, ..
        } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_arena_with_mut_{rc}({a_c}, {r_c}, {cb_c})")
        }
        IrExprKind::MapNew { map_id } => {
            let mc = &program.maps[map_id.0].c_name;
            format!("noor_map_new_{mc}()")
        }
        IrExprKind::MapLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::MapContains { map, key } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_contains_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapInsert { map, key, val } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let val_c = emit_expr(val, program);
            format!("noor_map_insert_{mc}({ptr}, {key_c}, {val_c})")
        }
        IrExprKind::MapRemove { map, key, .. } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_remove_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapWith { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapWithMut { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_mut_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapUpsert {
            map,
            key,
            default_val,
            callback,
        } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let def_c = emit_expr(default_val, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_upsert_{mc}({ptr}, {key_c}, {def_c}, {cb_c})")
        }
        IrExprKind::PoolNew { pool_id } => {
            let pc = &program.pools[pool_id.0].c_name;
            format!("noor_pool_new_{pc}()")
        }
        IrExprKind::PoolLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::PoolInsert { pool, val, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let val_c = emit_expr(val, program);
            format!("noor_pool_insert_{pc}({ptr}, {val_c})")
        }
        IrExprKind::PoolContains { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_contains_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolRemove { pool, handle, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_remove_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("(*noor_pool_ptr_{pc}({ptr}, {h_c}))")
        }
        IrExprKind::PoolWith {
            pool,
            handle,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithMut {
            pool,
            handle,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_mut_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithPairMut {
            pool,
            h1,
            h2,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h1_c = emit_expr(h1, program);
            let h2_c = emit_expr(h2, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_pair_mut_{pc}({ptr}, {h1_c}, {h2_c}, {cb_c})")
        }
        IrExprKind::SharedNew { shared_id, val } => {
            let sc = &program.shares[shared_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_shared_new_{sc}({val_c})")
        }
        IrExprKind::SharedWith { shared, callback } => {
            let Type::Shared(sid) = shared.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(shared, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_shared_with_{sc}({s_c}, {cb_c})")
        }
        IrExprKind::SharedGet { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_get_{sc}({s_c})")
        }
        IrExprKind::SharedDowngrade { expr, .. } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_downgrade_{sc}({s_c})")
        }
        IrExprKind::SharedStrongCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_strong_count_{sc}({s_c})")
        }
        IrExprKind::SharedWeakCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_weak_count_{sc}({s_c})")
        }
        IrExprKind::WeakUpgrade { weak, .. } => {
            let Type::Weak(wid) = weak.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(weak, program);
            format!("noor_weak_upgrade_{wc}({w_c})")
        }
        IrExprKind::WeakStrongCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(expr, program);
            format!("noor_weak_strong_count_{wc}({w_c})")
        }
        IrExprKind::WeakWeakCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(expr, program);
            format!("noor_weak_weak_count_{wc}({w_c})")
        }
        IrExprKind::StructLit { struct_id, fields } => {
            let s = &program.structs[struct_id.0];
            if fields.is_empty() {
                format!("((noor_{}){{ 0 }})", s.c_name)
            } else {
                let inits = fields
                    .iter()
                    .map(|f| format!(".noor_{} = {}", f.name, emit_expr(&f.value, program)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("((noor_{}){{ {inits} }})", s.c_name)
            }
        }
        IrExprKind::EnumLit {
            enum_id,
            variant_idx,
            fields,
        } => {
            let e = &program.enums[enum_id.0];
            let v = &e.variants[*variant_idx];
            if is_handle_niche_option(e).is_some() {
                if v.name == "Some" {
                    let val_c = emit_expr(&fields[0], program);
                    emit_option_some_c(*enum_id, &val_c, program)
                } else {
                    emit_option_none_c(*enum_id, program)
                }
            } else if fields.is_empty() {
                format!("((noor_{}){{ .tag = noor_{}_Tag_{} }})", e.c_name, e.c_name, v.name)
            } else {
                let inits = fields
                    .iter()
                    .enumerate()
                    .map(|(i, val)| format!(".f{i} = {}", emit_expr(val, program)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "((noor_{}){{ .tag = noor_{}_Tag_{}, .payload = {{ .v_{} = {{ {inits} }} }} }})",
                    e.c_name, e.c_name, v.name, v.name
                )
            }
        }
        IrExprKind::Unary { op, expr: inner } => {
            let inner_c = emit_expr(inner, program);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner_c})")
        }
        IrExprKind::Cast {
            expr: inner,
            target_ty,
        } => {
            let inner_c = emit_expr(inner, program);
            let ct = c_type(*target_ty, program);
            format!("(({ct})({inner_c}))")
        }
        IrExprKind::Binary { left, op, right } => {
            if left.ty == Type::String {
                let eq_call = format!(
                    "noor_str_eq({}, {})",
                    emit_expr(left, program),
                    emit_expr(right, program)
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if left.ty == Type::Span {
                let eq_call = format!(
                    "noor_span_eq({}, {})",
                    emit_expr(left, program),
                    emit_expr(right, program)
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::ArenaRef(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ra = {l_c}; __typeof__({r_c}) __rb = {r_c}; (__ra.gen == __rb.gen && __ra.chunk == __rb.chunk && __ra.off == __rb.off); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::Handle(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ha = {l_c}; __typeof__({r_c}) __hb = {r_c}; (__ha.idx == __hb.idx && __ha.gen == __hb.gen); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            let left_c = emit_expr(left, program);
            let right_c = emit_expr(right, program);
            let op_c = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Mod => "%",
                BinaryOp::Eq => "==",
                BinaryOp::Neq => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Lte => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Gte => ">=",
                BinaryOp::And => "&&",
                BinaryOp::Or => "||",
            };
            format!("({left_c} {op_c} {right_c})")
        }
        IrExprKind::Call { c_callee, args } => {
            let args_c = args
                .iter()
                .map(|arg| emit_call_arg_c(arg, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{c_callee}({args_c})")
        }
        IrExprKind::CallbackCall { callee_c, args } => {
            let mut all_args = Vec::with_capacity(1 + args.len());
            all_args.push(format!("{callee_c}__env"));
            for arg in args {
                all_args.push(emit_call_arg_c(arg, program));
            }
            format!("{callee_c}__fn({})", all_args.join(", "))
        }
        IrExprKind::Clone { expr: inner } => {
            let inner_c = emit_expr(inner, program);
            if type_needs_clone_helper(inner.ty) {
                format!("{}({inner_c})", clone_fn_name(inner.ty, program))
            } else {
                inner_c
            }
        }
        IrExprKind::MutexNew { mutex_id, val } => {
            let mc = &program.mutexes[mutex_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_mutex_new_{mc}({val_c})")
        }
        IrExprKind::MutexLock { mutex, callback } => {
            let Type::Mutex(mid) = mutex.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(mutex, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_mutex_lock_{mc}({m_c}, {cb_c})")
        }
        IrExprKind::MutexGet { expr } => {
            let Type::Mutex(mid) = expr.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(expr, program);
            format!("noor_mutex_get_{mc}({m_c})")
        }
        IrExprKind::RwLockNew { rwlock_id, val } => {
            let rc = &program.rwlocks[rwlock_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_rwlock_new_{rc}({val_c})")
        }
        IrExprKind::RwLockRead { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_read_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockWrite { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_write_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockGet { expr } => {
            let Type::RwLock(rid) = expr.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(expr, program);
            format!("noor_rwlock_get_{rc}({rw_c})")
        }
        IrExprKind::SpawnThread {
            lifted_id,
            captures,
            ..
        } => {
            let args_c = captures
                .iter()
                .map(|c| emit_expr(&c.value, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("noor_spawn_helper_{lifted_id}({args_c})")
        }
        IrExprKind::ThreadJoin { thread } => {
            let Type::Thread(tid) = thread.ty else {
                unreachable!();
            };
            let tc = &program.threads[tid.0].c_name;
            let t_c = emit_expr(thread, program);
            format!("noor_thread_join_{tc}({t_c})")
        }
        IrExprKind::ChannelNew { channel_id } => {
            let cc = &program.channels[channel_id.0].c_name;
            format!("noor_chan_new_{cc}(0LL)")
        }
        IrExprKind::ChannelBounded { channel_id, cap } => {
            let cc = &program.channels[channel_id.0].c_name;
            let cap_c = emit_expr(cap, program);
            format!("noor_chan_new_{cc}({cap_c})")
        }
        IrExprKind::ChannelSender { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_sender_{cc}({ch_c})")
        }
        IrExprKind::ChannelReceiver { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_receiver_{cc}({ch_c})")
        }
        IrExprKind::ChannelSend { channel, val } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({ch_c}).state, {val_c})")
        }
        IrExprKind::ChannelRecv { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_recv_{cc}(({ch_c}).state)")
        }
        IrExprKind::ChannelClose { channel } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_close_{cc}(({ch_c}).state)")
        }
        IrExprKind::SenderSend { sender, val } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({tx_c}).state, {val_c})")
        }
        IrExprKind::SenderClose { sender } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            format!("noor_chan_close_{cc}(({tx_c}).state)")
        }
        IrExprKind::ReceiverRecv { receiver, .. } => {
            let Type::Receiver(rid) = receiver.ty else {
                unreachable!();
            };
            let cid = program.receivers[rid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let rx_c = emit_expr(receiver, program);
            format!("noor_chan_recv_{cc}(({rx_c}).state)")
        }
        IrExprKind::Println { arg } => {
            let arg_c = emit_expr(arg, program);
            match arg.ty {
                Type::Int => format!("printf(\"%lld\\n\", {arg_c})"),
                Type::Int32 | Type::Int16 | Type::Int8 => {
                    format!("printf(\"%d\\n\", (int)({arg_c}))")
                }
                Type::UInt64 => format!("printf(\"%llu\\n\", {arg_c})"),
                Type::UInt32 | Type::UInt16 | Type::UInt8 => {
                    format!("printf(\"%u\\n\", (unsigned int)({arg_c}))")
                }
                Type::Float | Type::Float32 => format!("printf(\"%g\\n\", (double)({arg_c}))"),
                Type::Bool => format!("printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::String => {
                    let ptr = emit_place_or_temp_addr(arg, program);
                    format!(
                        "(__extension__ ({{ const noor_String *__ps = {ptr}; printf(\"%.*s\\n\", (int)noor_str_len(__ps), noor_str_ptr(__ps)); }}))"
                    )
                }
                Type::Void
                | Type::Span
                | Type::Arena
                | Type::Ptr
                | Type::File
                | Type::Struct(_)
                | Type::Enum(_)
                | Type::List(_)
                | Type::Map(_)
                | Type::Pool(_)
                | Type::Handle(_)
                | Type::Shared(_)
                | Type::Weak(_)
                | Type::Mutex(_)
                | Type::RwLock(_)
                | Type::Thread(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
                | Type::Future(_)
                | Type::ArenaRef(_) => {
                    unreachable!("typecheck rejects unsupported types in println")
                }
            }
        }
        IrExprKind::Assert { cond, msg } => {
            let cond_c = emit_expr(cond, program);
            let msg_lit = emit_c_string_literal(msg);
            format!("(__extension__ ({{ if (NOOR_UNLIKELY(!({cond_c}))) noor_panic({msg_lit}); }}))")
        }
        IrExprKind::StringByteAt { s, index } => {
            let s_ptr = emit_place_or_temp_addr(s, program);
            let idx_c = emit_expr(index, program);
            format!("noor_str_byte_at({s_ptr}, {idx_c})")
        }
        IrExprKind::StringWithCstr { s, callback } => {
            let s_c = emit_expr(s, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_str_with_cstr({s_c}, {cb_c})")
        }
        IrExprKind::PtrNull => "((void *)0)".to_string(),
        IrExprKind::PtrIsNull { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("(({p_c}) == (void *)0)")
        }
        IrExprKind::PtrOffset { ptr, bytes } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(bytes, program);
            format!("noor_ptr_offset({p_c}, {b_c})")
        }
        IrExprKind::PtrReadByte { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_byte({p_c})")
        }
        IrExprKind::PtrWriteByte { ptr, byte } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(byte, program);
            format!("noor_ptr_write_byte({p_c}, {b_c})")
        }
        IrExprKind::PtrReadInt { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_int({p_c})")
        }
        IrExprKind::PtrWriteInt { ptr, val } => {
            let p_c = emit_expr(ptr, program);
            let v_c = emit_expr(val, program);
            format!("noor_ptr_write_int({p_c}, {v_c})")
        }
        IrExprKind::PtrToString { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_to_string({p_c})")
        }
        IrExprKind::PtrToStringLen { ptr, len } => {
            let p_c = emit_expr(ptr, program);
            let len_c = emit_expr(len, program);
            format!("noor_ptr_to_string_len({p_c}, {len_c})")
        }
        IrExprKind::IntToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_int_to_string({e_c})")
        }
        IrExprKind::ExternCall {
            name,
            args,
            arg_abis,
            ret_abi,
        } => {
            let formatted_args: Vec<String> = args
                .iter()
                .zip(arg_abis.iter())
                .map(|(a, abi)| {
                    let ac = emit_expr(a, program);
                    match abi {
                        ExternAbiType::CInt => format!("(int)({ac})"),
                        ExternAbiType::CUsize => format!("(noor_usize)({ac})"),
                        ExternAbiType::CStr => format!("(const char *)({ac})"),
                        _ => ac,
                    }
                })
                .collect();
            let call = format!("{name}({})", formatted_args.join(", "));
            match ret_abi {
                ExternAbiType::CInt | ExternAbiType::CUsize => format!("((long long)({call}))"),
                ExternAbiType::CStr => format!("((void *)({call}))"),
                _ => call,
            }
        }
        IrExprKind::FileOpen {
            path,
            mode,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let m_c = emit_expr(mode, program);
            format!("noor_file_open_{ec}({p_c}, {m_c})")
        }
        IrExprKind::FileReadAll { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_read_all({f_c})")
        }
        IrExprKind::FileReadLine { file, option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            format!("noor_file_read_line_{ec}({f_ptr})")
        }
        IrExprKind::FileWriteStr {
            file,
            s,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            let s_c = emit_expr(s, program);
            format!("noor_file_write_str_{ec}({f_ptr}, {s_c})")
        }
        IrExprKind::FileFlush { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_flush({f_c})")
        }
        IrExprKind::FileClose { file } => {
            let f_ptr = emit_place_addr(file, program);
            format!("noor_drop_File({f_ptr})")
        }
        IrExprKind::ReadFile { path, result_enum } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            format!("noor_read_file_{ec}({p_c})")
        }
        IrExprKind::WriteFile {
            path,
            contents,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let c_c = emit_expr(contents, program);
            format!("noor_write_file_{ec}({p_c}, {c_c})")
        }
        IrExprKind::StdinReadLine { option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            format!("noor_stdin_read_line_{ec}()")
        }
        IrExprKind::ProgramArgs { list_id } => {
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_program_args_{lc}()")
        }
        IrExprKind::EnumVariantTagIs { expr, tag } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if is_handle_niche_option(e).is_some() {
                if *tag == 0 {
                    format!("(({expr_c}).gen != 0U)")
                } else {
                    format!("(({expr_c}).gen == 0U)")
                }
            } else {
                let vname = &e.variants[*tag].name;
                format!("(({expr_c}).tag == noor_{}_Tag_{vname})", e.c_name)
            }
        }
        IrExprKind::EnumVariantField {
            expr,
            variant_idx,
            field_idx,
        } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if let Some(handle_ty) = is_handle_niche_option(e) {
                let h_c_ty = c_type(handle_ty, program);
                let ec = &e.c_name;
                format!(
                    "(__extension__ ({{ noor_{ec} __nh = ({expr_c}); ({h_c_ty}){{ .idx = __nh.idx, .gen = __nh.gen }}; }}))"
                )
            } else {
                let vname = &e.variants[*variant_idx].name;
                format!("(({expr_c}).payload.v_{vname}.f{field_idx})")
            }
        }
        IrExprKind::Await { .. } => {
            unreachable!("`.await` is lowered inside async_emit")
        }
        IrExprKind::BlockOn { future, future_id } => {
            let fut_c = emit_expr(future, program);
            let fut = &program.futures[future_id.0];
            let fc = &fut.c_name;
            if fut.out_ty == Type::Void {
                format!(
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); __noor_next_wake_ms = -1LL; while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf)) break; __noor_reactor_wait(); }} __noor_reactor_drain_tasks(); }}))"
                )
            } else {
                let out_c = c_type(fut.out_ty, program);
                format!(
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); {out_c} __bout; __noor_next_wake_ms = -1LL; while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf, &__bout)) break; __noor_reactor_wait(); }} __noor_reactor_drain_tasks(); __bout; }}))"
                )
            }
        }
        IrExprKind::YieldNow { future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            format!("((noor_{fc}){{ .__state = 0 }})")
        }
        IrExprKind::SleepMs { ms, future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            let ms_c = emit_expr(ms, program);
            format!("((noor_{fc}){{ .__state = 0, .ms = ({ms_c}), .deadline_ms = 0LL }})")
        }
        IrExprKind::JoinFutures {
            f1,
            f2,
            future_id,
            ..
        } => {
            let fc = &program.futures[future_id.0].c_name;
            let f1_c = emit_expr(f1, program);
            let f2_c = emit_expr(f2, program);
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
            let fc = &program.futures[future_id.0].c_name;
            let f1_c = emit_expr(f1, program);
            let f2_c = emit_expr(f2, program);
            format!(
                "((noor_{fc}){{ .__state = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
            )
        }
        IrExprKind::SpawnTask { future, future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            let fut_c = emit_expr(future, program);
            format!("__noor_spawn_{fc}({fut_c})")
        }
    }
}

pub(super) fn emit_call_arg_c(arg: &IrCallArg, program: &IrProgram) -> String {
    match arg {
        IrCallArg::Value { mode, expr } => {
            if *mode == ParamMode::Mut {
                emit_place_addr(expr, program)
            } else {
                emit_expr(expr, program)
            }
        }
        IrCallArg::CallbackLiteral { cb_id, captures } => {
            let fn_name = &program.callbacks[*cb_id].fn_c_name;
            if captures.is_empty() {
                format!("0, {fn_name}")
            } else {
                let env_ty = &program.callbacks[*cb_id].env_c_type;
                let mut inits = Vec::with_capacity(captures.len() * 2);
                for cap in captures {
                    match &cap.kind {
                        IrCaptureKind::Value { .. } => {
                            let ptr = if cap.outer_is_mut_param {
                                cap.outer_c_name.clone()
                            } else {
                                format!("&{}", cap.outer_c_name)
                            };
                            inits.push(format!(".{} = {ptr}", cap.field_name));
                        }
                        IrCaptureKind::Callback { .. } => {
                            inits.push(format!(
                                ".{0}__env = {1}__env",
                                cap.field_name, cap.outer_c_name
                            ));
                            inits.push(format!(
                                ".{0}__fn = {1}__fn",
                                cap.field_name, cap.outer_c_name
                            ));
                        }
                    }
                }
                format!("(&(({env_ty}){{ {} }})), {fn_name}", inits.join(", "))
            }
        }
        IrCallArg::CallbackParam { c_name } => {
            format!("{c_name}__env, {c_name}__fn")
        }
    }
}
