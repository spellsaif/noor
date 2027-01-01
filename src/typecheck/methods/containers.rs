use super::super::*;

impl<'a, 'b> FuncChecker<'a, 'b> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_container_instance_method(
        &mut self,
        receiver: &Expr,
        typed_receiver: TypedExpr,
        target_ty: Type,
        target_name: &str,
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<TypedExpr, String> {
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
                "is_empty" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.is_empty` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(TypedExpr {
                                kind: TypedExprKind::ListLen {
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
                    let self_place = self.require_mut_receiver(receiver, "List", "push")?;
                    let item = self.check_one_val_arg(&format!("{target_name}.push"), ParamMode::Move, "item", elem_ty, args, Some(self_place), span)?;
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
                    self.require_mut_receiver(receiver, "List", "pop")?;
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListPop {
                            list: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "reserve" => {
                    let self_place = self.require_mut_receiver(receiver, "List", "reserve")?;
                    let additional = self.check_one_val_arg(
                        &format!("{target_name}.reserve"),
                        ParamMode::In,
                        "additional",
                        Type::Int,
                        args,
                        Some(self_place),
                        span,
                    )?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListReserve {
                            list: Box::new(typed_receiver),
                            additional: Box::new(additional),
                        },
                        ty: Type::Void,
                    });
                }
                "clear" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.clear` expects 0 arguments"));
                    }
                    self.require_mut_receiver(receiver, "List", "clear")?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListClear {
                            list: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                "truncate" => {
                    let self_place = self.require_mut_receiver(receiver, "List", "truncate")?;
                    let new_len = self.check_one_val_arg(
                        &format!("{target_name}.truncate"),
                        ParamMode::In,
                        "new_len",
                        Type::Int,
                        args,
                        Some(self_place),
                        span,
                    )?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListTruncate {
                            list: Box::new(typed_receiver),
                            new_len: Box::new(new_len),
                        },
                        ty: Type::Void,
                    });
                }
                "try_get" => {
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "`List.try_get` requires a Copy element type, found {} (use indexing or `.clone()`)",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let idx_arg = self.check_one_val_arg(&format!("{target_name}.try_get"), ParamMode::In, "index", Type::Int, args, None, span)?;
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListTryGet {
                            list: Box::new(typed_receiver),
                            index: Box::new(idx_arg),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "swap" => {
                    let self_place = self.require_mut_receiver(receiver, "List", "swap")?;
                    let (i, j) = self.check_two_val_args(&format!("{target_name}.swap"), (ParamMode::In, "i", Type::Int), (ParamMode::In, "j", Type::Int), args, Some(self_place), span)?;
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
                    let callback = super::pop_cb_arg(&mut typed_args);
                    let j = super::pop_val_arg(&mut typed_args);
                    let i = super::pop_val_arg(&mut typed_args);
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
                "with_split_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.with_split_mut` requires a mutable List place expression")
                    })?;
                    let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `mut self` method '{target_name}.with_split_mut' on immutable binding '{}'",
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
                                ty: target_ty,
                            },
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: target_ty,
                            },
                        ],
                        return_type: Type::Void,
                    };
                    let (mid, callback) = self.check_val_and_cb_args(&format!("{target_name}.with_split_mut"), (ParamMode::In, "mid", Type::Int), "cb", cb_sig, args, Some(self_place), span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListWithSplitMut {
                            list: Box::new(typed_receiver),
                            mid: Box::new(mid),
                            list_ty: target_ty,
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    const LIST_METHODS: &[&str] = &[
                        "len", "is_empty", "push", "pop", "clear", "reserve",
                        "truncate", "try_get", "swap", "with_pair_mut",
                        "with_split_mut", "clone",
                    ];
                    let sug = crate::diag::closest_match(method, LIST_METHODS.iter().copied());
                    return Err(err(
                        span,
                        &crate::diag::with_suggestion(
                            format!("type '{target_name}' has no method '{method}'"),
                            sug,
                        ),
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
                "is_empty" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.is_empty` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(TypedExpr {
                                kind: TypedExprKind::MapLen {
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
                "keys" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.keys` expects 0 arguments"));
                    }
                    let list_id = self.mono.instantiate_list(key_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapKeys {
                            map: Box::new(typed_receiver),
                            map_id: mid,
                            list_id,
                        },
                        ty: Type::List(list_id),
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
                    let key = self.check_one_val_arg(&format!("{target_name}.contains"), ParamMode::In, "key", key_ty, args, None, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapContains {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                        },
                        ty: Type::Bool,
                    });
                }
                "insert" => {
                    let self_place = self.require_mut_receiver(receiver, "Map", "insert")?;
                    let (key, val) = self.check_two_val_args(&format!("{target_name}.insert"), (ParamMode::Move, "key", key_ty), (ParamMode::Move, "val", val_ty), args, Some(self_place), span)?;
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
                    let self_place = self.require_mut_receiver(receiver, "Map", "remove")?;
                    let key = self.check_one_val_arg(&format!("{target_name}.remove"), ParamMode::In, "key", key_ty, args, Some(self_place), span)?;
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
                "try_get" | "get_cloned" => {
                    if method == "try_get" && !val_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "`Map.try_get` requires a Copy value type, found {} (use `map.get_cloned(k)` or `map.with(k, fun(in v) {{ ... }})`)",
                                self.mono.format_type(val_ty)
                            ),
                        ));
                    }
                    if method == "get_cloned" && !val_ty.is_copy() && self.mono.non_cloneable_reason(val_ty).is_some() {
                        return Err(err(
                            span,
                            &format!(
                                "`Map.get_cloned` requires a Copy or Clone value type, found {} (use `map.with(k, fun(in v) {{ ... }})`)",
                                self.mono.format_type(val_ty)
                            ),
                        ));
                    }
                    let key = self.check_one_val_arg(&format!("{target_name}.{method}"), ParamMode::In, "key", key_ty, args, None, span)?;
                    let opt_eid = self.mono.instantiate_enum("Option", &[val_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapTryGet {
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
                    let (key, callback) = self.check_val_and_cb_args(&format!("{target_name}.with"), (ParamMode::In, "key", key_ty), "cb", cb_sig, args, Some(self_place), span)?;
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
                    let (key, callback) = self.check_val_and_cb_args(&format!("{target_name}.with_mut"), (ParamMode::In, "key", key_ty), "cb", cb_sig, args, Some(self_place), span)?;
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
                    let self_place = self.require_mut_receiver(receiver, "Map", "upsert")?;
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
                    let callback = super::pop_cb_arg(&mut typed_args);
                    let default_val = super::pop_val_arg(&mut typed_args);
                    let key = super::pop_val_arg(&mut typed_args);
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
                    const MAP_METHODS: &[&str] = &[
                        "len", "is_empty", "contains", "insert", "remove",
                        "try_get", "get_cloned", "keys", "with", "with_mut", "upsert", "clone",
                    ];
                    let sug = crate::diag::closest_match(method, MAP_METHODS.iter().copied());
                    return Err(err(
                        span,
                        &crate::diag::with_suggestion(
                            format!("type '{target_name}' has no method '{method}'"),
                            sug,
                        ),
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
                "is_empty" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Pool.is_empty` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(TypedExpr {
                                kind: TypedExprKind::PoolLen {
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
                    let h = self.check_one_val_arg(&format!("{target_name}.contains"), ParamMode::In, "h", handle_ty, args, None, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolContains {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: Type::Bool,
                    });
                }
                "get" => {
                    let h = self.check_one_val_arg(&format!("{target_name}.get"), ParamMode::In, "h", handle_ty, args, None, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolGet {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: elem_ty,
                    });
                }
                "try_get" => {
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "`Pool.try_get` requires a Copy element type, found {} (use `pool.with(h, fun(in v) {{ ... }})` or `with v = pool[h] {{ ... }}`)",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let h = self.check_one_val_arg(&format!("{target_name}.try_get"), ParamMode::In, "h", handle_ty, args, None, span)?;
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolTryGet {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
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
                    let val = self.check_one_val_arg(&format!("{target_name}.insert"), ParamMode::Move, "item", elem_ty, args, Some(self_place), span)?;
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
                    let h = self.check_one_val_arg(&format!("{target_name}.remove"), ParamMode::In, "h", handle_ty, args, Some(self_place), span)?;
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
                    let (h, callback) = self.check_val_and_cb_args(&format!("{target_name}.with"), (ParamMode::In, "h", handle_ty), "cb", cb_sig, args, Some(self_place), span)?;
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
                    let (h, callback) = self.check_val_and_cb_args(&format!("{target_name}.with_mut"), (ParamMode::In, "h", handle_ty), "cb", cb_sig, args, Some(self_place), span)?;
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
                    let callback = super::pop_cb_arg(&mut typed_args);
                    let h2 = super::pop_val_arg(&mut typed_args);
                    let h1 = super::pop_val_arg(&mut typed_args);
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
                    const POOL_METHODS: &[&str] = &[
                        "len", "is_empty", "contains", "insert", "remove",
                        "with", "with_mut", "with_pair_mut", "clone",
                    ];
                    let sug = crate::diag::closest_match(method, POOL_METHODS.iter().copied());
                    return Err(err(
                        span,
                        &crate::diag::with_suggestion(
                            format!("type '{target_name}' has no method '{method}'"),
                            sug,
                        ),
                    ));
                }
            }
        }

        // Built-in `Shared<T>` methods (immutable atomic reference counting).
        unreachable!("check_container_instance_method called for non-container type")
    }
}
