use super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
    pub(super) fn check_method_or_assoc_call(
        &mut self,
        receiver: &Expr,
        receiver_type_args: &[TypeRef],
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        // Associated function or enum variant constructor on a type name (`Struct.fn`, `Enum.Variant`, `List<T>.new`, `Span.new`, `Arena.new`).
        if let ExprKind::Var(name) = &receiver.kind {
            if self.lookup_binding(name).is_none() {
                if name == "Task" {
                    if !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(span, "`Task` methods do not take generic type arguments"));
                    }
                    match method {
                        "run" => {
                            if args.len() != 1 {
                                return Err(err(
                                    span,
                                    &format!("`Task.run` expects 1 argument, found {}", args.len()),
                                ));
                            }
                            if args[0].mode == ArgMode::Mut {
                                return Err(err(args[0].span, "`Task.run` consumes the task; do not pass `mut`"));
                            }
                            let typed_arg = self.check_expr(&args[0].expr, None)?;
                            let Type::Future(fid) = typed_arg.ty else {
                                return Err(err(
                                    args[0].span,
                                    &format!(
                                        "`Task.run` requires a `Task` value, found {}",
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
                        "yield_now" => {
                            if !args.is_empty() {
                                return Err(err(span, "`Task.yield_now` takes 0 arguments"));
                            }
                            let fid = self.mono.ensure_yield_future();
                            return Ok(TypedExpr {
                                kind: TypedExprKind::YieldNow { future_id: fid },
                                ty: Type::Future(fid),
                            });
                        }
                        "sleep_ms" => {
                            if args.len() != 1 {
                                return Err(err(
                                    span,
                                    &format!("`Task.sleep_ms` expects 1 argument, found {}", args.len()),
                                ));
                            }
                            if args[0].mode != ArgMode::In {
                                return Err(err(args[0].span, "`Task.sleep_ms` takes an `in` Int argument"));
                            }
                            let ms = self.check_expr(&args[0].expr, Some(Type::Int))?;
                            if ms.ty != Type::Int {
                                return Err(err(
                                    args[0].span,
                                    &format!("`Task.sleep_ms` expects Int, found {}", self.mono.format_type(ms.ty)),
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
                        "join" => {
                            if args.len() != 2 {
                                return Err(err(
                                    span,
                                    &format!("`Task.join` expects 2 arguments, found {}", args.len()),
                                ));
                            }
                            for a in args {
                                if a.mode == ArgMode::Mut {
                                    return Err(err(a.span, "`Task.join` consumes futures; do not pass `mut`"));
                                }
                            }
                            let f1 = self.check_expr(&args[0].expr, None)?;
                            let f2 = self.check_expr(&args[1].expr, None)?;
                            let (Type::Future(f1_id), Type::Future(f2_id)) = (f1.ty, f2.ty) else {
                                return Err(err(span, "`Task.join` requires two `Task<Void>` arguments"));
                            };
                            if self.mono.mono_futures[f1_id.0].out_ty != Type::Void
                                || self.mono.mono_futures[f2_id.0].out_ty != Type::Void
                            {
                                return Err(err(span, "`Task.join` currently requires `Task<Void>` tasks"));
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
                        "select" => {
                            if args.len() != 2 {
                                return Err(err(
                                    span,
                                    &format!("`Task.select` expects 2 arguments, found {}", args.len()),
                                ));
                            }
                            for a in args {
                                if a.mode == ArgMode::Mut {
                                    return Err(err(a.span, "`Task.select` consumes futures; do not pass `mut`"));
                                }
                            }
                            let f1 = self.check_expr(&args[0].expr, None)?;
                            let f2 = self.check_expr(&args[1].expr, None)?;
                            let (Type::Future(f1_id), Type::Future(f2_id)) = (f1.ty, f2.ty) else {
                                return Err(err(span, "`Task.select` requires two `Task<Void>` arguments"));
                            };
                            if self.mono.mono_futures[f1_id.0].out_ty != Type::Void
                                || self.mono.mono_futures[f2_id.0].out_ty != Type::Void
                            {
                                return Err(err(span, "`Task.select` currently requires `Task<Void>` tasks"));
                            }
                            let fid = self.mono.ensure_select_future(f1_id, f2_id);
                            return Ok(TypedExpr {
                                kind: TypedExprKind::SelectFutures {
                                    f1: Box::new(f1),
                                    f2: Box::new(f2),
                                    f1_id,
                                    f2_id,
                                    future_id: fid,
                                },
                                ty: Type::Future(fid),
                            });
                        }
                        "spawn" => {
                            if args.len() != 1 {
                                return Err(err(
                                    span,
                                    &format!("`Task.spawn` expects 1 argument, found {}", args.len()),
                                ));
                            }
                            if args[0].mode == ArgMode::Mut {
                                return Err(err(args[0].span, "`Task.spawn` consumes the task; do not pass `mut`"));
                            }
                            let typed_arg = self.check_expr(&args[0].expr, None)?;
                            let Type::Future(fid) = typed_arg.ty else {
                                return Err(err(
                                    args[0].span,
                                    &format!(
                                        "`Task.spawn` requires a `Task<Void>` value, found {}",
                                        self.mono.format_type(typed_arg.ty)
                                    ),
                                ));
                            };
                            if self.mono.mono_futures[fid.0].out_ty != Type::Void {
                                return Err(err(
                                    args[0].span,
                                    "`Task.spawn` requires a `Task<Void>` task",
                                ));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::SpawnTask {
                                    future: Box::new(typed_arg),
                                    future_id: fid,
                                },
                                ty: Type::Void,
                            });
                        }
                        _ => {
                            return Err(err(
                                span,
                                &format!("`Task` has no method '{method}' (supported: run, yield_now, sleep_ms, join, select, spawn)"),
                            ));
                        }
                    }
                }
                if name == "Span" {
                    if method != "new" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`Span` only supports `Span.new(start, len)` as an associated constructor",
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        "Span.new",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "start".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "len".to_string(),
                                ty: Type::Int,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let len = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let start = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanNew {
                            start: Box::new(start),
                            len: Box::new(len),
                        },
                        ty: Type::Span,
                    });
                }

                if name == "Ptr" {
                    if method != "null"
                        || !receiver_type_args.is_empty()
                        || !method_type_args.is_empty()
                        || !args.is_empty()
                    {
                        return Err(err(span, "`Ptr` only supports `Ptr.null()` as an associated constructor"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrNull,
                        ty: Type::Ptr,
                    });
                }

                if name == "File" {
                    if method != "open" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`File` only supports `File.open(path, mode)` as an associated constructor",
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        "File.open",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "path".to_string(),
                                ty: Type::String,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "mode".to_string(),
                                ty: Type::String,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let mode = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let path = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let result_enum = self
                        .mono
                        .instantiate_enum("Result", &[Type::File, Type::String], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::FileOpen {
                            path: Box::new(path),
                            mode: Box::new(mode),
                            result_enum,
                        },
                        ty: Type::Enum(result_enum),
                    });
                }

                if name == "Arena" {
                    if method != "new"
                        || !receiver_type_args.is_empty()
                        || !method_type_args.is_empty()
                        || !args.is_empty()
                    {
                        return Err(err(
                            span,
                            "`Arena` only supports `Arena.new()` as an associated constructor",
                        ));
                    }
                    if !self.in_with_init {
                        return Err(err(
                            span,
                            "`Arena.new()` can only be used inside `with arena = Arena.new() { ... }`",
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaNew,
                        ty: Type::Arena,
                    });
                }

                if name == "List" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`List` only supports `List<T>.new()` as an associated constructor",
                        ));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'List' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::List(lid)) = expected {
                        self.mono.mono_lists[lid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `List.new()`; use `List<T>.new()`",
                        ));
                    };
                    if elem_ty == Type::Arena {
                        return Err(err(span, "cannot store scoped `Arena` inside `List`"));
                    }
                    let lid = self.mono.instantiate_list(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListNew { list_id: lid },
                        ty: Type::List(lid),
                    });
                }

                if name == "Map" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`Map` only supports `Map<K, V>.new()` as an associated constructor",
                        ));
                    }
                    let (key_ty, val_ty) = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 2 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Map' expects 2 type arguments, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        let k = self
                            .mono
                            .resolve_type_ref(&receiver_type_args[0], self.type_env)?;
                        let v = self
                            .mono
                            .resolve_type_ref(&receiver_type_args[1], self.type_env)?;
                        (k, v)
                    } else if let Some(Type::Map(mid)) = expected {
                        let m = &self.mono.mono_maps[mid.0];
                        (m.key_ty, m.val_ty)
                    } else {
                        return Err(err(
                            span,
                            "cannot infer key/value types for `Map.new()`; use `Map<K, V>.new()`",
                        ));
                    };
                    let mid = self.mono.instantiate_map(key_ty, val_ty, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapNew { map_id: mid },
                        ty: Type::Map(mid),
                    });
                }

                if name == "Pool" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`Pool` only supports `Pool<T>.new()` as an associated constructor",
                        ));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Pool' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        self.mono
                            .resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::Pool(pid)) = expected {
                        self.mono.mono_pools[pid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `Pool.new()`; use `Pool<T>.new()`",
                        ));
                    };
                    if elem_ty == Type::Arena {
                        return Err(err(span, "cannot store scoped `Arena` inside `Pool`"));
                    }
                    let pid = self.mono.instantiate_pool(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolNew { pool_id: pid },
                        ty: Type::Pool(pid),
                    });
                }

                if name == "Shared" {
                    if method != "new" || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`Shared` only supports `Shared<T>.new(val)` or `Shared.new(val)` as an associated constructor",
                        ));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Shared.new` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode == ArgMode::Mut {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Shared.new' is `move`, not `mut`",
                        ));
                    }
                    let explicit_or_expected_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Shared' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        Some(
                            self.mono
                                .resolve_type_ref(&receiver_type_args[0], self.type_env)?,
                        )
                    } else if let Some(Type::Shared(sid)) = expected {
                        Some(self.mono.mono_shares[sid.0].elem_ty)
                    } else {
                        None
                    };

                    let typed_val = self.check_expr(&args[0].expr, explicit_or_expected_ty)?;
                    if let Some(expected_ty) = explicit_or_expected_ty {
                        if typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of 'Shared.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
                        }
                    }
                    let elem_ty = typed_val.ty;
                    if elem_ty == Type::Arena {
                        return Err(err(
                            args[0].span,
                            "cannot store scoped `Arena` inside `Shared`",
                        ));
                    }
                    if elem_ty == Type::Void {
                        return Err(err(args[0].span, "cannot store `Void` inside `Shared`"));
                    }
                    let place = extract_place(&args[0].expr);
                    if args[0].mode == ArgMode::In && !elem_ty.is_copy() && place.is_some() {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Shared.new' is `move`; pass it as `move <place>`",
                        ));
                    }
                    if let Some(p) = &place {
                        if !elem_ty.is_copy() {
                            self.record_place_access(
                                p,
                                true,
                                args[0].span,
                                format_place_or_expr(&args[0].expr),
                            )?;
                        }
                    }
                    let shared_id = self.mono.instantiate_shared(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedNew {
                            shared_id,
                            val: Box::new(typed_val),
                        },
                        ty: Type::Shared(shared_id),
                    });
                }

                if name == "Weak" {
                    return Err(err(
                        span,
                        "`Weak` cannot be constructed directly; call `.downgrade()` on a `Shared<T>`",
                    ));
                }

                if name == "Mutex" || name == "RwLock" {
                    let is_rw = name == "RwLock";
                    if method != "new" || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            &format!("`{name}` only supports `{name}<T>.new(val)` or `{name}.new(val)`"),
                        ));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`{name}.new` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode == ArgMode::Mut {
                        return Err(err(
                            args[0].span,
                            &format!("parameter 'val' of '{name}.new' is `move`, not `mut`"),
                        ));
                    }
                    let explicit_or_expected_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!("'{name}' expects 1 type argument, found {}", receiver_type_args.len()),
                            ));
                        }
                        Some(self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?)
                    } else if !is_rw {
                        if let Some(Type::Mutex(mid)) = expected {
                            Some(self.mono.mono_mutexes[mid.0].elem_ty)
                        } else {
                            None
                        }
                    } else if let Some(Type::RwLock(rid)) = expected {
                        Some(self.mono.mono_rwlocks[rid.0].elem_ty)
                    } else {
                        None
                    };
                    let typed_val = self.check_expr(&args[0].expr, explicit_or_expected_ty)?;
                    if let Some(expected_ty) = explicit_or_expected_ty {
                        if typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of '{name}.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
                        }
                    }
                    let elem_ty = typed_val.ty;
                    if elem_ty == Type::Arena || elem_ty == Type::Void {
                        return Err(err(args[0].span, &format!("cannot store `{}` inside `{name}`", self.mono.format_type(elem_ty))));
                    }
                    let place = extract_place(&args[0].expr);
                    if args[0].mode == ArgMode::In && !elem_ty.is_copy() && place.is_some() {
                        return Err(err(
                            args[0].span,
                            &format!("parameter 'val' of '{name}.new' is `move`; pass it as `move <place>`"),
                        ));
                    }
                    if let Some(p) = &place {
                        if !elem_ty.is_copy() {
                            self.record_place_access(p, true, args[0].span, format_place_or_expr(&args[0].expr))?;
                        }
                    }
                    if !is_rw {
                        let mutex_id = self.mono.instantiate_mutex(elem_ty);
                        return Ok(TypedExpr {
                            kind: TypedExprKind::MutexNew {
                                mutex_id,
                                val: Box::new(typed_val),
                            },
                            ty: Type::Mutex(mutex_id),
                        });
                    } else {
                        let rwlock_id = self.mono.instantiate_rwlock(elem_ty);
                        return Ok(TypedExpr {
                            kind: TypedExprKind::RwLockNew {
                                rwlock_id,
                                val: Box::new(typed_val),
                            },
                            ty: Type::RwLock(rwlock_id),
                        });
                    }
                }

                if name == "Channel" {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Channel` constructors do not take method type arguments"));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!("'Channel' expects 1 type argument, found {}", receiver_type_args.len()),
                            ));
                        }
                        self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::Channel(cid)) = expected {
                        self.mono.mono_channels[cid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `Channel`; use `Channel<T>.new()` or `Channel<T>.bounded(cap)`",
                        ));
                    };
                    if elem_ty == Type::Arena || elem_ty == Type::Void || !self.mono.is_send(elem_ty) {
                        return Err(err(
                            span,
                            &format!(
                                "`Channel` element type '{}' must be `Send` and non-Void",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let cid = self.mono.instantiate_channel(elem_ty);
                    match method {
                        "new" => {
                            if !args.is_empty() {
                                return Err(err(span, "`Channel.new` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::ChannelNew { channel_id: cid },
                                ty: Type::Channel(cid),
                            });
                        }
                        "bounded" => {
                            let mut typed_args = self.check_call_args(
                                "Channel.bounded",
                                &[FuncParamSig::Value {
                                    mode: ParamMode::In,
                                    name: "cap".to_string(),
                                    ty: Type::Int,
                                }],
                                args,
                                None,
                                span,
                            )?;
                            let cap = match typed_args.pop().unwrap() {
                                TypedCallArg::Value { expr, .. } => expr,
                                TypedCallArg::Callback { .. } => unreachable!(),
                            };
                            return Ok(TypedExpr {
                                kind: TypedExprKind::ChannelBounded {
                                    channel_id: cid,
                                    cap: Box::new(cap),
                                },
                                ty: Type::Channel(cid),
                            });
                        }
                        _ => {
                            return Err(err(
                                span,
                                "`Channel` only supports `Channel<T>.new()` and `Channel<T>.bounded(cap)`",
                            ));
                        }
                    }
                }

                if name == "Sender" || name == "Receiver" || name == "Thread" {
                    return Err(err(
                        span,
                        &format!("`{name}` cannot be constructed directly"),
                    ));
                }

                if self.mono.enum_defs.contains_key(name) {
                    let is_variant = self.mono.enum_defs[name]
                        .variants
                        .iter()
                        .any(|v| v.name == method);
                    if is_variant {
                        if !method_type_args.is_empty() {
                            return Err(err(
                                span,
                                "put generic type arguments on the enum type (`Enum<T>.Variant`), not the variant",
                            ));
                        }
                        return self.check_enum_variant_expr(
                            name,
                            receiver_type_args,
                            method,
                            args,
                            expected,
                            span,
                        );
                    }

                    // Associated function on enum (e.g. `impl Option<T>`).
                    let eid = self.instantiate_named_enum(name, receiver_type_args, expected, span)?;
                    let target_ty = Type::Enum(eid);
                    return self.check_assoc_impl_call(
                        target_ty,
                        name,
                        method,
                        method_type_args,
                        args,
                        expected,
                        span,
                    );
                }

                if self.mono.struct_defs.contains_key(name) {
                    if receiver_type_args.is_empty()
                        && !self.mono.struct_defs[name].generic_params.is_empty()
                        && expected.is_none()
                    {
                        if let Some(inferred_sid) =
                            self.infer_assoc_struct_from_call(name, method, args, span)?
                        {
                            return self.check_assoc_impl_call(
                                Type::Struct(inferred_sid),
                                name,
                                method,
                                method_type_args,
                                args,
                                expected,
                                span,
                            );
                        }
                    }
                    let sid =
                        self.instantiate_named_struct(name, receiver_type_args, expected, span)?;
                    let target_ty = Type::Struct(sid);
                    return self.check_assoc_impl_call(
                        target_ty,
                        name,
                        method,
                        method_type_args,
                        args,
                        expected,
                        span,
                    );
                }
            }
        }

        // Instance method call: `expr.method(...)`.
        let typed_receiver = self.check_expr(receiver, None)?;
        let target_ty = typed_receiver.ty;
        let target_name = self.mono.format_type(target_ty);

        // Built-in `Int` methods.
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
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Arena.alloc` expects 1 argument, found {}", args.len()),
                        ));
                    }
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
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Arena.get` expects 1 argument, found {}", args.len()),
                        ));
                    }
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
                    if args.len() != 2 {
                        return Err(err(
                            span,
                            &format!("`Arena.set` expects 2 arguments, found {}", args.len()),
                        ));
                    }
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
        if let Type::List(lid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`List.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_lists[lid.0].elem_ty;
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "push" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.push` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.push` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.push"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "item".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let item = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListPush {
                            list: Box::new(typed_receiver),
                            item: Box::new(item),
                        },
                        ty: Type::Void,
                    });
                }
                "pop" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.pop` expects 0 arguments"));
                    }
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.pop` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.pop` on immutable binding '{}'",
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
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListPop {
                            list: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "swap" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.swap` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.swap` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.swap"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "i".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "j".to_string(),
                                ty: Type::Int,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let j = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let i = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListSwap {
                            list: Box::new(typed_receiver),
                            i: Box::new(i),
                            j: Box::new(j),
                        },
                        ty: Type::Void,
                    });
                }
                "with_pair_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`List.with_pair_mut` requires a mutable List binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.with_pair_mut` on immutable binding '{}'",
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
                    let cb_sig = CallbackSig {
                        params: vec![
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                        ],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_pair_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "i".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "j".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let j = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let i = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListWithPairMut {
                            list: Box::new(typed_receiver),
                            i: Box::new(i),
                            j: Box::new(j),
                            elem_ty,
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Map<K, V>` methods.
        if let Type::Map(mid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Map.{method}` does not take generic type arguments"),
                ));
            }
            let key_ty = self.mono.mono_maps[mid.0].key_ty;
            let val_ty = self.mono.mono_maps[mid.0].val_ty;
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "contains" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.contains"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "key".to_string(),
                            ty: key_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapContains {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                        },
                        ty: Type::Bool,
                    });
                }
                "insert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.insert` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.insert` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.insert"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "val".to_string(),
                                ty: val_ty,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapInsert {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "remove" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.remove` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.remove` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.remove"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "key".to_string(),
                            ty: key_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let opt_eid = self.mono.instantiate_enum("Option", &[val_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapRemove {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "with" => {
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: extract_place(receiver),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapWith {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Map.with_mut` requires a mutable Map binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.with_mut` on immutable binding '{}'",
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
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapWithMut {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "upsert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.upsert` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.upsert` on immutable binding '{}'",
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
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.upsert"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "default_val".to_string(),
                                ty: val_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let default_val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapUpsert {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            default_val: Box::new(default_val),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Pool<T>` methods.
        if let Type::Pool(pid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Pool.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_pools[pid.0].elem_ty;
            let handle_id = self.mono.mono_pools[pid.0].handle_id;
            let handle_ty = Type::Handle(handle_id);
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Pool.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Pool.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "contains" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.contains"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolContains {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: Type::Bool,
                    });
                }
                "get" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.get"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolGet {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: elem_ty,
                    });
                }
                "insert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.insert` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.insert` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.insert"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "item".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolInsert {
                            pool: Box::new(typed_receiver),
                            val: Box::new(val),
                            handle_id,
                        },
                        ty: handle_ty,
                    });
                }
                "remove" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.remove` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.remove` on immutable binding '{}'",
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.remove"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolRemove {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "with" => {
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: extract_place(receiver),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWith {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.with_mut` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.with_mut` on immutable binding '{}'",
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
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWithMut {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_pair_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.with_pair_mut` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.with_pair_mut` on immutable binding '{}'",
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
                    let cb_sig = CallbackSig {
                        params: vec![
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                        ],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_pair_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h1".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h2".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h2 = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let h1 = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWithPairMut {
                            pool: Box::new(typed_receiver),
                            h1: Box::new(h1),
                            h2: Box::new(h2),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Shared<T>` methods (immutable atomic reference counting).
        if let Type::Shared(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Shared.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_shares[sid.0].elem_ty;
            let weak_id = self.mono.mono_shares[sid.0].weak_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "downgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.downgrade` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedDowngrade {
                            expr: Box::new(typed_receiver),
                            weak_id,
                        },
                        ty: Type::Weak(weak_id),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Shared`; use `.with(|v| ...)` instead",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "with" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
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
                        kind: TypedExprKind::SharedWith {
                            shared: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Weak<T>` methods.
        if let Type::Weak(wid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Weak.{method}` does not take generic type arguments"),
                ));
            }
            let shared_id = self.mono.mono_weaks[wid.0].shared_id;
            let shared_ty = Type::Shared(shared_id);
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "upgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.upgrade` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[shared_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakUpgrade {
                            weak: Box::new(typed_receiver),
                            shared_id,
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Mutex<T>` methods.
        if let Type::Mutex(mid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Mutex.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_mutexes[mid.0].elem_ty;
            match method {
                "lock" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.lock"),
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
                        kind: TypedExprKind::MutexLock {
                            mutex: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Mutex.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Mutex`; use `.lock(|mut v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MutexGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `Mutex`; wrap it in `Shared<Mutex<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `RwLock<T>` methods.
        if let Type::RwLock(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`RwLock.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_rwlocks[rid.0].elem_ty;
            match method {
                "read" | "write" => {
                    let is_write = method == "write";
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: is_write,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, is_write, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: if is_write { ParamMode::Mut } else { ParamMode::In },
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.{method}"),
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
                    let kind = if is_write {
                        TypedExprKind::RwLockWrite {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    } else {
                        TypedExprKind::RwLockRead {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    };
                    return Ok(TypedExpr {
                        kind,
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`RwLock.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `RwLock`; use `.read(|v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::RwLockGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `RwLock`; wrap it in `Shared<RwLock<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Thread<T>` methods.
        if let Type::Thread(tid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Thread.{method}` does not take generic type arguments")));
            }
            let ret_ty = self.mono.mono_threads[tid.0].ret_ty;
            match method {
                "join" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Thread.join` expects 0 arguments"));
                    }
                    if let Some(p) = extract_place(receiver) {
                        self.record_place_access(&p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ThreadJoin {
                            thread: Box::new(typed_receiver),
                        },
                        ty: ret_ty,
                    });
                }
                "clone" => {
                    return Err(err(span, "cannot clone `Thread` join handle"));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Channel<T>` methods.
        if let Type::Channel(cid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Channel.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_channels[cid.0].elem_ty;
            let sender_id = self.mono.mono_channels[cid.0].sender_id;
            let receiver_id = self.mono.mono_channels[cid.0].receiver_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "sender" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.sender` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelSender {
                            channel: Box::new(typed_receiver),
                            sender_id,
                        },
                        ty: Type::Sender(sender_id),
                    });
                }
                "receiver" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.receiver` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelReceiver {
                            channel: Box::new(typed_receiver),
                            receiver_id,
                        },
                        ty: Type::Receiver(receiver_id),
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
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
                        kind: TypedExprKind::ChannelSend {
                            channel: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "recv" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.recv` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelRecv {
                            channel: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelClose {
                            channel: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Sender<T>` methods.
        if let Type::Sender(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Sender.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_senders[sid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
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
                        kind: TypedExprKind::SenderSend {
                            sender: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SenderClose {
                            sender: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Receiver<T>` methods.
        if let Type::Receiver(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Receiver.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_receivers[rid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Receiver.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "recv" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Receiver.recv` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ReceiverRecv {
                            receiver: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }
        let mut resolved_m_args = Vec::with_capacity(method_type_args.len());
        for ta in method_type_args {
            resolved_m_args.push(self.mono.resolve_type_ref(ta, self.type_env)?);
        }

        let found = self
            .mono
            .find_impl_method(target_ty, method, &resolved_m_args, span)?;

        // Built-in `.clone()` fallback when no custom `impl` method overrides it.
        if found.is_none() && method == "clone" && method_type_args.is_empty() && args.is_empty() {
            if let Some(reason) = self.mono.non_cloneable_reason(target_ty) {
                return Err(err(span, reason));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Clone {
                    expr: Box::new(typed_receiver),
                },
                ty: target_ty,
            });
        }

        let sig = found.ok_or_else(|| {
            err(
                span,
                &format!("type '{target_name}' has no method '{method}'"),
            )
        })?;

        if !sig.has_self {
            return Err(err(
                span,
                &format!(
                    "'{target_name}.{method}' is an associated function without `self`; call it on the type"
                ),
            ));
        }

        let self_mode = sig.self_mode.expect("has_self implies self_mode");
        let self_is_mut = self_mode == ParamMode::Mut;
        let recv_place = extract_place(receiver);

        if self_is_mut {
            let place = recv_place.as_ref().ok_or_else(|| {
                err(
                    receiver.span,
                    &format!(
                        "method '{target_name}.{method}' requires a mutable `self` place expression"
                    ),
                )
            })?;
            let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, receiver.span)?;
            if !root_mutable {
                return Err(err(
                    receiver.span,
                    &format!(
                        "cannot call `mut self` method '{target_name}.{method}' on immutable binding '{}'",
                        place.root
                    ),
                ));
            }
            self.record_place_access(
                place,
                true,
                receiver.span,
                format_place_or_expr(receiver),
            )?;
        }

        let self_place_arg = PlaceArg {
            group: 0,
            is_mut: self_mode != ParamMode::In,
            place: recv_place,
            span: receiver.span,
            label: format_place_or_expr(receiver),
        };

        let full_name = format!("{target_name}.{method}");
        let mut typed_args = self.check_call_args(
            &full_name,
            &sig.params[1..],
            args,
            Some(self_place_arg),
            span,
        )?;

        let mut all_args = Vec::with_capacity(1 + typed_args.len());
        all_args.push(TypedCallArg::Value {
            mode: self_mode,
            expr: typed_receiver,
        });
        all_args.append(&mut typed_args);

        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: all_args,
            },
            ty: sig.return_type,
        })
    }


}
