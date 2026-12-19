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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.try_get"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "index".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let idx_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_split_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "mid".to_string(),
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
                    let mid = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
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
                "try_get" => {
                    if !val_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "`Map.try_get` requires a Copy value type, found {} (use `map.with(k, fun(in v) {{ ... }})` or `with v = map[k] {{ ... }}`)",
                                self.mono.format_type(val_ty)
                            ),
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.try_get"),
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
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.try_get"),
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
        unreachable!("check_container_instance_method called for non-container type")
    }
}
