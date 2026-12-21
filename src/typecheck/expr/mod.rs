use super::*;

mod calls;


impl<'a, 'b> FuncChecker<'a, 'b> {
    pub(super) fn check_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Result<TypedExpr, String> {
        self.check_expr_inner(expr, expected, false)
    }

    pub(super) fn check_expr_inner(
        &mut self,
        expr: &Expr,
        expected: Option<Type>,
        suppress_place_capture: bool,
    ) -> Result<TypedExpr, String> {
        match &expr.kind {
            ExprKind::Int(n) => {
                let ty = match expected {
                    Some(t) if t.is_int() => {
                        let fits = match t {
                            Type::Int => true,
                            Type::Int32 => *n >= i32::MIN as i64 && *n <= i32::MAX as i64,
                            Type::Int16 => *n >= i16::MIN as i64 && *n <= i16::MAX as i64,
                            Type::Int8 => *n >= i8::MIN as i64 && *n <= i8::MAX as i64,
                            Type::UInt64 => *n >= 0,
                            Type::UInt32 => *n >= 0 && *n <= u32::MAX as i64,
                            Type::UInt16 => *n >= 0 && *n <= u16::MAX as i64,
                            Type::UInt8 => *n >= 0 && *n <= u8::MAX as i64,
                            _ => false,
                        };
                        if !fits {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "integer literal {} is out of range for {}",
                                    n,
                                    self.mono.format_type(t)
                                ),
                            ));
                        }
                        t
                    }
                    _ => Type::Int,
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Int(*n),
                    ty,
                })
            }
            ExprKind::Float(f) => {
                let ty = match expected {
                    Some(Type::Float32) => Type::Float32,
                    _ => Type::Float,
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Float(*f),
                    ty,
                })
            }
            ExprKind::Bool(b) => Ok(TypedExpr {
                kind: TypedExprKind::Bool(*b),
                ty: Type::Bool,
            }),
            ExprKind::String(s) => Ok(TypedExpr {
                kind: TypedExprKind::StringLit(s.clone()),
                ty: Type::String,
            }),
            ExprKind::FString { parts } => {
                let mut str_parts: Vec<TypedExpr> = Vec::with_capacity(parts.len());
                for part in parts {
                    match part {
                        ast::FStringPart::Literal(s) => {
                            str_parts.push(TypedExpr {
                                kind: TypedExprKind::StringLit(s.clone()),
                                ty: Type::String,
                            });
                        }
                        ast::FStringPart::Placeholder(pspan) => {
                            return Err(err(
                                *pspan,
                                "empty '{}' placeholder is only valid in `print` or `println` with format arguments",
                            ));
                        }
                        ast::FStringPart::Expr(e) => {
                            let typed = self.check_expr(e, None)?;
                            str_parts.push(self.format_expr_to_string(typed, e.span)?);
                        }
                    }
                }
                Ok(Self::fold_string_parts(str_parts))
            }
            ExprKind::ListLit { items } => {
                let expected_elem = match expected {
                    Some(Type::List(lid)) => Some(self.mono.mono_lists[lid.0].elem_ty),
                    _ => None,
                };
                if items.is_empty() {
                    let elem_ty = expected_elem.ok_or_else(|| {
                        err(
                            expr.span,
                            "cannot infer element type of empty list `[]`; annotate type `List<T>` or use `List<T>.new()`",
                        )
                    })?;
                    let lid = self.mono.instantiate_list(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListLit {
                            list_id: lid,
                            items: Vec::new(),
                        },
                        ty: Type::List(lid),
                    });
                }
                let first = self.check_expr(&items[0], expected_elem)?;
                let elem_ty = expected_elem.unwrap_or(first.ty);
                if first.ty != elem_ty {
                    return Err(err(
                        items[0].span,
                        &format!(
                            "list element expected {}, found {}",
                            self.mono.format_type(elem_ty),
                            self.mono.format_type(first.ty)
                        ),
                    ));
                }
                let mut typed_items = Vec::with_capacity(items.len());
                typed_items.push(first);
                for item in &items[1..] {
                    let ti = self.check_expr(item, Some(elem_ty))?;
                    if ti.ty != elem_ty {
                        return Err(err(
                            item.span,
                            &format!(
                                "list element expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(ti.ty)
                            ),
                        ));
                    }
                    typed_items.push(ti);
                }
                let lid = self.mono.instantiate_list(elem_ty);
                Ok(TypedExpr {
                    kind: TypedExprKind::ListLit {
                        list_id: lid,
                        items: typed_items,
                    },
                    ty: Type::List(lid),
                })
            }
            ExprKind::Index { base, index } => {
                let place_opt = extract_place(expr);
                if !suppress_place_capture
                    && let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
                let typed_base =
                    self.check_expr_inner(base, None, suppress_place_capture || place_opt.is_some())?;
                match typed_base.ty {
                    Type::List(lid) => {
                        let typed_idx = self.check_expr(index, Some(Type::Int))?;
                        if typed_idx.ty != Type::Int {
                            return Err(err(
                                index.span,
                                &format!(
                                    "list index must be Int, found {}",
                                    self.mono.format_type(typed_idx.ty)
                                ),
                            ));
                        }
                        let elem_ty = self.mono.mono_lists[lid.0].elem_ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Index {
                                base: Box::new(typed_base),
                                index: Box::new(typed_idx),
                            },
                            ty: elem_ty,
                        })
                    }
                    Type::Pool(pid) => {
                        let expected_handle = Type::Handle(self.mono.mono_pools[pid.0].handle_id);
                        let typed_idx = self.check_expr(index, Some(expected_handle))?;
                        if typed_idx.ty != expected_handle {
                            return Err(err(
                                index.span,
                                &format!(
                                    "pool index must be {}, found {}",
                                    self.mono.format_type(expected_handle),
                                    self.mono.format_type(typed_idx.ty)
                                ),
                            ));
                        }
                        let elem_ty = self.mono.mono_pools[pid.0].elem_ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::PoolGet {
                                pool: Box::new(typed_base),
                                handle: Box::new(typed_idx),
                            },
                            ty: elem_ty,
                        })
                    }
                    other => Err(err(
                        expr.span,
                        &format!(
                            "cannot index non-List/Pool type {}",
                            self.mono.format_type(other)
                        ),
                    )),
                }
            }
            ExprKind::Var(name) => {
                if let Some((scope_idx, info)) = self.lookup_binding(name) {
                    let info = info.clone();
                    match info {
                        BindingInfo::Value {
                            ty,
                            is_mut_param,
                            ..
                        } => {
                            self.record_var_capture(
                                scope_idx,
                                CaptureSpec {
                                    name: name.clone(),
                                    ty: Some(ty),
                                    callback_sig: None,
                                    is_mut: false,
                                },
                            );
                            if !suppress_place_capture {
                                self.record_place_capture(
                                    scope_idx,
                                    PlacePath {
                                        root: name.clone(),
                                        segments: Vec::new(),
                                    },
                                    false,
                                    expr.span,
                                    name.clone(),
                                );
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::Var {
                                    name: name.clone(),
                                    is_mut_param,
                                },
                                ty,
                            });
                        }
                        BindingInfo::Callback { .. } => {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "scoped callback parameter '{name}' cannot escape; call it or pass it directly as a callback argument"
                                ),
                            ));
                        }
                    }
                }
                if let Some(cv) = self.mono.const_values.get(name) {
                    return Ok(cv.to_typed_expr());
                }
                // Support shorthand unit variant `None` when expected type is `Option<T>`.
                if name == "None" {
                    if let Some(Type::Enum(eid)) = expected {
                        let is_option = self
                            .mono
                            .enum_cache
                            .iter()
                            .any(|((n, _), &id)| id == eid && n == "Option");
                        if is_option {
                            let v_idx = self.mono.mono_enums[eid.0]
                                .variants
                                .iter()
                                .position(|v| v.name == "None")
                                .ok_or_else(|| err(expr.span, "enum 'Option' has no variant 'None'"))?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::EnumLit {
                                    enum_id: eid,
                                    variant_idx: v_idx,
                                    fields: Vec::new(),
                                },
                                ty: Type::Enum(eid),
                            });
                        }
                    }
                    return Err(err(
                        expr.span,
                        "cannot infer type for `None`; annotate the binding or use `Option<T>.None`",
                    ));
                }
                let sug = crate::diag::closest_match(
                    name,
                    self.scopes.iter().rev().flat_map(|s| s.keys().map(String::as_str)),
                );
                Err(err(
                    expr.span,
                    &crate::diag::with_suggestion(format!("undefined variable '{name}'"), sug),
                ))
            }
            ExprKind::FieldAccess { base, field } => {
                // Check qualified unit enum variant: `Status.Active` or `Option.None`.
                if let ExprKind::Var(name) = &base.kind
                    && self.lookup_binding(name).is_none() && self.mono.enum_defs.contains_key(name)
                    {
                        return self.check_enum_variant_expr(
                            name,
                            &[],
                            field,
                            &[],
                            expected,
                            expr.span,
                        );
                    }

                let place_opt = extract_place(expr);
                if !suppress_place_capture
                    && let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
                let typed_base =
                    self.check_expr_inner(base, None, suppress_place_capture || place_opt.is_some())?;
                if typed_base.ty == Type::Span {
                    return match field.as_str() {
                        "start" => Ok(TypedExpr::builtin(BuiltinOp::SpanStart, vec![typed_base], Type::Int)),
                        "len" => Ok(TypedExpr::builtin(BuiltinOp::SpanLen, vec![typed_base], Type::Int)),
                        _ => Err(err(
                            expr.span,
                            &format!("`Span` has no field '{field}' (expected `start` or `len`)"),
                        )),
                    };
                }
                let Type::Struct(sid) = typed_base.ty else {
                    return Err(err(
                        expr.span,
                        &format!(
                            "cannot access field '{field}' on non-struct type {}",
                            self.mono.format_type(typed_base.ty)
                        ),
                    ));
                };
                let sdef = &self.mono.mono_structs[sid.0];
                let field_ty = sdef
                    .fields
                    .iter()
                    .find(|f| f.name == *field)
                    .map(|f| f.ty)
                    .ok_or_else(|| {
                        let sug = crate::diag::closest_match(
                            field,
                            sdef.fields.iter().map(|f| f.name.as_str()),
                        );
                        err(
                            expr.span,
                            &crate::diag::with_suggestion(
                                format!("struct '{}' has no field '{field}'", sdef.display_name),
                                sug,
                            ),
                        )
                    })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::FieldAccess {
                        base: Box::new(typed_base),
                        field: field.clone(),
                    },
                    ty: field_ty,
                })
            }
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            } => self.check_struct_lit(name, type_args, fields, expected, expr.span),
            ExprKind::Cast {
                expr: inner,
                target,
            } => {
                let target_ty = self.mono.resolve_type_ref(target, self.type_env)?;
                let typed_inner = self.check_expr(inner, None)?;
                if !typed_inner.ty.is_numeric() || !target_ty.is_numeric() {
                    return Err(err(
                        expr.span,
                        &format!(
                            "cannot cast `{}` to `{}` (`as` supports numeric types)",
                            self.mono.format_type(typed_inner.ty),
                            self.mono.format_type(target_ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::Cast {
                        expr: Box::new(typed_inner),
                        target_ty,
                    },
                    ty: target_ty,
                })
            }
            ExprKind::Unary { op, expr: inner } => {
                if *op == UnaryOp::Neg
                    && let ExprKind::Int(n) = &inner.kind
                    && let Some(t) = expected
                    && t.is_signed_int()
                {
                    let neg_val = n.checked_neg();
                    let fits = match (t, neg_val) {
                        (Type::Int, _) => true,
                        (Type::Int32, Some(v)) => v >= i32::MIN as i64 && v <= i32::MAX as i64,
                        (Type::Int16, Some(v)) => v >= i16::MIN as i64 && v <= i16::MAX as i64,
                        (Type::Int8, Some(v)) => v >= i8::MIN as i64 && v <= i8::MAX as i64,
                        _ => false,
                    };
                    if !fits {
                        return Err(err(
                            expr.span,
                            &format!(
                                "integer literal -{} is out of range for {}",
                                n,
                                self.mono.format_type(t)
                            ),
                        ));
                    }
                    if let Some(neg) = neg_val {
                        return Ok(TypedExpr {
                            kind: TypedExprKind::Int(neg),
                            ty: t,
                        });
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: Box::new(TypedExpr {
                                kind: TypedExprKind::Int(*n),
                                ty: t,
                            }),
                        },
                        ty: t,
                    });
                }
                let typed_inner = self.check_expr(inner, expected)?;
                match op {
                    UnaryOp::Neg => {
                        if !typed_inner.ty.is_signed_int() && !typed_inner.ty.is_float() {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '-' requires signed Int or Float, found {}",
                                    self.mono.format_type(typed_inner.ty)
                                ),
                            ));
                        }
                        let ty = typed_inner.ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty,
                        })
                    }
                    UnaryOp::Not => {
                        if typed_inner.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '!' requires Bool, found {}",
                                    self.mono.format_type(typed_inner.ty)
                                ),
                            ));
                        }
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty: Type::Bool,
                        })
                    }
                    UnaryOp::BitNot => {
                        if !typed_inner.ty.is_int() {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '~' requires integer type, found {}",
                                    self.mono.format_type(typed_inner.ty)
                                ),
                            ));
                        }
                        let ty = typed_inner.ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty,
                        })
                    }
                }
            }
            ExprKind::Move { expr: inner } => {
                let typed_inner = self.check_expr(inner, expected)?;
                if typed_inner.ty == Type::Void {
                    return Err(err(expr.span, "cannot `move` a Void expression"));
                }
                if typed_inner.ty == Type::Arena {
                    return Err(err(expr.span, "scoped `Arena` cannot be moved"));
                }
                let ty = typed_inner.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Move {
                        expr: Box::new(typed_inner),
                    },
                    ty,
                })
            }
            ExprKind::Binary { left, op, right } => {
                let hint = match op {
                    BinaryOp::And | BinaryOp::Or => Some(Type::Bool),
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Mod
                    | BinaryOp::BitAnd
                    | BinaryOp::BitOr
                    | BinaryOp::BitXor
                    | BinaryOp::Shl
                    | BinaryOp::Shr => expected,
                    _ => None,
                };
                let tl = self.check_expr(left, hint)?;
                let tr = self.check_expr(right, Some(tl.ty))?;

                if tl.ty != tr.ty {
                    return Err(err(
                        expr.span,
                        &format!(
                            "binary operator type mismatch: {} vs {}",
                            self.mono.format_type(tl.ty),
                            self.mono.format_type(tr.ty)
                        ),
                    ));
                }

                if *op == BinaryOp::Add && tl.ty == Type::String {
                    return Ok(TypedExpr::builtin(BuiltinOp::StringConcat, vec![tl, tr], Type::String));
                }

                let result_ty = match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                        if !tl.ty.is_numeric() {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "arithmetic requires numeric type, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::Mod => {
                        if !tl.ty.is_int() {
                            return Err(err(
                                expr.span,
                                &format!("'%' requires integer type, found {}", self.mono.format_type(tl.ty)),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::BitAnd
                    | BinaryOp::BitOr
                    | BinaryOp::BitXor
                    | BinaryOp::Shl
                    | BinaryOp::Shr => {
                        if !tl.ty.is_int() {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "bitwise operator requires integer type, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                        if !tl.ty.is_numeric() {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "comparison requires numeric type, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Neq => {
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
                                expr.span,
                                &format!(
                                    "equality comparison not supported for {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if tl.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "logical operator requires Bool, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                };

                Ok(TypedExpr {
                    kind: TypedExprKind::Binary {
                        left: Box::new(tl),
                        op: *op,
                        right: Box::new(tr),
                    },
                    ty: result_ty,
                })
            }

            ExprKind::NullCoalesce { expr: inner, fallback } => {
                let typed_inner = self.check_expr(inner, None)?;
                let Type::Enum(eid) = typed_inner.ty else {
                    return Err(err(
                        expr.span,
                        &format!(
                            "`??` requires Option<T> or Result<T, E>, found {}",
                            self.mono.format_type(typed_inner.ty)
                        ),
                    ));
                };
                let ed = &self.mono.mono_enums[eid.0];
                if !matches!(ed.base_name.as_str(), "Option" | "Result") || ed.variants[0].fields.len() != 1 {
                    return Err(err(
                        expr.span,
                        &format!(
                            "`??` requires Option<T> or Result<T, E>, found {}",
                            ed.display_name
                        ),
                    ));
                }
                let ok_ty = ed.variants[0].fields[0];
                let typed_fb = self.check_expr(fallback, Some(ok_ty))?;
                if typed_fb.ty != ok_ty {
                    return Err(err(
                        expr.span,
                        &format!(
                            "`??` fallback type mismatch: expected {}, found {}",
                            self.mono.format_type(ok_ty),
                            self.mono.format_type(typed_fb.ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::NullCoalesce {
                        expr: Box::new(typed_inner),
                        fallback: Box::new(typed_fb),
                        enum_id: eid,
                    },
                    ty: ok_ty,
                })
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
            } => self.check_free_call(callee, type_args, args, expected, expr.span),
            ExprKind::MethodCall {
                receiver,
                receiver_type_args,
                method,
                type_args,
                args,
            } => self.check_method_or_assoc_call(
                receiver,
                receiver_type_args,
                method,
                type_args,
                args,
                expected,
                expr.span,
            ),
            ExprKind::Callback { .. } => Err(err(
                expr.span,
                "scoped callback literal (`fun(...) { ... }`) cannot escape; pass it directly as a callback argument or use `move fun(...)` for an owned escaping closure",
            )),
            ExprKind::Closure {
                params,
                return_type,
                body,
                arrow_expr,
            } => {
                let expected_sig = match expected {
                    Some(Type::BoxClosure(cid)) => Some(self.mono.mono_box_closures[cid.0].sig.clone()),
                    _ => None,
                };
                if let Some(esig) = &expected_sig
                    && params.len() != esig.params.len()
                {
                    return Err(err(
                        expr.span,
                        &format!(
                            "closure expects {} parameter(s), found {}",
                            esig.params.len(),
                            params.len()
                        ),
                    ));
                }
                let mut typed_params = Vec::with_capacity(params.len());
                let mut sig_params = Vec::with_capacity(params.len());
                for (i, p) in params.iter().enumerate() {
                    let resolved_ty = if let Some(tref) = &p.ty {
                        let t = self.mono.resolve_type_ref(tref, self.type_env)?;
                        if let Some(esig) = &expected_sig {
                            if t != esig.params[i].ty {
                                return Err(err(
                                    p.span,
                                    &format!(
                                        "closure parameter '{}': expected {}, found {}",
                                        p.name,
                                        self.mono.format_type(esig.params[i].ty),
                                        self.mono.format_type(t)
                                    ),
                                ));
                            }
                            if p.mode != esig.params[i].mode {
                                return Err(err(
                                    p.span,
                                    &format!(
                                        "closure parameter '{}' has wrong mode; expected `{:?}`",
                                        p.name, esig.params[i].mode
                                    ),
                                ));
                            }
                        }
                        t
                    } else if let Some(esig) = &expected_sig {
                        if p.mode != esig.params[i].mode {
                            return Err(err(
                                p.span,
                                &format!(
                                    "closure parameter '{}' has wrong mode; expected `{:?}`",
                                    p.name, esig.params[i].mode
                                ),
                            ));
                        }
                        esig.params[i].ty
                    } else {
                        return Err(err(
                            p.span,
                            &format!(
                                "cannot infer type of closure parameter '{}'; add a type annotation or an expected `Box<fun(...)>` type",
                                p.name
                            ),
                        ));
                    };
                    typed_params.push(TypedCallbackParam {
                        name: p.name.clone(),
                        mode: p.mode,
                        ty: resolved_ty,
                    });
                    sig_params.push(CallbackParamSig {
                        mode: p.mode,
                        ty: resolved_ty,
                    });
                }

                let target = if let Some(rt) = return_type {
                    let resolved_rt = if matches!(&rt.kind, TypeRefKind::Named { name, args } if name == "Void" && args.is_empty()) {
                        Type::Void
                    } else {
                        self.mono.resolve_type_ref(rt, self.type_env)?
                    };
                    if let Some(esig) = &expected_sig
                        && resolved_rt != esig.return_type
                    {
                        return Err(err(
                            rt.span,
                            &format!(
                                "closure return type: expected {}, found {}",
                                self.mono.format_type(esig.return_type),
                                self.mono.format_type(resolved_rt)
                            ),
                        ));
                    }
                    ReturnTarget::Fixed(resolved_rt)
                } else if let Some(esig) = &expected_sig {
                    ReturnTarget::Fixed(esig.return_type)
                } else {
                    ReturnTarget::Infer(None)
                };

                let boundary = self.scopes.len();
                self.scopes.push(HashMap::new());
                for tp in &typed_params {
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(
                            tp.name.clone(),
                            BindingInfo::Value {
                                ty: tp.ty,
                                mutable: tp.mode == ParamMode::Mut,
                                is_mut_param: tp.mode == ParamMode::Mut,
                            },
                        );
                    }
                }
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

                let body_res: Result<(Vec<TypedStmt>, bool), String> = if let Some(ae) = arrow_expr {
                    let cur_target = self.return_targets.last().copied();
                    match cur_target {
                        Some(ReturnTarget::Fixed(Type::Void)) => {
                            let te = self.check_expr(ae, None)?;
                            Ok((vec![TypedStmt::Expr(te)], false))
                        }
                        Some(ReturnTarget::Fixed(rt)) => {
                            let te = self.check_expr(ae, Some(rt))?;
                            if te.ty != rt {
                                Err(err(
                                    ae.span,
                                    &format!(
                                        "closure expression: expected {}, found {}",
                                        self.mono.format_type(rt),
                                        self.mono.format_type(te.ty)
                                    ),
                                ))
                            } else {
                                Ok((vec![TypedStmt::Return { value: Some(te) }], true))
                            }
                        }
                        _ => {
                            let te = self.check_expr(ae, None)?;
                            let inferred = te.ty;
                            if let Some(last) = self.return_targets.last_mut() {
                                *last = ReturnTarget::Infer(Some(inferred));
                            }
                            if inferred == Type::Void {
                                Ok((vec![TypedStmt::Expr(te)], false))
                            } else {
                                Ok((vec![TypedStmt::Return { value: Some(te) }], true))
                            }
                        }
                    }
                } else {
                    self.check_block(body, false)
                };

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
                        expr.span,
                        &format!(
                            "closure returns {} but not all control paths return a value",
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                }
                for cap in &frame.vars {
                    let Some(cty) = cap.ty else {
                        return Err(err(
                            expr.span,
                            &format!(
                                "cannot capture non-escaping callback parameter '{}' inside `move fun`",
                                cap.name
                            ),
                        ));
                    };
                    if matches!(cty, Type::Arena | Type::DynTrait(_)) {
                        return Err(err(
                            expr.span,
                            &format!(
                                "cannot capture non-escaping value '{}' of type '{}' inside `move fun`",
                                cap.name,
                                self.mono.format_type(cty)
                            ),
                        ));
                    }
                }
                let closure_id = self.mono.instantiate_box_closure(CallbackSig {
                    params: sig_params,
                    return_type: ret_ty,
                });
                Ok(TypedExpr {
                    kind: TypedExprKind::ClosureNew {
                        closure_id,
                        params: typed_params,
                        captures: frame.vars,
                        body: typed_body,
                        return_type: ret_ty,
                    },
                    ty: Type::BoxClosure(closure_id),
                })
            }
            ExprKind::IfExpr {
                cond,
                then_expr,
                else_expr,
            } => {
                let typed_cond = self.check_expr(cond, Some(Type::Bool))?;
                if typed_cond.ty != Type::Bool {
                    return Err(err(
                        cond.span,
                        &format!(
                            "`if` condition must be Bool, found {}",
                            self.mono.format_type(typed_cond.ty)
                        ),
                    ));
                }
                let typed_then = self.check_expr(then_expr, expected)?;
                let typed_else = self.check_expr(else_expr, Some(typed_then.ty))?;
                if typed_then.ty != typed_else.ty {
                    return Err(err(
                        expr.span,
                        &format!(
                            "`if` expression branches have incompatible types: {} vs {}",
                            self.mono.format_type(typed_then.ty),
                            self.mono.format_type(typed_else.ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    ty: typed_then.ty,
                    kind: TypedExprKind::IfExpr {
                        cond: Box::new(typed_cond),
                        then_expr: Box::new(typed_then),
                        else_expr: Box::new(typed_else),
                    },
                })
            }
            ExprKind::MatchExpr {
                expr: scrutinee,
                arms,
            } => self.check_match_expr(scrutinee, arms, expected, expr.span),
            ExprKind::Try { expr: inner } => self.check_try_expr(inner, expr.span),
            ExprKind::Await { expr: inner } => {
                if !self.sig.is_async {
                    return Err(err(
                        expr.span,
                        "`wait` can only be used inside a `task fun`",
                    ));
                }
                let typed_inner = self.check_expr(inner, None)?;
                let Type::Future(fid) = typed_inner.ty else {
                    return Err(err(
                        expr.span,
                        &format!(
                            "`wait` requires a `Task` value, found {}",
                            self.mono.format_type(typed_inner.ty)
                        ),
                    ));
                };
                let out_ty = self.mono.mono_futures[fid.0].out_ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Await {
                        future: Box::new(typed_inner),
                        future_id: fid,
                    },
                    ty: out_ty,
                })
            }
            ExprKind::Range { .. } => Err(err(
                expr.span,
                "range expressions (`start..end`) can only be used as `for` loop iterators",
            )),
        }
    }

    pub(super) fn check_try_expr(&mut self, inner: &Expr, span: Span) -> Result<TypedExpr, String> {
        let typed_inner = self.check_expr(inner, None)?;
        let Type::Enum(src_enum) = typed_inner.ty else {
            return Err(err(
                span,
                &format!(
                    "`?` operator requires `Result<T, E>` or `Option<T>`, found {}",
                    self.mono.format_type(typed_inner.ty)
                ),
            ));
        };
        let src_base = self.mono.mono_enums[src_enum.0].base_name.clone();
        let src_args = self.mono.mono_enums[src_enum.0].type_args.clone();

        let target = *self
            .return_targets
            .last()
            .unwrap_or(&ReturnTarget::Fixed(self.sig.return_type));
        let ret_ty = match target {
            ReturnTarget::Fixed(t) | ReturnTarget::Infer(Some(t)) => t,
            ReturnTarget::Infer(None) => {
                return Err(err(
                    span,
                    "cannot infer return type for `?` operator; specify `Result` or `Option` return type",
                ));
            }
        };

        match src_base.as_str() {
            "Result" if src_args.len() == 2 => {
                let ok_ty = src_args[0];
                let err_ty = src_args[1];
                let Type::Enum(dst_enum) = ret_ty else {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on `{}` requires enclosing function to return `Result<_, {}>`, found {}",
                            self.mono.format_type(typed_inner.ty),
                            self.mono.format_type(err_ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                };
                let dst_base = &self.mono.mono_enums[dst_enum.0].base_name;
                let dst_args = &self.mono.mono_enums[dst_enum.0].type_args;
                if dst_base != "Result" || dst_args.len() != 2 || dst_args[1] != err_ty {
                    return Err(err(
                        span,
                        &format!(
                            "`?` error type mismatch: expected `Result<_, {}>`, enclosing function returns {}",
                            self.mono.format_type(err_ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::TryResult {
                        expr: Box::new(typed_inner),
                        src_enum,
                        dst_enum,
                        ok_ty,
                        err_ty,
                    },
                    ty: ok_ty,
                })
            }
            "Option" if src_args.len() == 1 => {
                let some_ty = src_args[0];
                let Type::Enum(dst_enum) = ret_ty else {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on `{}` requires enclosing function to return `Option<_>`, found {}",
                            self.mono.format_type(typed_inner.ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                };
                let dst_base = &self.mono.mono_enums[dst_enum.0].base_name;
                if dst_base != "Option" {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on Option requires enclosing function to return `Option<_>`, found {}",
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::TryOption {
                        expr: Box::new(typed_inner),
                        src_enum,
                        dst_enum,
                        some_ty,
                    },
                    ty: some_ty,
                })
            }
            _ => Err(err(
                span,
                &format!(
                    "`?` operator requires `Result<T, E>` or `Option<T>`, found {}",
                    self.mono.format_type(typed_inner.ty)
                ),
            )),
        }
    }

    pub(super) fn check_struct_lit(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        fields: &[ast::StructFieldInit],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let def = self
            .mono
            .struct_defs
            .get(name)
            .ok_or_else(|| {
                let sug = crate::diag::closest_match(
                    name,
                    self.mono.struct_defs.keys().map(String::as_str),
                );
                err(span, &crate::diag::with_suggestion(format!("unknown struct '{name}'"), sug))
            })?
            .clone();

        let mut seen = HashSet::new();
        for f in fields {
            if !seen.insert(f.name.as_str()) {
                return Err(err(
                    f.span,
                    &format!("duplicate field '{}' in '{name}' literal", f.name),
                ));
            }
            if !def.fields.iter().any(|df| df.name == f.name) {
                let sug = crate::diag::closest_match(
                    &f.name,
                    def.fields.iter().map(|df| df.name.as_str()),
                );
                return Err(err(
                    f.span,
                    &crate::diag::with_suggestion(format!("struct '{name}' has no field '{}'", f.name), sug),
                ));
            }
        }

        // Determine concrete type arguments for generic structs.
        let concrete_args: Vec<Type> = if !type_args.is_empty() || def.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            resolved
        } else {
            let generic_names: HashSet<&str> =
                def.generic_params.iter().map(|g| g.name.as_str()).collect();
            let mut inferred = HashMap::new();

            if let Some(Type::Struct(eid)) = expected
                && let Some((exp_name, exp_args)) = self
                    .mono
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                    && exp_name == name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }

            // Also infer from field initializer expressions.
            for f in fields {
                let df = def.fields.iter().find(|df| df.name == f.name).expect("validated struct field");
                let hint = self.mono.resolve_type_ref(&df.ty, &inferred).ok();
                let val = self.check_expr(&f.value, hint)?;
                self.mono.unify_type_ref(
                    &df.ty,
                    val.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }

            let mut out = Vec::with_capacity(def.generic_params.len());
            for gp in &def.generic_params {
                let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                    err(
                        span,
                        &format!(
                            "cannot infer generic parameter '{}' for struct '{name}'; specify '{name}<...> {{ ... }}'",
                            gp.name
                        ),
                    )
                })?;
                out.push(ty);
            }
            out
        };

        let sid = self.mono.instantiate_struct(name, &concrete_args, span)?;
        let sdef = self.mono.mono_structs[sid.0].clone();

        let mut inits: HashMap<String, TypedExpr> = HashMap::new();
        for f in fields {
            let expected_ty = sdef
                .fields
                .iter()
                .find(|df| df.name == f.name)
                .map(|df| df.ty)
                .expect("validated above");
            let typed_val = self.check_expr(&f.value, Some(expected_ty))?;
            if typed_val.ty != expected_ty {
                return Err(err(
                    f.span,
                    &format!(
                        "field '{}.{}' expected {}, found {}",
                        sdef.display_name,
                        f.name,
                        self.mono.format_type(expected_ty),
                        self.mono.format_type(typed_val.ty)
                    ),
                ));
            }
            inits.insert(f.name.clone(), typed_val);
        }

        let mut ordered = Vec::with_capacity(sdef.fields.len());
        for df in &sdef.fields {
            let val = inits.remove(&df.name).ok_or_else(|| {
                err(
                    span,
                    &format!("missing field '{}' in '{}' literal", df.name, sdef.display_name),
                )
            })?;
            ordered.push(TypedFieldInit {
                name: df.name.clone(),
                value: val,
            });
        }

        Ok(TypedExpr {
            kind: TypedExprKind::StructLit {
                struct_id: sid,
                fields: ordered,
            },
            ty: Type::Struct(sid),
        })
    }

    pub(super) fn check_enum_variant_expr(
        &mut self,
        enum_name: &str,
        type_args: &[TypeRef],
        variant_name: &str,
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let def = self
            .mono
            .enum_defs
            .get(enum_name)
            .ok_or_else(|| {
                let sug = crate::diag::closest_match(
                    enum_name,
                    self.mono.enum_defs.keys().map(String::as_str),
                );
                err(span, &crate::diag::with_suggestion(format!("unknown enum '{enum_name}'"), sug))
            })?
            .clone();

        let (v_idx, variant_def) = def
            .variants
            .iter()
            .enumerate()
            .find(|(_, v)| v.name == variant_name)
            .map(|(i, v)| (i, v.clone()))
            .ok_or_else(|| {
                err(
                    span,
                    &format!("enum '{enum_name}' has no variant '{variant_name}'"),
                )
            })?;

        if args.len() != variant_def.fields.len() {
            return Err(err(
                span,
                &format!(
                    "variant '{enum_name}.{variant_name}' expects {} argument(s), found {}",
                    variant_def.fields.len(),
                    args.len()
                ),
            ));
        }

        for arg in args {
            if arg.mode == ArgMode::Mut {
                return Err(err(
                    arg.span,
                    "enum variant constructors take values, not `mut` borrows",
                ));
            }
        }

        let concrete_args = if !type_args.is_empty() || def.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            resolved
        } else {
            let generic_names: HashSet<&str> =
                def.generic_params.iter().map(|g| g.name.as_str()).collect();
            let mut inferred = HashMap::new();

            if let Some(Type::Enum(eid)) = expected
                && let Some((exp_name, exp_args)) = self
                    .mono
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                    && exp_name == enum_name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }

            for (arg, field_ref) in args.iter().zip(variant_def.fields.iter()) {
                let hint = self.mono.resolve_type_ref(field_ref, &inferred).ok();
                let val = self.check_expr(&arg.expr, hint)?;
                self.mono.unify_type_ref(
                    field_ref,
                    val.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }

            let mut out = Vec::with_capacity(def.generic_params.len());
            for gp in &def.generic_params {
                let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                    err(
                        span,
                        &format!(
                            "cannot infer generic parameter '{}' for '{enum_name}.{variant_name}'; use '{enum_name}<...>.{variant_name}'",
                            gp.name
                        ),
                    )
                })?;
                out.push(ty);
            }
            out
        };

        let eid = self.mono.instantiate_enum(enum_name, &concrete_args, span)?;
        let expected_fields = self.mono.mono_enums[eid.0].variants[v_idx].fields.clone();

        let mut typed_fields = Vec::with_capacity(args.len());
        for (arg, &fty) in args.iter().zip(expected_fields.iter()) {
            let val = self.check_expr(&arg.expr, Some(fty))?;
            if val.ty != fty {
                return Err(err(
                    arg.span,
                    &format!(
                        "argument for '{}.{variant_name}': expected {}, found {}",
                        self.mono.mono_enums[eid.0].display_name,
                        self.mono.format_type(fty),
                        self.mono.format_type(val.ty)
                    ),
                ));
            }
            typed_fields.push(val);
        }

        Ok(TypedExpr {
            kind: TypedExprKind::EnumLit {
                enum_id: eid,
                variant_idx: v_idx,
                fields: typed_fields,
            },
            ty: Type::Enum(eid),
        })
    }


    pub(super) fn format_expr_to_string(
        &mut self,
        typed: TypedExpr,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let (op, cast_to) = match typed.ty {
            Type::String => return Ok(typed),
            Type::Int => (BuiltinOp::IntToString, None),
            Type::Int32 | Type::Int16 | Type::Int8 => (BuiltinOp::IntToString, Some(Type::Int)),
            Type::UInt64 => (BuiltinOp::UIntToString, None),
            Type::UInt32 | Type::UInt16 | Type::UInt8 => (BuiltinOp::UIntToString, Some(Type::UInt64)),
            Type::Float => (BuiltinOp::FloatToString, None),
            Type::Float32 => (BuiltinOp::FloatToString, Some(Type::Float)),
            Type::Bool => (BuiltinOp::BoolToString, None),
            other => {
                return Err(err(
                    span,
                    &format!(
                        "cannot interpolate type '{}' in string (expected String, Int, UInt, Float, or Bool)",
                        self.mono.format_type(other)
                    ),
                ));
            }
        };
        let arg = match cast_to {
            Some(target_ty) => TypedExpr {
                kind: TypedExprKind::Cast {
                    expr: Box::new(typed),
                    target_ty,
                },
                ty: target_ty,
            },
            None => typed,
        };
        Ok(TypedExpr::builtin(op, vec![arg], Type::String))
    }

    pub(super) fn fold_string_parts(mut str_parts: Vec<TypedExpr>) -> TypedExpr {
        if str_parts.is_empty() {
            return TypedExpr {
                kind: TypedExprKind::StringLit(String::new()),
                ty: Type::String,
            };
        }
        if str_parts.len() == 1
            && let Some(single) = str_parts.pop()
        {
            let already_fresh = matches!(
                single.kind,
                TypedExprKind::StringLit(_)
                    | TypedExprKind::BuiltinCall {
                        op: BuiltinOp::IntToString
                            | BuiltinOp::UIntToString
                            | BuiltinOp::FloatToString
                            | BuiltinOp::BoolToString
                            | BuiltinOp::StringConcat,
                        ..
                    }
            );
            if already_fresh {
                return single;
            }
            return TypedExpr::builtin(
                BuiltinOp::StringConcat,
                vec![
                    TypedExpr {
                        kind: TypedExprKind::StringLit(String::new()),
                        ty: Type::String,
                    },
                    single,
                ],
                Type::String,
            );
        }
        let mut iter = str_parts.into_iter();
        let Some(mut acc) = iter.next() else {
            return TypedExpr {
                kind: TypedExprKind::StringLit(String::new()),
                ty: Type::String,
            };
        };
        for next in iter {
            acc = TypedExpr::builtin(BuiltinOp::StringConcat, vec![acc, next], Type::String);
        }
        acc
    }
}
