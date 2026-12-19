use crate::ast::{CallArg, CallbackParam};
use super::*;

#[derive(Clone, Copy)]
pub(super) enum ReturnTarget {
    Fixed(Type),
    Infer(Option<Type>),
}

pub(super) struct ScopeSpawnRecord {
    pub(super) places: Vec<PlaceArg>,
}

pub(super) struct ScopeCheckState {
    pub(super) async_mode: bool,
    pub(super) scope_depth: usize,
    pub(super) loop_depth: usize,
    pub(super) spawns: Vec<ScopeSpawnRecord>,
}

pub(super) struct FuncChecker<'a, 'b> {
    pub(super) mono: &'a mut MonoCtx<'b>,
    pub(super) sig: &'a FuncSig,
    pub(super) type_env: &'a HashMap<String, Type>,
    pub(super) scopes: Vec<HashMap<String, BindingInfo>>,
    pub(super) loop_depth: usize,
    pub(super) unsafe_depth: usize,
    pub(super) return_targets: Vec<ReturnTarget>,
    pub(super) capture_frames: Vec<CaptureFrame>,
    pub(super) scope_stack: Vec<ScopeCheckState>,
    pub(super) in_with_init: bool,
}

impl<'a, 'b> FuncChecker<'a, 'b> {
    pub(super) fn check_function(
        mono: &'a mut MonoCtx<'b>,
        func: &Function,
        sig: &'a FuncSig,
        type_env: &'a HashMap<String, Type>,
    ) -> Result<Vec<TypedStmt>, String> {
        let mut root_scope = HashMap::new();
        for p in &sig.params {
            match p {
                FuncParamSig::Value { mode, name, ty } => {
                    let is_mut = *mode == ParamMode::Mut;
                    root_scope.insert(
                        name.clone(),
                        BindingInfo::Value {
                            ty: *ty,
                            mutable: is_mut,
                            is_mut_param: is_mut,
                        },
                    );
                }
                FuncParamSig::Callback { name, sig } => {
                    root_scope.insert(name.clone(), BindingInfo::Callback { sig: sig.clone() });
                }
            }
        }

        let return_target_ty = sig.async_out_ty.unwrap_or(sig.return_type);
        let mut checker = Self {
            mono,
            sig,
            type_env,
            scopes: vec![root_scope],
            loop_depth: 0,
            unsafe_depth: 0,
            return_targets: vec![ReturnTarget::Fixed(return_target_ty)],
            capture_frames: Vec::new(),
            scope_stack: Vec::new(),
            in_with_init: false,
        };

        let (body, definitely_returns) = checker.check_block(&func.body, false)?;
        if return_target_ty != Type::Void && !definitely_returns {
            return Err(err(
                func.span,
                &format!(
                    "function '{}' returns {} but not all control paths return a value",
                    func.name,
                    checker.mono.format_type(return_target_ty)
                ),
            ));
        }
        Ok(body)
    }

    pub(super) fn lookup_binding(&self, name: &str) -> Option<(usize, &BindingInfo)> {
        for (idx, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(info) = scope.get(name) {
                return Some((idx, info));
            }
        }
        None
    }

    pub(super) fn lookup_value_var(&self, name: &str, span: Span) -> Result<(usize, Type, bool, bool), String> {
        let (idx, info) = self
            .lookup_binding(name)
            .ok_or_else(|| err(span, &format!("undefined variable '{name}'")))?;
        match info {
            BindingInfo::Value {
                ty,
                mutable,
                is_mut_param,
            } => Ok((idx, *ty, *mutable, *is_mut_param)),
            BindingInfo::Callback { .. } => Err(err(
                span,
                &format!(
                    "scoped callback parameter '{name}' cannot be used as a value; call it or pass it as a callback argument"
                ),
            )),
        }
    }

    pub(super) fn record_var_capture(&mut self, scope_idx: usize, spec: CaptureSpec) {
        for frame in &mut self.capture_frames {
            if scope_idx < frame.scope_boundary {
                if let Some(existing) = frame.vars.iter_mut().find(|c| c.name == spec.name) {
                    existing.is_mut |= spec.is_mut;
                } else {
                    frame.vars.push(spec.clone());
                }
            }
        }
    }

    pub(super) fn record_place_capture(
        &mut self,
        scope_idx: usize,
        place: PlacePath,
        is_mut: bool,
        span: Span,
        label: String,
    ) {
        for frame in &mut self.capture_frames {
            if scope_idx < frame.scope_boundary {
                frame.places.push(PlaceArg {
                    group: 0,
                    is_mut,
                    place: Some(place.clone()),
                    span,
                    label: label.clone(),
                });
                if is_mut
                    && let Some(existing) = frame.vars.iter_mut().find(|c| c.name == place.root) {
                        existing.is_mut = true;
                    }
            }
        }
    }

    pub(super) fn record_place_access(
        &mut self,
        place: &PlacePath,
        is_mut: bool,
        span: Span,
        label: String,
    ) -> Result<(), String> {
        let (scope_idx, ty, _, _) = self.lookup_value_var(&place.root, span)?;
        self.record_var_capture(
            scope_idx,
            CaptureSpec {
                name: place.root.clone(),
                ty: Some(ty),
                callback_sig: None,
                is_mut,
            },
        );
        self.record_place_capture(scope_idx, place.clone(), is_mut, span, label);
        Ok(())
    }

    pub(super) fn insert_var(&mut self, name: String, info: BindingInfo) {
        self.scopes
            .last_mut()
            .expect("at least one scope")
            .insert(name, info);
    }

    pub(super) fn check_block(
        &mut self,
        block: &Block,
        new_scope: bool,
    ) -> Result<(Vec<TypedStmt>, bool), String> {
        if new_scope {
            self.scopes.push(HashMap::new());
        }

        let mut typed = Vec::with_capacity(block.statements.len());
        let mut definitely_returns = false;

        for stmt in &block.statements {
            let sp = stmt_span(stmt);
            let (ts, returns) = self.check_stmt(stmt)?;
            if returns {
                definitely_returns = true;
            }
            if sp.line > 0 {
                typed.push(TypedStmt::Line(sp));
            }
            typed.push(ts);
        }

        if new_scope {
            self.scopes.pop();
        }

        Ok((typed, definitely_returns))
    }

