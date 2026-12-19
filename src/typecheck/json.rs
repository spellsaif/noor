use super::*;

fn str_lit(s: impl Into<String>) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::StringLit(s.into()),
        ty: Type::String,
    }
}

fn int_lit(n: i64) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::Int(n),
        ty: Type::Int,
    }
}

fn bool_lit(b: bool) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::Bool(b),
        ty: Type::Bool,
    }
}

fn var_expr(name: impl Into<String>, ty: Type) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::Var {
            name: name.into(),
            is_mut_param: false,
        },
        ty,
    }
}

fn str_concat(left: TypedExpr, right: TypedExpr) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::StringConcat {
            left: Box::new(left),
            right: Box::new(right),
        },
        ty: Type::String,
    }
}

fn call_in1(c_callee: String, arg: TypedExpr, ret_ty: Type) -> TypedExpr {
    TypedExpr {
        kind: TypedExprKind::Call {
            c_callee,
            args: vec![TypedCallArg::Value {
                mode: ParamMode::In,
                expr: arg,
            }],
        },
        ty: ret_ty,
    }
}

struct JsonValueLayout {
    enum_id: EnumId,
    null_idx: usize,
    bool_idx: usize,
    int_idx: usize,
    float_idx: usize,
    str_idx: usize,
    array_idx: usize,
    array_list_ty: Type,
    object_idx: usize,
    object_list_ty: Type,
    field_struct_ty: Type,
}

impl<'a> MonoCtx<'a> {
    fn find_json_helper(&mut self, helper_name: &str, span: Span) -> Result<String, String> {
        let suffix = format!("_{helper_name}");
        let key = self
            .func_defs
            .keys()
            .find(|k| {
                k.as_str() == helper_name
                    || (k.starts_with("__noor_m") && k.ends_with(suffix.as_str()))
            })
            .cloned()
            .ok_or_else(|| {
                err(
                    span,
                    &format!("internal error: std/json helper '{helper_name}' not found"),
                )
            })?;
        let sig = self.instantiate_function(&key, &[], span)?;
        Ok(sig.c_name)
    }

    fn option_inner_type(&self, eid: EnumId) -> Option<Type> {
        for ((name, args), &id) in &self.enum_cache {
            if id == eid && name == "Option" && args.len() == 1 {
                return Some(args[0]);
            }
        }
        None
    }

    fn is_json_value_enum(&self, eid: EnumId) -> bool {
        let def = &self.mono_enums[eid.0];
        let names: Vec<&str> = def.variants.iter().map(|v| v.name.as_str()).collect();
        names == ["Null", "Bool", "Int", "Float", "Str", "Array", "Object"]
    }

    fn inspect_json_value_layout(
        &self,
        json_val_eid: EnumId,
        span: Span,
    ) -> Result<JsonValueLayout, String> {
        let def = &self.mono_enums[json_val_eid.0];
        let find_var = |name: &str| -> Result<usize, String> {
            def.variants
                .iter()
                .position(|v| v.name == name)
                .ok_or_else(|| {
                    err(
                        span,
                        &format!("internal error: JsonValue missing variant '{name}'"),
                    )
                })
        };
        let null_idx = find_var("Null")?;
        let bool_idx = find_var("Bool")?;
        let int_idx = find_var("Int")?;
        let float_idx = find_var("Float")?;
        let str_idx = find_var("Str")?;
        let array_idx = find_var("Array")?;
        let object_idx = find_var("Object")?;

        let array_list_ty = def.variants[array_idx]
            .fields
            .first()
            .copied()
            .ok_or_else(|| err(span, "internal error: JsonValue.Array missing payload"))?;
        let object_list_ty = def.variants[object_idx]
            .fields
            .first()
            .copied()
            .ok_or_else(|| err(span, "internal error: JsonValue.Object missing payload"))?;
        let Type::List(obj_lid) = object_list_ty else {
            return Err(err(
                span,
                "internal error: JsonValue.Object payload is not a List",
            ));
        };
        let field_struct_ty = self.mono_lists[obj_lid.0].elem_ty;

        Ok(JsonValueLayout {
            enum_id: json_val_eid,
            null_idx,
            bool_idx,
            int_idx,
            float_idx,
            str_idx,
            array_idx,
            array_list_ty,
            object_idx,
            object_list_ty,
            field_struct_ty,
        })
    }

