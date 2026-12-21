use super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
    pub(in crate::typecheck) fn check_free_call(
        &mut self,
        callee: &str,
        type_args: &[TypeRef],
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        if let Some((scope_idx, BindingInfo::Callback { sig })) = self.lookup_binding(callee) {
            let sig = sig.clone();
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    "callback parameters do not take generic type arguments",
                ));
            }
            self.record_var_capture(
                scope_idx,
                CaptureSpec {
                    name: callee.to_string(),
                    ty: None,
                    callback_sig: Some(sig.clone()),
                    is_mut: false,
                },
            );
            let cb_params: Vec<FuncParamSig> = sig
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| FuncParamSig::Value {
                    mode: p.mode,
                    name: format!("arg{i}"),
                    ty: p.ty,
                })
                .collect();
            let typed_args = self.check_call_args(callee, &cb_params, args, None, span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::CallbackCall {
                    callee: callee.to_string(),
                    args: typed_args,
                },
                ty: sig.return_type,
            });
        }

        if let Some((scope_idx, BindingInfo::Value { ty: Type::BoxClosure(cid), is_mut_param, .. })) = self.lookup_binding(callee) {
            let cid = *cid;
            let is_mut_param = *is_mut_param;
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    "closure calls do not take generic type arguments",
                ));
            }
            self.record_var_capture(
                scope_idx,
                CaptureSpec {
                    name: callee.to_string(),
                    ty: Some(Type::BoxClosure(cid)),
                    callback_sig: None,
                    is_mut: false,
                },
            );
            let sig = self.mono.mono_box_closures[cid.0].sig.clone();
            let cb_params: Vec<FuncParamSig> = sig
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| FuncParamSig::Value {
                    mode: p.mode,
                    name: format!("arg{i}"),
                    ty: p.ty,
                })
                .collect();
            let typed_args = self.check_call_args(callee, &cb_params, args, None, span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::ClosureCall {
                    callee: Box::new(TypedExpr {
                        kind: TypedExprKind::Var {
                            name: callee.to_string(),
                            is_mut_param,
                        },
                        ty: Type::BoxClosure(cid),
                    }),
                    closure_id: cid,
                    args: typed_args,
                },
                ty: sig.return_type,
            });
        }

        if callee == "__noor_json_encode" {
            if type_args.len() != 1 {
                return Err(err(
                    span,
                    "`__noor_json_encode` requires exactly 1 generic type argument",
                ));
            }
            if args.len() != 1 {
                return Err(err(span, "`__noor_json_encode` expects 1 argument"));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(args[0].span, "`json.encode` takes an `in` argument"));
            }
            let target_ty = self.mono.resolve_type_ref(&type_args[0], self.type_env)?;
            let typed_val = self.check_expr(&args[0].expr, Some(target_ty))?;
            if typed_val.ty != target_ty {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`json.encode` argument type mismatch: expected {}, found {}",
                        self.mono.format_type(target_ty),
                        self.mono.format_type(typed_val.ty)
                    ),
                ));
            }
            let enc_c_name = self.mono.ensure_json_encoder(target_ty, span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::Call {
                    c_callee: enc_c_name,
                    args: vec![TypedCallArg::Value {
                        mode: ParamMode::In,
                        expr: typed_val,
                    }],
                },
                ty: Type::String,
            });
        }

        if callee == "__noor_json_decode_value" {
            if type_args.len() != 1 {
                return Err(err(
                    span,
                    "`__noor_json_decode_value` requires exactly 1 generic type argument",
                ));
            }
            if args.len() != 1 {
                return Err(err(span, "`__noor_json_decode_value` expects 1 argument"));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(args[0].span, "`json.decode` takes an `in` argument"));
            }
            let target_ty = self.mono.resolve_type_ref(&type_args[0], self.type_env)?;
            let typed_jv = self.check_expr(&args[0].expr, None)?;
            let Type::Enum(jv_eid) = typed_jv.ty else {
                return Err(err(
                    args[0].span,
                    "internal error: `__noor_json_decode_value` expects `JsonValue`",
                ));
            };
            let (dec_c_name, res_eid) =
                self.mono.ensure_json_decoder(target_ty, jv_eid, span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::Call {
                    c_callee: dec_c_name,
                    args: vec![TypedCallArg::Value {
                        mode: ParamMode::In,
                        expr: typed_jv,
                    }],
                },
                ty: Type::Enum(res_eid),
            });
        }

        if callee == "yield_now" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`yield_now` takes 0 arguments"));
            }
            let fid = self.mono.ensure_yield_future();
            return Ok(TypedExpr {
                kind: TypedExprKind::YieldNow { future_id: fid },
                ty: Type::Future(fid),
            });
        }

        if callee == "sleep_ms" {
            if !type_args.is_empty() {
                return Err(err(span, "`sleep_ms` does not take generic type arguments"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`sleep_ms` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(args[0].span, "`sleep_ms` takes an `in` Int argument"));
            }
            let ms = self.check_expr(&args[0].expr, Some(Type::Int))?;
            if ms.ty != Type::Int {
                return Err(err(
                    args[0].span,
                    &format!("`sleep_ms` expects Int, found {}", self.mono.format_type(ms.ty)),
                ));
            }
            let fid = self.mono.ensure_sleep_future();
            return Ok(TypedExpr {
                kind: TypedExprKind::SleepMs {
                    ms: Box::new(ms),
                    future_id: fid,
                },
                ty: Type::Future(fid),
            });
        }

        if callee == "join" {
            if !type_args.is_empty() {
                return Err(err(span, "`join` does not take generic type arguments"));
            }
            if args.len() != 2 {
                return Err(err(
                    span,
                    &format!("`join` expects 2 arguments, found {}", args.len()),
                ));
            }
            for a in args {
                if a.mode == ArgMode::Mut {
                    return Err(err(a.span, "`join` consumes futures; do not pass `mut`"));
                }
            }
            let f1 = self.check_expr(&args[0].expr, None)?;
            let f2 = self.check_expr(&args[1].expr, None)?;
            let (Type::Future(f1_id), Type::Future(f2_id)) = (f1.ty, f2.ty) else {
                return Err(err(
                    span,
                    "`join` requires two `Task<Void>` arguments",
                ));
            };
            if self.mono.mono_futures[f1_id.0].out_ty != Type::Void
                || self.mono.mono_futures[f2_id.0].out_ty != Type::Void
            {
                return Err(err(
                    span,
                    "`join` currently requires `Task<Void>` tasks",
                ));
            }
            let fid = self.mono.ensure_join_future(f1_id, f2_id);
            return Ok(TypedExpr {
                kind: TypedExprKind::JoinFutures {
                    f1: Box::new(f1),
                    f2: Box::new(f2),
                    f1_id,
                    f2_id,
                    future_id: fid,
                },
                ty: Type::Future(fid),
            });
        }

        if callee == "block_on" {
            if !type_args.is_empty() {
                return Err(err(span, "`block_on` does not take generic type arguments"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`block_on` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].mode == ArgMode::Mut {
                return Err(err(args[0].span, "`block_on` consumes the future; do not pass `mut`"));
            }
            let typed_arg = self.check_expr(&args[0].expr, None)?;
            let Type::Future(fid) = typed_arg.ty else {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`block_on` requires a `Task` value, found {}",
                        self.mono.format_type(typed_arg.ty)
                    ),
                ));
            };
            let out_ty = self.mono.mono_futures[fid.0].out_ty;
            return Ok(TypedExpr {
                kind: TypedExprKind::BlockOn {
                    future: Box::new(typed_arg),
                    future_id: fid,
                },
                ty: out_ty,
            });
        }

        if callee == "println" || callee == "print" {
            let is_println = callee == "println";
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`{callee}` does not take generic type arguments"),
                ));
            }
            if args.is_empty() {
                if is_println {
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Println {
                            arg: Box::new(TypedExpr {
                                kind: TypedExprKind::StringLit(String::new()),
                                ty: Type::String,
                            }),
                        },
                        ty: Type::Void,
                    });
                }
                return Err(err(span, "`print` expects at least 1 argument, found 0"));
            }
            for a in args {
                if a.mode != ArgMode::In {
                    return Err(err(
                        a.span,
                        &format!("`{callee}` takes `in` arguments, not `mut` or `move`"),
                    ));
                }
            }
            let typed_arg = if args.len() == 1 {
                let single = self.check_expr(&args[0].expr, None)?;
                if !single.ty.is_numeric()
                    && !matches!(single.ty, Type::Bool | Type::String)
                {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "`{callee}` supports Int, Float, Bool, or String, found {}",
                            self.mono.format_type(single.ty)
                        ),
                    ));
                }
                single
            } else {
                let extra = &args[1..];
                match &args[0].expr.kind {
                    ExprKind::FString { parts } => {
                        let placeholder_count = parts
                            .iter()
                            .filter(|p| matches!(p, ast::FStringPart::Placeholder(_)))
                            .count();
                        if placeholder_count != extra.len() {
                            return Err(err(
                                span,
                                &format!(
                                    "`{callee}` format string has {placeholder_count} '{{}}' placeholder(s), but {} argument(s) were given",
                                    extra.len()
                                ),
                            ));
                        }
                        let mut extra_idx = 0usize;
                        let mut str_parts: Vec<TypedExpr> = Vec::with_capacity(parts.len());
                        for part in parts {
                            match part {
                                ast::FStringPart::Literal(s) => {
                                    str_parts.push(TypedExpr {
                                        kind: TypedExprKind::StringLit(s.clone()),
                                        ty: Type::String,
                                    });
                                }
                                ast::FStringPart::Expr(e) => {
                                    let typed = self.check_expr(e, None)?;
                                    str_parts.push(self.format_expr_to_string(typed, e.span)?);
                                }
                                ast::FStringPart::Placeholder(_) => {
                                    let arg = &extra[extra_idx];
                                    extra_idx += 1;
                                    let typed = self.check_expr(&arg.expr, None)?;
                                    str_parts.push(self.format_expr_to_string(typed, arg.span)?);
                                }
                            }
                        }
                        Self::fold_string_parts(str_parts)
                    }
                    ExprKind::String(_) => {
                        return Err(err(
                            span,
                            &format!(
                                "`{callee}` format string has 0 '{{}}' placeholder(s), but {} argument(s) were given",
                                extra.len()
                            ),
                        ));
                    }
                    _ => {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`{callee}` with multiple arguments requires a format string literal as the first argument"
                            ),
                        ));
                    }
                }
            };
            let kind = if is_println {
                TypedExprKind::Println {
                    arg: Box::new(typed_arg),
                }
            } else {
                TypedExprKind::Print {
                    arg: Box::new(typed_arg),
                }
            };
            return Ok(TypedExpr {
                kind,
                ty: Type::Void,
            });
        }

        if callee == "assert" {
            if !type_args.is_empty() {
                return Err(err(span, "`assert` does not take generic type arguments"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`assert` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(
                    args[0].span,
                    "`assert` takes an `in` argument, not `mut` or `move`",
                ));
            }
            let typed_arg = self.check_expr(&args[0].expr, Some(Type::Bool))?;
            if typed_arg.ty != Type::Bool {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`assert` requires Bool, found {}",
                        self.mono.format_type(typed_arg.ty)
                    ),
                ));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Assert {
                    cond: Box::new(typed_arg),
                    msg: format!("assertion failed at line {}, col {}", span.line, span.col),
                },
                ty: Type::Void,
            });
        }

        if callee == "assert_eq" {
            if !type_args.is_empty() {
                return Err(err(span, "`assert_eq` does not take generic type arguments"));
            }
            if args.len() != 2 {
                return Err(err(
                    span,
                    &format!("`assert_eq` expects 2 arguments, found {}", args.len()),
                ));
            }
            for a in args {
                if a.mode != ArgMode::In {
                    return Err(err(
                        a.span,
                        "`assert_eq` takes `in` arguments, not `mut` or `move`",
                    ));
                }
            }
            let tl = self.check_expr(&args[0].expr, None)?;
            let tr = self.check_expr(&args[1].expr, Some(tl.ty))?;
            if tl.ty != tr.ty {
                return Err(err(
                    span,
                    &format!(
                        "`assert_eq` type mismatch: {} vs {}",
                        self.mono.format_type(tl.ty),
                        self.mono.format_type(tr.ty)
                    ),
                ));
            }
            if !tl.ty.is_numeric()
                && !matches!(
                    tl.ty,
                    Type::Bool
                        | Type::String
                        | Type::Span
                        | Type::Ptr
                        | Type::ArenaRef(_)
                        | Type::Handle(_)
                )
            {
                return Err(err(
                    span,
                    &format!(
                        "`assert_eq` not supported for {}",
                        self.mono.format_type(tl.ty)
                    ),
                ));
            }
            let eq_expr = TypedExpr {
                kind: TypedExprKind::Binary {
                    left: Box::new(tl),
                    op: BinaryOp::Eq,
                    right: Box::new(tr),
                },
                ty: Type::Bool,
            };
            return Ok(TypedExpr {
                kind: TypedExprKind::Assert {
                    cond: Box::new(eq_expr),
                    msg: format!("assert_eq failed at line {}, col {}", span.line, span.col),
                },
                ty: Type::Void,
            });
        }

        if callee == "read_file" {
            if !type_args.is_empty() {
                return Err(err(span, "`read_file` does not take generic type arguments"));
            }
            let path = self.check_one_val_arg("read_file", ParamMode::In, "path", Type::String, args, None, span)?;
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::String, Type::String], span)?;
            return Ok(TypedExpr::builtin(BuiltinOp::ReadFile, vec![path], Type::Enum(result_enum)));
        }

        if callee == "write_file" {
            if !type_args.is_empty() {
                return Err(err(span, "`write_file` does not take generic type arguments"));
            }
            let (path, contents) = self.check_two_val_args("write_file", (ParamMode::In, "path", Type::String), (ParamMode::In, "contents", Type::String), args, None, span)?;
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::Int, Type::String], span)?;
            return Ok(TypedExpr::builtin(BuiltinOp::WriteFile, vec![path, contents], Type::Enum(result_enum)));
        }

        if callee == "read_line" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`read_line` expects 0 arguments"));
            }
            let option_enum = self
                .mono
                .instantiate_enum("Option", &[Type::String], span)?;
            return Ok(TypedExpr::builtin(BuiltinOp::StdinReadLine, Vec::new(), Type::Enum(option_enum)));
        }

        if callee == "args" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`args` expects 0 arguments"));
            }
            let list_id = self.mono.instantiate_list(Type::String);
            return Ok(TypedExpr::builtin(BuiltinOp::ProgramArgs, Vec::new(), Type::List(list_id)));
        }

        if let Some(ext) = self.mono.extern_funcs.get(callee).cloned() {
            if self.unsafe_depth == 0 {
                return Err(err(
                    span,
                    &format!("calling extern C function '{}' requires an `unsafe {{ ... }}` block", callee),
                ));
            }
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("extern function '{}' does not take generic type arguments", callee),
                ));
            }
            let sig_params: Vec<FuncParamSig> = ext
                .params
                .iter()
                .map(|(pname, _, pty)| FuncParamSig::Value {
                    mode: ParamMode::In,
                    name: pname.clone(),
                    ty: *pty,
                })
                .collect();
            let typed_args = self.check_call_args(callee, &sig_params, args, None, span)?;
            let call_args: Vec<TypedExpr> = typed_args
                .into_iter()
                .map(|a| match a {
                    TypedCallArg::Value { expr, .. } => expr,
                    TypedCallArg::Callback { .. } => unreachable!(),
                })
                .collect();
            let arg_abis: Vec<ExternAbiType> = ext.params.iter().map(|(_, abi, _)| *abi).collect();
            return Ok(TypedExpr {
                kind: TypedExprKind::ExternCall {
                    name: ext.name,
                    args: call_args,
                    arg_abis,
                    ret_abi: ext.return_abi,
                },
                ty: ext.return_type,
            });
        }

        if callee == "spawn_thread" {
            if type_args.len() > 1 {
                return Err(err(span, "`spawn_thread` takes at most 1 return type argument"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`spawn_thread` expects 1 callback argument (`fun() {{ ... }}`), found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(
                    args[0].span,
                    "callback argument to `spawn_thread` does not take `mut` or `move`",
                ));
            }
            let (cb_params, body) = match &args[0].expr.kind {
                ExprKind::Callback { params, body, arrow_expr } => {
                    if let Some(ae) = arrow_expr {
                        // Desugar `fun() => expr` for spawn_thread
                        (params, Block { statements: vec![Stmt::Return { value: Some((**ae).clone()), span: ae.span }] })
                    } else {
                        (params, body.clone())
                    }
                }
                _ => {
                    return Err(err(
                        args[0].span,
                        "`spawn_thread` requires an inline closure literal (`fun() { ... }`)",
                    ));
                }
            };
            if !cb_params.is_empty() {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`spawn_thread` closure expects 0 parameters (`fun() {{ ... }}`), found {}",
                        cb_params.len()
                    ),
                ));
            }

            let target = if type_args.len() == 1 {
                let explicit = if matches!(&type_args[0].kind, TypeRefKind::Named { name, args: sub } if name == "Void" && sub.is_empty())
                {
                    Type::Void
                } else {
                    self.mono.resolve_type_ref(&type_args[0], self.type_env)?
                };
                ReturnTarget::Fixed(explicit)
            } else if let Some(Type::Thread(tid)) = expected {
                ReturnTarget::Fixed(self.mono.mono_threads[tid.0].ret_ty)
            } else {
                ReturnTarget::Infer(None)
            };

            let boundary = self.scopes.len();
            self.scopes.push(HashMap::new());
            self.capture_frames.push(CaptureFrame {
                scope_boundary: boundary,
                vars: Vec::new(),
                places: Vec::new(),
            });
            self.return_targets.push(target);
            let saved_loop = self.loop_depth;
            let saved_unsafe = self.unsafe_depth;
            self.loop_depth = 0;
            self.unsafe_depth = 0;

            let body_res = self.check_block(&body, false);

            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            let popped_target = self.return_targets.pop().expect("return target");
            let frame = self.capture_frames.pop().expect("capture frame");
            self.scopes.pop();

            let (typed_body, definitely_returns) = body_res?;
            let ret_ty = match popped_target {
                ReturnTarget::Fixed(t) | ReturnTarget::Infer(Some(t)) => t,
                ReturnTarget::Infer(None) => Type::Void,
            };
            if ret_ty != Type::Void && !definitely_returns {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`spawn_thread` closure returns {} but not all control paths return a value",
                        self.mono.format_type(ret_ty)
                    ),
                ));
            }
            if ret_ty == Type::Arena || !self.mono.is_send(ret_ty) {
                return Err(err(
                    args[0].span,
                    &format!(
                        "cannot return non-Send type '{}' from `spawn_thread`",
                        self.mono.format_type(ret_ty)
                    ),
                ));
            }
            for cap in &frame.vars {
                let Some(cty) = cap.ty else {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "cannot capture non-escaping callback parameter '{}' inside `spawn_thread`",
                            cap.name
                        ),
                    ));
                };
                if !self.mono.is_send(cty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "cannot capture non-Send value '{}' of type '{}' in `spawn_thread`",
                            cap.name,
                            self.mono.format_type(cty)
                        ),
                    ));
                }
            }
            let thread_id = self.mono.instantiate_thread(ret_ty);
            return Ok(TypedExpr {
                kind: TypedExprKind::SpawnThread {
                    thread_id,
                    captures: frame.vars,
                    body: typed_body,
                    return_type: ret_ty,
                },
                ty: Type::Thread(thread_id),
            });
        }

        // Prelude shorthand constructors: Some(x), Ok(x), Err(e) when not defined as user functions.
        if !self.mono.func_defs.contains_key(callee) {
            match callee {
                "Some" => {
                    return self.check_enum_variant_expr(
                        "Option", type_args, "Some", args, expected, span,
                    );
                }
                "Ok" => {
                    return self.check_enum_variant_expr(
                        "Result", type_args, "Ok", args, expected, span,
                    );
                }
                "Err" => {
                    return self.check_enum_variant_expr(
                        "Result", type_args, "Err", args, expected, span,
                    );
                }
                _ => {}
            }
        }

        let func = *self
            .mono
            .func_defs
            .get(callee)
            .ok_or_else(|| {
                const BUILTIN_FNS: &[&str] = &["print", "println", "eprintln", "assert", "assert_eq", "panic", "Some", "Ok", "Err"];
                let sug = crate::diag::closest_match(
                    callee,
                    self.mono
                        .func_defs
                        .keys()
                        .map(String::as_str)
                        .chain(self.mono.extern_funcs.keys().map(String::as_str))
                        .chain(BUILTIN_FNS.iter().copied()),
                );
                err(span, &crate::diag::with_suggestion(format!("undefined function '{callee}'"), sug))
            })?;

        let concrete_args =
            self.resolve_call_type_args(func, type_args, args, expected, None, span)?;
        let sig = self
            .mono
            .instantiate_function(callee, &concrete_args, span)?;

        let typed_args = self.check_call_args(callee, &sig.params, args, None, span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }

    pub(in crate::typecheck) fn resolve_call_type_args(
        &mut self,
        func: &Function,
        explicit_args: &[TypeRef],
        call_args: &[ast::CallArg],
        expected: Option<Type>,
        impl_env: Option<&HashMap<String, Type>>,
        span: Span,
    ) -> Result<Vec<Type>, String> {
        if !explicit_args.is_empty() || func.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(explicit_args.len());
            for ta in explicit_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return Ok(resolved);
        }

        let generic_names: HashSet<&str> =
            func.generic_params.iter().map(|g| g.name.as_str()).collect();
        let mut inferred = impl_env.cloned().unwrap_or_default();

        if let (Some(ret_ref), Some(exp_ty)) = (&func.return_type, expected) {
            self.mono.unify_type_ref(
                ret_ref,
                exp_ty,
                &generic_names,
                &mut inferred,
                self.type_env,
            )?;
        }

        let non_self_params: Vec<&ast::Param> =
            func.params.iter().filter(|p| !p.is_self).collect();
        for (arg, param) in call_args.iter().zip(non_self_params.iter()) {
            if let Some(p_ty) = &param.ty {
                if matches!(p_ty.kind, TypeRefKind::Callback { .. }) {
                    continue;
                }
                let hint = self.mono.resolve_type_ref(p_ty, &inferred).ok();
                let typed = self.check_expr(&arg.expr, hint)?;
                self.mono.unify_type_ref(
                    p_ty,
                    typed.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }
        }

        let mut out = Vec::with_capacity(func.generic_params.len());
        for gp in &func.generic_params {
            let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                err(
                    span,
                    &format!(
                        "cannot infer generic parameter '{}' for '{}'; specify '{}<...>(...)'",
                        gp.name, func.name, func.name
                    ),
                )
            })?;
            out.push(ty);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::typecheck) fn infer_assoc_struct_from_call(
        &mut self,
        struct_name: &str,
        method_name: &str,
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<Option<StructId>, String> {
        let entries = match self
            .mono
            .impl_entries
            .get(&(ImplTargetKey::Struct(struct_name.to_string()), method_name.to_string()))
        {
            Some(e) if e.len() == 1 => e,
            _ => return Ok(None),
        };
        let entry = &entries[0];
        let imp = entry.impl_block;
        let method = entry.method;
        if imp.generic_params.is_empty() || method.params.iter().any(|p| p.is_self) {
            return Ok(None);
        }

        let generic_names: HashSet<&str> =
            imp.generic_params.iter().map(|g| g.name.as_str()).collect();
        let mut inferred = HashMap::new();
        for (arg, param) in args.iter().zip(method.params.iter()) {
            if let Some(p_ty) = &param.ty {
                let typed = self.check_expr(&arg.expr, None)?;
                self.mono.unify_type_ref(
                    p_ty,
                    typed.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }
        }

        let Some((_, imp_target_args)) = imp.target.as_named() else {
            return Ok(None);
        };
        let mut target_args = Vec::with_capacity(imp_target_args.len());
        for ta in imp_target_args {
            let Ok(ty) = self.mono.resolve_type_ref(ta, &inferred) else {
                return Ok(None);
            };
            target_args.push(ty);
        }
        let sid = self.mono.instantiate_struct(struct_name, &target_args, span)?;
        Ok(Some(sid))
    }

    pub(in crate::typecheck) fn instantiate_named_struct(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        expected: Option<Type>,
        span: Span,
    ) -> Result<StructId, String> {
        if !type_args.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return self.mono.instantiate_struct(name, &resolved, span);
        }
        let expected_count = self.mono.struct_defs[name].generic_params.len();
        if expected_count == 0 {
            return self.mono.instantiate_struct(name, &[], span);
        }
        if let Some(Type::Struct(eid)) = expected
            && let Some((exp_name, exp_args)) = self
                .mono
                .struct_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                && exp_name == name {
                    return self.mono.instantiate_struct(name, &exp_args, span);
                }
        Err(err(
            span,
            &format!("generic struct '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    pub(in crate::typecheck) fn instantiate_named_enum(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        expected: Option<Type>,
        span: Span,
    ) -> Result<EnumId, String> {
        if !type_args.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return self.mono.instantiate_enum(name, &resolved, span);
        }
        let expected_count = self.mono.enum_defs[name].generic_params.len();
        if expected_count == 0 {
            return self.mono.instantiate_enum(name, &[], span);
        }
        if let Some(Type::Enum(eid)) = expected
            && let Some((exp_name, exp_args)) = self
                .mono
                .enum_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                && exp_name == name {
                    return self.mono.instantiate_enum(name, &exp_args, span);
                }
        Err(err(
            span,
            &format!("generic enum '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::typecheck) fn check_assoc_impl_call(
        &mut self,
        target_ty: Type,
        type_name: &str,
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        _expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let mut resolved_m_args = Vec::with_capacity(method_type_args.len());
        for ta in method_type_args {
            resolved_m_args.push(self.mono.resolve_type_ref(ta, self.type_env)?);
        }

        let sig = self
            .mono
            .find_impl_method(target_ty, method, &resolved_m_args, span)?
            .ok_or_else(|| {
                err(
                    span,
                    &format!("type '{type_name}' has no associated function '{method}'"),
                )
            })?;

        if sig.has_self {
            return Err(err(
                span,
                &format!("'{type_name}.{method}' is a method taking `self`; call it on a value"),
            ));
        }

        let full_name = format!("{type_name}.{method}");
        let typed_args = self.check_call_args(&full_name, &sig.params, args, None, span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }

    pub(in crate::typecheck) fn check_call_args(
        &mut self,
        callee_label: &str,
        expected_params: &[FuncParamSig],
        args: &[ast::CallArg],
        receiver_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<Vec<TypedCallArg>, String> {
        if args.len() != expected_params.len() {
            return Err(err(
                span,
                &format!(
                    "function '{callee_label}' expects {} argument(s), found {}",
                    expected_params.len(),
                    args.len()
                ),
            ));
        }

        let mut place_args: Vec<PlaceArg> = Vec::with_capacity(args.len() + 1);
        if let Some(mut recv) = receiver_place {
            recv.group = 0;
            place_args.push(recv);
        }

        let mut typed_args = Vec::with_capacity(args.len());
        for (arg_idx, (arg, param)) in args.iter().zip(expected_params.iter()).enumerate() {
            let arg_group = arg_idx + 1;
            match param {
                FuncParamSig::Value {
                    mode: param_mode,
                    name: param_name,
                    ty: param_ty,
                } => match param_mode {
                    ParamMode::In => {
                        if arg.mode != ArgMode::In {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `in`; remove `mut`/`move` at call site"
                                ),
                            ));
                        }
                        let typed_expr = if let Type::DynTrait(dyn_id) = *param_ty {
                            let inner = self.check_expr(&arg.expr, None)?;
                            if inner.ty == Type::DynTrait(dyn_id) {
                                inner
                            } else if inner.ty == Type::BoxDynTrait(dyn_id) {
                                TypedExpr {
                                    kind: TypedExprKind::DynCoerce {
                                        dyn_id,
                                        vtable_idx: usize::MAX,
                                        expr: Box::new(inner),
                                    },
                                    ty: Type::DynTrait(dyn_id),
                                }
                            } else {
                                let vtable_idx = self.mono.instantiate_vtable(dyn_id, inner.ty, arg.span)?;
                                TypedExpr {
                                    kind: TypedExprKind::DynCoerce {
                                        dyn_id,
                                        vtable_idx,
                                        expr: Box::new(inner),
                                    },
                                    ty: Type::DynTrait(dyn_id),
                                }
                            }
                        } else {
                            let te = self.check_expr(&arg.expr, Some(*param_ty))?;
                            if te.ty != *param_ty {
                                return Err(err(
                                    arg.span,
                                    &format!(
                                        "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                        self.mono.format_type(*param_ty),
                                        self.mono.format_type(te.ty)
                                    ),
                                ));
                            }
                            te
                        };
                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: false,
                            place: extract_place(&arg.expr),
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::In,
                            expr: typed_expr,
                        });
                    }
                    ParamMode::Mut => {
                        if arg.mode != ArgMode::Mut {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `mut`; pass it as `mut <place>`"
                                ),
                            ));
                        }
                        let place = extract_place(&arg.expr).ok_or_else(|| {
                            err(
                                arg.span,
                                "`mut` argument must be a mutable variable or field path",
                            )
                        })?;
                        let (_, _, root_mutable, _) =
                            self.lookup_value_var(&place.root, arg.span)?;
                        if !root_mutable {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "cannot pass immutable binding '{}' as `mut` (declare with `let mut`)",
                                    place.root
                                ),
                            ));
                        }
                        self.record_place_access(
                            &place,
                            true,
                            arg.span,
                            format_place_or_expr(&arg.expr),
                        )?;

                        let typed_expr = if let Type::DynTrait(dyn_id) = *param_ty {
                            let inner = self.check_expr(&arg.expr, None)?;
                            if inner.ty == Type::DynTrait(dyn_id) {
                                inner
                            } else if inner.ty == Type::BoxDynTrait(dyn_id) {
                                TypedExpr {
                                    kind: TypedExprKind::DynCoerce {
                                        dyn_id,
                                        vtable_idx: usize::MAX,
                                        expr: Box::new(inner),
                                    },
                                    ty: Type::DynTrait(dyn_id),
                                }
                            } else {
                                let vtable_idx = self.mono.instantiate_vtable(dyn_id, inner.ty, arg.span)?;
                                TypedExpr {
                                    kind: TypedExprKind::DynCoerce {
                                        dyn_id,
                                        vtable_idx,
                                        expr: Box::new(inner),
                                    },
                                    ty: Type::DynTrait(dyn_id),
                                }
                            }
                        } else {
                            let te = self.check_expr(&arg.expr, Some(*param_ty))?;
                            if te.ty != *param_ty {
                                return Err(err(
                                    arg.span,
                                    &format!(
                                        "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                        self.mono.format_type(*param_ty),
                                        self.mono.format_type(te.ty)
                                    ),
                                ));
                            }
                            te
                        };

                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: true,
                            place: Some(place),
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::Mut,
                            expr: typed_expr,
                        });
                    }
                    ParamMode::Move => {
                        if arg.mode == ArgMode::Mut {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `move`, not `mut`"
                                ),
                            ));
                        }
                        let typed_expr = self.check_expr(&arg.expr, Some(*param_ty))?;
                        if typed_expr.ty != *param_ty {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                    self.mono.format_type(*param_ty),
                                    self.mono.format_type(typed_expr.ty)
                                ),
                            ));
                        }
                        let place = extract_place(&arg.expr);
                        if arg.mode == ArgMode::In && !typed_expr.ty.is_copy() && place.is_some() {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `move`; pass it as `move <place>`"
                                ),
                            ));
                        }
                        if let Some(p) = &place
                            && !typed_expr.ty.is_copy() {
                                self.record_place_access(
                                    p,
                                    true,
                                    arg.span,
                                    format_place_or_expr(&arg.expr),
                                )?;
                            }
                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: true,
                            place,
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::Move,
                            expr: typed_expr,
                        });
                    }
                },
                FuncParamSig::Callback {
                    name: param_name,
                    sig: expected_cb,
                } => {
                    if arg.mode != ArgMode::In {
                        return Err(err(
                            arg.span,
                            &format!(
                                "callback parameter '{param_name}' of '{callee_label}' does not take `mut`/`move` at the call site"
                            ),
                        ));
                    }
                    match &arg.expr.kind {
                        ExprKind::Callback { params, body, arrow_expr } => {
                            if params.len() != expected_cb.params.len() {
                                return Err(err(
                                    arg.expr.span,
                                    &format!(
                                        "callback for '{param_name}' expects {} parameter(s), found {}",
                                        expected_cb.params.len(),
                                        params.len()
                                    ),
                                ));
                            }

                            let mut seen = HashSet::new();
                            let mut typed_cb_params = Vec::with_capacity(params.len());
                            let boundary = self.scopes.len();
                            let mut cb_scope = HashMap::new();

                            for (p, ep) in params.iter().zip(expected_cb.params.iter()) {
                                if p.mode != ep.mode {
                                    let expected_str = match ep.mode {
                                        ParamMode::In => "in",
                                        ParamMode::Mut => "mut",
                                        ParamMode::Move => "move",
                                    };
                                    let found_str = match p.mode {
                                        ParamMode::In => "in",
                                        ParamMode::Mut => "mut",
                                        ParamMode::Move => "move",
                                    };
                                    return Err(err(
                                        p.span,
                                        &format!(
                                            "callback parameter '{}' mode mismatch: expected `{expected_str} {}`, found `{found_str}`",
                                            p.name,
                                            self.mono.format_type(ep.ty)
                                        ),
                                    ));
                                }
                                if !seen.insert(p.name.as_str()) {
                                    return Err(err(
                                        p.span,
                                        &format!("duplicate callback parameter '{}'", p.name),
                                    ));
                                }
                                let is_mut = p.mode == ParamMode::Mut;
                                cb_scope.insert(
                                    p.name.clone(),
                                    BindingInfo::Value {
                                        ty: ep.ty,
                                        mutable: is_mut,
                                        is_mut_param: is_mut,
                                    },
                                );
                                typed_cb_params.push(TypedCallbackParam {
                                    mode: p.mode,
                                    name: p.name.clone(),
                                    ty: ep.ty,
                                });
                            }

                            self.scopes.push(cb_scope);
                            self.capture_frames.push(CaptureFrame {
                                scope_boundary: boundary,
                                vars: Vec::new(),
                                places: Vec::new(),
                            });
                            self.return_targets.push(ReturnTarget::Fixed(expected_cb.return_type));
                            let saved_loop = self.loop_depth;
                            self.loop_depth = 0;

                            let synth_block;
                            let check_block_ref: &Block = if let Some(ae) = arrow_expr {
                                synth_block = Block {
                                    statements: if expected_cb.return_type == Type::Void {
                                        vec![Stmt::Expr { expr: (**ae).clone(), span: ae.span }]
                                    } else {
                                        vec![Stmt::Return { value: Some((**ae).clone()), span: ae.span }]
                                    },
                                };
                                &synth_block
                            } else {
                                body
                            };
                            let body_res = self.check_block(check_block_ref, false);

                            self.loop_depth = saved_loop;
                            self.return_targets.pop();
                            let frame = self.capture_frames.pop().expect("capture frame");
                            self.scopes.pop();

                            let (typed_body, definitely_returns) = body_res?;
                            if expected_cb.return_type != Type::Void && !definitely_returns {
                                return Err(err(
                                    arg.expr.span,
                                    &format!(
                                        "callback returns {} but not all control paths return a value",
                                        self.mono.format_type(expected_cb.return_type)
                                    ),
                                ));
                            }

                            let mut cap_places = frame.places;
                            for p in &mut cap_places {
                                p.group = arg_group;
                            }
                            place_args.extend(cap_places);
                            typed_args.push(TypedCallArg::Callback {
                                expr: TypedExpr {
                                    kind: TypedExprKind::Callback {
                                        params: typed_cb_params,
                                        return_type: expected_cb.return_type,
                                        captures: frame.vars,
                                        body: typed_body,
                                    },
                                    ty: Type::Void,
                                },
                            });
                        }
                        ExprKind::Var(cb_name) => {
                            let (scope_idx, found_sig) = match self.lookup_binding(cb_name) {
                                Some((idx, BindingInfo::Callback { sig })) => (idx, sig.clone()),
                                _ => {
                                    return Err(err(
                                        arg.span,
                                        &format!(
                                            "argument for callback parameter '{param_name}' of '{callee_label}' must be a scoped callback literal (`fun(...) {{ ... }}`) or callback parameter"
                                        ),
                                    ));
                                }
                            };
                            if found_sig != *expected_cb {
                                return Err(err(
                                    arg.span,
                                    &format!(
                                        "callback signature mismatch when forwarding '{cb_name}' to '{param_name}'"
                                    ),
                                ));
                            }
                            self.record_var_capture(
                                scope_idx,
                                CaptureSpec {
                                    name: cb_name.clone(),
                                    ty: None,
                                    callback_sig: Some(found_sig.clone()),
                                    is_mut: false,
                                },
                            );
                            typed_args.push(TypedCallArg::Callback {
                                expr: TypedExpr {
                                    kind: TypedExprKind::CallbackParam {
                                        name: cb_name.clone(),
                                        sig: found_sig,
                                    },
                                    ty: Type::Void,
                                },
                            });
                        }
                        _ => {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for callback parameter '{param_name}' of '{callee_label}' must be a scoped callback literal (`fun(...) {{ ... }}`) or callback parameter"
                                ),
                            ));
                        }
                    }
                }
            }
        }

        check_place_aliasing(&place_args)?;
        Ok(typed_args)
    }
}

