use super::*;

mod builtins;
mod concurrency;
mod containers;

impl<'a, 'b> FuncChecker<'a, 'b> {
    #[allow(clippy::too_many_arguments)]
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
        if let ExprKind::Var(name) = &receiver.kind
            && self.lookup_binding(name).is_none() {
                if name == "Task" {
                    if !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(span, "`Task` methods do not take generic type arguments"));
                    }
                    match method {
                        "run" => {
                            self.expect_arity("Task.run", args, 1, span)?;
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
                            self.expect_arity("Task.sleep_ms", args, 1, span)?;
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
                            self.expect_arity("Task.join", args, 2, span)?;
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
                            self.expect_arity("Task.select", args, 2, span)?;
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
                            self.expect_arity("Task.spawn", args, 1, span)?;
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
                if name == "String" {
                    if !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`String` associated constructors do not take generic type arguments",
                        ));
                    }
                    match method {
                        "from_byte" => {
                            let byte_arg = self.check_one_val_arg("String.from_byte", ParamMode::In, "b", Type::Int, args, None, span)?;
                            return Ok(TypedExpr::builtin(BuiltinOp::StringFromByte, vec![byte_arg], Type::String));
                        }
                        "from_bytes" => {
                            let list_id = self.mono.instantiate_list(Type::UInt8);
                            let bytes_arg = self.check_one_val_arg("String.from_bytes", ParamMode::In, "bytes", Type::List(list_id), args, None, span)?;
                            return Ok(TypedExpr::builtin(BuiltinOp::StringFromBytes, vec![bytes_arg], Type::String));
                        }
                        _ => {
                            return Err(err(
                                span,
                                "`String` only supports `String.from_byte(b)` and `String.from_bytes(bytes)` as associated constructors",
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
                    let (start, len) = self.check_two_val_args("Span.new", (ParamMode::In, "start", Type::Int), (ParamMode::In, "len", Type::Int), args, None, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::SpanNew, vec![start, len], Type::Span));
                }

                if name == "Ptr" {
                    if method != "null"
                        || !receiver_type_args.is_empty()
                        || !method_type_args.is_empty()
                        || !args.is_empty()
                    {
                        return Err(err(span, "`Ptr` only supports `Ptr.null()` as an associated constructor"));
                    }
                    return Ok(TypedExpr::builtin(BuiltinOp::PtrNull, Vec::new(), Type::Ptr));
                }

                if name == "File" {
                    if method != "open" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`File` only supports `File.open(path, mode)` as an associated constructor",
                        ));
                    }
                    let (path, mode) = self.check_two_val_args("File.open", (ParamMode::In, "path", Type::String), (ParamMode::In, "mode", Type::String), args, None, span)?;
                    let result_enum = self
                        .mono
                        .instantiate_enum("Result", &[Type::File, Type::String], span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::FileOpen, vec![path, mode], Type::Enum(result_enum)));
                }

                if name == "AtomicInt" {
                    if method != "new" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`AtomicInt` only supports `AtomicInt.new(val)` as an associated constructor",
                        ));
                    }
                    let val = self.check_one_val_arg("AtomicInt.new", ParamMode::In, "val", Type::Int, args, None, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::AtomicIntNew, vec![val], Type::AtomicInt));
                }

                if name == "AtomicBool" {
                    if method != "new" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`AtomicBool` only supports `AtomicBool.new(val)` as an associated constructor",
                        ));
                    }
                    let val = self.check_one_val_arg("AtomicBool.new", ParamMode::In, "val", Type::Bool, args, None, span)?;
                    return Ok(TypedExpr::builtin(BuiltinOp::AtomicBoolNew, vec![val], Type::AtomicBool));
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
                    return Ok(TypedExpr::builtin(BuiltinOp::ArenaNew, Vec::new(), Type::Arena));
                }

                if name == "List" {
                    if !matches!(method, "new" | "with_capacity") || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`List` only supports `List<T>.new()` and `List<T>.with_capacity(cap)` as associated constructors",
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
                            &format!(
                                "cannot infer element type for `List.{method}(...)`; use `List<T>.{method}(...)`"
                            ),
                        ));
                    };
                    if elem_ty == Type::Arena {
                        return Err(err(span, "cannot store scoped `Arena` inside `List`"));
                    }
                    let lid = self.mono.instantiate_list(elem_ty);
                    if method == "with_capacity" {
                        let cap = self.check_one_val_arg(
                            "List.with_capacity",
                            ParamMode::In,
                            "cap",
                            Type::Int,
                            args,
                            None,
                            span,
                        )?;
                        return Ok(TypedExpr {
                            kind: TypedExprKind::ListWithCapacity {
                                list_id: lid,
                                cap: Box::new(cap),
                            },
                            ty: Type::List(lid),
                        });
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`List.new` expects 0 arguments"));
                    }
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

                let is_builtin_box = name == "Box"
                    && (!self.mono.struct_defs.contains_key("Box")
                        || matches!(expected, Some(Type::BoxDynTrait(_)))
                        || receiver_type_args
                            .first()
                            .is_some_and(|t| matches!(t.kind, TypeRefKind::DynTrait { .. }))
                        || method_type_args
                            .first()
                            .is_some_and(|t| matches!(t.kind, TypeRefKind::DynTrait { .. })));
                if is_builtin_box {
                    if method != "new" {
                        return Err(err(
                            span,
                            "`Box` only supports `Box.new(move val)` or `Box<dyn Trait>.new(move val)`",
                        ));
                    }
                    self.expect_arity("Box.new", args, 1, span)?;
                    if args[0].mode == ArgMode::Mut {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Box.new' is `move`, not `mut`",
                        ));
                    }
                    let dyn_tref = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Box' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        Some(&receiver_type_args[0])
                    } else if !method_type_args.is_empty() {
                        if method_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Box.new' expects 1 type argument, found {}",
                                    method_type_args.len()
                                ),
                            ));
                        }
                        Some(&method_type_args[0])
                    } else {
                        None
                    };
                    let dyn_id = if let Some(tref) = dyn_tref {
                        match &tref.kind {
                            TypeRefKind::DynTrait { name: tname, args: targs } => {
                                self.mono.instantiate_dyn_trait(tname, targs, tref.span)?
                            }
                            _ => {
                                return Err(err(
                                    tref.span,
                                    "`Box.new` expects a `dyn Trait` target type (e.g. `Box<dyn MyTrait>.new(move x)`)",
                                ));
                            }
                        }
                    } else if let Some(Type::BoxDynTrait(did)) = expected {
                        did
                    } else {
                        return Err(err(
                            span,
                            "cannot infer `dyn Trait` target for `Box.new`; annotate the type (e.g. `let x: Box<dyn Trait> = Box.new(move v)`) or write `Box<dyn Trait>.new(move v)`",
                        ));
                    };

                    let typed_val = self.check_expr(&args[0].expr, None)?;
                    if typed_val.ty == Type::Arena {
                        return Err(err(args[0].span, "cannot store scoped `Arena` inside `Box`"));
                    }
                    if typed_val.ty == Type::Void {
                        return Err(err(args[0].span, "cannot store `Void` inside `Box`"));
                    }
                    if matches!(typed_val.ty, Type::DynTrait(_)) {
                        return Err(err(args[0].span, "cannot box a non-escaping `dyn Trait` reference"));
                    }
                    let place = extract_place(&args[0].expr);
                    if args[0].mode == ArgMode::In && !typed_val.ty.is_copy() && place.is_some() {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Box.new' is `move`; pass it as `move <place>`",
                        ));
                    }
                    if let Some(p) = &place
                        && !typed_val.ty.is_copy()
                    {
                        self.record_place_access(
                            p,
                            true,
                            args[0].span,
                            format_place_or_expr(&args[0].expr),
                        )?;
                    }
                    let vtable_idx =
                        self.mono.instantiate_vtable(dyn_id, typed_val.ty, args[0].span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::BoxDynNew {
                            dyn_id,
                            vtable_idx,
                            expr: Box::new(typed_val),
                        },
                        ty: Type::BoxDynTrait(dyn_id),
                    });
                }

                if name == "Shared" {
                    if method != "new" || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`Shared` only supports `Shared<T>.new(val)` or `Shared.new(val)` as an associated constructor",
                        ));
                    }
                    self.expect_arity("Shared.new", args, 1, span)?;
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
                    if let Some(expected_ty) = explicit_or_expected_ty
                        && typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of 'Shared.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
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
                    if let Some(p) = &place
                        && !elem_ty.is_copy() {
                            self.record_place_access(
                                p,
                                true,
                                args[0].span,
                                format_place_or_expr(&args[0].expr),
                            )?;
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
                    self.expect_arity("{name}.new", args, 1, span)?;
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
                    if let Some(expected_ty) = explicit_or_expected_ty
                        && typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of '{name}.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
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
                    if let Some(p) = &place
                        && !elem_ty.is_copy() {
                            self.record_place_access(p, true, args[0].span, format_place_or_expr(&args[0].expr))?;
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
                            let cap = self.check_one_val_arg("Channel.bounded", ParamMode::In, "cap", Type::Int, args, None, span)?;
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
                        && let Some(inferred_sid) =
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

        // Instance method call: `expr.method(...)`.
        let typed_receiver = self.check_expr(receiver, None)?;
        let target_ty = typed_receiver.ty;
        let target_name = self.mono.format_type(target_ty);


        if (matches!(
            target_ty,
            Type::Int
                | Type::Int8
                | Type::Int16
                | Type::Int32
                | Type::UInt8
                | Type::UInt16
                | Type::UInt32
                | Type::UInt64
                | Type::Float
                | Type::Float32
                | Type::Bool
                | Type::String
                | Type::Ptr
                | Type::File
                | Type::AtomicInt
                | Type::AtomicBool
                | Type::Span
        ) && method_type_args.is_empty())
            || target_ty == Type::Arena
        {
            return self.check_builtin_instance_method(
                receiver,
                typed_receiver,
                target_ty,
                &target_name,
                method,
                method_type_args,
                args,
                span,
            );
        }
        if matches!(target_ty, Type::List(_) | Type::Map(_) | Type::Pool(_)) {
            return self.check_container_instance_method(
                receiver,
                typed_receiver,
                target_ty,
                &target_name,
                method,
                method_type_args,
                args,
                span,
            );
        }
        if matches!(
            target_ty,
            Type::Shared(_)
                | Type::Weak(_)
                | Type::Mutex(_)
                | Type::RwLock(_)
                | Type::Thread(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
        ) {
            return self.check_concurrency_instance_method(
                receiver,
                typed_receiver,
                target_ty,
                &target_name,
                method,
                method_type_args,
                args,
                span,
            );
        }
        if let Type::DynTrait(dyn_id) | Type::BoxDynTrait(dyn_id) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    "trait object method calls do not accept generic type arguments",
                ));
            }
            let methods = self.mono.mono_dyn_traits[dyn_id.0].methods.clone();
            let Some((method_idx, dm)) = methods
                .iter()
                .enumerate()
                .find(|(_, m)| m.name == method)
            else {
                return Err(err(
                    span,
                    &format!("type '{target_name}' has no method '{method}'"),
                ));
            };
            let self_is_mut = dm.self_mode == ParamMode::Mut;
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
                is_mut: self_is_mut,
                place: recv_place,
                span: receiver.span,
                label: format_place_or_expr(receiver),
            };
            let param_sigs: Vec<FuncParamSig> = dm
                .params
                .iter()
                .enumerate()
                .map(|(i, (mode, ty))| FuncParamSig::Value {
                    mode: *mode,
                    name: format!("arg{i}"),
                    ty: *ty,
                })
                .collect();
            let full_name = format!("{target_name}.{method}");
            let typed_args = self.check_call_args(
                &full_name,
                &param_sigs,
                args,
                Some(self_place_arg),
                span,
            )?;
            return Ok(TypedExpr {
                kind: TypedExprKind::DynMethodCall {
                    dyn_id,
                    method_idx,
                    receiver: Box::new(typed_receiver),
                    args: typed_args,
                },
                ty: dm.return_type,
            });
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
            let sug = crate::diag::closest_match(
                method,
                self.mono
                    .impl_entries
                    .keys()
                    .map(|(_, m)| m.as_str())
                    .chain(std::iter::once("clone")),
            );
            err(
                span,
                &crate::diag::with_suggestion(
                    format!("type '{target_name}' has no method '{method}'"),
                    sug,
                ),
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

    pub(super) fn expect_arity(
        &self,
        label: &str,
        args: &[ast::CallArg],
        expected: usize,
        span: Span,
    ) -> Result<(), String> {
        if args.len() != expected {
            let noun = if expected == 1 { "argument" } else { "arguments" };
            return Err(err(
                span,
                &format!("`{label}` expects {expected} {noun}, found {}", args.len()),
            ));
        }
        Ok(())
    }

    pub(super) fn require_mut_receiver(
        &mut self,
        receiver: &Expr,
        type_label: &str,
        method: &str,
    ) -> Result<PlaceArg, String> {
        let place = extract_place(receiver).ok_or_else(|| {
            err(
                receiver.span,
                &format!("`{type_label}.{method}` requires a mutable {type_label} binding"),
            )
        })?;
        let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, receiver.span)?;
        if !root_mutable {
            return Err(err(
                receiver.span,
                &format!(
                    "cannot call `{type_label}.{method}` on immutable binding '{}'",
                    place.root
                ),
            ));
        }
        let label = format_place_or_expr(receiver);
        self.record_place_access(&place, true, receiver.span, label.clone())?;
        Ok(PlaceArg {
            group: 0,
            is_mut: true,
            place: Some(place),
            span: receiver.span,
            label,
        })
    }

    pub(super) fn readonly_receiver_place(&self, receiver: &Expr) -> Option<PlaceArg> {
        extract_place(receiver).map(|place| PlaceArg {
            group: 0,
            is_mut: false,
            place: Some(place),
            span: receiver.span,
            label: format_place_or_expr(receiver),
        })
    }

    pub(super) fn require_unsafe(&self, label: &str, span: Span) -> Result<(), String> {
        if self.unsafe_depth == 0 {
            return Err(err(span, &format!("`{label}` requires an `unsafe {{ ... }}` block")));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::typecheck) fn check_one_val_arg(
        &mut self,
        label: &str,
        mode: ParamMode,
        name: &str,
        ty: Type,
        args: &[ast::CallArg],
        self_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let mut typed_args = self.check_call_args(
            label,
            &[FuncParamSig::Value {
                mode,
                name: name.to_string(),
                ty,
            }],
            args,
            self_place,
            span,
        )?;
        match typed_args.pop() {
            Some(TypedCallArg::Value { expr, .. }) => Ok(expr),
            _ => unreachable!(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::typecheck) fn check_two_val_args(
        &mut self,
        label: &str,
        p1: (ParamMode, &str, Type),
        p2: (ParamMode, &str, Type),
        args: &[ast::CallArg],
        self_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<(TypedExpr, TypedExpr), String> {
        let mut typed_args = self.check_call_args(
            label,
            &[
                FuncParamSig::Value {
                    mode: p1.0,
                    name: p1.1.to_string(),
                    ty: p1.2,
                },
                FuncParamSig::Value {
                    mode: p2.0,
                    name: p2.1.to_string(),
                    ty: p2.2,
                },
            ],
            args,
            self_place,
            span,
        )?;
        let a2 = match typed_args.pop() {
            Some(TypedCallArg::Value { expr, .. }) => expr,
            _ => unreachable!(),
        };
        let a1 = match typed_args.pop() {
            Some(TypedCallArg::Value { expr, .. }) => expr,
            _ => unreachable!(),
        };
        Ok((a1, a2))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_one_cb_arg(
        &mut self,
        label: &str,
        name: &str,
        sig: CallbackSig,
        args: &[ast::CallArg],
        self_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let mut typed_args = self.check_call_args(
            label,
            &[FuncParamSig::Callback {
                name: name.to_string(),
                sig,
            }],
            args,
            self_place,
            span,
        )?;
        match typed_args.pop() {
            Some(TypedCallArg::Callback { expr }) => Ok(expr),
            _ => unreachable!(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_val_and_cb_args(
        &mut self,
        label: &str,
        p1: (ParamMode, &str, Type),
        cb_name: &str,
        cb_sig: CallbackSig,
        args: &[ast::CallArg],
        self_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<(TypedExpr, TypedExpr), String> {
        let mut typed_args = self.check_call_args(
            label,
            &[
                FuncParamSig::Value {
                    mode: p1.0,
                    name: p1.1.to_string(),
                    ty: p1.2,
                },
                FuncParamSig::Callback {
                    name: cb_name.to_string(),
                    sig: cb_sig,
                },
            ],
            args,
            self_place,
            span,
        )?;
        let cb = match typed_args.pop() {
            Some(TypedCallArg::Callback { expr }) => expr,
            _ => unreachable!(),
        };
        let v = match typed_args.pop() {
            Some(TypedCallArg::Value { expr, .. }) => expr,
            _ => unreachable!(),
        };
        Ok((v, cb))
    }
}

pub(in crate::typecheck) fn pop_val_arg(args: &mut Vec<TypedCallArg>) -> TypedExpr {
    match args.pop() {
        Some(TypedCallArg::Value { expr, .. }) => expr,
        _ => unreachable!(),
    }
}

pub(super) fn pop_cb_arg(args: &mut Vec<TypedCallArg>) -> TypedExpr {
    match args.pop() {
        Some(TypedCallArg::Callback { expr }) => expr,
        _ => unreachable!(),
    }
}