    pub(in crate::typecheck) fn ensure_json_encoder(
        &mut self,
        ty: Type,
        span: Span,
    ) -> Result<String, String> {
        if let Some(c_name) = self.json_encode_cache.get(&ty) {
            return Ok(c_name.clone());
        }

        let idx = self.json_encode_cache.len();
        let c_name = format!("__noor_json_enc_{idx}");
        self.json_encode_cache.insert(ty, c_name.clone());

        let body_res = self.build_json_encoder_body(ty, span);
        let body = match body_res {
            Ok(b) => b,
            Err(e) => {
                self.json_encode_cache.remove(&ty);
                return Err(e);
            }
        };

        self.mono_functions.push(TypedFunction {
            name: c_name.clone(),
            c_name: c_name.clone(),
            is_async: false,
            future_id: None,
            params: vec![TypedParam::Value {
                mode: ParamMode::In,
                name: "v".to_string(),
                ty,
            }],
            return_type: Type::String,
            body,
        });

        Ok(c_name)
    }

    fn build_json_encoder_body(&mut self, ty: Type, span: Span) -> Result<Vec<TypedStmt>, String> {
        let v_var = var_expr("v", ty);

        match ty {
            Type::Bool => Ok(vec![TypedStmt::Return {
                value: Some(TypedExpr {
                    kind: TypedExprKind::BoolToString {
                        expr: Box::new(v_var),
                    },
                    ty: Type::String,
                }),
            }]),

            Type::Int | Type::Int8 | Type::Int16 | Type::Int32 => {
                let as_int = if ty == Type::Int {
                    v_var
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Cast {
                            expr: Box::new(v_var),
                            target_ty: Type::Int,
                        },
                        ty: Type::Int,
                    }
                };
                Ok(vec![TypedStmt::Return {
                    value: Some(TypedExpr {
                        kind: TypedExprKind::IntToString {
                            expr: Box::new(as_int),
                        },
                        ty: Type::String,
                    }),
                }])
            }

            Type::UInt8 | Type::UInt16 | Type::UInt32 | Type::UInt64 => {
                let as_u64 = if ty == Type::UInt64 {
                    v_var
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Cast {
                            expr: Box::new(v_var),
                            target_ty: Type::UInt64,
                        },
                        ty: Type::UInt64,
                    }
                };
                Ok(vec![TypedStmt::Return {
                    value: Some(TypedExpr {
                        kind: TypedExprKind::UIntToString {
                            expr: Box::new(as_u64),
                        },
                        ty: Type::String,
                    }),
                }])
            }

