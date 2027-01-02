
use super::*;


mod expr;
mod opt;
pub(in crate::codegen) use expr::*;
pub(in crate::codegen) use opt::*;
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
    emitln!(out, "{} {{", emit_callback_signature(cb, program, opts));
    if cb.captures.is_empty() {
        emitln!(out, "    (void)__raw_env;");
    } else {
        emitln!(
            out,
            "    {0} *__env = ({0} *)__raw_env;",
            cb.env_c_type
        );
    }
    for (_, fname) in &cb.param_drop_flags {
        emitln!(out, "    _Bool {fname} = 1;");
    }
    emit_block(out, &cb.body, 1, program, &mut temp_counter, opts);
    emitln!(out, "}}");
}

pub(super) fn emit_lifted_closure_def(
    out: &mut String,
    cl: &IrLiftedClosure,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    let ret_c = c_type(cl.return_type, program);
    let mut fn_params = vec!["void *__raw".to_string()];
    for p in &cl.params {
        if let IrParam::Value { mode, c_name, ty, .. } = p {
            let pt = c_type(*ty, program);
            if *mode == ParamMode::Mut {
                fn_params.push(format!("{pt} *{c_name}"));
            } else {
                fn_params.push(format!("{pt} {c_name}"));
            }
        }
    }
    emitln!(
        out,
        "static {ret_c} {}({}) {{",
        cl.fn_c_name,
        fn_params.join(", ")
    );
    if cl.captures.is_empty() {
        emitln!(out, "    (void)__raw;");
    } else {
        emitln!(out, "    {0} *__env = ({0} *)__raw;", cl.env_c_type);
        for (local_c_name, field_name, ty) in &cl.captures {
            let ct = c_type(*ty, program);
            emitln!(out, "    {ct} {local_c_name} = __env->{field_name};");
        }
    }
    for (_, fname) in &cl.param_drop_flags {
        emitln!(out, "    _Bool {fname} = 1;");
    }
    emit_block(out, &cl.body, 1, program, &mut temp_counter, opts);
    emitln!(out, "}}");
}

