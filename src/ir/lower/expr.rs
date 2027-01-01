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
                            self.err_prefix()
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

            TypedExprKind::ListWithCapacity { list_id, cap } => {
                is_owned_rvalue = true;
                let ir_cap = self.lower_expr(cap, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListWithCapacity {
                    list_id: *list_id,
                    cap: Box::new(ir_cap),
                }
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
                        self.err_prefix()
                    ));
                }
                let ir_base = self.lower_expr(base, false, pre, post_writes, temp_drops)?;
                let ir_idx = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                IrExprKind::Index {
                    base: Box::new(ir_base),
                    index: Box::new(ir_idx),
                }
            }

            TypedExprKind::ListLen { expr: inner } => {
                let ir_inner = self.lower_expr(inner, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListLen {
                    expr: Box::new(ir_inner),
                }
            }

            TypedExprKind::ListPush { list, item } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.push()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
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
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.pop()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListPop {
                    list: Box::new(ir_list),
                    option_enum: *option_enum,
                }
            }

            TypedExprKind::ListReserve { list, additional } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.reserve()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_add = self.lower_expr(additional, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListReserve {
                    list: Box::new(ir_list),
                    additional: Box::new(ir_add),
                }
            }

            TypedExprKind::ListClear { list } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.clear()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListClear {
                    list: Box::new(ir_list),
                }
            }

            TypedExprKind::ListTruncate { list, new_len } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.truncate()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_len = self.lower_expr(new_len, false, pre, post_writes, temp_drops)?;
                IrExprKind::ListTruncate {
                    list: Box::new(ir_list),
                    new_len: Box::new(ir_len),
                }
            }

            TypedExprKind::ListSwap { list, i, j } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.swap()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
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
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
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

            TypedExprKind::ListWithSplitMut {
                list,
                mid,
                list_ty,
                callback,
            } => {
                if let Some((root, _)) = self.extract_root_for_assign(list)
                    && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0 {
                        return Err(format!(
                            "{}: cannot call `.with_split_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root.0].name
                        ));
                    }
                let ir_list = self.lower_expr(list, false, pre, post_writes, temp_drops)?;
                let ir_mid = self.lower_expr(mid, false, pre, post_writes, temp_drops)?;
                let ir_cb = self.lower_callback_arg(callback)?;
                IrExprKind::ListWithSplitMut {
                    list: Box::new(ir_list),
                    mid: Box::new(ir_mid),
                    list_ty: *list_ty,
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

            TypedExprKind::IfExpr {
                cond,
                then_expr,
                else_expr,
            } => {
                is_owned_rvalue = true;
                let ir_cond = self.lower_expr(cond, false, pre, post_writes, temp_drops)?;
                let out_ty = expr.ty;
                let out_name = self.next_temp_name("__noor_if_out");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: out_name.clone(),
                    ty: out_ty,
                    value: IrExpr {
                        kind: IrExprKind::ZeroInit,
                        ty: out_ty,
                    },
                    drop_flags: Vec::new(),
                });
                let out_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: out_name.clone(),
                        is_mut_param: false,
                    },
                    ty: out_ty,
                };
                let consume_branch = self.type_needs_drop(out_ty);

                let pre_states = self.states.clone();
                let mut then_pre = Vec::new();
                let mut then_post = Vec::new();
                let mut then_drops = Vec::new();
                let ir_then = self.lower_expr(
                    then_expr,
                    consume_branch,
                    &mut then_pre,
                    &mut then_post,
                    &mut then_drops,
                )?;
                let then_states = self.states.clone();
                let mut then_body = then_pre;
                then_body.push(IrStmt::Assign {
                    target: out_var.clone(),
                    op: AssignOp::Assign,
                    value: ir_then,
                    drop_old: false,
                });
                then_body.extend(then_post);
                then_body.extend(then_drops);

                self.states = pre_states;
                let mut else_pre = Vec::new();
                let mut else_post = Vec::new();
                let mut else_drops = Vec::new();
                let ir_else = self.lower_expr(
                    else_expr,
                    consume_branch,
                    &mut else_pre,
                    &mut else_post,
                    &mut else_drops,
                )?;
                let else_states = self.states.clone();
                let mut else_body = else_pre;
                else_body.push(IrStmt::Assign {
                    target: out_var,
                    op: AssignOp::Assign,
                    value: ir_else,
                    drop_old: false,
                });
                else_body.extend(else_post);
                else_body.extend(else_drops);

                self.states = merge_state_maps(&then_states, &else_states, self.structs);

                pre.push(IrStmt::If {
                    cond: ir_cond,
                    then_body,
                    else_body: Some(else_body),
                });
                IrExprKind::Var {
                    c_name: out_name,
                    is_mut_param: false,
                }
            }

            TypedExprKind::MatchExpr {
                expr: scrutinee,
                arms,
            } => {
                is_owned_rvalue = true;
                let out_ty = expr.ty;
                let has_guard = arms.iter().any(|a| a.guard.is_some());
                let is_borrowed_in = self
                    .extract_place(scrutinee)
                    .is_some_and(|p| self.locals[p.local.0].is_borrowed_param && !self.locals[p.local.0].is_mut_param);
                let moves_scrutinee = !has_guard
                    && !is_borrowed_in
                    && arms.iter().any(|arm| pattern_binds_non_copy(&arm.pattern));

                let mut s_pre = Vec::new();
                let mut s_post = Vec::new();
                let mut s_temp_drops = Vec::new();
                let ir_scrutinee = self.lower_expr(
                    scrutinee,
                    moves_scrutinee,
                    &mut s_pre,
                    &mut s_post,
                    &mut s_temp_drops,
                )?;
                pre.extend(s_pre);
                pre.extend(s_post);

                if moves_scrutinee
                    && let Some(place) = self.extract_place(scrutinee)
                    && self.locals[place.local.0].is_borrowed_param
                {
                    return Err(format!(
                        "{}: cannot move out of borrowed binding '{}' inside `match` (use `.clone()`)",
                        self.err_prefix(),
                        place.label
                    ));
                }

                let out_name = self.next_temp_name("__noor_match_out");
                pre.push(IrStmt::Let {
                    local: LocalId(usize::MAX),
                    c_name: out_name.clone(),
                    ty: out_ty,
                    value: IrExpr {
                        kind: IrExprKind::ZeroInit,
                        ty: out_ty,
                    },
                    drop_flags: Vec::new(),
                });
                let out_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: out_name.clone(),
                        is_mut_param: false,
                    },
                    ty: out_ty,
                };
                let consume_arm = self.type_needs_drop(out_ty);

                let base_states = self.states.clone();
                let mut ir_arms = Vec::with_capacity(arms.len());
                let mut merged: Option<HashMap<LocalId, InitState>> = None;

                for arm in arms {
                    self.states = base_states.clone();
                    self.scopes.push(Vec::new());
                    self.name_scopes.push(HashMap::new());

                    let ir_pat = self.lower_pattern(&arm.pattern, scrutinee.ty, moves_scrutinee);
                    let ir_guard = match &arm.guard {
                        Some(g) => {
                            let mut g_pre = Vec::new();
                            let mut g_post = Vec::new();
                            let mut g_drops = Vec::new();
                            let ig =
                                self.lower_expr(g, false, &mut g_pre, &mut g_post, &mut g_drops)?;
                            if !g_pre.is_empty() || !g_post.is_empty() || !g_drops.is_empty() {
                                return Err(format!(
                                    "{}: `match` guard cannot contain complex temporary allocations or moves",
                                    self.err_prefix()
                                ));
                            }
                            Some(ig)
                        }
                        None => None,
                    };

                    let (mut arm_body, arm_term) = self.lower_block(&arm.stmts, false)?;
                    if !arm_term
                        && let Some(val_expr) = &arm.value
                    {
                        let mut arm_pre = Vec::new();
                        let mut arm_post = Vec::new();
                        let mut arm_drops = Vec::new();
                        let ir_val = self.lower_expr(
                            val_expr,
                            consume_arm,
                            &mut arm_pre,
                            &mut arm_post,
                            &mut arm_drops,
                        )?;
                        arm_body.extend(arm_pre);
                        arm_body.push(IrStmt::Assign {
                            target: out_var.clone(),
                            op: AssignOp::Assign,
                            value: ir_val,
                            drop_old: false,
                        });
                        arm_body.extend(arm_post);
                        arm_body.extend(arm_drops);
                    }

                    let arm_locals = self.pop_scope();
                    if !arm_term {
                        arm_body.extend(self.emit_drops_for_locals(&arm_locals));
                    }
                    for id in arm_locals {
                        self.states.remove(&id);
                    }

                    if !arm_term {
                        let end_states = self.states.clone();
                        merged = Some(match merged {
                            None => end_states,
                            Some(prev) => merge_state_maps(&prev, &end_states, self.structs),
                        });
                    }

                    ir_arms.push(IrMatchArm {
                        pattern: ir_pat,
                        guard: ir_guard,
                        arm_drop_flags: Vec::new(),
                        body: arm_body,
                    });
                }

                if let Some(m) = merged {
                    self.states = m;
                }

                let is_rvalue_drop = !moves_scrutinee
                    && self.type_needs_drop(scrutinee.ty)
                    && self.extract_place(scrutinee).is_none()
                    && s_temp_drops.is_empty();

                pre.push(IrStmt::Match {
                    expr: ir_scrutinee,
                    scrutinee_ty: scrutinee.ty,
                    move_scrutinee: is_rvalue_drop,
                    arms: ir_arms,
                });
                pre.extend(s_temp_drops);

                IrExprKind::Var {
                    c_name: out_name,
                    is_mut_param: false,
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

            _ => self.lower_builtin_expr(expr, consume_value, pre, post_writes, temp_drops, &mut is_owned_rvalue)?,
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
                    if *mode == ParamMode::Mut
                        && let Some((root, has_index)) = self.extract_root_for_assign(arg_expr)
                            && !has_index
                                && self.active_for_borrows.get(&root).copied().unwrap_or(0) > 0
                                && !self.locals[root.0].is_mut_param
                            {
                                self.in_flight_try_drops.truncate(saved_in_flight);
                                return Err(format!(
                                    "{}: cannot pass '{}' as `mut` while it is borrowed by a `for` loop",
                                    self.err_prefix(), self.locals[root.0].name
                                ));
                            }
                    let consume = *mode == ParamMode::Move && !arg_expr.ty.is_copy();
                    let ir_arg =
                        self.lower_expr(arg_expr, consume, pre, post_writes, temp_drops)?;
                    let arg_final = if *mode == ParamMode::Mut && matches!(arg_expr.kind, TypedExprKind::DynCoerce { .. }) {
                        let tmp_arg = self.next_temp_name("__noor_dyn");
                        pre.push(IrStmt::Let {
                            local: LocalId(usize::MAX),
                            c_name: tmp_arg.clone(),
                            ty: arg_expr.ty,
                            value: ir_arg,
                            drop_flags: Vec::new(),
                        });
                        IrExpr {
                            kind: IrExprKind::Var {
                                c_name: tmp_arg,
                                is_mut_param: false,
                            },
                            ty: arg_expr.ty,
                        }
                    } else if track_in_flight && consume && self.type_needs_drop(arg_expr.ty) {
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
                        if let IrParam::Value { local, mode, .. } = p
                            && *mode == ParamMode::Move {
                                for (fk, fname) in cb_ctx.all_flag_decls_for_local(*local) {
                                    if active_flags.contains(&fname) {
                                        cb_param_drop_flags.push((fk, fname));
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
