use super::super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
    fn check_arena_ref_arg(
        &mut self,
        label: &str,
        arg: &ast::CallArg,
        method_type_args: &[TypeRef],
        span: Span,
    ) -> Result<(TypedExpr, ArenaRefId, Type), String> {
        if method_type_args.len() > 1 {
            return Err(err(span, &format!("`{label}` takes at most 1 type argument")));
        }
        if arg.mode != ArgMode::In {
            return Err(err(arg.span, &format!("`{label}` expects an `in` ArenaRef argument")));
        }
        let typed_r = self.check_expr(&arg.expr, None)?;
        let Type::ArenaRef(rid) = typed_r.ty else {
            return Err(err(
                arg.span,
                &format!(
                    "`{label}` expects `ArenaRef<T>`, found {}",
                    self.mono.format_type(typed_r.ty)
                ),
            ));
        };
        let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
        if let Some(targ) = method_type_args.first() {
            let exp = self.mono.resolve_type_ref(targ, self.type_env)?;
            if exp != elem_ty {
                return Err(err(
                    span,
                    &format!(
                        "`{label}` type argument mismatch: expected {}, found {}",
                        self.mono.format_type(elem_ty),
                        self.mono.format_type(exp)
                    ),
                ));
            }
        }
        Ok((typed_r, rid, elem_ty))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_builtin_instance_method(
        &mut self,
        receiver: &Expr,
        typed_receiver: TypedExpr,
        target_ty: Type,
        _target_name: &str,
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<TypedExpr, String> {
        // Primitive `to_string` methods across numeric & Bool types.
        if matches!(
            target_ty,
            Type::Int
                | Type::Int8
                | Type::Int16
                | Type::Int32
                | Type::UInt8
                | Type::UInt16
                | Type::UInt32
                | Type::UInt64
                | Type::Bool
                | Type::Float
                | Type::Float32
        ) && method_type_args.is_empty()
        {
            if method != "to_string" {
                return Err(err(
                    span,
                    &format!(
                        "type '{}' has no method '{method}'",
                        self.mono.format_type(target_ty)
                    ),
                ));
            }
            let label = format!("{}.to_string", self.mono.format_type(target_ty));
            self.expect_arity(&label, args, 0, span)?;
            let cast_if = |expr: TypedExpr, to: Type| -> TypedExpr {
                if expr.ty == to {
                    expr
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Cast {
                            expr: Box::new(expr),
                            target_ty: to,
                        },
                        ty: to,
                    }
                }
            };
            let (op, arg) = match target_ty {
                Type::Int | Type::Int8 | Type::Int16 | Type::Int32 => {
                    (BuiltinOp::IntToString, cast_if(typed_receiver, Type::Int))
                }
                Type::UInt8 | Type::UInt16 | Type::UInt32 | Type::UInt64 => {
                    (BuiltinOp::UIntToString, cast_if(typed_receiver, Type::UInt64))
                }
                Type::Bool => (BuiltinOp::BoolToString, typed_receiver),
                Type::Float | Type::Float32 => {
                    (BuiltinOp::FloatToString, cast_if(typed_receiver, Type::Float))
                }
                _ => unreachable!(),
            };
            return Ok(TypedExpr::builtin(op, vec![arg], Type::String));
        }

        // Built-in `String` methods.
        if target_ty == Type::String && method_type_args.is_empty() {
            match method {
                "len" => {
                    self.expect_arity("String.len", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::StringLen, vec![typed_receiver], Type::Int));
                }
                "is_empty" => {
                    self.expect_arity("String.is_empty", args, 0, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(TypedExpr::builtin(
                                BuiltinOp::StringLen,
                                vec![typed_receiver],
                                Type::Int,
                            )),
                            op: BinaryOp::Eq,
                            right: Box::new(TypedExpr {
                                kind: TypedExprKind::Int(0),
                                ty: Type::Int,
                            }),
                        },
                        ty: Type::Bool,
                    });
                }
                "clone" => {
                    self.expect_arity("String.clone", args, 0, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "trim" => {
                    self.expect_arity("String.trim", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::StringTrim, vec![typed_receiver], Type::String));
                }
                "contains" | "starts_with" | "ends_with" | "split" | "compare" => {
                    let str_arg = self.check_one_val_arg(
                        &format!("String.{method}"),
                        ParamMode::In,
                        "s",
                        Type::String,
                        args,
                        None,
                        span,
                    )?;
                    let (op, ty) = match method {
                        "contains" => (BuiltinOp::StringContains, Type::Bool),
                        "starts_with" => (BuiltinOp::StringStartsWith, Type::Bool),
                        "compare" => (BuiltinOp::StringCompare, Type::Int),
                        "ends_with" => (BuiltinOp::StringEndsWith, Type::Bool),
                        "split" => {
                            let list_id = self.mono.instantiate_list(Type::String);
                            (BuiltinOp::StringSplit, Type::List(list_id))
                        }
                        _ => unreachable!(),
                    };
                    return Ok(TypedExpr::builtin(op, vec![typed_receiver, str_arg], ty));
                }
                "byte_at" => {
                    let index_arg = self.check_one_val_arg(
                        "String.byte_at",
                        ParamMode::In,
                        "index",
                        Type::Int,
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::StringByteAt,
                        vec![typed_receiver, index_arg],
                        Type::Int,
                    ));
                }
                "find_byte" => {
                    let (byte_arg, start_arg) = self.check_two_val_args(
                        "String.find_byte",
                        (ParamMode::In, "byte", Type::Int),
                        (ParamMode::In, "start", Type::Int),
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::StringFindByte,
                        vec![typed_receiver, byte_arg, start_arg],
                        Type::Int,
                    ));
                }
                "find" => {
                    let (needle_arg, start_arg) = self.check_two_val_args(
                        "String.find",
                        (ParamMode::In, "needle", Type::String),
                        (ParamMode::In, "start", Type::Int),
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::StringFind,
                        vec![typed_receiver, needle_arg, start_arg],
                        Type::Int,
                    ));
                }
                "with_bytes" => {
                    let list_id = self.mono.instantiate_list(Type::UInt8);
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: Type::List(list_id),
                        }],
                        return_type: Type::Void,
                    };
                    let self_place = self.readonly_receiver_place(receiver);
                    let callback = self.check_one_cb_arg(
                        "String.with_bytes",
                        "cb",
                        cb_sig,
                        args,
                        self_place,
                        span,
                    )?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithBytes {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                            list_id,
                        },
                        ty: Type::Void,
                    });
                }
                "with_cstr" => {
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: Type::Ptr,
                        }],
                        return_type: Type::Void,
                    };
                    let self_place = self.readonly_receiver_place(receiver);
                    let callback = self.check_one_cb_arg(
                        "String.with_cstr",
                        "cb",
                        cb_sig,
                        args,
                        self_place,
                        span,
                    )?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithCstr {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "slice" | "try_slice" => {
                    let span_arg = self.check_one_val_arg(
                        &format!("String.{method}"),
                        ParamMode::In,
                        "span",
                        Type::Span,
                        args,
                        None,
                        span,
                    )?;
                    if method == "slice" {
                        return Ok(TypedExpr::builtin(
                            BuiltinOp::StringSlice,
                            vec![typed_receiver, span_arg],
                            Type::String,
                        ));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[Type::String], span)?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::StringTrySlice,
                        vec![typed_receiver, span_arg],
                        Type::Enum(opt_eid),
                    ));
                }
                _ => {
                    let candidates = [
                        "len",
                        "is_empty",
                        "byte_at",
                        "find_byte",
                        "find",
                        "slice",
                        "substr",
                        "contains",
                        "starts_with",
                        "ends_with",
                        "trim",
                        "split",
                        "clone",
                        "with_bytes",
                        "with_cstr",
                    ];
                    let hint = crate::diag::closest_match(method, candidates.iter().copied())
                        .map(|s| format!("; did you mean '{s}'?"))
                        .unwrap_or_default();
                    return Err(err(
                        span,
                        &format!("type 'String' has no method '{method}'{hint}"),
                    ));
                }
            }
        }

        // Built-in `Ptr` methods.
        if target_ty == Type::Ptr && method_type_args.is_empty() {
            match method {
                "is_null" => {
                    self.expect_arity("Ptr.is_null", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::PtrIsNull, vec![typed_receiver], Type::Bool));
                }
                "clone" => {
                    self.expect_arity("Ptr.clone", args, 0, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Ptr,
                    });
                }
                "read_byte" | "read_int" | "to_string" => {
                    let label = format!("Ptr.{method}");
                    self.require_unsafe(&label, span)?;
                    self.expect_arity(&label, args, 0, span)?;
                    let (op, ty) = match method {
                        "read_byte" => (BuiltinOp::PtrReadByte, Type::Int),
                        "read_int" => (BuiltinOp::PtrReadInt, Type::Int),
                        "to_string" => (BuiltinOp::PtrToString, Type::String),
                        _ => unreachable!(),
                    };
                    return Ok(TypedExpr::builtin(op, vec![typed_receiver], ty));
                }
                "offset" | "write_byte" | "write_int" | "to_string_len" => {
                    let label = format!("Ptr.{method}");
                    self.require_unsafe(&label, span)?;
                    let (param_name, op, ty) = match method {
                        "offset" => ("bytes", BuiltinOp::PtrOffset, Type::Ptr),
                        "write_byte" => ("byte", BuiltinOp::PtrWriteByte, Type::Void),
                        "write_int" => ("val", BuiltinOp::PtrWriteInt, Type::Void),
                        "to_string_len" => ("len", BuiltinOp::PtrToStringLen, Type::String),
                        _ => unreachable!(),
                    };
                    let arg = self.check_one_val_arg(&label, ParamMode::In, param_name, Type::Int, args, None, span)?;
                    return Ok(TypedExpr::builtin(op, vec![typed_receiver, arg], ty));
                }
                _ => {
                    return Err(err(span, &format!("type 'Ptr' has no method '{method}'")));
                }
            }
        }

        // Built-in `File` methods.
        if target_ty == Type::File && method_type_args.is_empty() {
            match method {
                "read_all" => {
                    self.expect_arity("File.read_all", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::FileReadAll, vec![typed_receiver], Type::String));
                }
                "read_line" | "write_str" | "flush" | "close" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            &format!("`File.{method}` requires a mutable File binding"),
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `File.{method}` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format!("File.{method}"),
                    )?;
                    let label = format!("File.{method}");
                    match method {
                        "read_line" => {
                            self.expect_arity(&label, args, 0, span)?;
                            let opt_eid =
                                self.mono.instantiate_enum("Option", &[Type::String], span)?;
                            return Ok(TypedExpr::builtin(
                                BuiltinOp::FileReadLine,
                                vec![typed_receiver],
                                Type::Enum(opt_eid),
                            ));
                        }
                        "write_str" => {
                            let s = self.check_one_val_arg(
                                &label,
                                ParamMode::In,
                                "s",
                                Type::String,
                                args,
                                None,
                                span,
                            )?;
                            let res_eid = self.mono.instantiate_enum(
                                "Result",
                                &[Type::Int, Type::String],
                                span,
                            )?;
                            return Ok(TypedExpr::builtin(
                                BuiltinOp::FileWriteStr,
                                vec![typed_receiver, s],
                                Type::Enum(res_eid),
                            ));
                        }
                        "flush" => {
                            self.expect_arity(&label, args, 0, span)?;
                            return Ok(TypedExpr::builtin(BuiltinOp::FileFlush, vec![typed_receiver], Type::Void));
                        }
                        "close" => {
                            self.expect_arity(&label, args, 0, span)?;
                            return Ok(TypedExpr::builtin(BuiltinOp::FileClose, vec![typed_receiver], Type::Void));
                        }
                        _ => unreachable!(),
                    }
                }
                "clone" => {
                    return Err(err(span, "cannot clone `File` handle"));
                }
                _ => {
                    return Err(err(span, &format!("type 'File' has no method '{method}'")));
                }
            }
        }

        // Built-in `AtomicInt` methods (`in self` for lock-free sharing across `scope`/`Shared`).
        if target_ty == Type::AtomicInt && method_type_args.is_empty() {
            match method {
                "load" => {
                    self.expect_arity("AtomicInt.load", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::AtomicIntLoad, vec![typed_receiver], Type::Int));
                }
                "store" | "swap" | "fetch_add" | "fetch_sub" => {
                    let (param_name, op, ty) = match method {
                        "store" => ("val", BuiltinOp::AtomicIntStore, Type::Void),
                        "swap" => ("val", BuiltinOp::AtomicIntSwap, Type::Int),
                        "fetch_add" => ("delta", BuiltinOp::AtomicIntFetchAdd, Type::Int),
                        "fetch_sub" => ("delta", BuiltinOp::AtomicIntFetchSub, Type::Int),
                        _ => unreachable!(),
                    };
                    let val = self.check_one_val_arg(
                        &format!("AtomicInt.{method}"),
                        ParamMode::In,
                        param_name,
                        Type::Int,
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(op, vec![typed_receiver, val], ty));
                }
                "compare_exchange" => {
                    let (expected, desired) = self.check_two_val_args(
                        "AtomicInt.compare_exchange",
                        (ParamMode::In, "expected", Type::Int),
                        (ParamMode::In, "desired", Type::Int),
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::AtomicIntCmpExch,
                        vec![typed_receiver, expected, desired],
                        Type::Bool,
                    ));
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `AtomicInt`; wrap it in `Shared<AtomicInt>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'AtomicInt' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `AtomicBool` methods.
        if target_ty == Type::AtomicBool && method_type_args.is_empty() {
            match method {
                "load" => {
                    self.expect_arity("AtomicBool.load", args, 0, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::AtomicBoolLoad, vec![typed_receiver], Type::Bool));
                }
                "store" | "swap" => {
                    let val = self.check_one_val_arg(
                        &format!("AtomicBool.{method}"),
                        ParamMode::In,
                        "val",
                        Type::Bool,
                        args,
                        None,
                        span,
                    )?;
                    let (op, ty) = if method == "store" {
                        (BuiltinOp::AtomicBoolStore, Type::Void)
                    } else {
                        (BuiltinOp::AtomicBoolSwap, Type::Bool)
                    };
                    return Ok(TypedExpr::builtin(op, vec![typed_receiver, val], ty));
                }
                "compare_exchange" => {
                    let (expected, desired) = self.check_two_val_args(
                        "AtomicBool.compare_exchange",
                        (ParamMode::In, "expected", Type::Bool),
                        (ParamMode::In, "desired", Type::Bool),
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::AtomicBoolCmpExch,
                        vec![typed_receiver, expected, desired],
                        Type::Bool,
                    ));
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `AtomicBool`; wrap it in `Shared<AtomicBool>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'AtomicBool' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Span` methods.
        if target_ty == Type::Span && method_type_args.is_empty() {
            match method {
                "start" | "len" | "clone" => {
                    self.expect_arity(&format!("Span.{method}"), args, 0, span)?;
                    return Ok(match method {
                        "start" => TypedExpr::builtin(BuiltinOp::SpanStart, vec![typed_receiver], Type::Int),
                        "len" => TypedExpr::builtin(BuiltinOp::SpanLen, vec![typed_receiver], Type::Int),
                        "clone" => TypedExpr {
                            kind: TypedExprKind::Clone {
                                expr: Box::new(typed_receiver),
                            },
                            ty: Type::Span,
                        },
                        _ => unreachable!(),
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Span' has no method '{method}'")));
                }
            }
        }

        // Built-in `Arena` methods.
        if target_ty == Type::Arena {
            match method {
                "alloc_str" => {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Arena.alloc_str` does not take type arguments"));
                    }
                    let s_arg = self.check_one_val_arg(
                        "Arena.alloc_str",
                        ParamMode::In,
                        "s",
                        Type::String,
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::ArenaAllocStr,
                        vec![typed_receiver, s_arg],
                        Type::Span,
                    ));
                }
                "slice" => {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Arena.slice` does not take type arguments"));
                    }
                    let span_arg = self.check_one_val_arg(
                        "Arena.slice",
                        ParamMode::In,
                        "span",
                        Type::Span,
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::ArenaSlice,
                        vec![typed_receiver, span_arg],
                        Type::String,
                    ));
                }
                "bytes_used" => {
                    if !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(span, "`Arena.bytes_used` expects 0 arguments"));
                    }
                    return Ok(TypedExpr::builtin(
                        BuiltinOp::ArenaBytesUsed,
                        vec![typed_receiver],
                        Type::Int,
                    ));
                }
                "alloc" => {
                    if method_type_args.len() > 1 {
                        return Err(err(
                            span,
                            &format!(
                                "`Arena.alloc` expects at most 1 type argument, found {}",
                                method_type_args.len()
                            ),
                        ));
                    }
                    self.expect_arity("Arena.alloc", args, 1, span)?;
                    if args[0].mode != ArgMode::In {
                        return Err(err(
                            args[0].span,
                            "`Arena.alloc` takes an `in` value (TrivialDrop types copy without `mut`/`move`)",
                        ));
                    }
                    let hint = if let Some(targ) = method_type_args.first() {
                        Some(self.mono.resolve_type_ref(targ, self.type_env)?)
                    } else {
                        None
                    };
                    let typed_val = self.check_expr(&args[0].expr, hint)?;
                    let elem_ty = hint.unwrap_or(typed_val.ty);
                    if typed_val.ty != elem_ty {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.alloc` argument mismatch: expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(typed_val.ty)
                            ),
                        ));
                    }
                    if !self.mono.is_trivial_drop(elem_ty, args[0].span)? {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.alloc` requires a TrivialDrop type, found '{}' (types owning heap memory or custom `drop` are not allowed in Arena)",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let ref_id = self.mono.instantiate_arena_ref(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaAlloc {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            ref_id,
                            val: Box::new(typed_val),
                        },
                        ty: Type::ArenaRef(ref_id),
                    });
                }
                "get" => {
                    self.expect_arity("Arena.get", args, 1, span)?;
                    let (typed_r, _, elem_ty) =
                        self.check_arena_ref_arg("Arena.get", &args[0], method_type_args, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaGet {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(typed_r),
                        },
                        ty: elem_ty,
                    });
                }
                "set" => {
                    self.expect_arity("Arena.set", args, 2, span)?;
                    let (typed_r, _, elem_ty) =
                        self.check_arena_ref_arg("Arena.set", &args[0], method_type_args, span)?;
                    if args[1].mode != ArgMode::In {
                        return Err(err(
                            args[1].span,
                            "`Arena.set` value argument takes `in` mode",
                        ));
                    }
                    let typed_val = self.check_expr(&args[1].expr, Some(elem_ty))?;
                    if typed_val.ty != elem_ty {
                        return Err(err(
                            args[1].span,
                            &format!(
                                "`Arena.set` value mismatch: expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(typed_val.ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaSet {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(typed_r),
                            val: Box::new(typed_val),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    self.expect_arity("Arena.with_mut", args, 2, span)?;
                    let (_, rid, elem_ty) = self.check_arena_ref_arg(
                        "Arena.with_mut",
                        &args[0],
                        method_type_args,
                        span,
                    )?;
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let (r_expr, callback) = self.check_val_and_cb_args(
                        "Arena.with_mut",
                        (ParamMode::In, "r", Type::ArenaRef(rid)),
                        "cb",
                        cb_sig,
                        args,
                        None,
                        span,
                    )?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaWithMut {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(r_expr),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'Arena' has no method '{method}'"),
                    ));
                }
            }
        }

        unreachable!("check_builtin_instance_method called for non-builtin type")
    }
}