pub(super) fn emit_lifted_thread_def(
    out: &mut String,
    th: &IrLiftedThread,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    let st_c = &program.threads[th.thread_id.0].c_name;
    emitln!(out, "static void *{}(void *__raw) {{", th.fn_c_name);
    emitln!(out, "    {0} *__env = ({0} *)__raw;", th.env_c_type);
    emitln!(out, "    noor_{st_c}_State *__st = __env->state;");
    if th.return_type == Type::Void {
        emitln!(out, "    (void)__st;");
    }
    for (local_c_name, field_name, ty) in &th.captures {
        let ct = c_type(*ty, program);
        emitln!(out, "    {ct} {local_c_name} = __env->{field_name};");
    }
    emitln!(out, "    free(__env);");
    for (_, fname) in &th.param_drop_flags {
        emitln!(out, "    _Bool {fname} = 1;");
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
    emitln!(out, "    return 0;");
    emitln!(out, "}}");
}

pub(super) fn emit_lifted_scope_spawn_def(
    out: &mut String,
    sp: &IrLiftedScopeSpawn,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    emitln!(out, "static void *{}(void *__raw) {{", sp.fn_c_name);
    if sp.captures.is_empty() {
        emitln!(out, "    (void)__raw;");
    } else {
        emitln!(out, "    {0} *__env = ({0} *)__raw;", sp.env_c_type);
        for (local_c_name, cap) in &sp.captures {
            if let IrCaptureKind::Value { ty, .. } = &cap.kind {
                let ct = c_type(*ty, program);
                emitln!(out, "    {ct} *{local_c_name} = __env->{};", cap.field_name);
            }
        }
        emitln!(out, "    free(__env);");
    }
    for (_, fname) in &sp.param_drop_flags {
        emitln!(out, "    _Bool {fname} = 1;");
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
    emitln!(out, "    return 0;");
    emitln!(out, "}}");
}

pub(super) fn emit_signature(func: &IrFunction, program: &IrProgram, opts: CodegenOptions) -> String {
    let ret = c_type(func.return_type, program);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .enumerate()
            .map(|(idx, p)| match p {
                IrParam::Value {
                    c_name, mode, ty, ..
                } => {
                    if *mode == ParamMode::Mut
                        && let Type::List(lid) = ty
                        && opt::is_slice_abi_param(&func.c_name, idx)
                    {
                        let elem_c = c_type(program.lists[lid.0].elem_ty, program);
                        let restrict_kw = if opts.emit_restrict { "restrict " } else { "" };
                        return format!("{elem_c} *{restrict_kw}{c_name}__data, long long {c_name}__len");
                    }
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

    let storage = if opts.emit_kind == CodegenOptions::default().emit_kind
        && func.c_name != "noor_main"
        && !func.is_async
    {
        "static "
    } else {
        ""
    };
    format!("{storage}{ret} {}({params})", func.c_name)
}

pub(super) fn emit_function(
    out: &mut String,
    func: &IrFunction,
    program: &IrProgram,
    opts: CodegenOptions,
    non_resizing: Option<&std::collections::HashSet<String>>,
) {
    let mut temp_counter = 0usize;
    emitln!(out, "{} {{", emit_signature(func, program, opts));
    let mut cached_slices = std::collections::HashSet::new();
    let restrict_kw = if opts.emit_restrict { "restrict " } else { "" };
    for (idx, p) in func.params.iter().enumerate() {
        if let IrParam::Value {
            c_name, mode, ty, ..
        } = p
        {
            if c_name.starts_with("noor__") {
                emitln!(out, "    (void){c_name};");
            } else if *mode == ParamMode::Mut
                && matches!(ty, Type::List(_))
                && opt::is_slice_abi_param(&func.c_name, idx)
            {
                emitln!(out, "    (void){c_name}__data; (void){c_name}__len;");
                cached_slices.insert(c_name.clone());
            } else if *mode == ParamMode::Mut
                && let Type::List(lid) = ty
                && non_resizing.is_some_and(|set| set.contains(c_name))
            {
                let elem_c = c_type(program.lists[lid.0].elem_ty, program);
                emitln!(
                    out,
                    "    NOOR_UNUSED {elem_c} *{restrict_kw}{c_name}__data = {c_name}->data;"
                );
                emitln!(out, "    NOOR_UNUSED long long {c_name}__len = {c_name}->len;");
                cached_slices.insert(c_name.clone());
            }
        }
    }
    for (_, fname) in &func.param_drop_flags {
        emitln!(out, "    _Bool {fname} = 1;");
    }
    let _slice_guard = opt::enter_cached_slices(cached_slices);
    emit_block(out, &func.body, 1, program, &mut temp_counter, opts);
    emitln!(out, "}}");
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
                emitln!(out, "{pad}{c_ty} {c_name} = {val_c};");
                if c_name.starts_with("noor__") {
                    emitln!(out, "{pad}(void){c_name};");
                }
                for (_, fname) in drop_flags {
                    emitln!(out, "{pad}_Bool {fname} = 1;");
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
                    emit!(out, "{pad}{elem_c} *__noor_slot_{tmp_id} = {ptr_c};
{pad}{elem_c} __noor_new_{tmp_id} = {val_c};
{pad}{helper}(__noor_slot_{tmp_id});
{pad}*__noor_slot_{tmp_id} = __noor_new_{tmp_id};
");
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
                    emitln!(out, "{pad}{elem_c} *__noor_slot_{tmp_id} = {ptr_c};");
                    emitln!(out, "{pad}*__noor_slot_{tmp_id} = {res_c};");
                } else {
                    let target_c = emit_lvalue(target, program);
                    let val_c = emit_expr(value, program);
                    emitln!(out, "{pad}{target_c} {op_c} {val_c};");
                }
            }
            IrStmt::SetDropFlag { flag_name, active } => {
                let val = if *active { 1 } else { 0 };
                emitln!(out, "{pad}{flag_name} = {val};");
            }
            IrStmt::DropDirect {
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                emitln!(out, "{pad}{helper}({ptr});");
            }
            IrStmt::DropIfFlag {
                flag_name,
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                emit!(out, "{pad}if ({flag_name}) {{
{pad}    {helper}({ptr});
{pad}}}
");
            }
            IrStmt::DropTemp { expr } => {
                let tmp_id = *temp_counter;
                *temp_counter += 1;
                let c_ty = c_type(expr.ty, program);
                let val_c = emit_expr(expr, program);
                let helper = drop_fn_name(expr.ty, program);
                emitln!(out, "{pad}{c_ty} __noor_tmp_{tmp_id} = {val_c};");
                emitln!(out, "{pad}{helper}(&__noor_tmp_{tmp_id});");
            }
            IrStmt::Return { value: None, drops } => {
                emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                if thread_ret.is_some() {
                    emitln!(out, "{pad}return 0;");
                } else {
                    emitln!(out, "{pad}return;");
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
                    emitln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};");
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                    emit!(out, "{pad}__st->ret = __noor_ret_{tmp_id};
{pad}__st->has_ret = 1;
{pad}return 0;
");
                } else if drops.is_empty() {
                    emitln!(out, "{pad}return {val_c};");
                } else {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    emitln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};");
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret, opts);
                    emitln!(out, "{pad}return __noor_ret_{tmp_id};");
                }
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                emitln!(out, "{pad}if ({cond_c}) {{");
                emit_block_with_thread_ret(out, then_body, indent + 1, program, temp_counter, thread_ret, opts);
                if let Some(eb) = else_body {
                    emitln!(out, "{pad}}} else {{");
                    emit_block_with_thread_ret(out, eb, indent + 1, program, temp_counter, thread_ret, opts);
                }
                emitln!(out, "{pad}}}");
            }
            IrStmt::While { cond, body } => {
                if !opt::try_emit_hoisted_while(
                    out,
                    cond,
                    body,
                    indent,
                    program,
                    temp_counter,
                    thread_ret,
                    opts,
                ) {
                    let hoist_strs = opt::collect_hoistable_strings(body);
                    let mut fast_strs = std::collections::HashMap::new();
                    for s_name in hoist_strs {
                        if opt::fast_string_view(&s_name).is_some() {
                            continue;
                        }
                        let hid = *temp_counter;
                        *temp_counter += 1;
                        let p_var = format!("__noor_sptr_{hid}");
                        let l_var = format!("__noor_slen_{hid}");
                        emitln!(
                            out,
                            "{pad}const unsigned char *{p_var} = (const unsigned char *)noor_str_ptr(&{s_name});"
                        );
                        emitln!(out, "{pad}long long {l_var} = noor_str_len(&{s_name});");
                        fast_strs.insert(s_name, (p_var, l_var));
                    }
                    let _str_guard = if !fast_strs.is_empty() {
                        let mut merged = std::collections::HashMap::new();
                        for (k, v) in fast_strs {
                            merged.insert(k, v);
                        }
                        Some(opt::enter_fast_strings(merged))
                    } else {
                        None
                    };
                    let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                    emitln!(out, "{pad}while ({cond_c}) {{");
                    emit_block_with_thread_ret(
                        out,
                        body,
                        indent + 1,
                        program,
                        temp_counter,
                        thread_ret,
                        opts,
                    );
                    emitln!(out, "{pad}}}");
                }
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
                    emitln!(out, "{pad}{iter_c_ty} {iter_tmp} = {iter_expr_c};");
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
                emit!(out, "{pad}long long __noor_len_{loop_id} = {iter_ref}.len;
{pad}{elem_c_ty} *__noor_data_{loop_id} = {iter_ref}.{data_field};
{pad}for (long long __noor_i_{loop_id} = 0LL; __noor_i_{loop_id} < __noor_len_{loop_id}; __noor_i_{loop_id}++) {{
");
                let inner_pad = "    ".repeat(indent + 1);
                if *mutable {
                    emitln!(
                        out,
                        "{inner_pad}{elem_c_ty} *{var_c_name} = &__noor_data_{loop_id}[__noor_i_{loop_id}];"
                    );
                } else {
                    emitln!(
                        out,
                        "{inner_pad}{elem_c_ty} {var_c_name} = __noor_data_{loop_id}[__noor_i_{loop_id}];"
                    );
                }
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                emitln!(out, "{pad}}}");
                if *drop_temp_iter {
                    let helper = drop_fn_name(iter.ty, program);
                    emitln!(out, "{pad}{helper}(&{iter_ref});");
                }
            }
            IrStmt::ForRange {
                var_c_name,
                start,
                end,
                body,
            } => {
                if opt::try_emit_hoisted_for_range(
                    out,
                    var_c_name,
                    start,
                    end,
                    body,
                    indent,
                    program,
                    temp_counter,
                    thread_ret,
                    opts,
                ) {
                    continue;
                }
                let loop_id = *temp_counter;
                *temp_counter += 1;
                let start_c = emit_expr(start, program);
                let end_c = emit_expr(end, program);
                emitln!(out, "{pad}long long __noor_end_{loop_id} = {end_c};");
                emitln!(
                    out,
                    "{pad}for (long long {var_c_name} = {start_c}; {var_c_name} < __noor_end_{loop_id}; {var_c_name}++) {{"
                );
                emit_block_with_thread_ret(
                    out,
                    body,
                    indent + 1,
                    program,
                    temp_counter,
                    thread_ret,
                    opts,
                );
                emitln!(out, "{pad}}}");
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
                emitln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_val};");

                let has_guards = arms.iter().any(|a| a.guard.is_some());
                if has_guards {
                    let end_label = format!("__noor_match_end_{tmp_id}");
                    let mut needs_end_label = false;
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
                        emitln!(out, "{pad}if ({cond_str}) {{");
                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, var_ty, access_expr) in bindings {
                            let b_ty = c_type(var_ty, program);
                            emitln!(out, "{inner_pad}{b_ty} {var_c_name} = {access_expr};");
                        }
                        let arm_terminates = block_terminates(&arm.body);
                        if let Some(guard) = &arm.guard {
                            let g_c = emit_expr(guard, program);
                            emitln!(out, "{inner_pad}if ({g_c}) {{");
                            let body_pad = "    ".repeat(indent + 2);
                            for (_, fname) in &arm.arm_drop_flags {
                                emitln!(out, "{body_pad}_Bool {fname} = 1;");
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
                            if !arm_terminates {
                                emitln!(out, "{body_pad}goto {end_label};");
                                needs_end_label = true;
                            }
                            emitln!(out, "{inner_pad}}}");
                        } else {
                            for (_, fname) in &arm.arm_drop_flags {
                                emitln!(out, "{inner_pad}_Bool {fname} = 1;");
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
                            if !arm_terminates {
                                emitln!(out, "{inner_pad}goto {end_label};");
                                needs_end_label = true;
                            }
                        }
                        emitln!(out, "{pad}}}");
                    }
                    emitln!(out, "{pad}abort(); __builtin_unreachable();");
                    if needs_end_label {
                        emitln!(out, "{end_label}: (void)0;");
                    }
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
                            emitln!(out, "{pad}{{");
                        } else if idx == 0 {
                            let cond_str = if conds.is_empty() {
                                "1".to_string()
                            } else {
                                conds.join(" && ")
                            };
                            emitln!(out, "{pad}if ({cond_str}) {{");
                        } else if idx == last_idx {
                            emitln!(out, "{pad}}} else {{");
                        } else {
                            let cond_str = if conds.is_empty() {
                                "1".to_string()
                            } else {
                                conds.join(" && ")
                            };
                            emitln!(out, "{pad}}} else if ({cond_str}) {{");
                        }

                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, var_ty, access_expr) in bindings {
                            let b_ty = c_type(var_ty, program);
                            emitln!(out, "{inner_pad}{b_ty} {var_c_name} = {access_expr};");
                        }
                        for (_, fname) in &arm.arm_drop_flags {
                            emitln!(out, "{inner_pad}_Bool {fname} = 1;");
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
                    emitln!(out, "{pad}}}");
                }

                if *move_scrutinee && type_needs_drop(*scrutinee_ty, program) {
                    let helper = drop_fn_name(*scrutinee_ty, program);
                    emitln!(out, "{pad}{helper}(&{tmp_name});");
                }
            }
            IrStmt::Break => {
                emitln!(out, "{pad}break;");
            }
            IrStmt::Continue => {
                emitln!(out, "{pad}continue;");
            }
            IrStmt::Scope(body) => {
                emitln!(out, "{pad}{{");
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                emitln!(out, "{pad}}}");
            }
            IrStmt::SyncScope { scope_var, body } => {
                emit!(out, "{pad}NoorSyncScope {scope_var};
{pad}noor_sync_scope_init(&{scope_var});
{pad}{{
");
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret, opts);
                emitln!(out, "{pad}}}");
            }
            IrStmt::SyncScopeSpawn {
                scope_var,
                lifted_id,
                captures,
            } => {
                let sp = &program.lifted_scope_spawns[*lifted_id];
                if captures.is_empty() {
                    emitln!(out, "{pad}noor_sync_scope_spawn(&{scope_var}, {}, 0);", sp.fn_c_name);
                } else {
                    let env_t = &sp.env_c_type;
                    let env_var = format!("__noor_senv_{}", *temp_counter);
                    *temp_counter += 1;
                    emitln!(out, "{pad}{env_t} *{env_var} = ({env_t} *)malloc(sizeof({env_t}));");
                    emitln!(out, "{pad}if (NOOR_UNLIKELY(!{env_var})) noor_panic(\"out of memory\");");
                    for cap in captures {
                        let addr = if cap.outer_is_mut_param {
                            cap.outer_c_name.clone()
                        } else {
                            format!("&{}", cap.outer_c_name)
                        };
                        emitln!(out, "{pad}{env_var}->{} = {addr};", cap.field_name);
                    }
                    emitln!(out, "{pad}noor_sync_scope_spawn(&{scope_var}, {}, {env_var});", sp.fn_c_name);
                }
            }
            IrStmt::SyncScopeJoin { scope_var } => {
                emitln!(out, "{pad}noor_sync_scope_join(&{scope_var});");
            }
            IrStmt::AsyncScope { .. }
            | IrStmt::AsyncScopeSpawn { .. }
            | IrStmt::AsyncScopeJoin { .. } => {
                unreachable!("async scope statements only occur in task fun")
            }
            IrStmt::Expr(expr) => {
                let expr_c = emit_expr(expr, program);
                if expr.ty == Type::Void {
                    emitln!(out, "{pad}{expr_c};");
                } else {
                    emitln!(out, "{pad}(void){expr_c};");
                }
            }
            IrStmt::Line(span) => {
                if opts.debug_info && span.line > 0 {
                    let src_name = program.source_file.as_deref().unwrap_or("main.noor");
                    emitln!(out, "#line {} {}", span.line, emit_c_string_literal(src_name));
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
            if let Some(niche) = niche_option_kind(e) {
                let zero = niche.zero_gen();
                if v.name == "Some" {
                    conds.push(format!("{access}.gen != {zero}"));
                    if let Some(sub_pat) = sub.first() {
                        let inner_c = c_type(niche.inner_ty(), program);
                        let sub_access = match niche {
                            NicheOptionKind::Handle(_) => format!(
                                "((({inner_c}){{ .idx = ({access}).idx, .gen = ({access}).gen }}))"
                            ),
                            NicheOptionKind::ArenaRef(_) => format!(
                                "((({inner_c}){{ .gen = ({access}).gen, .chunk = ({access}).chunk, .off = ({access}).off }}))"
                            ),
                        };
                        collect_pattern_checks(sub_pat, &sub_access, program, conds, bindings);
                    }
                } else {
                    conds.push(format!("{access}.gen == {zero}"));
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


fn block_terminates(stmts: &[IrStmt]) -> bool {
    let Some(last) = stmts.last() else {
        return false;
    };
    match last {
        IrStmt::Return { .. } | IrStmt::Break | IrStmt::Continue => true,
        IrStmt::Scope(inner) => block_terminates(inner),
        IrStmt::If {
            then_body,
            else_body: Some(else_body),
            ..
        } => block_terminates(then_body) && block_terminates(else_body),
        IrStmt::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|a| block_terminates(&a.body))
        }
        _ => false,
    }
}