    pub(super) fn check_stmt(&mut self, stmt: &Stmt) -> Result<(TypedStmt, bool), String> {
        match stmt {
            Stmt::Let {
                mutable,
                name,
                ty,
                value,
                span,
            } => {
                let expected = match ty {
                    Some(t) => Some(self.mono.resolve_type_ref(t, self.type_env)?),
                    None => None,
                };
                let typed_val = self.check_expr(value, expected)?;
                if typed_val.ty == Type::Void {
                    return Err(err(*span, "cannot bind a Void expression to a variable"));
                }
                if let Some(exp) = expected
                    && exp != typed_val.ty {
                        return Err(err(
                            *span,
                            &format!(
                                "type mismatch for '{}': expected {}, found {}",
                                name,
                                self.mono.format_type(exp),
                                self.mono.format_type(typed_val.ty)
                            ),
                        ));
                    }
                let var_ty = typed_val.ty;
                if var_ty == Type::Arena {
                    return Err(err(
                        *span,
                        "scoped `Arena` cannot be bound with `let`; use `with arena = Arena.new() { ... }`",
                    ));
                }
                self.insert_var(
                    name.clone(),
                    BindingInfo::Value {
                        ty: var_ty,
                        mutable: *mutable,
                        is_mut_param: false,
                    },
                );
                Ok((
                    TypedStmt::Let {
                        name: name.clone(),
                        ty: var_ty,
                        value: typed_val,
                    },
                    false,
                ))
            }

            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => {
                let place = extract_place(target).ok_or_else(|| {
                    err(
                        *span,
                        "invalid assignment target (expected variable or field path)",
                    )
                })?;
                let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, *span)?;
                if !root_mutable {
                    return Err(err(
                        *span,
                        &format!(
                            "cannot assign to immutable binding '{}' (declare with `mut`)",
                            place.root
                        ),
                    ));
                }
                self.record_place_access(
                    &place,
                    true,
                    target.span,
                    format_place_or_expr(target),
                )?;

                let typed_target = self.check_expr(target, None)?;
                let typed_val = self.check_expr(value, Some(typed_target.ty))?;
                if typed_val.ty != typed_target.ty {
                    return Err(err(
                        *span,
                        &format!(
                            "cannot assign {} to place of type {}",
                            self.mono.format_type(typed_val.ty),
                            self.mono.format_type(typed_target.ty)
                        ),
                    ));
                }

                match op {
                    AssignOp::Assign => {}
                    AssignOp::AddAssign
                    | AssignOp::SubAssign
                    | AssignOp::MulAssign
                    | AssignOp::DivAssign => {
                        if !typed_target.ty.is_numeric() {
                            return Err(err(
                                *span,
                                &format!(
                                    "compound arithmetic assignment requires numeric type, found {}",
                                    self.mono.format_type(typed_target.ty)
                                ),
                            ));
                        }
                    }
                    AssignOp::ModAssign
                    | AssignOp::BitAndAssign
                    | AssignOp::BitOrAssign
                    | AssignOp::BitXorAssign
                    | AssignOp::ShlAssign
                    | AssignOp::ShrAssign => {
                        if !typed_target.ty.is_int() {
                            return Err(err(
                                *span,
                                &format!(
                                    "integer compound assignment requires integer type, found {}",
                                    self.mono.format_type(typed_target.ty)
                                ),
                            ));
                        }
                    }
                }

                Ok((
                    TypedStmt::Assign {
                        target: typed_target,
                        op: *op,
                        value: typed_val,
                    },
                    false,
                ))
            }

            Stmt::Return { value, span } => {
                let target = *self
                    .return_targets
                    .last()
                    .unwrap_or(&ReturnTarget::Fixed(self.sig.return_type));
                match (target, value) {
                    (ReturnTarget::Fixed(Type::Void), None)
                    | (ReturnTarget::Infer(Some(Type::Void)), None) => {
                        Ok((TypedStmt::Return { value: None }, true))
                    }
                    (ReturnTarget::Infer(None), None) => {
                        if let Some(ReturnTarget::Infer(slot)) = self.return_targets.last_mut() {
                            *slot = Some(Type::Void);
                        }
                        Ok((TypedStmt::Return { value: None }, true))
                    }
                    (ReturnTarget::Fixed(Type::Void), Some(_))
                    | (ReturnTarget::Infer(Some(Type::Void)), Some(_)) => {
                        Err(err(*span, "cannot return a value from a Void function"))
                    }
                    (ReturnTarget::Fixed(expected), None)
                    | (ReturnTarget::Infer(Some(expected)), None) => Err(err(
                        *span,
                        &format!(
                            "expected return value of type {}",
                            self.mono.format_type(expected)
                        ),
                    )),
                    (ReturnTarget::Fixed(expected), Some(expr))
                    | (ReturnTarget::Infer(Some(expected)), Some(expr)) => {
                        let typed_val = self.check_expr(expr, Some(expected))?;
                        if typed_val.ty != expected {
                            return Err(err(
                                *span,
                                &format!(
                                    "return type mismatch: expected {}, found {}",
                                    self.mono.format_type(expected),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
                        }
                        Ok((
                            TypedStmt::Return {
                                value: Some(typed_val),
                            },
                            true,
                        ))
                    }
                    (ReturnTarget::Infer(None), Some(expr)) => {
                        let typed_val = self.check_expr(expr, None)?;
                        if let Some(ReturnTarget::Infer(slot)) = self.return_targets.last_mut() {
                            *slot = Some(typed_val.ty);
                        }
                        Ok((
                            TypedStmt::Return {
                                value: Some(typed_val),
                            },
                            true,
                        ))
                    }
                }
            }

            Stmt::If {
                cond,
                then_block,
                else_block,
                span,
            } => {
                let typed_cond = self.check_expr(cond, Some(Type::Bool))?;
                if typed_cond.ty != Type::Bool {
                    return Err(err(
                        *span,
                        &format!(
                            "`if` condition must be Bool, found {}",
                            self.mono.format_type(typed_cond.ty)
                        ),
                    ));
                }

                let (then_body, then_returns) = self.check_block(then_block, true)?;
                let (else_body, else_returns) = match else_block {
                    Some(eb) => {
                        let (body, ret) = self.check_block(eb, true)?;
                        (Some(body), ret)
                    }
                    None => (None, false),
                };

                Ok((
                    TypedStmt::If {
                        cond: typed_cond,
                        then_body,
                        else_body,
                    },
                    then_returns && else_returns,
                ))
            }

            Stmt::IfLet {
                pattern,
                expr,
                then_block,
                else_block,
                span,
            } => {
                let typed_expr = self.check_expr(expr, None)?;
                let effective_pat = if matches!(pattern.kind, PatternKind::Binding { .. }) {
                    match typed_expr.ty {
                        Type::Enum(eid)
                            if self.mono.mono_enums[eid.0].base_name == "Option" =>
                        {
                            Pattern {
                                kind: PatternKind::Variant {
                                    enum_name: None,
                                    type_args: Vec::new(),
                                    variant: "Some".to_string(),
                                    bindings: vec![pattern.clone()],
                                },
                                span: pattern.span,
                            }
                        }
                        Type::Enum(eid)
                            if self.mono.mono_enums[eid.0].base_name == "Result" =>
                        {
                            Pattern {
                                kind: PatternKind::Variant {
                                    enum_name: None,
                                    type_args: Vec::new(),
                                    variant: "Ok".to_string(),
                                    bindings: vec![pattern.clone()],
                                },
                                span: pattern.span,
                            }
                        }
                        other => {
                            return Err(err(
                                *span,
                                &format!(
                                    "`if let` simple binding requires Option or Result, found {}",
                                    self.mono.format_type(other)
                                ),
                            ));
                        }
                    }
                } else {
                    pattern.clone()
                };
                let arms = vec![
                    ast::MatchArm {
                        pattern: effective_pat,
                        guard: None,
                        body: then_block.clone(),
                        span: *span,
                    },
                    ast::MatchArm {
                        pattern: Pattern {
                            kind: PatternKind::Wildcard,
                            span: *span,
                        },
                        guard: None,
                        body: else_block
                            .clone()
                            .unwrap_or(Block { statements: Vec::new() }),
                        span: *span,
                    },
                ];
                self.check_match_with_expr(typed_expr, &arms, *span)
            }

            Stmt::While { cond, body, span } => {
                let typed_cond = self.check_expr(cond, Some(Type::Bool))?;
                if typed_cond.ty != Type::Bool {
                    return Err(err(
                        *span,
                        &format!(
                            "`while` condition must be Bool, found {}",
                            self.mono.format_type(typed_cond.ty)
                        ),
                    ));
                }

                self.loop_depth += 1;
                let (typed_body, _) = self.check_block(body, true)?;
                self.loop_depth -= 1;

                Ok((
                    TypedStmt::While {
                        cond: typed_cond,
                        body: typed_body,
                    },
                    false,
                ))
            }

            Stmt::For {
                mutable,
                var_name,
                iter,
                body,
                span,
            } => {
                if let ExprKind::Range { start, end } = &iter.kind {
                    let typed_start = self.check_expr(start, Some(Type::Int))?;
                    let typed_end = self.check_expr(end, Some(Type::Int))?;
                    if typed_start.ty != Type::Int || typed_end.ty != Type::Int {
                        return Err(err(
                            *span,
                            "`for` range bounds (`start..end`) must have type Int",
                        ));
                    }
                    self.scopes.push(HashMap::new());
                    self.insert_var(
                        var_name.clone(),
                        BindingInfo::Value {
                            ty: Type::Int,
                            mutable: *mutable,
                            is_mut_param: false,
                        },
                    );
                    self.loop_depth += 1;
                    let (typed_body, _) = self.check_block(body, false)?;
                    self.loop_depth -= 1;
                    self.scopes.pop();
                    return Ok((
                        TypedStmt::ForRange {
                            mutable: *mutable,
                            var_name: var_name.clone(),
                            start: typed_start,
                            end: typed_end,
                            body: typed_body,
                        },
                        false,
                    ));
                }

                let typed_iter = self.check_expr(iter, None)?;
                if matches!(typed_iter.ty, Type::Struct(_) | Type::Enum(_))
                    && let Some(sig) = self.mono.find_impl_method(typed_iter.ty, "next", &[], *span)? {
                        let valid_self = matches!(
                            sig.params.as_slice(),
                            [FuncParamSig::Value { mode: ParamMode::Mut, .. }]
                        );
                        if !valid_self {
                            return Err(err(
                                *span,
                                &format!(
                                    "iterator method `{}.next` must take `(mut self)`",
                                    self.mono.format_type(typed_iter.ty)
                                ),
                            ));
                        }
                        let Type::Enum(opt_eid) = sig.return_type else {
                            return Err(err(
                                *span,
                                &format!(
                                    "iterator method `{}.next` must return `Option<T>`, found {}",
                                    self.mono.format_type(typed_iter.ty),
                                    self.mono.format_type(sig.return_type)
                                ),
                            ));
                        };
                        let ed = &self.mono.mono_enums[opt_eid.0];
                        if ed.base_name != "Option" || ed.type_args.len() != 1 {
                            return Err(err(
                                *span,
                                &format!(
                                    "iterator method `{}.next` must return `Option<T>`, found {}",
                                    self.mono.format_type(typed_iter.ty),
                                    ed.display_name
                                ),
                            ));
                        }
                        let elem_ty = ed.type_args[0];
                        self.scopes.push(HashMap::new());
                        self.insert_var(
                            var_name.clone(),
                            BindingInfo::Value {
                                ty: elem_ty,
                                mutable: *mutable,
                                is_mut_param: false,
                            },
                        );
                        self.loop_depth += 1;
                        let (typed_body, _) = self.check_block(body, false)?;
                        self.loop_depth -= 1;
                        self.scopes.pop();
                        return Ok((
                            TypedStmt::ForNext {
                                mutable: *mutable,
                                var_name: var_name.clone(),
                                elem_ty,
                                iter: typed_iter,
                                next_fn_c_name: sig.c_name,
                                opt_enum_id: opt_eid,
                                body: typed_body,
                            },
                            false,
                        ));
                    }

                let elem_ty = match typed_iter.ty {
                    Type::List(lid) => self.mono.mono_lists[lid.0].elem_ty,
                    Type::Pool(pid) => self.mono.mono_pools[pid.0].elem_ty,
                    _ => {
                        return Err(err(
                            *span,
                            &format!(
                                "`for` loop requires List<T>, Pool<T>, range (`a..b`), or an iterator with `next(mut self) Option<T>`, found {}",
                                self.mono.format_type(typed_iter.ty)
                            ),
                        ));
                    }
                };
                if *mutable {
                    let place = extract_place(iter).ok_or_else(|| {
                        err(*span, "`for mut` requires a mutable List or Pool place expression")
                    })?;
                    let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, *span)?;
                    if !root_mutable {
                        return Err(err(
                            *span,
                            &format!(
                                "cannot iterate `for mut` over immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        iter.span,
                        format_place_or_expr(iter),
                    )?;
                }

                self.scopes.push(HashMap::new());
                self.insert_var(
                    var_name.clone(),
                    BindingInfo::Value {
                        ty: elem_ty,
                        mutable: *mutable,
                        is_mut_param: *mutable,
                    },
                );
                self.loop_depth += 1;
                let (typed_body, _) = self.check_block(body, false)?;
                self.loop_depth -= 1;
                self.scopes.pop();

                Ok((
                    TypedStmt::For {
                        mutable: *mutable,
                        var_name: var_name.clone(),
                        elem_ty,
                        iter: typed_iter,
                        body: typed_body,
                    },
                    false,
                ))
            }

            Stmt::Match { expr, arms, span } => self.check_match(expr, arms, *span),

            Stmt::With {
                init,
                var_name,
                is_mut,
                body,
                span,
            } => {
                // Scoped borrow projection: `with [mut] v = container[key_or_handle] { ... }`
                // desugars directly to `container.with(key, fun(v) { ... })` or
                // `container.with_mut(key, fun(mut v) { ... })`, inheriting verified C `restrict`
                // pointers, container aliasing checks, and non-panicking missing/stale handling.
                if let ExprKind::Index { base, index } = &init.kind {
                    let cb_expr = Expr {
                        kind: ExprKind::Callback {
                            params: vec![CallbackParam {
                                mode: if *is_mut { ParamMode::Mut } else { ParamMode::In },
                                name: var_name.clone(),
                                span: *span,
                            }],
                            body: body.clone(),
                        },
                        span: *span,
                    };
                    let desugared = Expr {
                        kind: ExprKind::MethodCall {
                            receiver: base.clone(),
                            receiver_type_args: Vec::new(),
                            method: if *is_mut {
                                "with_mut".to_string()
                            } else {
                                "with".to_string()
                            },
                            type_args: Vec::new(),
                            args: vec![
                                CallArg {
                                    mode: ArgMode::In,
                                    expr: (**index).clone(),
                                    span: index.span,
                                },
                                CallArg {
                                    mode: ArgMode::In,
                                    expr: cb_expr,
                                    span: *span,
                                },
                            ],
                        },
                        span: *span,
                    };
                    let typed_call = self.check_expr(&desugared, None)?;
                    return Ok((TypedStmt::Expr(typed_call), false));
                }

                if *is_mut {
                    return Err(err(
                        *span,
                        "`with` Arena binding does not use `mut`; write `with <name> = Arena.new() { ... }`",
                    ));
                }
                let prev = self.in_with_init;
                self.in_with_init = true;
                let typed_init_res = self.check_expr(init, Some(Type::Arena));
                self.in_with_init = prev;
                let typed_init = typed_init_res?;
                if typed_init.ty != Type::Arena {
                    return Err(err(
                        *span,
                        &format!(
                            "`with` initializer must have type `Arena` (`Arena.new()`), found {}",
                            self.mono.format_type(typed_init.ty)
                        ),
                    ));
                }

                self.scopes.push(HashMap::new());
                self.insert_var(
                    var_name.clone(),
                    BindingInfo::Value {
                        ty: Type::Arena,
                        mutable: false,
                        is_mut_param: false,
                    },
                );
                let (typed_body, definitely_returns) = self.check_block(body, false)?;
                self.scopes.pop();

                Ok((
                    TypedStmt::With {
                        var_name: var_name.clone(),
                        init: typed_init,
                        body: typed_body,
                    },
                    definitely_returns,
                ))
            }

            Stmt::Scope { body, span: _ } => {
                let is_async = self.sig.async_out_ty.is_some();
                self.scope_stack.push(ScopeCheckState {
                    async_mode: is_async,
                    scope_depth: self.scopes.len(),
                    loop_depth: self.loop_depth,
                    spawns: Vec::new(),
                });
                let res = self.check_block(body, false);
                self.scope_stack.pop();
                let (typed_body, definitely_returns) = res?;
                Ok((
                    TypedStmt::Scope {
                        body: typed_body,
                        is_async,
                    },
                    definitely_returns,
                ))
            }

            Stmt::Spawn { body, span } => {
                let (is_async, scope_depth, scope_loop_depth) = {
                    let st = self
                        .scope_stack
                        .last()
                        .ok_or_else(|| err(*span, "`spawn` can only be used inside a `scope` block"))?;
                    (st.async_mode, st.scope_depth, st.loop_depth)
                };
                let boundary = self.scopes.len();
                self.scopes.push(HashMap::new());
                self.capture_frames.push(CaptureFrame {
                    scope_boundary: boundary,
                    vars: Vec::new(),
                    places: Vec::new(),
                });
                self.return_targets.push(ReturnTarget::Fixed(Type::Void));
                let saved_loop = self.loop_depth;
                let saved_unsafe = self.unsafe_depth;
                self.loop_depth = 0;
                self.unsafe_depth = 0;

                let body_res = self.check_block(body, false);

                self.loop_depth = saved_loop;
                self.unsafe_depth = saved_unsafe;
                self.return_targets.pop();
                let frame = self.capture_frames.pop().expect("capture frame");
                self.scopes.pop();

                let (typed_body, _) = body_res?;

                for cap in &frame.vars {
                    let Some(cty) = cap.ty else {
                        return Err(err(
                            *span,
                            &format!(
                                "cannot capture non-escaping callback parameter '{}' inside `spawn`",
                                cap.name
                            ),
                        ));
                    };
                    if !is_async && !self.mono.is_send(cty) {
                        return Err(err(
                            *span,
                            &format!(
                                "cannot capture non-Send value '{}' of type '{}' in sync `spawn`",
                                cap.name,
                                self.mono.format_type(cty)
                            ),
                        ));
                    }
                    if let Ok((cap_scope_idx, _, _, _)) = self.lookup_value_var(&cap.name, *span)
                        && cap_scope_idx >= scope_depth {
                            return Err(err(
                                *span,
                                &format!(
                                    "cannot capture local '{}' declared inside `scope` (declare it before `scope`)",
                                    cap.name
                                ),
                            ));
                        }
                    if saved_loop > scope_loop_depth && cap.is_mut {
                        return Err(err(
                            *span,
                            &format!(
                                "cannot mutably borrow '{}' in `spawn` inside a loop",
                                cap.name
                            ),
                        ));
                    }
                }
                if saved_loop > scope_loop_depth {
                    for p in &frame.places {
                        if p.is_mut {
                            return Err(err(
                                p.span,
                                &format!(
                                    "cannot mutably borrow '{}' in `spawn` inside a loop",
                                    p.label
                                ),
                            ));
                        }
                    }
                }

                if let Some(scope_state) = self.scope_stack.last_mut() {
                    for prev in &scope_state.spawns {
                        for p_new in &frame.places {
                            let Some(pa) = &p_new.place else { continue };
                            for p_prev in &prev.places {
                                if !p_new.is_mut && !p_prev.is_mut {
                                    continue;
                                }
                                let Some(pb) = &p_prev.place else { continue };
                                if places_overlap(pa, pb) {
                                    return Err(err(
                                        p_new.span,
                                        &format!(
                                            "cannot {} '{}' in `spawn`: conflicts with sibling `spawn` {} '{}'",
                                            if p_new.is_mut { "mutably borrow" } else { "borrow" },
                                            p_new.label,
                                            if p_prev.is_mut { "mutable borrow of" } else { "borrow of" },
                                            p_prev.label
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                    scope_state.spawns.push(ScopeSpawnRecord {
                        places: frame.places,
                    });
                }

                Ok((
                    TypedStmt::Spawn {
                        captures: frame.vars,
                        body: typed_body,
                        is_async,
                    },
                    false,
                ))
            }

            Stmt::Unsafe { body, span: _ } => {
                self.unsafe_depth += 1;
                let res = self.check_block(body, true);
                self.unsafe_depth -= 1;
                let (typed_body, definitely_returns) = res?;
                Ok((TypedStmt::Unsafe { body: typed_body }, definitely_returns))
            }

            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    return Err(err(*span, "`break` can only be used inside a loop"));
                }
                Ok((TypedStmt::Break, false))
            }

            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(err(*span, "`continue` can only be used inside a loop"));
                }
                Ok((TypedStmt::Continue, false))
            }

            Stmt::Expr { expr, .. } => {
                let typed_expr = self.check_expr(expr, None)?;
                Ok((TypedStmt::Expr(typed_expr), false))
            }
        }
    }

    pub(super) fn check_match_expr(
        &mut self,
        expr: &Expr,
        arms: &[ast::MatchExprArm],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        if arms.is_empty() {
            return Err(err(span, "`match` expression must have at least one `case` arm"));
        }
        let typed_expr = self.check_expr(expr, None)?;
        let scrutinee_ty = typed_expr.ty;
        if scrutinee_ty == Type::Void {
            return Err(err(span, "cannot `match` on Void"));
        }

        let mut covered_variants = match scrutinee_ty {
            Type::Enum(eid) => vec![false; self.mono.mono_enums[eid.0].variants.len()],
            _ => Vec::new(),
        };
        let mut seen_true = false;
        let mut seen_false = false;
        let mut covered_all = false;

        let mut typed_arms = Vec::with_capacity(arms.len());
        let mut unguarded_pats: Vec<TypedPattern> = Vec::new();
        let mut result_ty: Option<Type> = expected;

        for arm in arms {
            if covered_all {
                return Err(err(arm.span, "unreachable match arm after wildcard/catch-all"));
            }

            self.scopes.push(HashMap::new());
            let typed_pat = self.check_pattern(&arm.pattern, scrutinee_ty)?;
            let typed_guard = match &arm.guard {
                Some(g) => {
                    let tg = self.check_expr(g, Some(Type::Bool))?;
                    if tg.ty != Type::Bool {
                        self.scopes.pop();
                        return Err(err(
                            g.span,
                            &format!(
                                "`match` guard must be Bool, found {}",
                                self.mono.format_type(tg.ty)
                            ),
                        ));
                    }
                    Some(tg)
                }
                None => None,
            };

            if typed_guard.is_none() {
                let mut track = |p: &TypedPattern| -> Result<(), String> {
                    match (p, scrutinee_ty) {
                        (TypedPattern::Wildcard | TypedPattern::Binding { .. }, _) => {
                            covered_all = true;
                        }
                        (TypedPattern::Bool(true), Type::Bool) => {
                            if seen_true {
                                return Err(err(arm.span, "duplicate `true` match arm"));
                            }
                            seen_true = true;
                            if seen_false {
                                covered_all = true;
                            }
                        }
                        (TypedPattern::Bool(false), Type::Bool) => {
                            if seen_false {
                                return Err(err(arm.span, "duplicate `false` match arm"));
                            }
                            seen_false = true;
                            if seen_true {
                                covered_all = true;
                            }
                        }
                        (
                            TypedPattern::Variant {
                                variant_idx,
                                bindings,
                                ..
                            },
                            Type::Enum(_),
                        )
                            if bindings.iter().all(pattern_is_irrefutable) =>
                        {
                            if covered_variants[*variant_idx] {
                                return Err(err(arm.span, "duplicate match arm for enum variant"));
                            }
                            covered_variants[*variant_idx] = true;
                            if covered_variants.iter().all(|&c| c) {
                                covered_all = true;
                            }
                        }
                        _ => {}
                    }
                    Ok(())
                };
                let track_res = if let TypedPattern::Or(alts) = &typed_pat {
                    let mut res = Ok(());
                    for alt in alts {
                        res = track(alt);
                        if res.is_err() {
                            break;
                        }
                    }
                    res
                } else {
                    track(&typed_pat)
                };
                if let Err(e) = track_res {
                    self.scopes.pop();
                    return Err(e);
                }
                unguarded_pats.push(typed_pat.clone());
                if !covered_all
                    && let Type::Enum(eid) = scrutinee_ty
                {
                    for (v_idx, covered) in covered_variants.iter_mut().enumerate() {
                        if !*covered
                            && is_enum_variant_covered(self.mono, eid, v_idx, &unguarded_pats)
                        {
                            *covered = true;
                        }
                    }
                    if covered_variants.iter().all(|&c| c) {
                        covered_all = true;
                    }
                }
            }

            let mut typed_stmts = Vec::with_capacity(arm.stmts.len());
            let mut arm_diverges = false;
            for stmt in &arm.stmts {
                let (ts, stmt_returns) = self.check_stmt(stmt)?;
                if stmt_returns
                    || matches!(stmt, Stmt::Break { .. } | Stmt::Continue { .. })
                {
                    arm_diverges = true;
                }
                typed_stmts.push(ts);
            }

            let arm_val = if let Some(val_expr) = &arm.value {
                let v = self.check_expr(val_expr, result_ty)?;
                if let Some(prev_ty) = result_ty {
                    if v.ty != prev_ty {
                        self.scopes.pop();
                        return Err(err(
                            val_expr.span,
                            &format!(
                                "`match` expression arms have incompatible types: expected {}, found {}",
                                self.mono.format_type(prev_ty),
                                self.mono.format_type(v.ty)
                            ),
                        ));
                    }
                } else {
                    result_ty = Some(v.ty);
                }
                Some(v)
            } else {
                if !arm_diverges {
                    self.scopes.pop();
                    return Err(err(
                        arm.span,
                        "`match` expression arm must end with a value expression or diverge with `return`, `break`, or `continue`",
                    ));
                }
                None
            };
            self.scopes.pop();

            typed_arms.push(TypedMatchExprArm {
                pattern: typed_pat,
                guard: typed_guard,
                stmts: typed_stmts,
                value: arm_val,
            });
        }

        if !covered_all {
            match scrutinee_ty {
                Type::Enum(eid) => {
                    let missing: Vec<&str> = self.mono.mono_enums[eid.0]
                        .variants
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !covered_variants[*i])
                        .map(|(_, v)| v.name.as_str())
                        .collect();
                    return Err(err(
                        span,
                        &format!(
                            "non-exhaustive `match`: missing enum variant(s): {}",
                            missing.join(", ")
                        ),
                    ));
                }
                Type::Bool => {
                    return Err(err(
                        span,
                        "non-exhaustive `match` on Bool: cover both `true` and `false`, or add `case _`",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        "non-exhaustive `match`: add a wildcard `case _` arm",
                    ));
                }
            }
        }

        Ok(TypedExpr {
            ty: result_ty.unwrap_or(Type::Void),
            kind: TypedExprKind::MatchExpr {
                expr: Box::new(typed_expr),
                arms: typed_arms,
            },
        })
    }

    pub(super) fn check_match(
        &mut self,
        expr: &Expr,
        arms: &[ast::MatchArm],
        span: Span,
    ) -> Result<(TypedStmt, bool), String> {
        if arms.is_empty() {
            return Err(err(span, "`match` must have at least one arm"));
        }

        let typed_expr = self.check_expr(expr, None)?;
        self.check_match_with_expr(typed_expr, arms, span)
    }

    pub(super) fn check_match_with_expr(
        &mut self,
        typed_expr: TypedExpr,
        arms: &[ast::MatchArm],
        span: Span,
    ) -> Result<(TypedStmt, bool), String> {
        let scrutinee_ty = typed_expr.ty;
        if scrutinee_ty == Type::Void {
            return Err(err(span, "cannot `match` on Void"));
        }

        let mut covered_variants = match scrutinee_ty {
            Type::Enum(eid) => vec![false; self.mono.mono_enums[eid.0].variants.len()],
            _ => Vec::new(),
        };
        let mut seen_true = false;
        let mut seen_false = false;
        let mut covered_all = false;

        let mut typed_arms = Vec::with_capacity(arms.len());
        let mut unguarded_pats: Vec<TypedPattern> = Vec::new();
        let mut all_arms_return = true;

        for arm in arms {
            if covered_all {
                return Err(err(arm.span, "unreachable match arm after wildcard/catch-all"));
            }

            self.scopes.push(HashMap::new());
            let typed_pat = self.check_pattern(&arm.pattern, scrutinee_ty)?;
            let typed_guard = match &arm.guard {
                Some(g) => {
                    let tg = self.check_expr(g, Some(Type::Bool))?;
                    if tg.ty != Type::Bool {
                        return Err(err(
                            g.span,
                            &format!(
                                "`match` guard must be Bool, found {}",
                                self.mono.format_type(tg.ty)
                            ),
                        ));
                    }
                    Some(tg)
                }
                None => None,
            };

            // Guarded arms are never exhaustively covering.
            if typed_guard.is_none() {
                let mut track = |p: &TypedPattern| -> Result<(), String> {
                    match (p, scrutinee_ty) {
                        (TypedPattern::Wildcard | TypedPattern::Binding { .. }, _) => {
                            covered_all = true;
                        }
                        (TypedPattern::Bool(true), Type::Bool) => {
                            if seen_true {
                                return Err(err(arm.span, "duplicate `true` match arm"));
                            }
                            seen_true = true;
                            if seen_false {
                                covered_all = true;
                            }
                        }
                        (TypedPattern::Bool(false), Type::Bool) => {
                            if seen_false {
                                return Err(err(arm.span, "duplicate `false` match arm"));
                            }
                            seen_false = true;
                            if seen_true {
                                covered_all = true;
                            }
                        }
                        (
                            TypedPattern::Variant {
                                variant_idx,
                                bindings,
                                ..
                            },
                            Type::Enum(_),
                        )
                            if bindings.iter().all(pattern_is_irrefutable) => {
                                if covered_variants[*variant_idx] {
                                    return Err(err(arm.span, "duplicate match arm for enum variant"));
                                }
                                covered_variants[*variant_idx] = true;
                                if covered_variants.iter().all(|&c| c) {
                                    covered_all = true;
                                }
                            }
                        _ => {}
                    }
                    Ok(())
                };
                let track_res = if let TypedPattern::Or(alts) = &typed_pat {
                    let mut res = Ok(());
                    for alt in alts {
                        res = track(alt);
                        if res.is_err() {
                            break;
                        }
                    }
                    res
                } else {
                    track(&typed_pat)
                };
                if let Err(e) = track_res {
                    self.scopes.pop();
                    return Err(e);
                }
                unguarded_pats.push(typed_pat.clone());
                if !covered_all
                    && let Type::Enum(eid) = scrutinee_ty
                {
                    for (v_idx, covered) in covered_variants.iter_mut().enumerate() {
                        if !*covered
                            && is_enum_variant_covered(self.mono, eid, v_idx, &unguarded_pats)
                        {
                            *covered = true;
                        }
                    }
                    if covered_variants.iter().all(|&c| c) {
                        covered_all = true;
                    }
                }
            }

            let (arm_body, arm_returns) = self.check_block(&arm.body, false)?;
            self.scopes.pop();

            if !arm_returns {
                all_arms_return = false;
            }
            typed_arms.push(TypedMatchArm {
                pattern: typed_pat,
                guard: typed_guard,
                body: arm_body,
            });
        }

        if !covered_all {
            match scrutinee_ty {
                Type::Enum(eid) => {
                    let ed = &self.mono.mono_enums[eid.0];
                    let missing: Vec<&str> = ed
                        .variants
                        .iter()
                        .enumerate()
                        .filter(|(idx, _)| !covered_variants[*idx])
                        .map(|(_, v)| v.name.as_str())
                        .collect();
                    return Err(err(
                        span,
                        &format!(
                            "non-exhaustive `match` on '{}': missing variant(s) {}",
                            ed.display_name,
                            missing.join(", ")
                        ),
                    ));
                }
                Type::Bool => {
                    return Err(err(
                        span,
                        "non-exhaustive `match` on Bool: cover both `true` and `false` or add `_`",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!(
                            "non-exhaustive `match` on {}: add a `_` wildcard arm",
                            self.mono.format_type(scrutinee_ty)
                        ),
                    ));
                }
            }
        }

        Ok((
            TypedStmt::Match {
                expr: typed_expr,
                arms: typed_arms,
            },
            all_arms_return,
        ))
    }

    pub(super) fn check_pattern(&mut self, pat: &Pattern, expected: Type) -> Result<TypedPattern, String> {
        match &pat.kind {
            PatternKind::Or(alts) => {
                let mut typed_alts = Vec::with_capacity(alts.len());
                let mut first_bindings: Option<HashMap<String, Type>> = None;
                for alt in alts {
                    self.scopes.push(HashMap::new());
                    let tp = self.check_pattern(alt, expected)?;
                    let alt_scope = self.scopes.pop().unwrap();
                    let mut alt_map = HashMap::new();
                    for (k, info) in alt_scope {
                        if let BindingInfo::Value { ty, .. } = info {
                            alt_map.insert(k, ty);
                        }
                    }
                    if let Some(ref fb) = first_bindings {
                        if fb != &alt_map {
                            return Err(err(
                                alt.span,
                                "all branches of an `|` pattern must bind the same variables with the same types",
                            ));
                        }
                    } else {
                        first_bindings = Some(alt_map);
                    }
                    typed_alts.push(tp);
                }
                if let Some(fb) = first_bindings {
                    for (k, ty) in fb {
                        self.insert_var(
                            k,
                            BindingInfo::Value {
                                ty,
                                mutable: false,
                                is_mut_param: false,
                            },
                        );
                    }
                }
                Ok(TypedPattern::Or(typed_alts))
            }
            PatternKind::Wildcard => Ok(TypedPattern::Wildcard),
            PatternKind::Int(n) => {
                if !expected.is_int() {
                    return Err(err(
                        pat.span,
                        &format!(
                            "integer pattern cannot match {}",
                            self.mono.format_type(expected)
                        ),
                    ));
                }
                let fits = match expected {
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
                        pat.span,
                        &format!(
                            "integer pattern {} is out of range for {}",
                            n,
                            self.mono.format_type(expected)
                        ),
                    ));
                }
                Ok(TypedPattern::Int(*n))
            }
            PatternKind::Bool(b) => {
                if expected != Type::Bool {
                    return Err(err(
                        pat.span,
                        &format!(
                            "boolean pattern cannot match {}",
                            self.mono.format_type(expected)
                        ),
                    ));
                }
                Ok(TypedPattern::Bool(*b))
            }
            PatternKind::String(s) => {
                if expected != Type::String {
                    return Err(err(
                        pat.span,
                        &format!(
                            "string pattern cannot match {}",
                            self.mono.format_type(expected)
                        ),
                    ));
                }
                Ok(TypedPattern::String(s.clone()))
            }
            PatternKind::Binding { mutable, name } => {
                // Allow shorthand unit enum variants like `None` or `Active` when matching an enum.
                if !*mutable
                    && let Type::Enum(eid) = expected
                        && let Some((v_idx, v)) = self.mono.mono_enums[eid.0]
                            .variants
                            .iter()
                            .enumerate()
                            .find(|(_, v)| v.name == *name)
                        {
                            if !v.fields.is_empty() {
                                return Err(err(
                                    pat.span,
                                    &format!(
                                        "variant '{}' expects {} field pattern(s)",
                                        v.name,
                                        v.fields.len()
                                    ),
                                ));
                            }
                            return Ok(TypedPattern::Variant {
                                enum_id: eid,
                                variant_idx: v_idx,
                                bindings: Vec::new(),
                            });
                        }
                self.insert_var(
                    name.clone(),
                    BindingInfo::Value {
                        ty: expected,
                        mutable: *mutable,
                        is_mut_param: false,
                    },
                );
                Ok(TypedPattern::Binding {
                    name: name.clone(),
                    ty: expected,
                })
            }
            PatternKind::Variant {
                enum_name,
                type_args,
                variant,
                bindings,
            } => {
                let Type::Enum(eid) = expected else {
                    return Err(err(
                        pat.span,
                        &format!(
                            "enum variant pattern cannot match non-enum type {}",
                            self.mono.format_type(expected)
                        ),
                    ));
                };

                if let Some(en) = enum_name {
                    let expected_raw = self
                        .mono
                        .enum_cache
                        .iter()
                        .find_map(|((n, _), &id)| (id == eid).then_some(n.as_str()))
                        .expect("enum in cache");
                    if en != expected_raw {
                        return Err(err(
                            pat.span,
                            &format!(
                                "mismatched enum in pattern: expected {}, found '{en}'",
                                self.mono.mono_enums[eid.0].display_name
                            ),
                        ));
                    }
                    if !type_args.is_empty() {
                        let mut resolved = Vec::with_capacity(type_args.len());
                        for ta in type_args {
                            resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
                        }
                        let explicit_eid = self.mono.instantiate_enum(en, &resolved, pat.span)?;
                        if explicit_eid != eid {
                            return Err(err(
                                pat.span,
                                &format!(
                                    "mismatched type arguments in pattern: expected {}",
                                    self.mono.mono_enums[eid.0].display_name
                                ),
                            ));
                        }
                    }
                }

                let (v_idx, field_types) = {
                    let ed = &self.mono.mono_enums[eid.0];
                    ed.variants
                        .iter()
                        .enumerate()
                        .find(|(_, v)| v.name == *variant)
                        .map(|(idx, v)| (idx, v.fields.clone()))
                        .ok_or_else(|| {
                            err(
                                pat.span,
                                &format!("enum '{}' has no variant '{variant}'", ed.display_name),
                            )
                        })?
                };

                if bindings.len() != field_types.len() {
                    return Err(err(
                        pat.span,
                        &format!(
                            "variant '{variant}' has {} field(s), pattern has {}",
                            field_types.len(),
                            bindings.len()
                        ),
                    ));
                }

                let mut typed_bindings = Vec::with_capacity(bindings.len());
                for (sub_pat, field_ty) in bindings.iter().zip(field_types.iter()) {
                    typed_bindings.push(self.check_pattern(sub_pat, *field_ty)?);
                }

                Ok(TypedPattern::Variant {
                    enum_id: eid,
                    variant_idx: v_idx,
                    bindings: typed_bindings,
                })
            }
        }
    }
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::If { span, .. }
        | Stmt::IfLet { span, .. }
        | Stmt::While { span, .. }
        | Stmt::For { span, .. }
        | Stmt::Match { span, .. }
        | Stmt::With { span, .. }
        | Stmt::Scope { span, .. }
        | Stmt::Spawn { span, .. }
        | Stmt::Unsafe { span, .. }
        | Stmt::Break { span }
        | Stmt::Continue { span }
        | Stmt::Expr { span, .. } => *span,
    }
}


fn flatten_or_patterns<'p>(pat: &'p TypedPattern, out: &mut Vec<&'p TypedPattern>) {
    match pat {
        TypedPattern::Or(alts) => {
            for alt in alts {
                flatten_or_patterns(alt, out);
            }
        }
        other => out.push(other),
    }
}

fn is_matrix_exhaustive(mono: &MonoCtx<'_>, tys: &[Type], rows: &[Vec<TypedPattern>]) -> bool {
    if rows.is_empty() {
        return false;
    }
    if tys.is_empty() {
        return true;
    }

    let mut expanded: Vec<Vec<TypedPattern>> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut col0 = Vec::new();
        flatten_or_patterns(&row[0], &mut col0);
        for p0 in col0 {
            let mut new_row = Vec::with_capacity(row.len());
            new_row.push(p0.clone());
            new_row.extend_from_slice(&row[1..]);
            expanded.push(new_row);
        }
    }

    let head_ty = tys[0];
    let rest_tys = &tys[1..];

    match head_ty {
        Type::Bool => {
            for b in [true, false] {
                let mut sub_rows = Vec::new();
                for row in &expanded {
                    match &row[0] {
                        TypedPattern::Wildcard | TypedPattern::Binding { .. } => {
                            sub_rows.push(row[1..].to_vec());
                        }
                        TypedPattern::Bool(v) if *v == b => {
                            sub_rows.push(row[1..].to_vec());
                        }
                        _ => {}
                    }
                }
                if !is_matrix_exhaustive(mono, rest_tys, &sub_rows) {
                    return false;
                }
            }
            true
        }
        Type::Enum(eid) => {
            let variants = &mono.mono_enums[eid.0].variants;
            for (v_idx, var) in variants.iter().enumerate() {
                let mut sub_tys = Vec::with_capacity(var.fields.len() + rest_tys.len());
                sub_tys.extend_from_slice(&var.fields);
                sub_tys.extend_from_slice(rest_tys);

                let mut sub_rows = Vec::new();
                for row in &expanded {
                    match &row[0] {
                        TypedPattern::Wildcard | TypedPattern::Binding { .. } => {
                            let mut nr = vec![TypedPattern::Wildcard; var.fields.len()];
                            nr.extend_from_slice(&row[1..]);
                            sub_rows.push(nr);
                        }
                        TypedPattern::Variant {
                            variant_idx,
                            bindings,
                            ..
                        } if *variant_idx == v_idx => {
                            let mut nr = Vec::with_capacity(bindings.len() + rest_tys.len());
                            nr.extend_from_slice(bindings);
                            nr.extend_from_slice(&row[1..]);
                            sub_rows.push(nr);
                        }
                        _ => {}
                    }
                }
                if !is_matrix_exhaustive(mono, &sub_tys, &sub_rows) {
                    return false;
                }
            }
            true
        }
        _ => {
            let mut default_rows = Vec::new();
            for row in &expanded {
                if matches!(row[0], TypedPattern::Wildcard | TypedPattern::Binding { .. }) {
                    default_rows.push(row[1..].to_vec());
                }
            }
            is_matrix_exhaustive(mono, rest_tys, &default_rows)
        }
    }
}

fn is_enum_variant_covered(
    mono: &MonoCtx<'_>,
    eid: EnumId,
    target_v_idx: usize,
    unguarded_pats: &[TypedPattern],
) -> bool {
    let field_tys = &mono.mono_enums[eid.0].variants[target_v_idx].fields;
    let mut rows: Vec<Vec<TypedPattern>> = Vec::new();
    for pat in unguarded_pats {
        let mut flat = Vec::new();
        flatten_or_patterns(pat, &mut flat);
        for p in flat {
            match p {
                TypedPattern::Wildcard | TypedPattern::Binding { .. } => return true,
                TypedPattern::Variant {
                    variant_idx,
                    bindings,
                    ..
                } if *variant_idx == target_v_idx => {
                    rows.push(bindings.clone());
                }
                _ => {}
            }
        }
    }
    if field_tys.is_empty() {
        !rows.is_empty()
    } else {
        is_matrix_exhaustive(mono, field_tys, &rows)
    }
}
