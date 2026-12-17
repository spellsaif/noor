use super::*;

pub(super) struct LowerCtx<'a> {
    pub(super) func_name: &'a str,
    pub(super) structs: &'a [MonoStructDef],
    pub(super) enums: &'a [MonoEnumDef],
    pub(super) futures_out: &'a mut Vec<MonoFutureDef>,
    pub(super) extra_functions_out: &'a mut Vec<IrFunction>,
    pub(super) callbacks_out: &'a mut Vec<IrLiftedCallback>,
    pub(super) next_cb_id: &'a mut usize,
    pub(super) lifted_threads_out: &'a mut Vec<IrLiftedThread>,
    pub(super) next_thread_id: &'a mut usize,
    pub(super) lifted_scope_spawns_out: &'a mut Vec<IrLiftedScopeSpawn>,
    pub(super) next_scope_spawn_id: &'a mut usize,
    pub(super) callback_params: HashMap<String, String>,
    pub(super) locals: Vec<LocalMeta>,
    pub(super) used_c_names: HashSet<String>,
    pub(super) scopes: Vec<Vec<LocalId>>,
    pub(super) name_scopes: Vec<HashMap<String, LocalId>>,
    pub(super) states: HashMap<LocalId, InitState>,
    pub(super) loop_stack: Vec<(usize, LoopExitStates)>,
    pub(super) active_for_borrows: HashMap<LocalId, usize>,
    pub(super) active_sync_scopes: Vec<(usize, String)>,
    pub(super) active_async_scopes: Vec<(usize, String)>,
    pub(super) temp_counter: usize,
    pub(super) suppress_flag_writes: bool,
    pub(super) in_flight_try_drops: Vec<(IrExpr, Type)>,
    pub(super) current_span: Span,
}

