use super::super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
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
        if target_ty == Type::Int && method_type_args.is_empty() {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Int.to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::IntToString {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Int' has no method '{method}'")));
                }
            }
        }

        if matches!(
            target_ty,
            Type::Int8 | Type::Int16 | Type::Int32
        ) && method_type_args.is_empty()
        {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::IntToString {
                            expr: Box::new(TypedExpr {
                                kind: TypedExprKind::Cast {
                                    expr: Box::new(typed_receiver),
                                    target_ty: Type::Int,
                                },
                                ty: Type::Int,
                            }),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{}' has no method '{method}'", self.mono.format_type(target_ty)),
                    ));
                }
            }
        }

        if matches!(
            target_ty,
            Type::UInt8 | Type::UInt16 | Type::UInt32 | Type::UInt64
        ) && method_type_args.is_empty()
        {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`to_string` expects 0 arguments"));
                    }
                    let as_u64 = if target_ty == Type::UInt64 {
                        typed_receiver
                    } else {
                        TypedExpr {
                            kind: TypedExprKind::Cast {
                                expr: Box::new(typed_receiver),
                                target_ty: Type::UInt64,
                            },
                            ty: Type::UInt64,
                        }
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::UIntToString {
                            expr: Box::new(as_u64),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{}' has no method '{method}'", self.mono.format_type(target_ty)),
                    ));
                }
            }
        }

        if target_ty == Type::Bool && method_type_args.is_empty() {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Bool.to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::BoolToString {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Bool' has no method '{method}'")));
                }
            }
        }

        if matches!(target_ty, Type::Float | Type::Float32) && method_type_args.is_empty() {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Float.to_string` expects 0 arguments"));
                    }
                    let as_f64 = if target_ty == Type::Float {
                        typed_receiver
                    } else {
                        TypedExpr {
                            kind: TypedExprKind::Cast {
                                expr: Box::new(typed_receiver),
                                target_ty: Type::Float,
                            },
                            ty: Type::Float,
                        }
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::FloatToString {
                            expr: Box::new(as_f64),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{}' has no method '{method}'", self.mono.format_type(target_ty)),
                    ));
                }
            }
        }

        // Built-in `String` methods.
        if target_ty == Type::String && method_type_args.is_empty() {
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`String.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "is_empty" => {
                    if !args.is_empty() {
                        return Err(err(span, "`String.is_empty` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(TypedExpr {
                                kind: TypedExprKind::StringLen {
                                    expr: Box::new(typed_receiver),
                                },
                                ty: Type::Int,
                            }),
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
                    if !args.is_empty() {
                        return Err(err(span, "`String.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "trim" => {
                    if !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(span, "`String.trim` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringTrim {
                            s: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "contains" | "starts_with" | "ends_with" | "split" | "compare" => {
                    if !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            &format!("`String.{method}` does not take type arguments"),
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        &format!("String.{method}"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "s".to_string(),
                            ty: Type::String,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let str_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    match method {
                        "contains" => {
                            return Ok(TypedExpr {
                                kind: TypedExprKind::StringContains {
                                    s: Box::new(typed_receiver),
                                    arg: Box::new(str_arg),
                                },
                                ty: Type::Bool,
                            });
                        }
                        "starts_with" => {
                            return Ok(TypedExpr {
                                kind: TypedExprKind::StringStartsWith {
                                    s: Box::new(typed_receiver),
                                    arg: Box::new(str_arg),
                                },
                                ty: Type::Bool,
                            });
                        }
                        "compare" => {
                            return Ok(TypedExpr {
                                kind: TypedExprKind::StringCompare {
                                    s: Box::new(typed_receiver),
                                    arg: Box::new(str_arg),
                                },
                                ty: Type::Int,
                            });
                        }
                        "ends_with" => {
                            return Ok(TypedExpr {
                                kind: TypedExprKind::StringEndsWith {
                                    s: Box::new(typed_receiver),
                                    arg: Box::new(str_arg),
                                },
                                ty: Type::Bool,
                            });
                        }
                        "split" => {
                            let list_id = self.mono.instantiate_list(Type::String);
                            return Ok(TypedExpr {
                                kind: TypedExprKind::StringSplit {
                                    s: Box::new(typed_receiver),
                                    arg: Box::new(str_arg),
                                    list_id,
                                },
                                ty: Type::List(list_id),
                            });
                        }
                        _ => unreachable!(),
                    }
                }
                "byte_at" => {
                    let mut typed_args = self.check_call_args(
                        "String.byte_at",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "index".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let index_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringByteAt {
                            s: Box::new(typed_receiver),
                            index: Box::new(index_arg),
                        },
                        ty: Type::Int,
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
                    let self_place = extract_place(receiver).map(|p| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(p),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let mut typed_args = self.check_call_args(
                        "String.with_cstr",
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithCstr {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "slice" => {
                    let mut typed_args = self.check_call_args(
                        "String.slice",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "span".to_string(),
                            ty: Type::Span,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let span_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringSlice {
                            s: Box::new(typed_receiver),
                            span: Box::new(span_arg),
                        },
                        ty: Type::String,
                    });
                }
                "try_slice" => {
                    let mut typed_args = self.check_call_args(
                        "String.try_slice",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "span".to_string(),
                            ty: Type::Span,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let span_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let opt_eid = self.mono.instantiate_enum("Option", &[Type::String], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringTrySlice {
                            s: Box::new(typed_receiver),
                            span: Box::new(span_arg),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'String' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Ptr` methods.
        if target_ty == Type::Ptr && method_type_args.is_empty() {
            match method {
                "is_null" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.is_null` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrIsNull {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Bool,
                    });
                }
                "offset" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.offset` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.offset",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "bytes".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let bytes = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrOffset {
                            ptr: Box::new(typed_receiver),
                            bytes: Box::new(bytes),
                        },
                        ty: Type::Ptr,
                    });
                }
                "read_byte" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.read_byte` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.read_byte` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrReadByte {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "write_byte" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.write_byte` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.write_byte",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "byte".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let byte = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrWriteByte {
                            ptr: Box::new(typed_receiver),
                            byte: Box::new(byte),
                        },
                        ty: Type::Void,
                    });
                }
                "read_int" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.read_int` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.read_int` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrReadInt {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "write_int" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.write_int` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.write_int",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "val".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrWriteInt {
                            ptr: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "to_string" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.to_string` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrToString {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "to_string_len" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.to_string_len` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.to_string_len",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "len".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let len = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrToStringLen {
                            ptr: Box::new(typed_receiver),
                            len: Box::new(len),
                        },
                        ty: Type::String,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Ptr,
                    });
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
                    if !args.is_empty() {
                        return Err(err(span, "`File.read_all` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::FileReadAll {
                            file: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "read_line" | "write_str" | "flush" | "close" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, &format!("`File.{method}` requires a mutable File binding"))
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
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    match method {
                        "read_line" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.read_line` expects 0 arguments"));
                            }
                            let option_enum = self
                                .mono
                                .instantiate_enum("Option", &[Type::String], span)?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileReadLine {
                                    file: Box::new(typed_receiver),
                                    option_enum,
                                },
                                ty: Type::Enum(option_enum),
                            });
                        }
                        "write_str" => {
                            let mut typed_args = self.check_call_args(
                                "File.write_str",
                                &[FuncParamSig::Value {
                                    mode: ParamMode::In,
                                    name: "s".to_string(),
                                    ty: Type::String,
                                }],
                                args,
                                Some(self_place),
                                span,
                            )?;
                            let s = match typed_args.pop().unwrap() {
                                TypedCallArg::Value { expr, .. } => expr,
                                TypedCallArg::Callback { .. } => unreachable!(),
                            };
                            let result_enum = self
                                .mono
                                .instantiate_enum("Result", &[Type::Int, Type::String], span)?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileWriteStr {
                                    file: Box::new(typed_receiver),
                                    s: Box::new(s),
                                    result_enum,
                                },
                                ty: Type::Enum(result_enum),
                            });
                        }
                        "flush" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.flush` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileFlush {
                                    file: Box::new(typed_receiver),
                                },
                                ty: Type::Void,
                            });
                        }
                        "close" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.close` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileClose {
                                    file: Box::new(typed_receiver),
                                },
                                ty: Type::Void,
                            });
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
                    return Ok(TypedExpr {
                        kind: TypedExprKind::AtomicIntLoad {
                            atom: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "store" | "swap" | "fetch_add" | "fetch_sub" => {
                    let mut typed_args = self.check_call_args(
                        &format!("AtomicInt.{method}"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: if matches!(method, "fetch_add" | "fetch_sub") {
                                "delta".to_string()
                            } else {
                                "val".to_string()
                            },
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let (kind, out_ty) = match method {
                        "store" => (
                            TypedExprKind::AtomicIntStore {
                                atom: Box::new(typed_receiver),
                                val: Box::new(val),
                            },
                            Type::Void,
                        ),
                        "swap" => (
                            TypedExprKind::AtomicIntSwap {
                                atom: Box::new(typed_receiver),
                                val: Box::new(val),
                            },
                            Type::Int,
                        ),
                        "fetch_add" => (
                            TypedExprKind::AtomicIntFetchAdd {
                                atom: Box::new(typed_receiver),
                                delta: Box::new(val),
                            },
                            Type::Int,
                        ),
                        "fetch_sub" => (
                            TypedExprKind::AtomicIntFetchSub {
                                atom: Box::new(typed_receiver),
                                delta: Box::new(val),
                            },
                            Type::Int,
                        ),
                        _ => unreachable!(),
                    };
                    return Ok(TypedExpr { kind, ty: out_ty });
                }
                "compare_exchange" => {
                    let mut typed_args = self.check_call_args(
                        "AtomicInt.compare_exchange",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "expected".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "desired".to_string(),
                                ty: Type::Int,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let desired = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let expected = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::AtomicIntCmpExch {
                            atom: Box::new(typed_receiver),
                            expected: Box::new(expected),
                            desired: Box::new(desired),
                        },
                        ty: Type::Bool,
                    });
                }
                "clone" => {
                    return Err(err(span, "cannot clone `AtomicInt`; wrap it in `Shared<AtomicInt>` instead"));
                }
                _ => {
                    return Err(err(span, &format!("type 'AtomicInt' has no method '{method}'")));
                }
            }
        }

        // Built-in `AtomicBool` methods.
        if target_ty == Type::AtomicBool && method_type_args.is_empty() {
            match method {
                "load" => {
                    self.expect_arity("AtomicBool.load", args, 0, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::AtomicBoolLoad {
                            atom: Box::new(typed_receiver),
                        },
                        ty: Type::Bool,
                    });
                }
                "store" | "swap" => {
                    let mut typed_args = self.check_call_args(
                        &format!("AtomicBool.{method}"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "val".to_string(),
                            ty: Type::Bool,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let (kind, out_ty) = if method == "store" {
                        (
                            TypedExprKind::AtomicBoolStore {
                                atom: Box::new(typed_receiver),
                                val: Box::new(val),
                            },
                            Type::Void,
                        )
                    } else {
                        (
                            TypedExprKind::AtomicBoolSwap {
                                atom: Box::new(typed_receiver),
                                val: Box::new(val),
                            },
                            Type::Bool,
                        )
                    };
                    return Ok(TypedExpr { kind, ty: out_ty });
                }
                "compare_exchange" => {
                    let mut typed_args = self.check_call_args(
                        "AtomicBool.compare_exchange",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "expected".to_string(),
                                ty: Type::Bool,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "desired".to_string(),
                                ty: Type::Bool,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let desired = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let expected = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::AtomicBoolCmpExch {
                            atom: Box::new(typed_receiver),
                            expected: Box::new(expected),
                            desired: Box::new(desired),
                        },
                        ty: Type::Bool,
                    });
                }
                "clone" => {
                    return Err(err(span, "cannot clone `AtomicBool`; wrap it in `Shared<AtomicBool>` instead"));
                }
                _ => {
                    return Err(err(span, &format!("type 'AtomicBool' has no method '{method}'")));
                }
            }
        }

        // Built-in `Span` methods.
        if target_ty == Type::Span && method_type_args.is_empty() {
            match method {
                "start" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.start` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanStart {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Span,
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
                    let mut typed_args = self.check_call_args(
                        "Arena.alloc_str",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "s".to_string(),
                            ty: Type::String,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let s_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaAllocStr {
                            arena: Box::new(typed_receiver),
                            s: Box::new(s_arg),
                        },
                        ty: Type::Span,
                    });
                }
                "byte_at" => {
                    let mut typed_args = self.check_call_args(
                        "String.byte_at",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "index".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let index_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringByteAt {
                            s: Box::new(typed_receiver),
                            index: Box::new(index_arg),
                        },
                        ty: Type::Int,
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
                    let self_place = extract_place(receiver).map(|p| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(p),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let mut typed_args = self.check_call_args(
                        "String.with_cstr",
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithCstr {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "slice" => {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Arena.slice` does not take type arguments"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Arena.slice",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "span".to_string(),
                            ty: Type::Span,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let span_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaSlice {
                            arena: Box::new(typed_receiver),
                            span: Box::new(span_arg),
                        },
                        ty: Type::String,
                    });
                }
                "bytes_used" => {
                    if !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(span, "`Arena.bytes_used` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaBytesUsed {
                            arena: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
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
                    let hint = if method_type_args.len() == 1 {
                        Some(
                            self.mono
                                .resolve_type_ref(&method_type_args[0], self.type_env)?,
                        )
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
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.get` takes at most 1 type argument"));
                    }
                    self.expect_arity("Arena.get", args, 1, span)?;
                    if args[0].mode != ArgMode::In {
                        return Err(err(args[0].span, "`Arena.get` expects an `in` ArenaRef argument"));
                    }
                    let typed_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = typed_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.get` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(typed_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.get` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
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
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.set` takes at most 1 type argument"));
                    }
                    self.expect_arity("Arena.set", args, 2, span)?;
                    if args[0].mode != ArgMode::In {
                        return Err(err(args[0].span, "`Arena.set` expects an `in` ArenaRef argument"));
                    }
                    let typed_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = typed_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.set` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(typed_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.set` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
                    if args[1].mode != ArgMode::In {
                        return Err(err(args[1].span, "`Arena.set` value argument takes `in` mode"));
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
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.with_mut` takes at most 1 type argument"));
                    }
                    if args.len() != 2 {
                        return Err(err(
                            span,
                            &format!(
                                "`Arena.with_mut` expects 2 arguments, found {}",
                                args.len()
                            ),
                        ));
                    }
                    if args[0].mode != ArgMode::In {
                        return Err(err(
                            args[0].span,
                            "`Arena.with_mut` first argument expects `in` ArenaRef",
                        ));
                    }
                    let peek_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = peek_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.with_mut` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(peek_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.with_mut` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        "Arena.with_mut",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "r".to_string(),
                                ty: Type::ArenaRef(rid),
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let r_expr = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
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

        // Built-in `List<T>` methods.
        unreachable!("check_builtin_instance_method called for non-builtin type")
    }
}
