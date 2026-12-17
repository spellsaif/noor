use super::*;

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
                if !suppress_place_capture {
                    if let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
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
                Err(err(expr.span, &format!("undefined variable '{name}'")))
            }
            ExprKind::FieldAccess { base, field } => {
                // Check qualified unit enum variant: `Status.Active` or `Option.None`.
                if let ExprKind::Var(name) = &base.kind {
                    if self.lookup_binding(name).is_none() && self.mono.enum_defs.contains_key(name)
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
                }

                let place_opt = extract_place(expr);
                if !suppress_place_capture {
                    if let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
                }
                let typed_base =
                    self.check_expr_inner(base, None, suppress_place_capture || place_opt.is_some())?;
                if typed_base.ty == Type::Span {
                    return match field.as_str() {
                        "start" => Ok(TypedExpr {
                            kind: TypedExprKind::SpanStart {
                                expr: Box::new(typed_base),
                            },
                            ty: Type::Int,
                        }),
                        "len" => Ok(TypedExpr {
                            kind: TypedExprKind::SpanLen {
                                expr: Box::new(typed_base),
                            },
                            ty: Type::Int,
                        }),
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
                        err(
                            expr.span,
                            &format!("struct '{}' has no field '{field}'", sdef.display_name),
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
                let target_ty = self.mono.resolve_type_ref(target, &self.type_env)?;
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
                    | BinaryOp::Mod => expected,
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
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringConcat {
                            left: Box::new(tl),
                            right: Box::new(tr),
                        },
                        ty: Type::String,
                    });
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
                "scoped callback literal (`fun(...) { ... }`) cannot escape; pass it directly as a callback argument",
            )),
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
            .ok_or_else(|| err(span, &format!("unknown struct '{name}'")))?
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
                return Err(err(f.span, &format!("struct '{name}' has no field '{}'", f.name)));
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

            if let Some(Type::Struct(eid)) = expected {
                if let Some((exp_name, exp_args)) = self
                    .mono
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                {
                    if exp_name == name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }
                }
            }

            // Also infer from field initializer expressions.
            for f in fields {
                let df = def.fields.iter().find(|df| df.name == f.name).unwrap();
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
            .ok_or_else(|| err(span, &format!("unknown enum '{enum_name}'")))?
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

            if let Some(Type::Enum(eid)) = expected {
                if let Some((exp_name, exp_args)) = self
                    .mono
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                {
                    if exp_name == enum_name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }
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

    pub(super) fn check_free_call(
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

        if callee == "println" {
            if !type_args.is_empty() {
                return Err(err(span, "`println` does not take generic type arguments"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`println` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(
                    args[0].span,
                    "`println` takes an `in` argument, not `mut` or `move`",
                ));
            }
            let typed_arg = self.check_expr(&args[0].expr, None)?;
            if !typed_arg.ty.is_numeric()
                && !matches!(typed_arg.ty, Type::Bool | Type::String)
            {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`println` supports Int, Float, Bool, or String, found {}",
                        self.mono.format_type(typed_arg.ty)
                    ),
                ));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Println {
                    arg: Box::new(typed_arg),
                },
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
            let mut typed_args = self.check_call_args(
                "read_file",
                &[FuncParamSig::Value {
                    mode: ParamMode::In,
                    name: "path".to_string(),
                    ty: Type::String,
                }],
                args,
                None,
                span,
            )?;
            let path = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::String, Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::ReadFile {
                    path: Box::new(path),
                    result_enum,
                },
                ty: Type::Enum(result_enum),
            });
        }

        if callee == "write_file" {
            if !type_args.is_empty() {
                return Err(err(span, "`write_file` does not take generic type arguments"));
            }
            let mut typed_args = self.check_call_args(
                "write_file",
                &[
                    FuncParamSig::Value {
                        mode: ParamMode::In,
                        name: "path".to_string(),
                        ty: Type::String,
                    },
                    FuncParamSig::Value {
                        mode: ParamMode::In,
                        name: "contents".to_string(),
                        ty: Type::String,
                    },
                ],
                args,
                None,
                span,
            )?;
            let contents = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let path = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::Int, Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::WriteFile {
                    path: Box::new(path),
                    contents: Box::new(contents),
                    result_enum,
                },
                ty: Type::Enum(result_enum),
            });
        }

        if callee == "read_line" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`read_line` expects 0 arguments"));
            }
            let option_enum = self
                .mono
                .instantiate_enum("Option", &[Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::StdinReadLine { option_enum },
                ty: Type::Enum(option_enum),
            });
        }

        if callee == "args" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`args` expects 0 arguments"));
            }
            let list_id = self.mono.instantiate_list(Type::String);
            return Ok(TypedExpr {
                kind: TypedExprKind::ProgramArgs { list_id },
                ty: Type::List(list_id),
            });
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
                ExprKind::Callback { params, body } => (params, body),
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

            let body_res = self.check_block(body, false);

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
            .ok_or_else(|| err(span, &format!("undefined function '{callee}'")))?;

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

    pub(super) fn resolve_call_type_args(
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

    pub(super) fn infer_assoc_struct_from_call(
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

    pub(super) fn instantiate_named_struct(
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
        if let Some(Type::Struct(eid)) = expected {
            if let Some((exp_name, exp_args)) = self
                .mono
                .struct_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
            {
                if exp_name == name {
                    return self.mono.instantiate_struct(name, &exp_args, span);
                }
            }
        }
        Err(err(
            span,
            &format!("generic struct '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    pub(super) fn instantiate_named_enum(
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
        if let Some(Type::Enum(eid)) = expected {
            if let Some((exp_name, exp_args)) = self
                .mono
                .enum_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
            {
                if exp_name == name {
                    return self.mono.instantiate_enum(name, &exp_args, span);
                }
            }
        }
        Err(err(
            span,
            &format!("generic enum '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_assoc_impl_call(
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

    pub(super) fn check_call_args(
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
                        if let Some(p) = &place {
                            if !typed_expr.ty.is_copy() {
                                self.record_place_access(
                                    p,
                                    true,
                                    arg.span,
                                    format_place_or_expr(&arg.expr),
                                )?;
                            }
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
                        ExprKind::Callback { params, body } => {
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

                            let body_res = self.check_block(body, false);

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

