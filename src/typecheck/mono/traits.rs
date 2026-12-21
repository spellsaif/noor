use super::*;

impl<'a> MonoCtx<'a> {
    pub(in crate::typecheck) fn check_generic_bounds(
        &mut self,
        params: &[GenericParam],
        args: &[Type],
        span: Span,
    ) -> Result<(), String> {
        for (gp, &ty) in params.iter().zip(args.iter()) {
            for bound in &gp.bounds {
                match bound.as_str() {
                    "Send" => {
                        if !self.is_send(ty) {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not satisfy `Send` bound for generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                    "Copy" => {
                        if !ty.is_copy() {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not satisfy `Copy` bound for generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                    "TrivialDrop" => {
                        if !self.is_trivial_drop(ty, span)? {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not satisfy `TrivialDrop` bound for generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                    "Eq" => {
                        if !self.is_eq_type(ty) {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not satisfy `Eq` bound for generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                    "Clone" => {
                        if !self.is_clone_type(ty) {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not satisfy `Clone` bound for generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                    trait_name => {
                        if !self.type_implements_trait(ty, trait_name, span)? {
                            return Err(err(
                                span,
                                &format!(
                                    "type {} does not implement trait '{trait_name}' required by generic parameter '{}'",
                                    self.format_type(ty),
                                    gp.name
                                ),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(in crate::typecheck) fn is_eq_type(&self, ty: Type) -> bool {
        match ty {
            _ if ty.is_numeric() => true,
            Type::Bool | Type::String | Type::Span | Type::Ptr | Type::Handle(_) => true,
            Type::Struct(sid) => self.mono_structs[sid.0].fields.iter().all(|f| self.is_eq_type(f.ty)),
            _ => false,
        }
    }

    pub(in crate::typecheck) fn is_clone_type(&self, ty: Type) -> bool {
        match ty {
            Type::File | Type::AtomicInt | Type::AtomicBool | Type::Mutex(_) | Type::RwLock(_) | Type::Thread(_) | Type::Arena => false,
            Type::Struct(sid) => self.mono_structs[sid.0].fields.iter().all(|f| self.is_clone_type(f.ty)),
            Type::Enum(eid) => self.mono_enums[eid.0]
                .variants
                .iter()
                .all(|v| v.fields.iter().all(|&f| self.is_clone_type(f))),
            _ => true,
        }
    }

    pub(in crate::typecheck) fn type_implements_trait(
        &mut self,
        target_ty: Type,
        trait_name: &str,
        span: Span,
    ) -> Result<bool, String> {
        let Some(impls) = self.trait_impls.get(trait_name) else {
            return Ok(false);
        };
        let (is_struct, raw_name, target_type_args) = match target_ty {
            Type::Struct(sid) => {
                let Some((n, a)) = self
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == sid).then(|| (n.clone(), a.clone())))
                else {
                    return Ok(false);
                };
                (true, n, a)
            }
            Type::Enum(eid) => {
                let Some((n, a)) = self
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                else {
                    return Ok(false);
                };
                (false, n, a)
            }
            _ => return Ok(false),
        };

        let candidates: Vec<&ImplBlock> = impls.to_vec();
        for imp in candidates {
            let Some((imp_target_name, imp_target_args)) = imp.target.as_named() else {
                continue;
            };
            let target_matches = if is_struct {
                self.struct_defs.contains_key(imp_target_name) && imp_target_name == raw_name
            } else {
                self.enum_defs.contains_key(imp_target_name) && imp_target_name == raw_name
            };
            if !target_matches {
                continue;
            }
            let impl_param_names: HashSet<&str> =
                imp.generic_params.iter().map(|p| p.name.as_str()).collect();
            let mut env = HashMap::new();
            if self.match_target_type_args(imp_target_args, &target_type_args, &impl_param_names, &mut env)
                && env.len() == impl_param_names.len()
            {
                let imp_args: Vec<Type> = imp
                    .generic_params
                    .iter()
                    .map(|gp| *env.get(&gp.name).expect("matched impl generic param"))
                    .collect();
                if self.check_generic_bounds(&imp.generic_params, &imp_args, span).is_ok() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(in crate::typecheck) fn instantiate_enum(
        &mut self,
        name: &str,
        args: &[Type],
        span: Span,
    ) -> Result<EnumId, String> {
        if args.contains(&Type::Arena) {
            return Err(err(span, "scoped `Arena` cannot be used as an enum generic argument"));
        }
        let key = (name.to_string(), args.to_vec());
        if let Some(&id) = self.enum_cache.get(&key) {
            return Ok(id);
        }

        let def = self
            .enum_defs
            .get(name)
            .ok_or_else(|| err(span, &format!("unknown enum '{name}'")))?
            .clone();

        if args.len() != def.generic_params.len() {
            return Err(err(
                span,
                &format!(
                    "enum '{name}' expects {} type argument(s), found {}",
                    def.generic_params.len(),
                    args.len()
                ),
            ));
        }
        self.check_generic_bounds(&def.generic_params, args, span)?;

        if self.depth >= 64 {
            return Err(err(span, "monomorphization depth limit exceeded"));
        }

        let id = EnumId(self.mono_enums.len());
        let c_name = format!("{name}{}", self.mangle_suffix(args));
        let display_name = self.display_with_args(name, args);
        self.mono_enums.push(MonoEnumDef {
            id,
            base_name: name.to_string(),
            type_args: args.to_vec(),
            c_name,
            display_name,
            variants: Vec::new(),
            drop_fn: None,
            needs_drop: false,
        });
        self.enum_cache.insert(key, id);

        let type_env: HashMap<String, Type> = def
            .generic_params
            .iter()
            .zip(args.iter())
            .map(|(p, t)| (p.name.clone(), *t))
            .collect();

        self.depth += 1;
        let mut variants = Vec::with_capacity(def.variants.len());
        for v in &def.variants {
            let mut v_fields = Vec::with_capacity(v.fields.len());
            for ty_ref in &v.fields {
                v_fields.push(self.resolve_type_ref(ty_ref, &type_env)?);
            }
            variants.push(MonoVariantDef {
                name: v.name.clone(),
                fields: v_fields,
            });
        }
        self.depth -= 1;

        self.mono_enums[id.0].variants = variants;
        Ok(id)
    }

    pub(in crate::typecheck) fn attach_module_file(&self, sym_name: &str, e: String) -> String {
        if e.starts_with("line ")
            && let Some(rest) = sym_name.strip_prefix("__noor_m")
            && let Some((idx_str, _)) = rest.split_once('_')
            && let Ok(mod_idx) = idx_str.parse::<usize>()
            && let Some(file_label) = self.module_files.get(mod_idx)
        {
            return format!("{file_label}: {e}");
        }
        e
    }

    pub(in crate::typecheck) fn instantiate_function(
        &mut self,
        name: &str,
        args: &[Type],
        span: Span,
    ) -> Result<FuncSig, String> {
        let key = (name.to_string(), args.to_vec());
        if let Some(sig) = self.func_cache.get(&key) {
            return Ok(sig.clone());
        }

        let func = *self
            .func_defs
            .get(name)
            .ok_or_else(|| err(span, &format!("undefined function '{name}'")))?;

        if args.len() != func.generic_params.len() {
            return Err(err(
                span,
                &format!(
                    "function '{name}' expects {} type argument(s), found {}",
                    func.generic_params.len(),
                    args.len()
                ),
            ));
        }
        self.check_generic_bounds(&func.generic_params, args, span)?;

        if self.depth >= 64 {
            return Err(err(span, "monomorphization depth limit exceeded"));
        }

        let type_env: HashMap<String, Type> = func
            .generic_params
            .iter()
            .zip(args.iter())
            .map(|(p, t)| (p.name.clone(), *t))
            .collect();

        let c_name = format!("noor_{name}{}", self.mangle_suffix(args));
        let sig = self.build_func_sig(func, None, c_name, &type_env)?;
        self.func_cache.insert(key, sig.clone());

        self.depth += 1;
        let body_res = FuncChecker::check_function(self, func, &sig, &type_env);
        self.depth -= 1;
        let body = body_res.map_err(|e| self.attach_module_file(&func.name, e))?;

        self.mono_functions.push(TypedFunction {
            name: func.name.clone(),
            c_name: sig.c_name.clone(),
            is_async: sig.is_async,
            future_id: sig.future_id,
            params: sig
                .params
                .iter()
                .map(|p| match p {
                    FuncParamSig::Value { mode, name, ty } => TypedParam::Value {
                        mode: *mode,
                        name: name.clone(),
                        ty: *ty,
                    },
                    FuncParamSig::Callback { name, sig } => TypedParam::Callback {
                        name: name.clone(),
                        sig: sig.clone(),
                    },
                })
                .collect(),
            return_type: sig.return_type,
            body,
        });

        Ok(sig)
    }

    pub(in crate::typecheck) fn find_impl_method(
        &mut self,
        target_ty: Type,
        method_name: &str,
        method_type_args: &[Type],
        span: Span,
    ) -> Result<Option<FuncSig>, String> {
        let (target_key, impl_key, base_name, target_type_args) = match target_ty {
            Type::Struct(sid) => {
                let s = &self.mono_structs[sid.0];
                let raw_name = self
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == sid).then(|| (n.clone(), a.clone())))
                    .expect("struct in cache");
                (
                    TargetTypeKey::Struct(sid),
                    ImplTargetKey::Struct(raw_name.0.clone()),
                    s.c_name.clone(),
                    raw_name.1,
                )
            }
            Type::Enum(eid) => {
                let e = &self.mono_enums[eid.0];
                let raw_name = self
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                    .expect("enum in cache");
                (
                    TargetTypeKey::Enum(eid),
                    ImplTargetKey::Enum(raw_name.0.clone()),
                    e.c_name.clone(),
                    raw_name.1,
                )
            }
            _ => return Ok(None),
        };

        let cache_key = (target_key, method_name.to_string(), method_type_args.to_vec());
        if let Some(sig) = self.method_cache.get(&cache_key) {
            return Ok(Some(sig.clone()));
        }

        let Some(entries) = self.impl_entries.get(&(impl_key, method_name.to_string())) else {
            return Ok(None);
        };

        // Match concrete impls first, then generic impls.
        let mut matched: Option<(&ImplBlock, &Function, HashMap<String, Type>)> = None;
        for entry in entries {
            let impl_param_names: HashSet<&str> = entry
                .impl_block
                .generic_params
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            let mut env = HashMap::new();
            let target_args = entry
                .impl_block
                .target
                .as_named()
                .map(|(_, a)| a)
                .unwrap_or(&[]);
            if self.match_target_type_args(
                target_args,
                &target_type_args,
                &impl_param_names,
                &mut env,
            ) && env.len() == impl_param_names.len()
            {
                let is_concrete = entry.impl_block.generic_params.is_empty();
                if matched.is_none() || is_concrete {
                    matched = Some((entry.impl_block, entry.method, env));
                    if is_concrete {
                        break;
                    }
                }
            }
        }

        let Some((imp, method, mut type_env)) = matched else {
            return Ok(None);
        };

        let imp_args: Vec<Type> = imp
            .generic_params
            .iter()
            .map(|gp| *type_env.get(&gp.name).expect("bound impl generic param"))
            .collect();
        self.check_generic_bounds(&imp.generic_params, &imp_args, span)?;

        if method_type_args.len() != method.generic_params.len() {
            return Err(err(
                span,
                &format!(
                    "method '{base_name}.{method_name}' expects {} type argument(s), found {}",
                    method.generic_params.len(),
                    method_type_args.len()
                ),
            ));
        }
        self.check_generic_bounds(&method.generic_params, method_type_args, span)?;

        for (gp, ty) in method.generic_params.iter().zip(method_type_args.iter()) {
            if type_env.contains_key(&gp.name) {
                return Err(err(
                    gp.span,
                    &format!("method generic parameter '{}' shadows impl parameter", gp.name),
                ));
            }
            type_env.insert(gp.name.clone(), *ty);
        }

        if self.depth >= 64 {
            return Err(err(span, "monomorphization depth limit exceeded"));
        }

        let c_name = format!(
            "noor_impl_{base_name}_{method_name}{}",
            self.mangle_suffix(method_type_args)
        );
        let sig = self.build_func_sig(method, Some(target_ty), c_name, &type_env)?;
        self.method_cache.insert(cache_key, sig.clone());

        self.depth += 1;
        let body = FuncChecker::check_function(self, method, &sig, &type_env)?;
        self.depth -= 1;

        self.mono_functions.push(TypedFunction {
            name: method.name.clone(),
            c_name: sig.c_name.clone(),
            is_async: sig.is_async,
            future_id: sig.future_id,
            params: sig
                .params
                .iter()
                .map(|p| match p {
                    FuncParamSig::Value { mode, name, ty } => TypedParam::Value {
                        mode: *mode,
                        name: name.clone(),
                        ty: *ty,
                    },
                    FuncParamSig::Callback { name, sig } => TypedParam::Callback {
                        name: name.clone(),
                        sig: sig.clone(),
                    },
                })
                .collect(),
            return_type: sig.return_type,
            body,
        });

        Ok(Some(sig))
    }

    pub(in crate::typecheck) fn match_target_type_args(
        &mut self,
        pattern_args: &[TypeRef],
        concrete_args: &[Type],
        impl_params: &HashSet<&str>,
        env: &mut HashMap<String, Type>,
    ) -> bool {
        if pattern_args.len() != concrete_args.len() {
            return false;
        }
        for (pat, &conc) in pattern_args.iter().zip(concrete_args.iter()) {
            if let Some((pat_name, pat_args)) = pat.as_named()
                && impl_params.contains(pat_name) && pat_args.is_empty() {
                    if let Some(&prev) = env.get(pat_name) {
                        if prev != conc {
                            return false;
                        }
                    } else {
                        env.insert(pat_name.to_string(), conc);
                    }
                    continue;
                }
            let Ok(resolved) = self.resolve_type_ref(pat, env) else {
                return false;
            };
            if resolved != conc {
                return false;
            }
        }
        true
    }

    pub(in crate::typecheck) fn build_func_sig(
        &mut self,
        func: &Function,
        impl_target: Option<Type>,
        c_name: String,
        type_env: &HashMap<String, Type>,
    ) -> Result<FuncSig, String> {
        let mut seen_params = HashSet::new();
        let mut has_self = false;
        let mut self_mode = None;
        let mut params = Vec::new();

        for (idx, p) in func.params.iter().enumerate() {
            if !seen_params.insert(p.name.as_str()) {
                return Err(err(
                    p.span,
                    &format!("duplicate parameter '{}' in function '{}'", p.name, func.name),
                ));
            }

            if p.is_self {
                let Some(target_ty) = impl_target else {
                    return Err(err(
                        p.span,
                        "`self` parameter is only valid inside an `impl` block",
                    ));
                };
                if idx != 0 {
                    return Err(err(p.span, "`self` must be the first parameter"));
                }
                has_self = true;
                self_mode = Some(p.mode);
                params.push(FuncParamSig::Value {
                    mode: p.mode,
                    name: "self".to_string(),
                    ty: target_ty,
                });
            } else {
                let ty_ref = p.ty.as_ref().ok_or_else(|| {
                    err(
                        p.span,
                        &format!("parameter '{}' requires a type annotation", p.name),
                    )
                })?;
                match &ty_ref.kind {
                    TypeRefKind::Callback {
                        params: cb_params_spec,
                        return_type: cb_ret_opt,
                    } => {
                        if p.mode != ParamMode::In {
                            return Err(err(
                                p.span,
                                "callback parameters cannot use `mut` or `move`; mark parameter mutability inside `fun(...)` instead",
                            ));
                        }
                        let mut cb_params = Vec::with_capacity(cb_params_spec.len());
                        for cp in cb_params_spec {
                            let cty = self.resolve_type_ref(&cp.ty, type_env)?;
                            cb_params.push(CallbackParamSig {
                                mode: cp.mode,
                                ty: cty,
                            });
                        }
                        let cb_ret = match cb_ret_opt {
                            Some(r) => {
                                let resolved = self.resolve_type_ref(r, type_env)?;
                                if resolved == Type::Arena {
                                    return Err(err(r.span, "callbacks cannot return scoped `Arena`"));
                                }
                                resolved
                            }
                            None => Type::Void,
                        };
                        params.push(FuncParamSig::Callback {
                            name: p.name.clone(),
                            sig: CallbackSig {
                                params: cb_params,
                                return_type: cb_ret,
                            },
                        });
                    }
                    TypeRefKind::DynTrait { name, args } => {
                        if p.mode == ParamMode::Move {
                            return Err(err(
                                p.span,
                                "non-escaping `dyn` trait parameters only support `in` or `mut`; use `Box<dyn ...>` for `move`",
                            ));
                        }
                        let dyn_id = self.instantiate_dyn_trait(name, args, ty_ref.span)?;
                        params.push(FuncParamSig::Value {
                            mode: p.mode,
                            name: p.name.clone(),
                            ty: Type::DynTrait(dyn_id),
                        });
                    }
                    TypeRefKind::Named { .. } => {
                        let ty = self.resolve_type_ref(ty_ref, type_env)?;
                        if ty == Type::Arena && p.mode != ParamMode::In {
                            return Err(err(
                                p.span,
                                "scoped `Arena` parameters can only use `in` mode, not `mut` or `move`",
                            ));
                        }
                        params.push(FuncParamSig::Value {
                            mode: p.mode,
                            name: p.name.clone(),
                            ty,
                        });
                    }
                }
            }
        }

        let return_type = match &func.return_type {
            Some(t) => {
                let r = self.resolve_type_ref(t, type_env)?;
                if r == Type::Arena {
                    return Err(err(
                        t.span,
                        "functions cannot return scoped `Arena`",
                    ));
                }
                r
            }
            None => Type::Void,
        };

        let mut future_id = None;
        let mut async_out_ty = None;
        let final_return_type = if func.is_async {
            for p in &params {
                match p {
                    FuncParamSig::Callback { name, .. } => {
                        return Err(err(
                            func.span,
                            &format!("task fun cannot take scoped callback parameter '{name}'"),
                        ));
                    }
                    FuncParamSig::Value { mode, name, ty } => {
                        if *mode == ParamMode::Mut || (*mode == ParamMode::In && !ty.is_copy()) {
                            return Err(err(
                                func.span,
                                &format!(
                                    "task fun parameter '{name}' cannot be borrowed across `wait` (use 'move' or a Copy type)"
                                ),
                            ));
                        }
                    }
                }
            }
            let fid = FutureId(self.mono_futures.len());
            let fut_c = format!("Async_{c_name}");
            let disp = format!("Task<{}>", self.format_type(return_type));
            self.mono_futures.push(MonoFutureDef {
                id: fid,
                c_name: fut_c,
                display_name: disp,
                out_ty: return_type,
                kind: FutureKind::User,
            });
            future_id = Some(fid);
            async_out_ty = Some(return_type);
            Type::Future(fid)
        } else {
            return_type
        };

        Ok(FuncSig {
            c_name,
            has_self,
            self_mode,
            params,
            return_type: final_return_type,
            is_async: func.is_async,
            future_id,
            async_out_ty,
        })
    }

}
