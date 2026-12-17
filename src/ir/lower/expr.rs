use super::*;

impl<'a> LowerCtx<'a> {
    pub(in crate::ir) fn lower_expr(
        &mut self,
        expr: &TypedExpr,
        consume_value: bool,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
    ) -> Result<IrExpr, String> {
        let ty = expr.ty;
        let mut is_owned_rvalue = false;
        let kind = match &expr.kind {
            TypedExprKind::Int(n) => IrExprKind::Int(*n),
            TypedExprKind::Float(f) => IrExprKind::Float(*f),
            TypedExprKind::Bool(b) => IrExprKind::Bool(*b),
            TypedExprKind::StringLit(s) => {
                is_owned_rvalue = true;
                IrExprKind::StringLit(s.clone())
            }

            TypedExprKind::Var { .. } | TypedExprKind::FieldAccess { .. } => {
                if let Some(place) = self.extract_place(expr) {
                    if consume_value && !ty.is_copy() {
                        self.move_place(&place, ty, post_writes)?;
                    } else {
                        self.ensure_place_readable(&place)?;
                    }
                    return self.lower_place_expr(expr, pre, post_writes, temp_drops);
                } else {
                    let TypedExprKind::FieldAccess { base, field } = &expr.kind else {
                        unreachable!();
                    };
                    if consume_value && !ty.is_copy() {
                        return Err(format!(
                            "{}: cannot move field '{field}' out of indexed or temporary value",
                            self.func_name
                        ));
                    }
                    let ir_base = self.lower_expr(base, false, pre, post_writes, temp_drops)?;
                    IrExprKind::FieldAccess {
                        base: Box::new(ir_base),
                        field: field.clone(),
                    }
                }
            }

            TypedExprKind::ListNew { list_id } => {
                is_owned_rvalue = true;
                IrExprKind::ListNew { list_id: *list_id }
            }

            TypedExprKind::ListLit { list_id, items } => {
                is_owned_rvalue = true;
                let mut ir_items = Vec::with_capacity(items.len());
                for item in items {
                    ir_items.push(self.lower_expr(
                        item,
                        !item.ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?);
                }
                IrExprKind::ListLit {
                    list_id: *list_id,
                    items: ir_items,
                }
            }

            TypedExprKind::Index { base, index } => {
                if consume_value && !ty.is_copy() {
                    return Err(format!(
                        "{}: cannot move out of indexed List element (use `.pop()` or `.swap()`)",
                        self.func_name
                    ));
                }
                let ir_base = self.lower_expr(base, false, pre, post_writes, temp_drops)?;
                let ir_idx = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                IrExprKind::Index {
                    base: Box::new(ir_base),
                    index: Box::new(ir_idx),
                }
            }

            TypedExprKind::StringConcat { left, right } => {
                is_owned_rvalue = true;
                let ir_left = self.lower_expr(left, false, pre, post_writes, temp_drops)?;
                let ir_right = self.lower_expr(right, false, pre, post_writes, temp_drops)?;
                IrExprKind::StringConcat {
                    left: Box::new(ir_left),
                    right: Box::new(ir_right),
                }
            }

            TypedExprKind::StringLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::StringLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::ListLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::ListPush { list, item } => {
                if let Some((root, _)) = self.extract_root_for_assign(list) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.push()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_item = self.lower_expr(
                    item,
                    !item.ty.is_copy(),
                    pre,
                    post_writes,
                    temp_drops,
                )?;
                IrExprKind::ListPush {
                    list: Box::new(ir_list),
                    item: Box::new(ir_item),
                }
            }

            TypedExprKind::ListPop { list, option_enum } => {
                is_owned_rvalue = true;
                if let Some((root, _)) = self.extract_root_for_assign(list) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.pop()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListPop {
                    list: Box::new(ir_list),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::ListSwap { list, i, j } => {
                if let Some((root, _)) = self.extract_root_for_assign(list) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.swap()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_i = self.lower_expr(i, false, pre, post_writes, temp_drops)?;
                let ir_j = self.lower_expr(j, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListSwap {
                    list: Box::new(ir_list),
                    i: Box::new(ir_i),
                    j: Box::new(ir_j),
                }
            }

            TypedExprKind::ListWithPairMut {
                list,
                i,
                j,
                elem_ty,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(list) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_i = self.lower_expr(i, false, pre, post_writes, temp_drops)?;
                let ir_j = self.lower_expr(j, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::ListWithPairMut {
                    list: Box::new(ir_list),
                    i: Box::new(ir_i),
                    j: Box::new(ir_j),
                    elem_ty: *elem_ty,
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::Move { expr: inner } => {
                return self.lower_expr(inner, true, pre, post_writes, temp_drops);
            }

            TypedExprKind::Clone { expr: inner } => {
                is_owned_rvalue = true;
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::Clone {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::StructLit { struct_id, fields } => {
                is_owned_rvalue = true;
                let mut ir_fields = Vec::with_capacity(fields.len());
                for TypedFieldInit { name, value } in fields {
                    let ir_val = self.lower_expr(
                        value,
                        !value.ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?;
                    ir_fields.push(IrFieldInit {
                        name: name.clone(),
                        value: ir_val,
                    });
                }
                IrExprKind::StructLit {
                    struct_id: *struct_id,
                    fields: ir_fields,
                }
            }

            TypedExprKind::EnumLit {
                enum_id,
                variant_idx,
                fields,
            } => {
                is_owned_rvalue = true;
                let mut ir_fields = Vec::with_capacity(fields.len());
                for val in fields {
                    ir_fields.push(self.lower_expr(
                        val,
                        !val.ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?);
                }
                IrExprKind::EnumLit {
                    enum_id: *enum_id,
                    variant_idx: *variant_idx,
                    fields: ir_fields,
                }
            }

            TypedExprKind::Unary { op, expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::Unary {
                    op: *op,
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::Cast {
                expr: inner,
                target_ty,
            } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::Cast {
                    expr: Box::new(ir_inner),
                    target_ty: *target_ty,
                }
            }

            TypedExprKind::Binary { left, op, right } => {
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let ir_left = self.lower_expr(left, false, pre, post_writes, temp_drops)?;
                    let pre_right_states = self.states.clone();
                    let mut r_pre = Vec::new();
                    let mut r_post = Vec::new();
                    let mut r_drops = Vec::new();
                    let ir_right =
                        self.lower_expr(right, false, &mut r_pre, &mut r_post, &mut r_drops)?;
                    if r_pre.is_empty() && r_post.is_empty() && r_drops.is_empty() {
                        IrExprKind::Binary {
                            left: Box::new(ir_left),
                            op: *op,
                            right: Box::new(ir_right),
                        }
                    } else {
                        self.states =
                            merge_state_maps(&pre_right_states, &self.states, self.structs);
                        let sc_name = self.next_temp_name("__noor_sc");
                        pre.push(IrStmt::Let {
                            local: LocalId(usize::MAX),
                            c_name: sc_name.clone(),
                            ty: Type::Bool,
                            value: ir_left,
                            drop_flags: Vec::new(),
                        });
                        let sc_var = IrExpr {
                            kind: IrExprKind::Var {
                                c_name: sc_name.clone(),
                                is_mut_param: false,
                            },
                            ty: Type::Bool,
                        };
                        let guard = if *op == BinaryOp::And {
                            sc_var.clone()
                        } else {
                            IrExpr {
                                kind: IrExprKind::Unary {
                                    op: UnaryOp::Not,
                                    expr: Box::new(sc_var.clone()),
                                },
                                ty: Type::Bool,
                            }
                        };
                        let mut branch = r_pre;
                        branch.push(IrStmt::Assign {
                            target: sc_var,
                            op: AssignOp::Assign,
                            value: ir_right,
                            drop_old: false,
                        });
                        branch.extend(r_post);
                        branch.extend(r_drops);
                        pre.push(IrStmt::If {
                            cond: guard,
                            then_body: branch,
                            else_body: None,
                        });
                        IrExprKind::Var {
                            c_name: sc_name,
                            is_mut_param: false,
                        }
                    }
                } else {
                    let ir_left = self.lower_expr(left, false, pre, post_writes, temp_drops)?;
                    let ir_right = self.lower_expr(right, false, pre, post_writes, temp_drops)?;
                    IrExprKind::Binary {
                        left: Box::new(ir_left),
                        op: *op,
                        right: Box::new(ir_right),
                    }
                }
            }

            TypedExprKind::NullCoalesce {
                expr: inner,
                fallback,
                enum_id,
            } => {
                is_owned_rvalue = true;
                let src_ty = Type::Enum(*enum_id);
                let consume_inner = self.type_needs_drop(src_ty);
                let ir_inner = self.lower_expr(inner, consume_inner, pre, post_writes, temp_drops)?;
                let tmp_name = self.next_temp_name("__noor_nc");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: tmp_name.clone(),
                    ty: src_ty,
                    value: ir_inner,
                    drop_flags: Vec::new(),
                });
                let tmp_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: tmp_name.clone(),
                        is_mut_param: false,
                    },
                    ty: src_ty,
                };
                let ok_ty = expr.ty;
                let out_name = self.next_temp_name("__noor_nc_out");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: out_name.clone(),
                    ty: ok_ty,
                    value: IrExpr {
                        kind: IrExprKind::EnumVariantField {
                            expr: Box::new(tmp_var.clone()),
                            variant_idx: 0,
                            field_idx: 0,
                        },
                        ty: ok_ty,
                    },
                    drop_flags: Vec::new(),
                });
                let out_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: out_name.clone(),
                        is_mut_param: false,
                    },
                    ty: ok_ty,
                };

                let pre_fb_states = self.states.clone();
                let mut fb_pre = Vec::new();
                let mut fb_post = Vec::new();
                let mut fb_drops = Vec::new();
                let fb_consume = self.type_needs_drop(ok_ty);
                let ir_fb = self.lower_expr(
                    fallback,
                    fb_consume,
                    &mut fb_pre,
                    &mut fb_post,
                    &mut fb_drops,
                )?;
                self.states = merge_state_maps(&pre_fb_states, &self.states, self.structs);

                let mut else_branch = Vec::new();
                // Drop `Err(e)` payload if `Result<T, E>` and `E` needs drop.
                let enum_def = &self.enums[enum_id.0];
                if enum_def.variants.len() > 1 && !enum_def.variants[1].fields.is_empty() {
                    let err_ty = enum_def.variants[1].fields[0];
                    if self.type_needs_drop(err_ty) {
                        let err_name = self.next_temp_name("__noor_nc_err");
                        else_branch.push(IrStmt::Let {
                            local: LocalId(usize::MAX),
                            c_name: err_name.clone(),
                            ty: err_ty,
                            value: IrExpr {
                                kind: IrExprKind::EnumVariantField {
                                    expr: Box::new(tmp_var.clone()),
                                    variant_idx: 1,
                                    field_idx: 0,
                                },
                                ty: err_ty,
                            },
                            drop_flags: Vec::new(),
                        });
                        else_branch.push(IrStmt::DropTemp {
                            expr: IrExpr {
                                kind: IrExprKind::Var {
                                    c_name: err_name,
                                    is_mut_param: false,
                                },
                                ty: err_ty,
                            },
                        });
                    }
                }
                else_branch.extend(fb_pre);
                else_branch.push(IrStmt::Assign {
                    target: out_var,
                    op: AssignOp::Assign,
                    value: ir_fb,
                    drop_old: false,
                });
                else_branch.extend(fb_post);
                else_branch.extend(fb_drops);

                pre.push(IrStmt::If {
                    cond: IrExpr {
                        kind: IrExprKind::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(IrExpr {
                                kind: IrExprKind::EnumVariantTagIs {
                                    expr: Box::new(tmp_var),
                                    tag: 0,
                                },
                                ty: Type::Bool,
                            }),
                        },
                        ty: Type::Bool,
                    },
                    then_body: else_branch,
                    else_body: None,
                });

                IrExprKind::Var {
                    c_name: out_name,
                    is_mut_param: false,
                }
            }

            TypedExprKind::Call { c_callee, args } => {
                is_owned_rvalue = true;
                let ir_args = self.lower_call_args(args, pre, post_writes, temp_drops)?;
                IrExprKind::Call {
                    c_callee: c_callee.clone(),
                    args: ir_args,
                }
            }

            TypedExprKind::CallbackCall { callee, args } => {
                is_owned_rvalue = true;
                let callee_c = self
                    .callback_params
                    .get(callee)
                    .cloned()
                    .expect("callback parameter registered");
                let ir_args = self.lower_call_args(args, pre, post_writes, temp_drops)?;
                IrExprKind::CallbackCall {
                    callee_c,
                    args: ir_args,
                }
            }

            TypedExprKind::Callback { .. } | TypedExprKind::CallbackParam { .. } => {
                unreachable!("callbacks are lowered via lower_call_args")
            }

            TypedExprKind::SpanNew { start, len } => {
                let ir_start = self.lower_expr(start, false, pre, post_writes, temp_drops)?;
                let ir_len = self.lower_expr(len, false, pre, post_writes, temp_drops)?;
                IrExprKind::SpanNew {
                    start: Box::new(ir_start),
                    len: Box::new(ir_len),
                }
            }

            TypedExprKind::SpanStart { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::SpanStart {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::SpanLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::SpanLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::StringSlice { s, span } => {
                is_owned_rvalue = true;
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                let ir_span = self.lower_expr(span, false, pre, post_writes, temp_drops)?;
                IrExprKind::StringSlice {
                    s: Box::new(ir_s),
                    span: Box::new(ir_span),
                }
            }

            TypedExprKind::ArenaNew => IrExprKind::ArenaNew,

            TypedExprKind::ArenaAllocStr { arena, s } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaAllocStr {
                    arena: Box::new(ir_arena),
                    s: Box::new(ir_s),
                }
            }

            TypedExprKind::ArenaSlice { arena, span } => {
                is_owned_rvalue = true;
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_span = self.lower_expr(span, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaSlice {
                    arena: Box::new(ir_arena),
                    span: Box::new(ir_span),
                }
            }

            TypedExprKind::ArenaBytesUsed { arena } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaBytesUsed {
                    arena: Box::new(ir_arena),
                }
            }

            TypedExprKind::ArenaAlloc {
                arena,
                elem_ty,
                ref_id,
                val,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaAlloc {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    ref_id: *ref_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ArenaGet { arena, elem_ty, r } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaGet {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                }
            }

            TypedExprKind::ArenaSet {
                arena,
                elem_ty,
                r,
                val,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, false, pre, post_writes, temp_drops)?;
                IrExprKind::ArenaSet {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ArenaWithMut {
                arena,
                elem_ty,
                r,
                callback,
            } => {
                let ir_arena = self.lower_expr(arena, false, pre, post_writes, temp_drops)?;
                let ir_r = self.lower_expr(r, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::ArenaWithMut {
                    arena: Box::new(ir_arena),
                    elem_ty: *elem_ty,
                    r: Box::new(ir_r),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MapNew { map_id } => {
                is_owned_rvalue = true;
                IrExprKind::MapNew { map_id: *map_id }
            }

            TypedExprKind::MapLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::MapContains { map, key } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapContains {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                }
            }

            TypedExprKind::MapInsert { map, key, val } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key =
                    self.lower_expr(key, !key.ty.is_copy(), pre, post_writes, temp_drops)?;
                let ir_val =
                    self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::MapInsert {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::MapRemove {
                map,
                key,
                option_enum,
            } => {
                is_owned_rvalue = true;
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                IrExprKind::MapRemove {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::MapWith { map, key, callback } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapWith {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MapWithMut { map, key, callback } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key = self.lower_expr(key, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapWithMut {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MapUpsert {
                map,
                key,
                default_val,
                callback,
            } => {
                let ir_map = self.lower_expr(map, false, pre, post_writes, temp_drops)?;
                let ir_key =
                    self.lower_expr(key, !key.ty.is_copy(), pre, post_writes, temp_drops)?;
                let ir_def = self.lower_expr(
                    default_val,
                    !default_val.ty.is_copy(),
                    pre,
                    post_writes,
                    temp_drops,
                )?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MapUpsert {
                    map: Box::new(ir_map),
                    key: Box::new(ir_key),
                    default_val: Box::new(ir_def),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PoolNew { pool_id } => {
                is_owned_rvalue = true;
                IrExprKind::PoolNew { pool_id: *pool_id }
            }

            TypedExprKind::PoolLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::PoolInsert {
                pool,
                val,
                handle_id,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.insert()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_val =
                    self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::PoolInsert {
                    pool: Box::new(ir_pool),
                    val: Box::new(ir_val),
                    handle_id: *handle_id,
                }
            }

            TypedExprKind::PoolContains { pool, handle } => {
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolContains {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                }
            }

            TypedExprKind::PoolRemove {
                pool,
                handle,
                option_enum,
            } => {
                is_owned_rvalue = true;
                if let Some((root, _)) = self.extract_root_for_assign(pool) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.remove()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolRemove {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::PoolGet { pool, handle } => {
                if consume_value && !ty.is_copy() {
                    return Err(format!(
                        "{}: cannot move out of Pool element (use `.remove()`, `.with()`, or `.clone()`)",
                        self.func_name
                    ));
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                IrExprKind::PoolGet {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                }
            }

            TypedExprKind::PoolWith {
                pool,
                handle,
                callback,
            } => {
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWith {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PoolWithMut {
                pool,
                handle,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h = self.lower_expr(handle, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWithMut {
                    pool: Box::new(ir_pool),
                    handle: Box::new(ir_h),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PoolWithPairMut {
                pool,
                h1,
                h2,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(pool) {
                    if self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                }
                let ir_pool = self.lower_expr(pool, false, pre, post_writes, temp_drops)?;
                let ir_h1 = self.lower_expr(h1, false, pre, post_writes, temp_drops)?;
                let ir_h2 = self.lower_expr(h2, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::PoolWithPairMut {
                    pool: Box::new(ir_pool),
                    h1: Box::new(ir_h1),
                    h2: Box::new(ir_h2),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::SharedNew { shared_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::SharedNew {
                    shared_id: *shared_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::SharedWith { shared, callback } => {
                let ir_shared = self.lower_expr(shared, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::SharedWith {
                    shared: Box::new(ir_shared),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::SharedGet { expr } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::SharedGet {
                    expr: Box::new(ir_expr),
                }
            }

            TypedExprKind::SharedDowngrade { expr, weak_id } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::SharedDowngrade {
                    expr: Box::new(ir_expr),
                    weak_id: *weak_id,
                }
            }

            TypedExprKind::SharedStrongCount { expr } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::SharedStrongCount {
                    expr: Box::new(ir_expr),
                }
            }

            TypedExprKind::SharedWeakCount { expr } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::SharedWeakCount {
                    expr: Box::new(ir_expr),
                }
            }

            TypedExprKind::WeakUpgrade {
                weak,
                shared_id,
                option_enum,
            } => {
                let ir_weak = self.lower_expr(weak, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::WeakUpgrade {
                    weak: Box::new(ir_weak),
                    shared_id: *shared_id,
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::WeakStrongCount { expr } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::WeakStrongCount {
                    expr: Box::new(ir_expr),
                }
            }

            TypedExprKind::WeakWeakCount { expr } => {
                let ir_expr = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::WeakWeakCount {
                    expr: Box::new(ir_expr),
                }
            }

            TypedExprKind::MutexNew { mutex_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::MutexNew {
                    mutex_id: *mutex_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::MutexLock { mutex, callback } => {
                let ir_mtx = self.lower_expr(mutex, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::MutexLock {
                    mutex: Box::new(ir_mtx),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::MutexGet { expr } => {
                let ir_mtx = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::MutexGet {
                    expr: Box::new(ir_mtx),
                }
            }

            TypedExprKind::RwLockNew { rwlock_id, val } => {
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::RwLockNew {
                    rwlock_id: *rwlock_id,
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::RwLockRead { rwlock, callback } => {
                let ir_rw = self.lower_expr(rwlock, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::RwLockRead {
                    rwlock: Box::new(ir_rw),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::RwLockWrite { rwlock, callback } => {
                let ir_rw = self.lower_expr(rwlock, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::RwLockWrite {
                    rwlock: Box::new(ir_rw),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::RwLockGet { expr } => {
                let ir_rw = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                IrExprKind::RwLockGet {
                    expr: Box::new(ir_rw),
                }
            }

            TypedExprKind::SpawnThread {
                thread_id,
                captures,
                body,
                return_type,
            } => {
                let lifted_id = *self.next_thread_id;
                *self.next_thread_id += 1;

                let mut spawn_args = Vec::with_capacity(captures.len());
                let mut lifted_caps = Vec::with_capacity(captures.len());
                for (cap_idx, c) in captures.iter().enumerate() {
                    let c_ty = c.ty.expect("spawn_thread capture has concrete value type");
                    let outer_local = self
                        .lookup_local(&c.name)
                        .expect("captured variable in scope");
                    if self.active_for_borrows.get(&outer_local).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot capture '{}' in `spawn_thread` while it is borrowed by a `for` loop",
                            self.err_prefix(), c.name
                        ));
                    }
                    let meta_mut_param = self.locals[outer_local.0].is_mut_param;
                    let syn_var = TypedExpr {
                        kind: TypedExprKind::Var {
                            name: c.name.clone(),
                            is_mut_param: meta_mut_param,
                        },
                        ty: c_ty,
                    };
                    let ir_cap_val = self.lower_expr(
                        &syn_var,
                        !c_ty.is_copy(),
                        pre,
                        post_writes,
                        temp_drops,
                    )?;
                    let field_name = format!("c_{}_{}", c.name, cap_idx);
                    spawn_args.push(IrThreadCaptureArg {
                        field_name: field_name.clone(),
                        value: ir_cap_val,
                        ty: c_ty,
                    });
                    lifted_caps.push((c.name.clone(), field_name, c_ty));
                }

                let fn_c_name = format!("__noor_thread_fn_{lifted_id}");
                let env_c_type = format!("__noor_thread_env_t_{lifted_id}");

                let mut th_body;
                let mut th_param_drop_flags = Vec::new();
                let mut th_capture_specs = Vec::with_capacity(lifted_caps.len());
                {
                    let mut th_ctx = self.child();

                    let mut cap_local_ids = Vec::with_capacity(lifted_caps.len());
                    for (orig_name, field_name, c_ty) in &lifted_caps {
                        let id = th_ctx.alloc_local(orig_name.clone(), *c_ty, false, false);
                        th_ctx.states.insert(id, InitState::Owned);
                        let local_c_name = th_ctx.locals[id.0].c_name.clone();
                        th_capture_specs.push((local_c_name, field_name.clone(), *c_ty));
                        cap_local_ids.push(id);
                    }

                    let (lowered_body, terminated) = th_ctx.lower_block(body, false)?;
                    th_body = lowered_body;
                    if !terminated {
                        let root_scope = th_ctx.scopes[0].clone();
                        let drops = th_ctx.emit_drops_for_locals(&root_scope);
                        th_body.extend(drops);
                    }

                    let mut active_flags: HashSet<String> = HashSet::new();
                    collect_active_flags(&th_body, &mut active_flags);
                    prune_unused_flags(&mut th_body, &active_flags);

                    for id in cap_local_ids {
                        for (fk, fname) in th_ctx.all_flag_decls_for_local(id) {
                            if active_flags.contains(&fname) {
                                th_param_drop_flags.push((fk, fname));
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut th_body, &th_ctx, &active_flags);
                }

                self.lifted_threads_out.push(IrLiftedThread {
                    id: lifted_id,
                    thread_id: *thread_id,
                    fn_c_name,
                    env_c_type,
                    return_type: *return_type,
                    captures: th_capture_specs,
                    body: th_body,
                    param_drop_flags: th_param_drop_flags,
                });

                is_owned_rvalue = true;
                IrExprKind::SpawnThread {
                    lifted_id,
                    thread_id: *thread_id,
                    captures: spawn_args,
                }
            }

            TypedExprKind::ThreadJoin { thread } => {
                let ir_thread = self.lower_expr(thread, true, pre, post_writes, temp_drops)?;
                is_owned_rvalue = !ty.is_copy();
                IrExprKind::ThreadJoin {
                    thread: Box::new(ir_thread),
                }
            }

            TypedExprKind::ChannelNew { channel_id } => {
                is_owned_rvalue = true;
                IrExprKind::ChannelNew {
                    channel_id: *channel_id,
                }
            }

            TypedExprKind::ChannelBounded { channel_id, cap } => {
                let ir_cap = self.lower_expr(cap, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ChannelBounded {
                    channel_id: *channel_id,
                    cap: Box::new(ir_cap),
                }
            }

            TypedExprKind::ChannelSender { channel, sender_id } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ChannelSender {
                    channel: Box::new(ir_ch),
                    sender_id: *sender_id,
                }
            }

            TypedExprKind::ChannelReceiver {
                channel,
                receiver_id,
            } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ChannelReceiver {
                    channel: Box::new(ir_ch),
                    receiver_id: *receiver_id,
                }
            }

            TypedExprKind::ChannelSend { channel, val } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::ChannelSend {
                    channel: Box::new(ir_ch),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::ChannelRecv {
                channel,
                option_enum,
            } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ChannelRecv {
                    channel: Box::new(ir_ch),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::ChannelClose { channel } => {
                let ir_ch = self.lower_expr(channel, false, pre, post_writes, temp_drops)?;
                IrExprKind::ChannelClose {
                    channel: Box::new(ir_ch),
                }
            }

            TypedExprKind::SenderSend { sender, val } => {
                let ir_tx = self.lower_expr(sender, false, pre, post_writes, temp_drops)?;
                let ir_val = self.lower_expr(val, !val.ty.is_copy(), pre, post_writes, temp_drops)?;
                IrExprKind::SenderSend {
                    sender: Box::new(ir_tx),
                    val: Box::new(ir_val),
                }
            }

            TypedExprKind::SenderClose { sender } => {
                let ir_tx = self.lower_expr(sender, false, pre, post_writes, temp_drops)?;
                IrExprKind::SenderClose {
                    sender: Box::new(ir_tx),
                }
            }

            TypedExprKind::ReceiverRecv {
                receiver,
                option_enum,
            } => {
                let ir_rx = self.lower_expr(receiver, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ReceiverRecv {
                    receiver: Box::new(ir_rx),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::Println { arg } => {
                let ir_arg = self.lower_expr(arg, false, pre, post_writes, temp_drops)?;
                IrExprKind::Println {
                    arg: Box::new(ir_arg),
                }
            }
            TypedExprKind::Assert { cond, msg } => {
                let ir_cond = self.lower_expr(cond, false, pre, post_writes, temp_drops)?;
                IrExprKind::Assert {
                    cond: Box::new(ir_cond),
                    msg: msg.clone(),
                }
            }

            TypedExprKind::StringByteAt { s, index } => {
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                let ir_idx = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                IrExprKind::StringByteAt {
                    s: Box::new(ir_s),
                    index: Box::new(ir_idx),
                }
            }

            TypedExprKind::StringWithCstr { s, callback } => {
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::StringWithCstr {
                    s: Box::new(ir_s),
                    callback: Box::new(ir_cb),
                }
            }

            TypedExprKind::PtrNull => IrExprKind::PtrNull,

            TypedExprKind::PtrIsNull { ptr } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrIsNull { ptr: Box::new(ir_p) }
            }

            TypedExprKind::PtrOffset { ptr, bytes } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                let ir_b = self.lower_expr(bytes, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrOffset {
                    ptr: Box::new(ir_p),
                    bytes: Box::new(ir_b),
                }
            }

            TypedExprKind::PtrReadByte { ptr } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrReadByte { ptr: Box::new(ir_p) }
            }

            TypedExprKind::PtrWriteByte { ptr, byte } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                let ir_b = self.lower_expr(byte, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrWriteByte {
                    ptr: Box::new(ir_p),
                    byte: Box::new(ir_b),
                }
            }

            TypedExprKind::PtrReadInt { ptr } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrReadInt { ptr: Box::new(ir_p) }
            }

            TypedExprKind::PtrWriteInt { ptr, val } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                let ir_v = self.lower_expr(val, false, pre, post_writes, temp_drops)?;
                IrExprKind::PtrWriteInt {
                    ptr: Box::new(ir_p),
                    val: Box::new(ir_v),
                }
            }

            TypedExprKind::PtrToString { ptr } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::PtrToString { ptr: Box::new(ir_p) }
            }

            TypedExprKind::PtrToStringLen { ptr, len } => {
                let ir_p = self.lower_expr(ptr, false, pre, post_writes, temp_drops)?;
                let ir_len = self.lower_expr(len, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::PtrToStringLen {
                    ptr: Box::new(ir_p),
                    len: Box::new(ir_len),
                }
            }

            TypedExprKind::IntToString { expr } => {
                let ir_e = self.lower_expr(expr, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::IntToString {
                    expr: Box::new(ir_e),
                }
            }

            TypedExprKind::ExternCall {
                name,
                args,
                arg_abis,
                ret_abi,
            } => {
                let mut ir_args = Vec::with_capacity(args.len());
                for a in args {
                    ir_args.push(self.lower_expr(a, false, pre, post_writes, temp_drops)?);
                }
                IrExprKind::ExternCall {
                    name: name.clone(),
                    args: ir_args,
                    arg_abis: arg_abis.clone(),
                    ret_abi: *ret_abi,
                }
            }

            TypedExprKind::FileOpen {
                path,
                mode,
                result_enum,
            } => {
                let ir_path = self.lower_expr(path, false, pre, post_writes, temp_drops)?;
                let ir_mode = self.lower_expr(mode, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::FileOpen {
                    path: Box::new(ir_path),
                    mode: Box::new(ir_mode),
                    result_enum: *result_enum,
                }
            }

            TypedExprKind::FileReadAll { file } => {
                let ir_f = self.lower_expr(file, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::FileReadAll {
                    file: Box::new(ir_f),
                }
            }

            TypedExprKind::FileReadLine { file, option_enum } => {
                let ir_f = self.lower_expr(file, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::FileReadLine {
                    file: Box::new(ir_f),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::FileWriteStr { file, s, result_enum } => {
                let ir_f = self.lower_expr(file, false, pre, post_writes, temp_drops)?;
                let ir_s = self.lower_expr(s, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::FileWriteStr {
                    file: Box::new(ir_f),
                    s: Box::new(ir_s),
                    result_enum: *result_enum,
                }
            }

            TypedExprKind::FileFlush { file } => {
                let ir_f = self.lower_expr(file, false, pre, post_writes, temp_drops)?;
                IrExprKind::FileFlush {
                    file: Box::new(ir_f),
                }
            }

            TypedExprKind::FileClose { file } => {
                let ir_f = self.lower_expr(file, false, pre, post_writes, temp_drops)?;
                IrExprKind::FileClose {
                    file: Box::new(ir_f),
                }
            }

            TypedExprKind::ReadFile { path, result_enum } => {
                let ir_p = self.lower_expr(path, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::ReadFile {
                    path: Box::new(ir_p),
                    result_enum: *result_enum,
                }
            }

            TypedExprKind::WriteFile {
                path,
                contents,
                result_enum,
            } => {
                let ir_p = self.lower_expr(path, false, pre, post_writes, temp_drops)?;
                let ir_c = self.lower_expr(contents, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::WriteFile {
                    path: Box::new(ir_p),
                    contents: Box::new(ir_c),
                    result_enum: *result_enum,
                }
            }

            TypedExprKind::StdinReadLine { option_enum } => {
                is_owned_rvalue = true;
                IrExprKind::StdinReadLine {
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::ProgramArgs { list_id } => {
                is_owned_rvalue = true;
                IrExprKind::ProgramArgs { list_id: *list_id }
            }

            TypedExprKind::Await { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                is_owned_rvalue = self.type_needs_drop(expr.ty);
                IrExprKind::Await {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }

            TypedExprKind::BlockOn { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                is_owned_rvalue = self.type_needs_drop(expr.ty);
                IrExprKind::BlockOn {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }

            TypedExprKind::YieldNow { future_id } => {
                is_owned_rvalue = true;
                IrExprKind::YieldNow {
                    future_id: *future_id,
                }
            }

            TypedExprKind::SleepMs { ms, future_id } => {
                let ir_ms = self.lower_expr(ms, false, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::SleepMs {
                    ms: Box::new(ir_ms),
                    future_id: *future_id,
                }
            }

            TypedExprKind::JoinFutures {
                f1,
                f2,
                f1_id,
                f2_id,
                future_id,
            } => {
                let ir_f1 = self.lower_expr(f1, true, pre, post_writes, temp_drops)?;
                let ir_f2 = self.lower_expr(f2, true, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::JoinFutures {
                    f1: Box::new(ir_f1),
                    f2: Box::new(ir_f2),
                    f1_id: *f1_id,
                    f2_id: *f2_id,
                    future_id: *future_id,
                }
            }

            TypedExprKind::SelectFutures {
                f1,
                f2,
                f1_id,
                f2_id,
                future_id,
            } => {
                let ir_f1 = self.lower_expr(f1, true, pre, post_writes, temp_drops)?;
                let ir_f2 = self.lower_expr(f2, true, pre, post_writes, temp_drops)?;
                is_owned_rvalue = true;
                IrExprKind::SelectFutures {
                    f1: Box::new(ir_f1),
                    f2: Box::new(ir_f2),
                    f1_id: *f1_id,
                    f2_id: *f2_id,
                    future_id: *future_id,
                }
            }

            TypedExprKind::SpawnTask { future, future_id } => {
                let ir_fut = self.lower_expr(future, true, pre, post_writes, temp_drops)?;
                IrExprKind::SpawnTask {
                    future: Box::new(ir_fut),
                    future_id: *future_id,
                }
            }

            TypedExprKind::TryResult {
                expr: inner,
                src_enum,
                dst_enum,
                ok_ty: _,
                err_ty: _,
            } => {
                let src_ty = Type::Enum(*src_enum);
                let consume_inner = self.type_needs_drop(src_ty);
                let ir_inner = self.lower_expr(inner, consume_inner, pre, post_writes, temp_drops)?;
                let tmp_name = self.next_temp_name("__noor_try");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: tmp_name.clone(),
                    ty: src_ty,
                    value: ir_inner,
                    drop_flags: Vec::new(),
                });
                let tmp_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: tmp_name,
                        is_mut_param: false,
                    },
                    ty: src_ty,
                };
                let err_drops = self.collect_try_err_drops(temp_drops);
                let err_payload = IrExpr {
                    kind: IrExprKind::EnumVariantField {
                        expr: Box::new(tmp_var.clone()),
                        variant_idx: 1,
                        field_idx: 0,
                    },
                    ty: self.enums[src_enum.0].variants[1].fields[0],
                };
                let ret_err = IrExpr {
                    kind: IrExprKind::EnumLit {
                        enum_id: *dst_enum,
                        variant_idx: 1,
                        fields: vec![err_payload],
                    },
                    ty: Type::Enum(*dst_enum),
                };
                pre.push(IrStmt::If {
                    cond: IrExpr {
                        kind: IrExprKind::EnumVariantTagIs {
                            expr: Box::new(tmp_var.clone()),
                            tag: 1,
                        },
                        ty: Type::Bool,
                    },
                    then_body: vec![IrStmt::Return {
                        value: Some((ret_err, Type::Enum(*dst_enum))),
                        drops: err_drops,
                    }],
                    else_body: None,
                });
                is_owned_rvalue = true;
                IrExprKind::EnumVariantField {
                    expr: Box::new(tmp_var),
                    variant_idx: 0,
                    field_idx: 0,
                }
            }

            TypedExprKind::TryOption {
                expr: inner,
                src_enum,
                dst_enum,
                some_ty: _,
            } => {
                let src_ty = Type::Enum(*src_enum);
                let consume_inner = self.type_needs_drop(src_ty);
                let ir_inner = self.lower_expr(inner, consume_inner, pre, post_writes, temp_drops)?;
                let tmp_name = self.next_temp_name("__noor_try");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: tmp_name.clone(),
                    ty: src_ty,
                    value: ir_inner,
                    drop_flags: Vec::new(),
                });
                let tmp_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: tmp_name,
                        is_mut_param: false,
                    },
                    ty: src_ty,
                };
                let err_drops = self.collect_try_err_drops(temp_drops);
                let ret_none = IrExpr {
                    kind: IrExprKind::EnumLit {
                        enum_id: *dst_enum,
                        variant_idx: 1,
                        fields: Vec::new(),
                    },
                    ty: Type::Enum(*dst_enum),
                };
                pre.push(IrStmt::If {
                    cond: IrExpr {
                        kind: IrExprKind::EnumVariantTagIs {
                            expr: Box::new(tmp_var.clone()),
                            tag: 1,
                        },
                        ty: Type::Bool,
                    },
                    then_body: vec![IrStmt::Return {
                        value: Some((ret_none, Type::Enum(*dst_enum))),
                        drops: err_drops,
                    }],
                    else_body: None,
                });
                is_owned_rvalue = true;
                IrExprKind::EnumVariantField {
                    expr: Box::new(tmp_var),
                    variant_idx: 0,
                    field_idx: 0,
                }
            }
        };

        let built = IrExpr { kind, ty };
        if is_owned_rvalue && !consume_value && self.type_needs_drop(ty) {
            let tmp_name = self.next_temp_name("__noor_tmp");
            pre.push(IrStmt::Let {
                local: LocalId(usize::MAX),
                c_name: tmp_name.clone(),
                ty,
                value: built,
                drop_flags: Vec::new(),
            });
            temp_drops.push(IrStmt::DropDirect {
                local_c_name: tmp_name.clone(),
                path: Vec::new(),
                ty,
            });
            return Ok(IrExpr {
                kind: IrExprKind::Var {
                    c_name: tmp_name,
                    is_mut_param: false,
                },
                ty,
            });
        }
        Ok(built)
    }

    pub(in crate::ir) fn lower_call_args(
        &mut self,
        args: &[TypedCallArg],
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
    ) -> Result<Vec<IrCallArg>, String> {
        let track_in_flight = args.iter().any(|a| match a {
            TypedCallArg::Value { expr, .. } => typed_expr_has_try(expr),
            TypedCallArg::Callback { .. } => false,
        });
        let saved_in_flight = self.in_flight_try_drops.len();
        let mut ir_args = Vec::with_capacity(args.len());
        for arg in args {
            match arg {
                TypedCallArg::Value { mode, expr: arg_expr } => {
                    if *mode == ParamMode::Mut {
                        if let Some((root, has_index)) = self.extract_root_for_assign(arg_expr) {
                            if !has_index
                                && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0
                                && !self.locals[root.0].is_mut_param
                            {
                                self.in_flight_try_drops.truncate(saved_in_flight);
                                return Err(format!(
                                    "{}: cannot pass '{}' as `mut` while it is borrowed by a `for` loop",
                                    self.err_prefix(), self.locals[root.0].name
                                ));
                            }
                        }
                    }
                    let consume = *mode == ParamMode::Move && !arg_expr.ty.is_copy();
                    let ir_arg =
                        self.lower_expr(arg_expr, consume, pre, post_writes, temp_drops)?;
                    let arg_final = if track_in_flight && consume && self.type_needs_drop(arg_expr.ty) {
                        let tmp_arg = self.next_temp_name("__noor_arg");
                        pre.push(IrStmt::Let {
                            local: LocalId(usize::MAX),
                            c_name: tmp_arg.clone(),
                            ty: arg_expr.ty,
                            value: ir_arg,
                            drop_flags: Vec::new(),
                        });
                        let v = IrExpr {
                            kind: IrExprKind::Var {
                                c_name: tmp_arg,
                                is_mut_param: false,
                            },
                            ty: arg_expr.ty,
                        };
                        self.in_flight_try_drops.push((v.clone(), arg_expr.ty));
                        v
                    } else {
                        ir_arg
                    };
                    ir_args.push(IrCallArg::Value {
                        mode: *mode,
                        expr: arg_final,
                    });
                }
                TypedCallArg::Callback { expr } => {
                    ir_args.push(self.lower_callback_arg(expr)?);
                }
            }
        }
        self.in_flight_try_drops.truncate(saved_in_flight);
        Ok(ir_args)
    }

    pub(in crate::ir) fn lower_callback_arg(&mut self, expr: &TypedExpr) -> Result<IrCallArg, String> {
        match &expr.kind {
            TypedExprKind::CallbackParam { name, .. } => {
                let c_name = self
                    .callback_params
                    .get(name)
                    .cloned()
                    .expect("callback parameter registered");
                Ok(IrCallArg::CallbackParam { c_name })
            }
            TypedExprKind::Callback {
                params,
                return_type,
                captures,
                body,
            } => {
                let cb_id = *self.next_cb_id;
                *self.next_cb_id += 1;

                let mut ir_captures = Vec::with_capacity(captures.len());
                for (cap_idx, c) in captures.iter().enumerate() {
                    if let Some(ty) = c.ty {
                        let local = self
                            .lookup_local(&c.name)
                            .expect("captured outer variable in scope");
                        self.ensure_place_readable(&PlaceInfo {
                            local,
                            path: Vec::new(),
                            label: c.name.clone(),
                        })?;
                        if c.is_mut
                            && self.active_for_borrows.get(&local).copied().unwrap_or(0) > 0
                            && !self.locals[local.0].is_mut_param
                        {
                            return Err(format!(
                                "{}: cannot mutably capture '{}' while it is borrowed by a `for` loop",
                                self.err_prefix(), c.name
                            ));
                        }
                        let meta = &self.locals[local.0];
                        ir_captures.push(IrCapture {
                            outer_c_name: meta.c_name.clone(),
                            field_name: format!("c_{}_{}", c.name, cap_idx),
                            kind: IrCaptureKind::Value {
                                ty,
                                is_mut: c.is_mut,
                            },
                            outer_is_mut_param: meta.is_mut_param,
                        });
                    } else if let Some(sig) = &c.callback_sig {
                        let outer_c_name = self
                            .callback_params
                            .get(&c.name)
                            .cloned()
                            .expect("captured callback param in scope");
                        ir_captures.push(IrCapture {
                            outer_c_name,
                            field_name: format!("c_{}_{}", c.name, cap_idx),
                            kind: IrCaptureKind::Callback { sig: sig.clone() },
                            outer_is_mut_param: false,
                        });
                    }
                }

                let fn_c_name = format!("__noor_cb_{cb_id}");
                let env_c_type = format!("__noor_env_t_{cb_id}");

                let cb_ir_params;
                let mut cb_body;
                let mut cb_param_drop_flags = Vec::new();
                {
                    let mut cb_ctx = self.child();

                    for (cap_spec, ir_cap) in captures.iter().zip(ir_captures.iter()) {
                        match &ir_cap.kind {
                            IrCaptureKind::Value { ty, .. } => {
                                let id = cb_ctx.alloc_local(
                                    cap_spec.name.clone(),
                                    *ty,
                                    true,
                                    true,
                                );
                                cb_ctx.locals[id.0].c_name =
                                    format!("__env->{}", ir_cap.field_name);
                            }
                            IrCaptureKind::Callback { .. } => {
                                cb_ctx.callback_params.insert(
                                    cap_spec.name.clone(),
                                    format!("__env->{}", ir_cap.field_name),
                                );
                            }
                        }
                    }

                    let mut p_vec = Vec::with_capacity(params.len());
                    for p in params {
                        let is_borrowed = p.mode != ParamMode::Move;
                        let is_mut_param = p.mode == ParamMode::Mut;
                        let id = cb_ctx.alloc_local(
                            p.name.clone(),
                            p.ty,
                            is_borrowed,
                            is_mut_param,
                        );
                        let c_name = cb_ctx.locals[id.0].c_name.clone();
                        if !is_borrowed {
                            cb_ctx.states.insert(id, InitState::Owned);
                        }
                        p_vec.push(IrParam::Value {
                            local: id,
                            c_name,
                            mode: p.mode,
                            ty: p.ty,
                        });
                    }
                    cb_ir_params = p_vec;

                    let (lowered_body, terminated) = cb_ctx.lower_block(body, false)?;
                    cb_body = lowered_body;
                    if !terminated {
                        let root_scope = cb_ctx.scopes[0].clone();
                        let drops = cb_ctx.emit_drops_for_locals(&root_scope);
                        cb_body.extend(drops);
                    }

                    let mut active_flags: HashSet<String> = HashSet::new();
                    collect_active_flags(&cb_body, &mut active_flags);
                    prune_unused_flags(&mut cb_body, &active_flags);

                    for p in &cb_ir_params {
                        if let IrParam::Value { local, mode, .. } = p {
                            if *mode == ParamMode::Move {
                                for (fk, fname) in cb_ctx.all_flag_decls_for_local(*local) {
                                    if active_flags.contains(&fname) {
                                        cb_param_drop_flags.push((fk, fname));
                                    }
                                }
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut cb_body, &cb_ctx, &active_flags);
                }

                self.callbacks_out.push(IrLiftedCallback {
                    id: cb_id,
                    fn_c_name,
                    env_c_type,
                    params: cb_ir_params,
                    return_type: *return_type,
                    captures: ir_captures.clone(),
                    body: cb_body,
                    param_drop_flags: cb_param_drop_flags,
                });

                Ok(IrCallArg::CallbackLiteral {
                    cb_id,
                    captures: ir_captures,
                })
            }
            _ => unreachable!("expected Callback or CallbackParam"),
        }
    }


}