            Type::Float | Type::Float32 => {
                let as_f64 = if ty == Type::Float {
                    v_var
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Cast {
                            expr: Box::new(v_var),
                            target_ty: Type::Float,
                        },
                        ty: Type::Float,
                    }
                };
                let fmt_fn = self.find_json_helper("format_json_float", span)?;
                Ok(vec![TypedStmt::Return {
                    value: Some(call_in1(fmt_fn, as_f64, Type::String)),
                }])
            }

            Type::String => {
                let esc_fn = self.find_json_helper("escape_json_str", span)?;
                Ok(vec![TypedStmt::Return {
                    value: Some(call_in1(esc_fn, v_var, Type::String)),
                }])
            }

            Type::List(lid) => {
                let elem_ty = self.mono_lists[lid.0].elem_ty;
                let elem_enc = self.ensure_json_encoder(elem_ty, span)?;
                let list_len = TypedExpr {
                    kind: TypedExprKind::ListLen {
                        expr: Box::new(v_var.clone()),
                    },
                    ty: Type::Int,
                };
                let elem_access = TypedExpr {
                    kind: TypedExprKind::Index {
                        base: Box::new(v_var),
                        index: Box::new(var_expr("i", Type::Int)),
                    },
                    ty: elem_ty,
                };
                let encoded_elem = call_in1(elem_enc, elem_access, Type::String);

                Ok(vec![
                    TypedStmt::Let {
                        name: "out".to_string(),
                        ty: Type::String,
                        value: str_lit("["),
                    },
                    TypedStmt::Let {
                        name: "n".to_string(),
                        ty: Type::Int,
                        value: list_len,
                    },
                    TypedStmt::ForRange {
                        mutable: false,
                        var_name: "i".to_string(),
                        start: int_lit(0),
                        end: var_expr("n", Type::Int),
                        body: vec![
                            TypedStmt::If {
                                cond: TypedExpr {
                                    kind: TypedExprKind::Binary {
                                        left: Box::new(var_expr("i", Type::Int)),
                                        op: BinaryOp::Gt,
                                        right: Box::new(int_lit(0)),
                                    },
                                    ty: Type::Bool,
                                },
                                then_body: vec![TypedStmt::Assign {
                                    target: var_expr("out", Type::String),
                                    op: AssignOp::Assign,
                                    value: str_concat(var_expr("out", Type::String), str_lit(",")),
                                }],
                                else_body: None,
                            },
                            TypedStmt::Assign {
                                target: var_expr("out", Type::String),
                                op: AssignOp::Assign,
                                value: str_concat(var_expr("out", Type::String), encoded_elem),
                            },
                        ],
                    },
                    TypedStmt::Return {
                        value: Some(str_concat(var_expr("out", Type::String), str_lit("]"))),
                    },
                ])
            }

            Type::Struct(sid) => {
                let fields = self.mono_structs[sid.0].fields.clone();
                let mut stmts = vec![TypedStmt::Let {
                    name: "out".to_string(),
                    ty: Type::String,
                    value: str_lit("{"),
                }];
                for (i, field) in fields.iter().enumerate() {
                    let fname = &field.name;
                    let fty = &field.ty;
                    let f_enc = self.ensure_json_encoder(*fty, span)?;
                    let prefix = if i == 0 {
                        format!("\"{fname}\":")
                    } else {
                        format!(",\"{fname}\":")
                    };
                    let field_expr = TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            base: Box::new(v_var.clone()),
                            field: fname.clone(),
                        },
                        ty: *fty,
                    };
                    let encoded = call_in1(f_enc, field_expr, Type::String);
                    stmts.push(TypedStmt::Assign {
                        target: var_expr("out", Type::String),
                        op: AssignOp::Assign,
                        value: str_concat(
                            str_concat(var_expr("out", Type::String), str_lit(prefix)),
                            encoded,
                        ),
                    });
                }
                stmts.push(TypedStmt::Return {
                    value: Some(str_concat(var_expr("out", Type::String), str_lit("}"))),
                });
                Ok(stmts)
            }

            Type::Enum(eid) => {
                if self.is_json_value_enum(eid) {
                    let stringify_fn = self.find_json_helper("stringify", span)?;
                    return Ok(vec![TypedStmt::Return {
                        value: Some(call_in1(stringify_fn, v_var, Type::String)),
                    }]);
                }

                if let Some(inner_ty) = self.option_inner_type(eid) {
                    let inner_enc = self.ensure_json_encoder(inner_ty, span)?;
                    let encoded_inner =
                        call_in1(inner_enc, var_expr("inner", inner_ty), Type::String);
                    return Ok(vec![
                        TypedStmt::Match {
                            expr: v_var,
                            arms: vec![
                                TypedMatchArm {
                                    pattern: TypedPattern::Variant {
                                        enum_id: eid,
                                        variant_idx: 0,
                                        bindings: vec![TypedPattern::Binding {
                                            name: "inner".to_string(),
                                            ty: inner_ty,
                                        }],
                                    },
                                    // Borrowing guard ensures zero-clone borrow of `inner` from `in v`.
                                    guard: Some(bool_lit(true)),
                                    body: vec![TypedStmt::Return {
                                        value: Some(encoded_inner),
                                    }],
                                },
                                TypedMatchArm {
                                    pattern: TypedPattern::Variant {
                                        enum_id: eid,
                                        variant_idx: 1,
                                        bindings: Vec::new(),
                                    },
                                    guard: None,
                                    body: vec![TypedStmt::Return {
                                        value: Some(str_lit("null")),
                                    }],
                                },
                            ],
                        },
                        TypedStmt::Return {
                            value: Some(str_lit("null")),
                        },
                    ]);
                }

                // Unit-only user enums encode as their variant name string (e.g., "Active").
                let variants = self.mono_enums[eid.0].variants.clone();
                if variants.iter().all(|v| v.fields.is_empty()) {
                    let mut arms = Vec::with_capacity(variants.len());
                    for (v_idx, var) in variants.iter().enumerate() {
                        arms.push(TypedMatchArm {
                            pattern: TypedPattern::Variant {
                                enum_id: eid,
                                variant_idx: v_idx,
                                bindings: Vec::new(),
                            },
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(str_lit(format!("\"{}\"", var.name))),
                            }],
                        });
                    }
                    return Ok(vec![
                        TypedStmt::Match { expr: v_var, arms },
                        TypedStmt::Return {
                            value: Some(str_lit("null")),
                        },
                    ]);
                }

                Err(err(
                    span,
                    &format!(
                        "cannot JSON-encode enum '{}' with variant payloads",
                        self.format_type(ty)
                    ),
                ))
            }

            _ => Err(err(
                span,
                &format!(
                    "cannot JSON-encode type '{}': unsupported type for `json.encode`",
                    self.format_type(ty)
                ),
            )),
        }
    }

    pub(in crate::typecheck) fn ensure_json_decoder(
        &mut self,
        ty: Type,
        json_val_eid: EnumId,
        span: Span,
    ) -> Result<(String, EnumId), String> {
        let res_eid = self.instantiate_enum("Result", &[ty, Type::String], span)?;
        if let Some(c_name) = self.json_decode_cache.get(&ty) {
            return Ok((c_name.clone(), res_eid));
        }

        let idx = self.json_decode_cache.len();
        let c_name = format!("__noor_json_dec_{idx}");
        self.json_decode_cache.insert(ty, c_name.clone());

        let body_res = self.build_json_decoder_body(ty, json_val_eid, res_eid, span);
        let body = match body_res {
            Ok(b) => b,
            Err(e) => {
                self.json_decode_cache.remove(&ty);
                return Err(e);
            }
        };

        self.mono_functions.push(TypedFunction {
            name: c_name.clone(),
            c_name: c_name.clone(),
            is_async: false,
            future_id: None,
            params: vec![TypedParam::Value {
                mode: ParamMode::In,
                name: "jv".to_string(),
                ty: Type::Enum(json_val_eid),
            }],
            return_type: Type::Enum(res_eid),
            body,
        });

        Ok((c_name, res_eid))
    }

    fn build_json_decoder_body(
        &mut self,
        ty: Type,
        json_val_eid: EnumId,
        res_eid: EnumId,
        span: Span,
    ) -> Result<Vec<TypedStmt>, String> {
        let layout = self.inspect_json_value_layout(json_val_eid, span)?;
        let jv_ty = Type::Enum(layout.enum_id);
        let jv_var = var_expr("jv", jv_ty);
        let res_ty = Type::Enum(res_eid);

        let mk_ok = |val: TypedExpr| TypedExpr {
            kind: TypedExprKind::EnumLit {
                enum_id: res_eid,
                variant_idx: 0,
                fields: vec![val],
            },
            ty: res_ty,
        };
        let mk_err = |msg: &str| TypedExpr {
            kind: TypedExprKind::EnumLit {
                enum_id: res_eid,
                variant_idx: 1,
                fields: vec![str_lit(msg)],
            },
            ty: res_ty,
        };

        match ty {
            Type::Bool => Ok(vec![
                TypedStmt::Match {
                    expr: jv_var,
                    arms: vec![
                        TypedMatchArm {
                            pattern: TypedPattern::Variant {
                                enum_id: layout.enum_id,
                                variant_idx: layout.bool_idx,
                                bindings: vec![TypedPattern::Binding {
                                    name: "b".to_string(),
                                    ty: Type::Bool,
                                }],
                            },
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_ok(var_expr("b", Type::Bool))),
                            }],
                        },
                        TypedMatchArm {
                            pattern: TypedPattern::Wildcard,
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_err("expected JSON Bool")),
                            }],
                        },
                    ],
                },
                TypedStmt::Return {
                    value: Some(mk_err("expected JSON Bool")),
                },
            ]),

            Type::Int => Ok(vec![
                TypedStmt::Match {
                    expr: jv_var,
                    arms: vec![
                        TypedMatchArm {
                            pattern: TypedPattern::Variant {
                                enum_id: layout.enum_id,
                                variant_idx: layout.int_idx,
                                bindings: vec![TypedPattern::Binding {
                                    name: "n".to_string(),
                                    ty: Type::Int,
                                }],
                            },
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_ok(var_expr("n", Type::Int))),
                            }],
                        },
                        TypedMatchArm {
                            pattern: TypedPattern::Wildcard,
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_err("expected JSON Int")),
                            }],
                        },
                    ],
                },
                TypedStmt::Return {
                    value: Some(mk_err("expected JSON Int")),
                },
            ]),

            Type::Int8
            | Type::Int16
            | Type::Int32
           
            | Type::UInt8
            | Type::UInt16
            | Type::UInt32
            | Type::UInt64
            => {
                let (min_v, max_v_opt): (i64, Option<i64>) = match ty {
                    Type::Int8 => (i8::MIN as i64, Some(i8::MAX as i64)),
                    Type::Int16 => (i16::MIN as i64, Some(i16::MAX as i64)),
                    Type::Int32 => (i32::MIN as i64, Some(i32::MAX as i64)),
                    Type::UInt8 => (0, Some(u8::MAX as i64)),
                    Type::UInt16 => (0, Some(u16::MAX as i64)),
                    Type::UInt32 => (0, Some(u32::MAX as i64)),
                    Type::UInt64 => (0, None),
                    _ => unreachable!(),
                };
                let ty_name = self.format_type(ty);
                let range_msg = format!("JSON integer out of range for {ty_name}");
                let type_msg = format!("expected JSON integer for {ty_name}");

                let low_check = TypedExpr {
                    kind: TypedExprKind::Binary {
                        left: Box::new(var_expr("n", Type::Int)),
                        op: BinaryOp::Lt,
                        right: Box::new(int_lit(min_v)),
                    },
                    ty: Type::Bool,
                };
                let cond = if let Some(max_v) = max_v_opt {
                    TypedExpr {
                        kind: TypedExprKind::Binary {
                            left: Box::new(low_check),
                            op: BinaryOp::Or,
                            right: Box::new(TypedExpr {
                                kind: TypedExprKind::Binary {
                                    left: Box::new(var_expr("n", Type::Int)),
                                    op: BinaryOp::Gt,
                                    right: Box::new(int_lit(max_v)),
                                },
                                ty: Type::Bool,
                            }),
                        },
                        ty: Type::Bool,
                    }
                } else {
                    low_check
                };

                let cast_expr = TypedExpr {
                    kind: TypedExprKind::Cast {
                        expr: Box::new(var_expr("n", Type::Int)),
                        target_ty: ty,
                    },
                    ty,
                };

                Ok(vec![
                    TypedStmt::Match {
                        expr: jv_var,
                        arms: vec![
                            TypedMatchArm {
                                pattern: TypedPattern::Variant {
                                    enum_id: layout.enum_id,
                                    variant_idx: layout.int_idx,
                                    bindings: vec![TypedPattern::Binding {
                                        name: "n".to_string(),
                                        ty: Type::Int,
                                    }],
                                },
                                guard: None,
                                body: vec![
                                    TypedStmt::If {
                                        cond,
                                        then_body: vec![TypedStmt::Return {
                                            value: Some(mk_err(&range_msg)),
                                        }],
                                        else_body: None,
                                    },
                                    TypedStmt::Return {
                                        value: Some(mk_ok(cast_expr)),
                                    },
                                ],
                            },
                            TypedMatchArm {
                                pattern: TypedPattern::Wildcard,
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_err(&type_msg)),
                                }],
                            },
                        ],
                    },
                    TypedStmt::Return {
                        value: Some(mk_err(&type_msg)),
                    },
                ])
            }

            Type::Float | Type::Float32 => {
                let from_float = if ty == Type::Float {
                    var_expr("f", Type::Float)
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Cast {
                            expr: Box::new(var_expr("f", Type::Float)),
                            target_ty: Type::Float32,
                        },
                        ty: Type::Float32,
                    }
                };
                let from_int = TypedExpr {
                    kind: TypedExprKind::Cast {
                        expr: Box::new(var_expr("n", Type::Int)),
                        target_ty: ty,
                    },
                    ty,
                };
                Ok(vec![
                    TypedStmt::Match {
                        expr: jv_var,
                        arms: vec![
                            TypedMatchArm {
                                pattern: TypedPattern::Variant {
                                    enum_id: layout.enum_id,
                                    variant_idx: layout.float_idx,
                                    bindings: vec![TypedPattern::Binding {
                                        name: "f".to_string(),
                                        ty: Type::Float,
                                    }],
                                },
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_ok(from_float)),
                                }],
                            },
                            TypedMatchArm {
                                pattern: TypedPattern::Variant {
                                    enum_id: layout.enum_id,
                                    variant_idx: layout.int_idx,
                                    bindings: vec![TypedPattern::Binding {
                                        name: "n".to_string(),
                                        ty: Type::Int,
                                    }],
                                },
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_ok(from_int)),
                                }],
                            },
                            TypedMatchArm {
                                pattern: TypedPattern::Wildcard,
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_err("expected JSON number for Float")),
                                }],
                            },
                        ],
                    },
                    TypedStmt::Return {
                        value: Some(mk_err("expected JSON number for Float")),
                    },
                ])
            }

            Type::String => Ok(vec![
                TypedStmt::Match {
                    expr: jv_var,
                    arms: vec![
                        TypedMatchArm {
                            pattern: TypedPattern::Variant {
                                enum_id: layout.enum_id,
                                variant_idx: layout.str_idx,
                                bindings: vec![TypedPattern::Binding {
                                    name: "s".to_string(),
                                    ty: Type::String,
                                }],
                            },
                            guard: Some(bool_lit(true)),
                            body: vec![TypedStmt::Return {
                                value: Some(mk_ok(TypedExpr {
                                    kind: TypedExprKind::Clone {
                                        expr: Box::new(var_expr("s", Type::String)),
                                    },
                                    ty: Type::String,
                                })),
                            }],
                        },
                        TypedMatchArm {
                            pattern: TypedPattern::Wildcard,
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_err("expected JSON String")),
                            }],
                        },
                    ],
                },
                TypedStmt::Return {
                    value: Some(mk_err("expected JSON String")),
                },
            ]),

            Type::List(lid) => {
                let elem_ty = self.mono_lists[lid.0].elem_ty;
                let (elem_dec, elem_res_eid) =
                    self.ensure_json_decoder(elem_ty, json_val_eid, span)?;
                let item_expr = TypedExpr {
                    kind: TypedExprKind::Index {
                        base: Box::new(var_expr("items", layout.array_list_ty)),
                        index: Box::new(var_expr("i", Type::Int)),
                    },
                    ty: jv_ty,
                };
                let dec_call = call_in1(elem_dec, item_expr, Type::Enum(elem_res_eid));
                let try_elem = TypedExpr {
                    kind: TypedExprKind::TryResult {
                        expr: Box::new(dec_call),
                        src_enum: elem_res_eid,
                        dst_enum: res_eid,
                        ok_ty: elem_ty,
                        err_ty: Type::String,
                    },
                    ty: elem_ty,
                };

                Ok(vec![
                    TypedStmt::Match {
                        expr: jv_var,
                        arms: vec![
                            TypedMatchArm {
                                pattern: TypedPattern::Variant {
                                    enum_id: layout.enum_id,
                                    variant_idx: layout.array_idx,
                                    bindings: vec![TypedPattern::Binding {
                                        name: "items".to_string(),
                                        ty: layout.array_list_ty,
                                    }],
                                },
                                guard: Some(bool_lit(true)),
                                body: vec![
                                    TypedStmt::Let {
                                        name: "out".to_string(),
                                        ty,
                                        value: TypedExpr {
                                            kind: TypedExprKind::ListNew { list_id: lid },
                                            ty,
                                        },
                                    },
                                    TypedStmt::Let {
                                        name: "n".to_string(),
                                        ty: Type::Int,
                                        value: TypedExpr {
                                            kind: TypedExprKind::ListLen {
                                                expr: Box::new(var_expr(
                                                    "items",
                                                    layout.array_list_ty,
                                                )),
                                            },
                                            ty: Type::Int,
                                        },
                                    },
                                    TypedStmt::ForRange {
                                        mutable: false,
                                        var_name: "i".to_string(),
                                        start: int_lit(0),
                                        end: var_expr("n", Type::Int),
                                        body: vec![TypedStmt::Expr(TypedExpr {
                                            kind: TypedExprKind::ListPush {
                                                list: Box::new(var_expr("out", ty)),
                                                item: Box::new(try_elem),
                                            },
                                            ty: Type::Void,
                                        })],
                                    },
                                    TypedStmt::Return {
                                        value: Some(mk_ok(var_expr("out", ty))),
                                    },
                                ],
                            },
                            TypedMatchArm {
                                pattern: TypedPattern::Wildcard,
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_err("expected JSON Array")),
                                }],
                            },
                        ],
                    },
                    TypedStmt::Return {
                        value: Some(mk_err("expected JSON Array")),
                    },
                ])
            }

            Type::Struct(sid) => {
                let struct_name = self.mono_structs[sid.0].display_name.clone();
                let fields = self.mono_structs[sid.0].fields.clone();
                let expected_obj_msg = format!("expected JSON Object for struct '{struct_name}'");

                let mut arm_body = vec![TypedStmt::Let {
                    name: "flen".to_string(),
                    ty: Type::Int,
                    value: TypedExpr {
                        kind: TypedExprKind::ListLen {
                            expr: Box::new(var_expr("fields", layout.object_list_ty)),
                        },
                        ty: Type::Int,
                    },
                }];

                let mut field_inits = Vec::with_capacity(fields.len());

                for (k, field) in fields.iter().enumerate() {
                    let fname = &field.name;
                    let fty = &field.ty;
                    let (field_dec, field_res_eid) =
                        self.ensure_json_decoder(*fty, json_val_eid, span)?;
                    let idx_var = format!("__idx_{k}");
                    let val_var = format!("__f_{k}");

                    arm_body.push(TypedStmt::Let {
                        name: idx_var.clone(),
                        ty: Type::Int,
                        value: int_lit(-1),
                    });

                    let entry_expr = TypedExpr {
                        kind: TypedExprKind::Index {
                            base: Box::new(var_expr("fields", layout.object_list_ty)),
                            index: Box::new(var_expr("i", Type::Int)),
                        },
                        ty: layout.field_struct_ty,
                    };
                    let key_expr = TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            base: Box::new(entry_expr),
                            field: "key".to_string(),
                        },
                        ty: Type::String,
                    };

                    arm_body.push(TypedStmt::ForRange {
                        mutable: false,
                        var_name: "i".to_string(),
                        start: int_lit(0),
                        end: var_expr("flen", Type::Int),
                        body: vec![TypedStmt::If {
                            cond: TypedExpr {
                                kind: TypedExprKind::Binary {
                                    left: Box::new(key_expr),
                                    op: BinaryOp::Eq,
                                    right: Box::new(str_lit(fname.clone())),
                                },
                                ty: Type::Bool,
                            },
                            then_body: vec![TypedStmt::Assign {
                                target: var_expr(idx_var.clone(), Type::Int),
                                op: AssignOp::Assign,
                                value: var_expr("i", Type::Int),
                            }],
                            else_body: None,
                        }],
                    });

                    let matched_entry = TypedExpr {
                        kind: TypedExprKind::Index {
                            base: Box::new(var_expr("fields", layout.object_list_ty)),
                            index: Box::new(var_expr(idx_var.clone(), Type::Int)),
                        },
                        ty: layout.field_struct_ty,
                    };
                    let matched_val = TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            base: Box::new(matched_entry),
                            field: "value".to_string(),
                        },
                        ty: jv_ty,
                    };
                    let dec_call = call_in1(field_dec, matched_val, Type::Enum(field_res_eid));
                    let try_field = TypedExpr {
                        kind: TypedExprKind::TryResult {
                            expr: Box::new(dec_call),
                            src_enum: field_res_eid,
                            dst_enum: res_eid,
                            ok_ty: *fty,
                            err_ty: Type::String,
                        },
                        ty: *fty,
                    };

                    // Optional struct fields default to `None` when omitted from the JSON object.
                    if let Type::Enum(opt_eid) = *fty
                        && self.option_inner_type(opt_eid).is_some()
                    {
                        let none_expr = TypedExpr {
                            kind: TypedExprKind::EnumLit {
                                enum_id: opt_eid,
                                variant_idx: 1,
                                fields: Vec::new(),
                            },
                            ty: *fty,
                        };
                        arm_body.push(TypedStmt::Let {
                            name: val_var.clone(),
                            ty: *fty,
                            value: none_expr,
                        });
                        arm_body.push(TypedStmt::If {
                            cond: TypedExpr {
                                kind: TypedExprKind::Binary {
                                    left: Box::new(var_expr(idx_var, Type::Int)),
                                    op: BinaryOp::Gte,
                                    right: Box::new(int_lit(0)),
                                },
                                ty: Type::Bool,
                            },
                            then_body: vec![TypedStmt::Assign {
                                target: var_expr(val_var.clone(), *fty),
                                op: AssignOp::Assign,
                                value: try_field,
                            }],
                            else_body: None,
                        });
                    } else {
                        let missing_msg =
                            format!("missing required field '{fname}' for struct '{struct_name}'");
                        arm_body.push(TypedStmt::If {
                            cond: TypedExpr {
                                kind: TypedExprKind::Binary {
                                    left: Box::new(var_expr(idx_var, Type::Int)),
                                    op: BinaryOp::Lt,
                                    right: Box::new(int_lit(0)),
                                },
                                ty: Type::Bool,
                            },
                            then_body: vec![TypedStmt::Return {
                                value: Some(mk_err(&missing_msg)),
                            }],
                            else_body: None,
                        });
                        arm_body.push(TypedStmt::Let {
                            name: val_var.clone(),
                            ty: *fty,
                            value: try_field,
                        });
                    }

                    field_inits.push(TypedFieldInit {
                        name: fname.clone(),
                        value: var_expr(val_var, *fty),
                    });
                }

                arm_body.push(TypedStmt::Return {
                    value: Some(mk_ok(TypedExpr {
                        kind: TypedExprKind::StructLit {
                            struct_id: sid,
                            fields: field_inits,
                        },
                        ty,
                    })),
                });

                Ok(vec![
                    TypedStmt::Match {
                        expr: jv_var,
                        arms: vec![
                            TypedMatchArm {
                                pattern: TypedPattern::Variant {
                                    enum_id: layout.enum_id,
                                    variant_idx: layout.object_idx,
                                    bindings: vec![TypedPattern::Binding {
                                        name: "fields".to_string(),
                                        ty: layout.object_list_ty,
                                    }],
                                },
                                guard: Some(bool_lit(true)),
                                body: arm_body,
                            },
                            TypedMatchArm {
                                pattern: TypedPattern::Wildcard,
                                guard: None,
                                body: vec![TypedStmt::Return {
                                    value: Some(mk_err(&expected_obj_msg)),
                                }],
                            },
                        ],
                    },
                    TypedStmt::Return {
                        value: Some(mk_err(&expected_obj_msg)),
                    },
                ])
            }

            Type::Enum(eid) => {
                if eid == layout.enum_id {
                    return Ok(vec![TypedStmt::Return {
                        value: Some(mk_ok(TypedExpr {
                            kind: TypedExprKind::Clone {
                                expr: Box::new(jv_var),
                            },
                            ty,
                        })),
                    }]);
                }

                if let Some(inner_ty) = self.option_inner_type(eid) {
                    let (inner_dec, inner_res_eid) =
                        self.ensure_json_decoder(inner_ty, json_val_eid, span)?;
                    let none_expr = TypedExpr {
                        kind: TypedExprKind::EnumLit {
                            enum_id: eid,
                            variant_idx: 1,
                            fields: Vec::new(),
                        },
                        ty,
                    };
                    let dec_call = call_in1(inner_dec, jv_var.clone(), Type::Enum(inner_res_eid));
                    let try_inner = TypedExpr {
                        kind: TypedExprKind::TryResult {
                            expr: Box::new(dec_call),
                            src_enum: inner_res_eid,
                            dst_enum: res_eid,
                            ok_ty: inner_ty,
                            err_ty: Type::String,
                        },
                        ty: inner_ty,
                    };
                    let some_expr = TypedExpr {
                        kind: TypedExprKind::EnumLit {
                            enum_id: eid,
                            variant_idx: 0,
                            fields: vec![var_expr("val", inner_ty)],
                        },
                        ty,
                    };
                    return Ok(vec![
                        TypedStmt::Match {
                            expr: jv_var,
                            arms: vec![
                                TypedMatchArm {
                                    pattern: TypedPattern::Variant {
                                        enum_id: layout.enum_id,
                                        variant_idx: layout.null_idx,
                                        bindings: Vec::new(),
                                    },
                                    guard: None,
                                    body: vec![TypedStmt::Return {
                                        value: Some(mk_ok(none_expr)),
                                    }],
                                },
                                TypedMatchArm {
                                    pattern: TypedPattern::Wildcard,
                                    guard: None,
                                    body: vec![
                                        TypedStmt::Let {
                                            name: "val".to_string(),
                                            ty: inner_ty,
                                            value: try_inner,
                                        },
                                        TypedStmt::Return {
                                            value: Some(mk_ok(some_expr)),
                                        },
                                    ],
                                },
                            ],
                        },
                        TypedStmt::Return {
                            value: Some(mk_err("unexpected JSON value")),
                        },
                    ]);
                }

                // Unit-only user enums decode from their variant name string.
                let enum_name = self.mono_enums[eid.0].display_name.clone();
                let variants = self.mono_enums[eid.0].variants.clone();
                if variants.iter().all(|v| v.fields.is_empty()) {
                    let expected_str_msg = format!("expected JSON String for enum '{enum_name}'");
                    let unknown_msg = format!("unknown variant for enum '{enum_name}'");
                    let mut str_arms = Vec::with_capacity(variants.len() + 1);
                    for (v_idx, var) in variants.iter().enumerate() {
                        str_arms.push(TypedMatchArm {
                            pattern: TypedPattern::String(var.name.clone()),
                            guard: None,
                            body: vec![TypedStmt::Return {
                                value: Some(mk_ok(TypedExpr {
                                    kind: TypedExprKind::EnumLit {
                                        enum_id: eid,
                                        variant_idx: v_idx,
                                        fields: Vec::new(),
                                    },
                                    ty,
                                })),
                            }],
                        });
                    }
                    str_arms.push(TypedMatchArm {
                        pattern: TypedPattern::Wildcard,
                        guard: None,
                        body: vec![TypedStmt::Return {
                            value: Some(mk_err(&unknown_msg)),
                        }],
                    });

                    return Ok(vec![
                        TypedStmt::Match {
                            expr: jv_var,
                            arms: vec![
                                TypedMatchArm {
                                    pattern: TypedPattern::Variant {
                                        enum_id: layout.enum_id,
                                        variant_idx: layout.str_idx,
                                        bindings: vec![TypedPattern::Binding {
                                            name: "s".to_string(),
                                            ty: Type::String,
                                        }],
                                    },
                                    guard: Some(bool_lit(true)),
                                    body: vec![TypedStmt::Match {
                                        expr: var_expr("s", Type::String),
                                        arms: str_arms,
                                    }],
                                },
                                TypedMatchArm {
                                    pattern: TypedPattern::Wildcard,
                                    guard: None,
                                    body: vec![TypedStmt::Return {
                                        value: Some(mk_err(&expected_str_msg)),
                                    }],
                                },
                            ],
                        },
                        TypedStmt::Return {
                            value: Some(mk_err(&expected_str_msg)),
                        },
                    ]);
                }

                Err(err(
                    span,
                    &format!(
                        "cannot JSON-decode enum '{}' with variant payloads",
                        self.format_type(ty)
                    ),
                ))
            }

            _ => Err(err(
                span,
                &format!(
                    "cannot JSON-decode type '{}': unsupported type for `json.decode`",
                    self.format_type(ty)
                ),
            )),
        }
    }
}