impl<'a> LowerCtx<'a> {
    pub(super) fn emit_scope_joins_from(&self, min_depth: usize, out: &mut Vec<IrStmt>) {
        for (depth, scope_var) in self.active_sync_scopes.iter().rev() {
            if *depth >= min_depth {
                out.push(IrStmt::SyncScopeJoin {
                    scope_var: scope_var.clone(),
                });
            }
        }
        for (depth, scope_var) in self.active_async_scopes.iter().rev() {
            if *depth >= min_depth {
                out.push(IrStmt::AsyncScopeJoin {
                    scope_var: scope_var.clone(),
                });
            }
        }
    }
    pub(super) fn type_needs_drop(&self, ty: Type) -> bool {
        match ty {
            Type::String
            | Type::List(_)
            | Type::Map(_)
            | Type::Pool(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::Mutex(_)
            | Type::RwLock(_)
            | Type::Thread(_)
            | Type::Channel(_)
            | Type::Sender(_)
            | Type::Receiver(_)
            | Type::Future(_)
            | Type::Arena
            | Type::File => true,
            Type::Struct(sid) => self.structs[sid.0].needs_drop,
            Type::Enum(eid) => self.enums[eid.0].needs_drop,
            _ => false,
        }
    }

    pub(super) fn next_temp_name(&mut self, prefix: &str) -> String {
        let id = self.temp_counter;
        self.temp_counter += 1;
        format!("{prefix}_{id}")
    }

    pub(super) fn has_custom_drop(&self, ty: Type) -> bool {
        match ty {
            Type::Struct(sid) => self.structs[sid.0].drop_fn.is_some(),
            Type::Enum(eid) => self.enums[eid.0].drop_fn.is_some(),
            _ => false,
        }
    }

    pub(super) fn alloc_local(
        &mut self,
        name: String,
        ty: Type,
        is_borrowed_param: bool,
        is_mut_param: bool,
    ) -> LocalId {
        let id = LocalId(self.locals.len());
        let base_c = format!("noor_{name}");
        let c_name = if self.used_c_names.insert(base_c.clone()) {
            base_c
        } else {
            let unique = format!("noor_{name}_{}", id.0);
            self.used_c_names.insert(unique.clone());
            unique
        };

        let needs_drop = !is_borrowed_param && self.type_needs_drop(ty);
        self.locals.push(LocalMeta {
            name: name.clone(),
            c_name,
            ty,
            is_borrowed_param,
            is_mut_param,
            needs_drop,
        });
        self.scopes.last_mut().unwrap().push(id);
        self.name_scopes.last_mut().unwrap().insert(name, id);
        id
    }

    pub(super) fn lookup_local(&self, name: &str) -> Option<LocalId> {
        for scope in self.name_scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some(id);
            }
        }
        None
    }

    pub(super) fn flag_name(&self, local: LocalId, path: &[String]) -> String {
        if path.is_empty() {
            format!("__noor_drop_{}", local.0)
        } else {
            format!("__noor_drop_{}_{}", local.0, path.join("_"))
        }
    }

    pub(super) fn all_flag_decls_for_local(&self, local: LocalId) -> Vec<(FlagKey, String)> {
        let meta = &self.locals[local.0];
        if !meta.needs_drop {
            return Vec::new();
        }
        let mut out = Vec::new();
        self.collect_leaf_drop_paths(local, Vec::new(), meta.ty, &mut out);
        out
    }

    pub(super) fn collect_leaf_drop_paths(
        &self,
        local: LocalId,
        path: Vec<String>,
        ty: Type,
        out: &mut Vec<(FlagKey, String)>,
    ) {
        if !self.type_needs_drop(ty) {
            return;
        }
        match ty {
            Type::Struct(sid) if self.structs[sid.0].drop_fn.is_none() => {
                for f in &self.structs[sid.0].fields {
                    if self.type_needs_drop(f.ty) {
                        let mut p = path.clone();
                        p.push(f.name.clone());
                        self.collect_leaf_drop_paths(local, p, f.ty, out);
                    }
                }
            }
            _ => {
                let name = self.flag_name(local, &path);
                out.push((FlagKey { local, path }, name));
            }
        }
    }

    pub(super) fn emit_set_flags_for_place(
        &self,
        local: LocalId,
        path: &[String],
        ty: Type,
        active: bool,
        out: &mut Vec<IrStmt>,
    ) {
        if self.suppress_flag_writes || self.locals[local.0].is_borrowed_param {
            return;
        }
        let mut leaves = Vec::new();
        self.collect_leaf_drop_paths(local, path.to_vec(), ty, &mut leaves);
        for (_, fname) in leaves {
            out.push(IrStmt::SetDropFlag {
                flag_name: fname,
                active,
            });
        }
    }

    pub(super) fn lower_block(
        &mut self,
        stmts: &[TypedStmt],
        new_scope: bool,
    ) -> Result<(Vec<IrStmt>, bool), String> {
        if new_scope {
            self.scopes.push(Vec::new());
            self.name_scopes.push(HashMap::new());
        }

        let mut ir_stmts = Vec::new();
        let mut terminated = false;

        for stmt in stmts {
            if terminated {
                break;
            }
            let term = self.lower_stmt(stmt, &mut ir_stmts)?;
            if term {
                terminated = true;
            }
        }

        if new_scope {
            let scope_locals = self.scopes.pop().unwrap();
            self.name_scopes.pop().unwrap();
            if !terminated {
                let drops = self.emit_drops_for_locals(&scope_locals);
                ir_stmts.extend(drops);
            }
            for id in scope_locals {
                self.states.remove(&id);
            }
        }

        Ok((ir_stmts, terminated))
    }

    pub(super) fn err_prefix(&self) -> String {
        if self.current_span.line > 0 {
            format!(
                "line {}, col {}: in function '{}'",
                self.current_span.line, self.current_span.col, self.func_name
            )
        } else {
            format!("in function '{}'", self.func_name)
        }
    }

    pub(super) fn lower_stmt(&mut self, stmt: &TypedStmt, out: &mut Vec<IrStmt>) -> Result<bool, String> {
        match stmt {
            TypedStmt::Line(span) => {
                self.current_span = *span;
                out.push(IrStmt::Line(*span));
                Ok(false)
            }
            TypedStmt::Let { name, ty, value } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_val = self.lower_expr(
                    value,
                    !ty.is_copy(),
                    &mut pre,
                    &mut post_writes,
                    &mut temp_drops,
                )?;
                out.extend(pre);
                out.extend(post_writes);

                let local = self.alloc_local(name.clone(), *ty, false, false);
                let c_name = self.locals[local.0].c_name.clone();
                if !ty.is_copy() {
                    self.states.insert(local, InitState::Owned);
                }

                out.push(IrStmt::Let {
                    local,
                    c_name,
                    ty: *ty,
                    value: ir_val,
                    drop_flags: Vec::new(),
                });
                out.extend(temp_drops);
                Ok(false)
            }

            TypedStmt::Assign { target, op, value } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();

                if let Some((root_local, has_index)) = self.extract_root_for_assign(target) {
                    if self.active_for_borrows.get(&root_local).copied().unwrap_or(0) > 0
                        && !has_index
                        && !self.locals[root_local.0].is_mut_param
                    {
                        return Err(format!(
                            "{}: cannot reassign '{}' while it is borrowed by a `for` loop",
                            self.err_prefix(), self.locals[root_local.0].name
                        ));
                    }

                    if has_index {
                        let ir_val = self.lower_expr(
                            value,
                            *op == AssignOp::Assign && !target.ty.is_copy(),
                            &mut pre,
                            &mut post_writes,
                            &mut temp_drops,
                        )?;
                        let ir_target =
                            self.lower_expr(target, false, &mut pre, &mut post_writes, &mut temp_drops)?;
                        out.extend(pre);
                        out.extend(post_writes);
                        out.push(IrStmt::Assign {
                            target: ir_target,
                            op: *op,
                            value: ir_val,
                            drop_old: *op == AssignOp::Assign && self.type_needs_drop(target.ty),
                        });
                        out.extend(temp_drops);
                        return Ok(false);
                    }
                }

                let place = self.extract_place(target).expect("typechecked place");

                if *op == AssignOp::Assign {
                    // Evaluate RHS into a staging temporary BEFORE dropping/overwriting target
                    // (handles self-referential reassignments like `out = out + suffix` across SSO->heap).
                    let ir_val = self.lower_expr(
                        value,
                        !target.ty.is_copy(),
                        &mut pre,
                        &mut post_writes,
                        &mut temp_drops,
                    )?;
                    out.extend(pre);
                    out.extend(post_writes);

                    let rhs_expr = if !target.ty.is_copy() {
                        let tmp_name = self.next_temp_name("__assign");
                        let tmp_id = LocalId(self.locals.len());
                        let base_c = format!("noor_{tmp_name}");
                        let tmp_c = if self.used_c_names.insert(base_c.clone()) {
                            base_c
                        } else {
                            let unique = format!("noor_{tmp_name}_{}", tmp_id.0);
                            self.used_c_names.insert(unique.clone());
                            unique
                        };
                        self.locals.push(LocalMeta {
                            name: tmp_name,
                            c_name: tmp_c.clone(),
                            ty: target.ty,
                            is_borrowed_param: false,
                            is_mut_param: false,
                            needs_drop: false,
                        });
                        out.push(IrStmt::Let {
                            local: tmp_id,
                            c_name: tmp_c.clone(),
                            ty: target.ty,
                            value: ir_val,
                            drop_flags: Vec::new(),
                        });
                        out.extend(temp_drops.drain(..));
                        IrExpr {
                            kind: IrExprKind::Var {
                                c_name: tmp_c,
                                is_mut_param: false,
                            },
                            ty: target.ty,
                        }
                    } else {
                        ir_val
                    };

                    if !target.ty.is_copy() {
                        // Drop any currently live value at the target place before overwriting.
                        let drops = self.emit_drops_for_place_overwrite(
                            place.local,
                            &place.path,
                            target.ty,
                        );
                        out.extend(drops);
                        self.restore_place_state(place.local, &place.path)?;
                        self.emit_set_flags_for_place(
                            place.local,
                            &place.path,
                            target.ty,
                            true,
                            out,
                        );
                    } else {
                        // Writing to a Copy field/var requires non-moved parents (except reassigning a moved Copy var itself).
                        if !place.path.is_empty() {
                            self.ensure_place_readable(&place)?;
                        }
                    }

                    let is_borrowed_target = self.locals[place.local.0].is_borrowed_param;
                    let drop_old = is_borrowed_target && self.type_needs_drop(target.ty);
                    let mut t_pre = Vec::new();
                    let mut t_post = Vec::new();
                    let ir_target =
                        self.lower_place_expr(target, &mut t_pre, &mut t_post, &mut temp_drops)?;
                    out.extend(t_pre);
                    out.extend(t_post);
                    out.push(IrStmt::Assign {
                        target: ir_target,
                        op: *op,
                        value: rhs_expr,
                        drop_old,
                    });
                    out.extend(temp_drops);
                } else {
                    self.ensure_place_readable(&place)?;
                    let ir_val =
                        self.lower_expr(value, false, &mut pre, &mut post_writes, &mut temp_drops)?;
                    out.extend(pre);
                    out.extend(post_writes);
                    let is_borrowed_target = self.locals[place.local.0].is_borrowed_param;
                    let drop_old = is_borrowed_target && self.type_needs_drop(target.ty);
                    let mut t_pre = Vec::new();
                    let mut t_post = Vec::new();
                    let ir_target =
                        self.lower_place_expr(target, &mut t_pre, &mut t_post, &mut temp_drops)?;
                    out.extend(t_pre);
                    out.extend(t_post);
                    out.push(IrStmt::Assign {
                        target: ir_target,
                        op: *op,
                        value: ir_val,
                        drop_old,
                    });
                    out.extend(temp_drops);
                }
                Ok(false)
            }

            TypedStmt::Return { value } => {
                let mut drops = Vec::new();
                let mut temp_drops = Vec::new();
                let ret_pair = if let Some(expr) = value {
                    let mut pre = Vec::new();
                    let mut post_writes = Vec::new();
                    let ir_val = self.lower_expr(
                        expr,
                        !expr.ty.is_copy(),
                        &mut pre,
                        &mut post_writes,
                        &mut temp_drops,
                    )?;
                    out.extend(pre);
                    out.extend(post_writes);
                    Some((ir_val, expr.ty))
                } else {
                    None
                };

                drops.extend(temp_drops);
                self.emit_scope_joins_from(0, &mut drops);
                for scope in self.scopes.iter().rev() {
                    drops.extend(self.emit_drops_for_locals(scope));
                }

                out.push(IrStmt::Return {
                    value: ret_pair,
                    drops,
                });
                Ok(true)
            }

            TypedStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_cond =
                    self.lower_expr(cond, false, &mut pre, &mut post_writes, &mut temp_drops)?;
                out.extend(pre);
                out.extend(post_writes);

                let final_cond = if temp_drops.is_empty() {
                    ir_cond
                } else {
                    let cond_name = self.next_temp_name("__noor_cond");
                    let cond_id = LocalId(usize::MAX);
                    out.push(IrStmt::Let {
                        local: cond_id,
                        c_name: cond_name.clone(),
                        ty: Type::Bool,
                        value: ir_cond,
                        drop_flags: Vec::new(),
                    });
                    out.extend(temp_drops);
                    IrExpr {
                        kind: IrExprKind::Var {
                            c_name: cond_name,
                            is_mut_param: false,
                        },
                        ty: Type::Bool,
                    }
                };

                let base_states = self.states.clone();

                let (then_ir, then_term) = self.lower_block(then_body, true)?;
                let then_states = self.states.clone();

                self.states = base_states;
                let (else_ir, else_term) = match else_body {
                    Some(eb) => {
                        let (body, term) = self.lower_block(eb, true)?;
                        (Some(body), term)
                    }
                    None => (None, false),
                };
                let else_states = self.states.clone();

                match (then_term, else_term) {
                    (true, true) => {
                        return {
                            out.push(IrStmt::If {
                                cond: final_cond,
                                then_body: then_ir,
                                else_body: else_ir,
                            });
                            Ok(true)
                        };
                    }
                    (true, false) => self.states = else_states,
                    (false, true) => self.states = then_states,
                    (false, false) => {
                        self.states = merge_state_maps(&then_states, &else_states, self.structs);
                    }
                }

                out.push(IrStmt::If {
                    cond: final_cond,
                    then_body: then_ir,
                    else_body: else_ir,
                });
                Ok(false)
            }

            TypedStmt::While { cond, body } => {
                let mut cond_pre = Vec::new();
                let mut cond_writes = Vec::new();
                let mut cond_drops = Vec::new();
                let ir_cond = self.lower_expr(
                    cond,
                    false,
                    &mut cond_pre,
                    &mut cond_writes,
                    &mut cond_drops,
                )?;
                let has_cond_pre = !cond_pre.is_empty();
                out.extend(cond_pre);
                out.extend(cond_writes);

                let pre_states = self.states.clone();
                let scope_depth = self.scopes.len();

                // Pass 1: lower loop body and gather continue/break exit states.
                self.loop_stack.push((
                    scope_depth,
                    LoopExitStates {
                        continue_states: Vec::new(),
                        break_states: Vec::new(),
                    },
                ));
                let (ir_body, body_term) = self.lower_block(body, true)?;
                let (_, mut exits) = self.loop_stack.pop().unwrap();
                if !body_term {
                    exits.continue_states.push(self.states.clone());
                }

                // Compute back-edge state across all continue paths and verify a 2nd iteration if anything moved.
                let mut back_edge = pre_states.clone();
                for cs in &exits.continue_states {
                    back_edge = merge_state_maps(&back_edge, cs, self.structs);
                }

                if back_edge != pre_states {
                    // Pass 2 (dry run with flag writes suppressed) to verify loop body & cond under back-edge state!
                    self.states = back_edge.clone();
                    let prev_suppress = self.suppress_flag_writes;
                    self.suppress_flag_writes = true;
                    let mut d1 = Vec::new();
                    let mut d2 = Vec::new();
                    let mut d3 = Vec::new();
                    let _ = self.lower_expr(cond, false, &mut d1, &mut d2, &mut d3)?;
                    self.loop_stack.push((
                        scope_depth,
                        LoopExitStates {
                            continue_states: Vec::new(),
                            break_states: Vec::new(),
                        },
                    ));
                    let _ = self.lower_block(body, true)?;
                    let _ = self.loop_stack.pop().unwrap();
                    self.suppress_flag_writes = prev_suppress;
                }

                // Post-loop state merges normal loop termination (`back_edge`) with any `break` exit states.
                let mut post_loop = back_edge;
                for bs in &exits.break_states {
                    post_loop = merge_state_maps(&post_loop, bs, self.structs);
                }
                self.states = post_loop;

                if cond_drops.is_empty() && !has_cond_pre {
                    out.push(IrStmt::While {
                        cond: ir_cond,
                        body: ir_body,
                    });
                } else {
                    // If loop condition allocated temporaries, re-evaluate and drop them each iteration.
                    let cond_name = self.next_temp_name("__noor_wcond");
                    let mut wrapped_body = Vec::new();
                    let mut r_pre = Vec::new();
                    let mut r_post = Vec::new();
                    let mut r_drops = Vec::new();
                    let prev_suppress = self.suppress_flag_writes;
                    self.suppress_flag_writes = true;
                    let re_cond =
                        self.lower_expr(cond, false, &mut r_pre, &mut r_post, &mut r_drops)?;
                    self.suppress_flag_writes = prev_suppress;
                    wrapped_body.extend(r_pre);
                    wrapped_body.push(IrStmt::Let {
                        local: LocalId(usize::MAX),
                        c_name: cond_name.clone(),
                        ty: Type::Bool,
                        value: re_cond,
                        drop_flags: Vec::new(),
                    });
                    wrapped_body.extend(r_drops);
                    wrapped_body.push(IrStmt::If {
                        cond: IrExpr {
                            kind: IrExprKind::Unary {
                                op: UnaryOp::Not,
                                expr: Box::new(IrExpr {
                                    kind: IrExprKind::Var {
                                        c_name: cond_name,
                                        is_mut_param: false,
                                    },
                                    ty: Type::Bool,
                                }),
                            },
                            ty: Type::Bool,
                        },
                        then_body: vec![IrStmt::Break],
                        else_body: None,
                    });
                    wrapped_body.extend(ir_body);
                    out.extend(cond_drops);
                    out.push(IrStmt::While {
                        cond: IrExpr {
                            kind: IrExprKind::Bool(true),
                            ty: Type::Bool,
                        },
                        body: wrapped_body,
                    });
                }
                Ok(false)
            }

            TypedStmt::For {
                mutable,
                var_name,
                elem_ty,
                iter,
                body,
            } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();

                let iter_place = self.extract_place(iter);
                let is_temp_iter = iter_place.is_none();
                let ir_iter = self.lower_expr(
                    iter,
                    is_temp_iter,
                    &mut pre,
                    &mut post_writes,
                    &mut temp_drops,
                )?;
                out.extend(pre);
                out.extend(post_writes);
                out.extend(temp_drops);

                let borrowed_root = iter_place.as_ref().map(|p| p.local);
                if let Some(root) = borrowed_root {
                    *self.active_for_borrows.entry(root).or_insert(0) += 1;
                }

                let pre_states = self.states.clone();
                let scope_depth = self.scopes.len();

                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let loop_var = self.alloc_local(var_name.clone(), *elem_ty, true, *mutable);
                let var_c_name = self.locals[loop_var.0].c_name.clone();

                self.loop_stack.push((
                    scope_depth,
                    LoopExitStates {
                        continue_states: Vec::new(),
                        break_states: Vec::new(),
                    },
                ));
                let (ir_body, body_term) = self.lower_block(body, false)?;
                let (_, mut exits) = self.loop_stack.pop().unwrap();
                let loop_scope_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                for id in loop_scope_locals {
                    self.states.remove(&id);
                }

                if !body_term {
                    exits.continue_states.push(self.states.clone());
                }

                let mut back_edge = pre_states.clone();
                for cs in &exits.continue_states {
                    back_edge = merge_state_maps(&back_edge, cs, self.structs);
                }

                if back_edge != pre_states {
                    self.states = back_edge.clone();
                    let prev_suppress = self.suppress_flag_writes;
                    self.suppress_flag_writes = true;
                    self.scopes.push(Vec::new());
                    self.name_scopes.push(HashMap::new());
                    let _ = self.alloc_local(var_name.clone(), *elem_ty, true, *mutable);
                    self.loop_stack.push((
                        scope_depth,
                        LoopExitStates {
                            continue_states: Vec::new(),
                            break_states: Vec::new(),
                        },
                    ));
                    let _ = self.lower_block(body, false)?;
                    let _ = self.loop_stack.pop().unwrap();
                    let l2 = self.scopes.pop().unwrap();
                    self.name_scopes.pop().unwrap();
                    for id in l2 {
                        self.states.remove(&id);
                    }
                    self.suppress_flag_writes = prev_suppress;
                }

                let mut post_loop = back_edge;
                for bs in &exits.break_states {
                    post_loop = merge_state_maps(&post_loop, bs, self.structs);
                }
                self.states = post_loop;

                if let Some(root) = borrowed_root {
                    let cnt = self.active_for_borrows.get_mut(&root).unwrap();
                    *cnt -= 1;
                    if *cnt == 0 {
                        self.active_for_borrows.remove(&root);
                    }
                }

                out.push(IrStmt::For {
                    var_c_name,
                    mutable: *mutable,
                    elem_ty: *elem_ty,
                    iter: ir_iter,
                    drop_temp_iter: is_temp_iter,
                    body: ir_body,
                });
                Ok(false)
            }

            TypedStmt::ForRange {
                mutable: _,
                var_name,
                start,
                end,
                body,
            } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_start =
                    self.lower_expr(start, false, &mut pre, &mut post_writes, &mut temp_drops)?;
                let ir_end =
                    self.lower_expr(end, false, &mut pre, &mut post_writes, &mut temp_drops)?;
                out.extend(pre);
                out.extend(post_writes);
                out.extend(temp_drops);

                let pre_states = self.states.clone();
                let scope_depth = self.scopes.len();
                self.loop_stack.push((
                    scope_depth,
                    LoopExitStates {
                        continue_states: Vec::new(),
                        break_states: Vec::new(),
                    },
                ));
                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let loop_var_id = self.alloc_local(var_name.clone(), Type::Int, true, false);
                let var_c_name = self.locals[loop_var_id.0].c_name.clone();
                let (mut ir_body, body_term) = self.lower_block(body, false)?;
                let loop_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                if !body_term {
                    ir_body.extend(self.emit_drops_for_locals(&loop_locals));
                }
                for id in loop_locals {
                    self.states.remove(&id);
                }
                let (_, mut exits) = self.loop_stack.pop().unwrap();
                if !body_term {
                    exits.continue_states.push(self.states.clone());
                }
                let mut back_edge = pre_states.clone();
                for cs in &exits.continue_states {
                    back_edge = merge_state_maps(&back_edge, cs, self.structs);
                }
                if back_edge != pre_states {
                    self.states = back_edge.clone();
                    let prev_suppress = self.suppress_flag_writes;
                    self.suppress_flag_writes = true;
                    self.scopes.push(Vec::new());
                    self.name_scopes.push(HashMap::new());
                    let _ = self.alloc_local(var_name.clone(), Type::Int, true, false);
                    let _ = self.lower_block(body, false)?;
                    let loop_locals2 = self.scopes.pop().unwrap();
                    self.name_scopes.pop().unwrap();
                    for id in loop_locals2 {
                        self.states.remove(&id);
                    }
                    self.suppress_flag_writes = prev_suppress;
                }
                let mut post_loop = back_edge;
                for bs in &exits.break_states {
                    post_loop = merge_state_maps(&post_loop, bs, self.structs);
                }
                self.states = post_loop;
                out.push(IrStmt::ForRange {
                    var_c_name,
                    start: ir_start,
                    end: ir_end,
                    body: ir_body,
                });
                Ok(false)
            }

            TypedStmt::ForNext {
                mutable: _,
                var_name,
                elem_ty,
                iter,
                next_fn_c_name,
                opt_enum_id,
                body,
            } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_iter =
                    self.lower_expr(iter, true, &mut pre, &mut post_writes, &mut temp_drops)?;
                out.extend(pre);
                out.extend(post_writes);
                out.extend(temp_drops);

                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let iter_id = self.alloc_local("__iter".to_string(), iter.ty, false, false);
                let iter_c_name = self.locals[iter_id.0].c_name.clone();
                self.states.insert(iter_id, InitState::Owned);

                let mut scope_stmts = Vec::new();
                scope_stmts.push(IrStmt::Let {
                    local: iter_id,
                    c_name: iter_c_name.clone(),
                    ty: iter.ty,
                    value: ir_iter,
                    drop_flags: Vec::new(),
                });

                let pre_states = self.states.clone();
                let scope_depth = self.scopes.len();
                self.loop_stack.push((
                    scope_depth,
                    LoopExitStates {
                        continue_states: Vec::new(),
                        break_states: Vec::new(),
                    },
                ));

                let opt_ty = Type::Enum(*opt_enum_id);
                let opt_c_name = format!("noor_{}", self.next_temp_name("__opt"));
                let opt_id = LocalId(self.locals.len());
                self.locals.push(LocalMeta {
                    name: opt_c_name.clone(),
                    c_name: opt_c_name.clone(),
                    ty: opt_ty,
                    is_borrowed_param: false,
                    is_mut_param: false,
                    needs_drop: false,
                });
                let none_idx = self.enums[opt_enum_id.0]
                    .variants
                    .iter()
                    .position(|v| v.name == "None")
                    .unwrap();
                let some_idx = self.enums[opt_enum_id.0]
                    .variants
                    .iter()
                    .position(|v| v.name == "Some")
                    .unwrap();
                let call_next = IrExpr {
                    kind: IrExprKind::Call {
                        c_callee: next_fn_c_name.clone(),
                        args: vec![IrCallArg::Value {
                            mode: ParamMode::Mut,
                            expr: IrExpr {
                                kind: IrExprKind::Var {
                                    c_name: iter_c_name,
                                    is_mut_param: false,
                                },
                                ty: iter.ty,
                            },
                        }],
                    },
                    ty: opt_ty,
                };
                let opt_var = IrExpr {
                    kind: IrExprKind::Var {
                        c_name: opt_c_name.clone(),
                        is_mut_param: false,
                    },
                    ty: opt_ty,
                };

                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let var_id = self.alloc_local(var_name.clone(), *elem_ty, false, false);
                let var_c_name = self.locals[var_id.0].c_name.clone();
                self.states.insert(var_id, InitState::Owned);

                let (mut inner_body, body_term) = self.lower_block(body, false)?;
                let loop_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                if !body_term {
                    inner_body.extend(self.emit_drops_for_locals(&loop_locals));
                }
                for id in loop_locals {
                    self.states.remove(&id);
                }

                let mut full_body = vec![
                    IrStmt::Let {
                        local: opt_id,
                        c_name: opt_c_name,
                        ty: opt_ty,
                        value: call_next,
                        drop_flags: Vec::new(),
                    },
                    IrStmt::If {
                        cond: IrExpr {
                            kind: IrExprKind::EnumVariantTagIs {
                                expr: Box::new(opt_var.clone()),
                                tag: none_idx,
                            },
                            ty: Type::Bool,
                        },
                        then_body: vec![IrStmt::Break],
                        else_body: None,
                    },
                    IrStmt::Let {
                        local: var_id,
                        c_name: var_c_name,
                        ty: *elem_ty,
                        value: IrExpr {
                            kind: IrExprKind::EnumVariantField {
                                expr: Box::new(opt_var),
                                variant_idx: some_idx,
                                field_idx: 0,
                            },
                            ty: *elem_ty,
                        },
                        drop_flags: Vec::new(),
                    },
                ];
                full_body.extend(inner_body);

                let (_, mut exits) = self.loop_stack.pop().unwrap();
                if !body_term {
                    exits.continue_states.push(self.states.clone());
                }
                let mut back_edge = pre_states.clone();
                for cs in &exits.continue_states {
                    back_edge = merge_state_maps(&back_edge, cs, self.structs);
                }
                let mut post_loop = back_edge;
                for bs in &exits.break_states {
                    post_loop = merge_state_maps(&post_loop, bs, self.structs);
                }
                self.states = post_loop;

                scope_stmts.push(IrStmt::While {
                    cond: IrExpr {
                        kind: IrExprKind::Bool(true),
                        ty: Type::Bool,
                    },
                    body: full_body,
                });

                let outer_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                scope_stmts.extend(self.emit_drops_for_locals(&outer_locals));
                for id in outer_locals {
                    self.states.remove(&id);
                }
                out.push(IrStmt::Scope(scope_stmts));
                Ok(false)
            }

            TypedStmt::Match { expr, arms } => self.lower_match(expr, arms, out),

            TypedStmt::With {
                var_name,
                init,
                body,
            } => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_init = self.lower_expr(
                    init,
                    true,
                    &mut pre,
                    &mut post_writes,
                    &mut temp_drops,
                )?;
                out.extend(pre);
                out.extend(post_writes);
                out.extend(temp_drops);

                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let local = self.alloc_local(var_name.clone(), Type::Arena, false, false);
                let c_name = self.locals[local.0].c_name.clone();
                self.states.insert(local, InitState::Owned);

                let (mut inner_ir, inner_term) = self.lower_block(body, false)?;
                let scope_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                if !inner_term {
                    inner_ir.extend(self.emit_drops_for_locals(&scope_locals));
                }
                for id in scope_locals {
                    self.states.remove(&id);
                }

                let mut wrapped = Vec::with_capacity(1 + inner_ir.len());
                wrapped.push(IrStmt::Let {
                    local,
                    c_name,
                    ty: Type::Arena,
                    value: ir_init,
                    drop_flags: Vec::new(),
                });
                wrapped.extend(inner_ir);
                out.push(IrStmt::Scope(wrapped));
                Ok(inner_term)
            }

            TypedStmt::Scope { body, is_async } => {
                let scope_var = self.next_temp_name(if *is_async {
                    "__noor_ascope"
                } else {
                    "__noor_scope"
                });
                let scope_depth = self.scopes.len();
                if *is_async {
                    self.active_async_scopes.push((scope_depth, scope_var.clone()));
                } else {
                    self.active_sync_scopes.push((scope_depth, scope_var.clone()));
                }
                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let (mut inner_ir, inner_term) = self.lower_block(body, false)?;
                let scope_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                if *is_async {
                    self.active_async_scopes.pop();
                } else {
                    self.active_sync_scopes.pop();
                }
                if !inner_term {
                    if *is_async {
                        inner_ir.push(IrStmt::AsyncScopeJoin {
                            scope_var: scope_var.clone(),
                        });
                    } else {
                        inner_ir.push(IrStmt::SyncScopeJoin {
                            scope_var: scope_var.clone(),
                        });
                    }
                    inner_ir.extend(self.emit_drops_for_locals(&scope_locals));
                }
                for id in scope_locals {
                    self.states.remove(&id);
                }
                if *is_async {
                    out.push(IrStmt::AsyncScope {
                        scope_var,
                        body: inner_ir,
                    });
                } else {
                    out.push(IrStmt::SyncScope {
                        scope_var,
                        body: inner_ir,
                    });
                }
                Ok(inner_term)
            }

            TypedStmt::Spawn {
                captures,
                body,
                is_async,
            } => {
                let mut ir_captures = Vec::with_capacity(captures.len());
                for (cap_idx, c) in captures.iter().enumerate() {
                    let ty = c.ty.expect("spawn capture has concrete type");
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
                            "{}: cannot mutably borrow '{}' in `spawn` while it is borrowed by a `for` loop",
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
                }

                if *is_async {
                    let scope_var = self
                        .active_async_scopes
                        .last()
                        .expect("async spawn inside async scope")
                        .1
                        .clone();
                    let fid = FutureId(self.futures_out.len());
                    let fut_c_name = format!("__noor_ascope_fut_{}", fid.0);
                    let fn_c_name = format!("__noor_ascope_fn_{}", fid.0);
                    self.futures_out.push(MonoFutureDef {
                        id: fid,
                        c_name: fut_c_name.clone(),
                        display_name: fn_c_name.clone(),
                        out_ty: Type::Void,
                        kind: crate::typecheck::FutureKind::User,
                    });

                    let mut sp_params = Vec::with_capacity(captures.len());
                    let mut sp_body;
                    let mut sp_param_drop_flags = Vec::new();
                    {
                        let mut sp_ctx = LowerCtx {
                            func_name: self.func_name,
                            structs: self.structs,
                            enums: self.enums,
                            futures_out: self.futures_out,
                            extra_functions_out: self.extra_functions_out,
                            callbacks_out: self.callbacks_out,
                            next_cb_id: self.next_cb_id,
                            lifted_threads_out: self.lifted_threads_out,
                            next_thread_id: self.next_thread_id,
                            lifted_scope_spawns_out: self.lifted_scope_spawns_out,
                            next_scope_spawn_id: self.next_scope_spawn_id,
                            callback_params: HashMap::new(),
                            locals: Vec::new(),
                            used_c_names: HashSet::new(),
                            scopes: vec![Vec::new()],
                            name_scopes: vec![HashMap::new()],
                            states: HashMap::new(),
                            loop_stack: Vec::new(),
                            active_for_borrows: HashMap::new(),
                            active_sync_scopes: Vec::new(),
                            active_async_scopes: Vec::new(),
                            temp_counter: 0,
                            suppress_flag_writes: false,
                            in_flight_try_drops: Vec::new(),
                            current_span: self.current_span,
                        };
                        for (cap_spec, ir_cap) in captures.iter().zip(ir_captures.iter()) {
                            let IrCaptureKind::Value { ty, .. } = ir_cap.kind else {
                                unreachable!();
                            };
                            let id = sp_ctx.alloc_local(cap_spec.name.clone(), ty, true, true);
                            sp_ctx.states.insert(id, InitState::Owned);
                            sp_params.push(IrParam::Value {
                                local: id,
                                mode: ParamMode::Mut,
                                c_name: sp_ctx.locals[id.0].c_name.clone(),
                                ty,
                            });
                        }
                        let (lowered_body, terminated) = sp_ctx.lower_block(body, false)?;
                        sp_body = lowered_body;
                        if !terminated {
                            let root_scope = sp_ctx.scopes[0].clone();
                            sp_body.extend(sp_ctx.emit_drops_for_locals(&root_scope));
                        }
                        let mut active_flags = HashSet::new();
                        collect_active_flags(&sp_body, &mut active_flags);
                        prune_unused_flags(&mut sp_body, &active_flags);
                        for p in &sp_params {
                            if let IrParam::Value { c_name, .. } = p {
                                let lid = sp_ctx.lookup_local(c_name).unwrap_or(LocalId(0));
                                for (fk, fname) in sp_ctx.all_flag_decls_for_local(lid) {
                                    if active_flags.contains(&fname) {
                                        sp_param_drop_flags.push((fk, fname));
                                    }
                                }
                            }
                        }
                    }

                    self.extra_functions_out.push(IrFunction {
                        name: fn_c_name.clone(),
                        c_name: fn_c_name.clone(),
                        is_async: true,
                        future_id: Some(fid),
                        params: sp_params,
                        return_type: Type::Future(fid),
                        param_drop_flags: sp_param_drop_flags,
                        body: sp_body,
                    });
                    out.push(IrStmt::AsyncScopeSpawn {
                        scope_var,
                        future_id: fid,
                        fn_c_name,
                        captures: ir_captures,
                    });
                } else {
                    let scope_var = self
                        .active_sync_scopes
                        .last()
                        .expect("sync spawn inside sync scope")
                        .1
                        .clone();
                    let spawn_id = *self.next_scope_spawn_id;
                    *self.next_scope_spawn_id += 1;
                    let fn_c_name = format!("__noor_scope_fn_{spawn_id}");
                    let env_c_type = format!("__noor_scope_env_{spawn_id}");

                    let mut sp_body;
                    let mut sp_param_drop_flags = Vec::new();
                    let mut sp_captures = Vec::with_capacity(captures.len());
                    {
                        let mut sp_ctx = LowerCtx {
                            func_name: self.func_name,
                            structs: self.structs,
                            enums: self.enums,
                            futures_out: self.futures_out,
                            extra_functions_out: self.extra_functions_out,
                            callbacks_out: self.callbacks_out,
                            next_cb_id: self.next_cb_id,
                            lifted_threads_out: self.lifted_threads_out,
                            next_thread_id: self.next_thread_id,
                            lifted_scope_spawns_out: self.lifted_scope_spawns_out,
                            next_scope_spawn_id: self.next_scope_spawn_id,
                            callback_params: HashMap::new(),
                            locals: Vec::new(),
                            used_c_names: HashSet::new(),
                            scopes: vec![Vec::new()],
                            name_scopes: vec![HashMap::new()],
                            states: HashMap::new(),
                            loop_stack: Vec::new(),
                            active_for_borrows: HashMap::new(),
                            active_sync_scopes: Vec::new(),
                            active_async_scopes: Vec::new(),
                            temp_counter: 0,
                            suppress_flag_writes: false,
                            in_flight_try_drops: Vec::new(),
                            current_span: self.current_span,
                        };
                        let mut cap_local_ids = Vec::with_capacity(captures.len());
                        for (cap_spec, ir_cap) in captures.iter().zip(ir_captures.iter()) {
                            let ty = cap_spec.ty.expect("sync spawn capture has type");
                            let id = sp_ctx.alloc_local(cap_spec.name.clone(), ty, true, true);
                            sp_ctx.states.insert(id, InitState::Owned);
                            sp_captures.push((sp_ctx.locals[id.0].c_name.clone(), ir_cap.clone()));
                            cap_local_ids.push(id);
                        }
                        let (lowered_body, terminated) = sp_ctx.lower_block(body, false)?;
                        sp_body = lowered_body;
                        if !terminated {
                            let root_scope = sp_ctx.scopes[0].clone();
                            sp_body.extend(sp_ctx.emit_drops_for_locals(&root_scope));
                        }
                        let mut active_flags = HashSet::new();
                        collect_active_flags(&sp_body, &mut active_flags);
                        prune_unused_flags(&mut sp_body, &active_flags);
                        for id in cap_local_ids {
                            for (fk, fname) in sp_ctx.all_flag_decls_for_local(id) {
                                if active_flags.contains(&fname) {
                                    sp_param_drop_flags.push((fk, fname));
                                }
                            }
                        }
                    }

                    self.lifted_scope_spawns_out.push(IrLiftedScopeSpawn {
                        id: spawn_id,
                        fn_c_name,
                        env_c_type,
                        captures: sp_captures,
                        body: sp_body,
                        param_drop_flags: sp_param_drop_flags,
                    });
                    out.push(IrStmt::SyncScopeSpawn {
                        scope_var,
                        lifted_id: spawn_id,
                        captures: ir_captures,
                    });
                }
                Ok(false)
            }

            TypedStmt::Unsafe { body } => {
                self.scopes.push(Vec::new());
                self.name_scopes.push(HashMap::new());
                let (mut inner_ir, inner_term) = self.lower_block(body, false)?;
                let scope_locals = self.scopes.pop().unwrap();
                self.name_scopes.pop().unwrap();
                if !inner_term {
                    inner_ir.extend(self.emit_drops_for_locals(&scope_locals));
                }
                for id in scope_locals {
                    self.states.remove(&id);
                }
                out.push(IrStmt::Scope(inner_ir));
                Ok(inner_term)
            }

            TypedStmt::Break => {
                let (loop_depth, _) = self
                    .loop_stack
                    .last()
                    .expect("typechecked break inside loop");
                let loop_depth = *loop_depth;
                self.emit_scope_joins_from(loop_depth, out);
                for scope in self.scopes[loop_depth..].iter().rev() {
                    out.extend(self.emit_drops_for_locals(scope));
                }
                let snap = self.states.clone();
                self.loop_stack
                    .last_mut()
                    .unwrap()
                    .1
                    .break_states
                    .push(snap);
                out.push(IrStmt::Break);
                Ok(true)
            }

            TypedStmt::Continue => {
                let (loop_depth, _) = self
                    .loop_stack
                    .last()
                    .expect("typechecked continue inside loop");
                let loop_depth = *loop_depth;
                self.emit_scope_joins_from(loop_depth, out);
                for scope in self.scopes[loop_depth..].iter().rev() {
                    out.extend(self.emit_drops_for_locals(scope));
                }
                let snap = self.states.clone();
                self.loop_stack
                    .last_mut()
                    .unwrap()
                    .1
                    .continue_states
                    .push(snap);
                out.push(IrStmt::Continue);
                Ok(true)
            }

            TypedStmt::Expr(expr) => {
                let mut pre = Vec::new();
                let mut post_writes = Vec::new();
                let mut temp_drops = Vec::new();
                let ir_expr = self.lower_expr(
                    expr,
                    false,
                    &mut pre,
                    &mut post_writes,
                    &mut temp_drops,
                )?;
                out.extend(pre);
                out.extend(post_writes);
                if self.type_needs_drop(expr.ty) && self.extract_place(expr).is_none() && temp_drops.is_empty() {
                    out.push(IrStmt::DropTemp { expr: ir_expr });
                } else {
                    out.push(IrStmt::Expr(ir_expr));
                }
                out.extend(temp_drops);
                Ok(false)
            }
        }
    }

    pub(super) fn lower_match(
        &mut self,
        expr: &TypedExpr,
        arms: &[TypedMatchArm],
        out: &mut Vec<IrStmt>,
    ) -> Result<bool, String> {
        let has_guard = arms.iter().any(|a| a.guard.is_some());
        let moves_scrutinee = !has_guard && arms.iter().any(|arm| pattern_binds_non_copy(&arm.pattern));
        let mut pre = Vec::new();
        let mut post_writes = Vec::new();
        let mut temp_drops = Vec::new();
        let ir_expr = self.lower_expr(
            expr,
            moves_scrutinee,
            &mut pre,
            &mut post_writes,
            &mut temp_drops,
        )?;
        out.extend(pre);
        out.extend(post_writes);

        // Disallow moving non-Copy payload out of a borrowed parameter (`in`/`mut`).
        if moves_scrutinee {
            if let Some(place) = self.extract_place(expr) {
                if self.locals[place.local.0].is_borrowed_param {
                    return Err(format!(
                        "{}: cannot move out of borrowed binding '{}' inside `match` (use `.clone()`)",
                        self.err_prefix(), place.label
                    ));
                }
            }
        }

        let base_states = self.states.clone();
        let mut arm_results: Vec<(IrMatchArm, bool, HashMap<LocalId, InitState>)> =
            Vec::with_capacity(arms.len());

        for arm in arms {
            self.states = base_states.clone();
            self.scopes.push(Vec::new());
            self.name_scopes.push(HashMap::new());

            let ir_pat = self.lower_pattern(&arm.pattern, expr.ty, moves_scrutinee);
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
            let (mut arm_body, arm_term) = self.lower_block(&arm.body, false)?;
            let arm_locals = self.scopes.pop().unwrap();
            self.name_scopes.pop().unwrap();
            if !arm_term {
                arm_body.extend(self.emit_drops_for_locals(&arm_locals));
            }
            for id in arm_locals {
                self.states.remove(&id);
            }

            let end_states = self.states.clone();
            arm_results.push((
                IrMatchArm {
                    pattern: ir_pat,
                    guard: ir_guard,
                    arm_drop_flags: Vec::new(),
                    body: arm_body,
                },
                arm_term,
                end_states,
            ));
        }

        let mut all_term = true;
        let mut merged: Option<HashMap<LocalId, InitState>> = None;
        let mut ir_arms = Vec::with_capacity(arm_results.len());

        for (ir_arm, term, st) in arm_results {
            ir_arms.push(ir_arm);
            if !term {
                all_term = false;
                merged = Some(match merged {
                    None => st,
                    Some(prev) => merge_state_maps(&prev, &st, self.structs),
                });
            }
        }

        if let Some(m) = merged {
            self.states = m;
        }

        let is_rvalue_drop = !moves_scrutinee
            && self.type_needs_drop(expr.ty)
            && self.extract_place(expr).is_none()
            && temp_drops.is_empty();

        out.push(IrStmt::Match {
            expr: ir_expr,
            scrutinee_ty: expr.ty,
            move_scrutinee: is_rvalue_drop,
            arms: ir_arms,
        });
        out.extend(temp_drops);

        Ok(all_term)
    }

    pub(super) fn lower_pattern(
        &mut self,
        pat: &TypedPattern,
        expected_ty: Type,
        moves_scrutinee: bool,
    ) -> IrPattern {
        match pat {
            TypedPattern::Wildcard => {
                if moves_scrutinee && self.type_needs_drop(expected_ty) {
                    let wild_name = self.next_temp_name("__wild");
                    let id = self.alloc_local(wild_name, expected_ty, false, false);
                    let c_name = self.locals[id.0].c_name.clone();
                    self.states.insert(id, InitState::Owned);
                    IrPattern::Binding {
                        local: id,
                        c_name,
                        ty: expected_ty,
                        moved_in: true,
                    }
                } else {
                    IrPattern::Wildcard
                }
            }
            TypedPattern::Int(n) => IrPattern::Int(*n),
            TypedPattern::Bool(b) => IrPattern::Bool(*b),
            TypedPattern::String(s) => IrPattern::String(s.clone()),
            TypedPattern::Or(alts) => IrPattern::Or(
                alts.iter()
                    .map(|p| self.lower_pattern(p, expected_ty, moves_scrutinee))
                    .collect(),
            ),
            TypedPattern::Binding { name, ty } => {
                let is_borrowed = !moves_scrutinee || ty.is_copy();
                let id = self.alloc_local(name.clone(), *ty, is_borrowed, false);
                let c_name = self.locals[id.0].c_name.clone();
                if !is_borrowed {
                    self.states.insert(id, InitState::Owned);
                }
                IrPattern::Binding {
                    local: id,
                    c_name,
                    ty: *ty,
                    moved_in: !is_borrowed,
                }
            }
            TypedPattern::Variant {
                enum_id,
                variant_idx,
                bindings,
            } => {
                let field_types = self.enums[enum_id.0].variants[*variant_idx].fields.clone();
                IrPattern::Variant {
                    enum_id: *enum_id,
                    variant_idx: *variant_idx,
                    bindings: bindings
                        .iter()
                        .zip(field_types.iter())
                        .map(|(b, &fty)| self.lower_pattern(b, fty, moves_scrutinee))
                        .collect(),
                }
            }
        }
    }

    pub(super) fn lower_expr(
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
                    let mut th_ctx = LowerCtx {
                        func_name: self.func_name,
                        structs: self.structs,
                        enums: self.enums,
                        futures_out: self.futures_out,
                        extra_functions_out: self.extra_functions_out,
                        callbacks_out: self.callbacks_out,
                        next_cb_id: self.next_cb_id,
                        lifted_threads_out: self.lifted_threads_out,
                        next_thread_id: self.next_thread_id,
                        lifted_scope_spawns_out: self.lifted_scope_spawns_out,
                        next_scope_spawn_id: self.next_scope_spawn_id,
                        callback_params: HashMap::new(),
                        locals: Vec::new(),
                        used_c_names: HashSet::new(),
                        scopes: vec![Vec::new()],
                        name_scopes: vec![HashMap::new()],
                        states: HashMap::new(),
                        loop_stack: Vec::new(),
                        active_for_borrows: HashMap::new(),
                        active_sync_scopes: Vec::new(),
                        active_async_scopes: Vec::new(),
                        temp_counter: 0,
                        suppress_flag_writes: false,
                        in_flight_try_drops: Vec::new(),
                        current_span: self.current_span,
                    };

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
                let mut err_drops = temp_drops.clone();
                self.emit_scope_joins_from(0, &mut err_drops);
                for (in_flight_expr, _) in &self.in_flight_try_drops {
                    err_drops.push(IrStmt::DropTemp {
                        expr: in_flight_expr.clone(),
                    });
                }
                for scope in self.scopes.iter().rev() {
                    err_drops.extend(self.emit_drops_for_locals(scope));
                }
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
                let mut err_drops = temp_drops.clone();
                self.emit_scope_joins_from(0, &mut err_drops);
                for (in_flight_expr, _) in &self.in_flight_try_drops {
                    err_drops.push(IrStmt::DropTemp {
                        expr: in_flight_expr.clone(),
                    });
                }
                for scope in self.scopes.iter().rev() {
                    err_drops.extend(self.emit_drops_for_locals(scope));
                }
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

    pub(super) fn lower_call_args(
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

    pub(super) fn lower_callback_arg(&mut self, expr: &TypedExpr) -> Result<IrCallArg, String> {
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
                    let mut cb_ctx = LowerCtx {
                        func_name: self.func_name,
                        structs: self.structs,
                        enums: self.enums,
                        futures_out: self.futures_out,
                        extra_functions_out: self.extra_functions_out,
                        callbacks_out: self.callbacks_out,
                        next_cb_id: self.next_cb_id,
                        lifted_threads_out: self.lifted_threads_out,
                        next_thread_id: self.next_thread_id,
                        lifted_scope_spawns_out: self.lifted_scope_spawns_out,
                        next_scope_spawn_id: self.next_scope_spawn_id,
                        callback_params: HashMap::new(),
                        locals: Vec::new(),
                        used_c_names: HashSet::new(),
                        scopes: vec![Vec::new()],
                        name_scopes: vec![HashMap::new()],
                        states: HashMap::new(),
                        loop_stack: Vec::new(),
                        active_for_borrows: HashMap::new(),
                        active_sync_scopes: Vec::new(),
                        active_async_scopes: Vec::new(),
                        temp_counter: 0,
                        suppress_flag_writes: false,
                        in_flight_try_drops: Vec::new(),
                        current_span: self.current_span,
                    };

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
