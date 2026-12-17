use std::collections::{HashMap, HashSet};

mod expr;
mod methods;
mod mono;
mod stmt;

use mono::*;
use stmt::*;

use crate::ast::{
    self, ArgMode, AssignOp, BinaryOp, Block, EnumDef, Expr, ExprKind, Function, GenericParam,
    ImplBlock, ParamMode, Pattern, PatternKind, Program, Span, Stmt, StructDef, TraitDef, TypeRef,
    TypeRefKind, UnaryOp, VariantDef,
};


mod typed_ir;
pub use typed_ir::*;


#[derive(Clone)]
pub(super) struct FuncSig {
    c_name: String,
    has_self: bool,
    self_mode: Option<ParamMode>,
    params: Vec<FuncParamSig>,
    return_type: Type,
    is_async: bool,
    future_id: Option<FutureId>,
    async_out_ty: Option<Type>,
}

#[derive(Clone)]
pub(super) enum BindingInfo {
    Value {
        ty: Type,
        mutable: bool,
        is_mut_param: bool,
    },
    Callback {
        sig: CallbackSig,
    },
}

pub(super) struct CaptureFrame {
    scope_boundary: usize,
    vars: Vec<CaptureSpec>,
    places: Vec<PlaceArg>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum PlaceSegment {
    Field(String),
    Index,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct PlacePath {
    root: String,
    segments: Vec<PlaceSegment>,
}

pub(super) struct PlaceArg {
    group: usize,
    is_mut: bool,
    place: Option<PlacePath>,
    span: Span,
    label: String,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum ImplTargetKey {
    Struct(String),
    Enum(String),
}

pub(super) struct ImplEntry<'a> {
    impl_block: &'a ImplBlock,
    method: &'a Function,
}

pub fn check(program: &Program) -> Result<TypedProgram, String> {
    if let Some(first) = program.imports.first() {
        return Err(err(
            first.span,
            &format!(
                "unresolved `import \"{}\"`; compile from a file path so module imports can be loaded",
                first.path
            ),
        ));
    }

    let mut trait_defs: HashMap<String, &TraitDef> = HashMap::new();
    let mut struct_defs: HashMap<String, StructDef> = HashMap::new();
    let mut enum_defs: HashMap<String, EnumDef> = HashMap::new();
    let mut func_defs: HashMap<String, &Function> = HashMap::new();
    let mut extern_funcs: HashMap<String, TypedExternFunc> = HashMap::new();
    let mut typed_externs: Vec<TypedExternFunc> = Vec::new();

    for t in &program.traits {
        if is_builtin_constraint(&t.name) || is_reserved_type(&t.name) {
            return Err(err(
                t.span,
                &format!("cannot define trait with reserved name '{}'", t.name),
            ));
        }
        if trait_defs.contains_key(&t.name) {
            return Err(err(
                t.span,
                &format!("duplicate trait definition '{}'", t.name),
            ));
        }
        let mut seen_methods = HashSet::new();
        for m in &t.methods {
            if !seen_methods.insert(m.name.as_str()) {
                return Err(err(
                    m.span,
                    &format!("duplicate method '{}' in trait '{}'", m.name, t.name),
                ));
            }
        }
        trait_defs.insert(t.name.clone(), t);
    }

    // Pre-register built-in Option<T> and Result<T, E> enums (user definitions override if provided).
    for builtin in builtin_enums() {
        enum_defs.insert(builtin.name.clone(), builtin);
    }

    for s in &program.structs {
        if is_reserved_type(&s.name) {
            return Err(err(
                s.span,
                &format!("cannot define struct with reserved primitive name '{}'", s.name),
            ));
        }
        if struct_defs.contains_key(&s.name) || enum_defs.contains_key(&s.name) {
            return Err(err(
                s.span,
                &format!("duplicate type definition '{}'", s.name),
            ));
        }
        validate_generic_params(&s.generic_params)?;
        let mut seen_fields = HashSet::new();
        for f in &s.fields {
            if !seen_fields.insert(f.name.as_str()) {
                return Err(err(
                    f.span,
                    &format!("duplicate field '{}' in struct '{}'", f.name, s.name),
                ));
            }
            reject_non_field_type_ref(&f.ty)?;
        }
        struct_defs.insert(s.name.clone(), s.clone());
    }

    for e in &program.enums {
        if is_reserved_type(&e.name) {
            return Err(err(
                e.span,
                &format!("cannot define enum with reserved primitive name '{}'", e.name),
            ));
        }
        if struct_defs.contains_key(&e.name) {
            return Err(err(
                e.span,
                &format!("duplicate type definition '{}'", e.name),
            ));
        }
        // Allow user-defined Option/Result to replace the built-in if explicitly declared once,
        // while rejecting duplicate user enum declarations.
        if program.enums.iter().filter(|other| other.name == e.name).count() > 1 {
            return Err(err(
                e.span,
                &format!("duplicate enum definition '{}'", e.name),
            ));
        }
        validate_generic_params(&e.generic_params)?;
        let mut seen_variants = HashSet::new();
        for v in &e.variants {
            if !seen_variants.insert(v.name.as_str()) {
                return Err(err(
                    v.span,
                    &format!("duplicate variant '{}' in enum '{}'", v.name, e.name),
                ));
            }
            for f_ty in &v.fields {
                reject_non_field_type_ref(f_ty)?;
            }
        }
        enum_defs.insert(e.name.clone(), e.clone());
    }

    for f in &program.functions {
        if matches!(
            f.name.as_str(),
            "println" | "read_file" | "write_file" | "read_line" | "args"
        ) {
            return Err(err(
                f.span,
                &format!("'{}' is a built-in function and cannot be redefined", f.name),
            ));
        }
        if func_defs.contains_key(&f.name) {
            return Err(err(
                f.span,
                &format!("duplicate function definition '{}'", f.name),
            ));
        }
        validate_generic_params(&f.generic_params)?;
        func_defs.insert(f.name.clone(), f);
    }

    for ext in &program.externs {
        if matches!(
            ext.name.as_str(),
            "println" | "spawn_thread" | "read_file" | "write_file" | "read_line" | "args"
        ) {
            return Err(err(
                ext.span,
                &format!("cannot declare extern function with built-in name '{}'", ext.name),
            ));
        }
        if func_defs.contains_key(&ext.name) || extern_funcs.contains_key(&ext.name) {
            return Err(err(
                ext.span,
                &format!("duplicate extern function definition '{}'", ext.name),
            ));
        }
        let mut typed_params = Vec::with_capacity(ext.params.len());
        for p in &ext.params {
            if p.is_self {
                return Err(err(p.span, "extern functions cannot take `self`"));
            }
            if p.mode != ParamMode::In {
                return Err(err(
                    p.span,
                    "extern function parameters must use `in` mode (use `Ptr` for C out-pointers)",
                ));
            }
            let ty_ref = p.ty.as_ref().expect("non-self extern param has type");
            let (abi, noor_ty) = resolve_extern_abi_type(ty_ref, false)?;
            typed_params.push((p.name.clone(), abi, noor_ty));
        }
        let (ret_abi, ret_ty) = match &ext.return_type {
            Some(rt) => resolve_extern_abi_type(rt, true)?,
            None => (ExternAbiType::Void, Type::Void),
        };
        let typed = TypedExternFunc {
            name: ext.name.clone(),
            params: typed_params,
            return_abi: ret_abi,
            return_type: ret_ty,
        };
        extern_funcs.insert(ext.name.clone(), typed.clone());
        typed_externs.push(typed);
    }

    let mut impl_entries: HashMap<(ImplTargetKey, String), Vec<ImplEntry<'_>>> = HashMap::new();
    let mut trait_impls: HashMap<String, Vec<&ImplBlock>> = HashMap::new();
    for imp in &program.impls {
        validate_generic_params_with_traits(&imp.generic_params, &trait_defs)?;
        let (target_name, target_args) = imp.target.as_named().ok_or_else(|| {
            err(
                imp.target.span,
                "cannot implement methods for a callback type",
            )
        })?;
        let target_key = if let Some(sd) = struct_defs.get(target_name) {
            if target_args.len() != sd.generic_params.len() {
                return Err(err(
                    imp.target.span,
                    &format!(
                        "struct '{}' expects {} type argument(s), found {}",
                        sd.name,
                        sd.generic_params.len(),
                        target_args.len()
                    ),
                ));
            }
            ImplTargetKey::Struct(target_name.to_string())
        } else if let Some(ed) = enum_defs.get(target_name) {
            if target_args.len() != ed.generic_params.len() {
                return Err(err(
                    imp.target.span,
                    &format!(
                        "enum '{}' expects {} type argument(s), found {}",
                        ed.name,
                        ed.generic_params.len(),
                        target_args.len()
                    ),
                ));
            }
            ImplTargetKey::Enum(target_name.to_string())
        } else {
            return Err(err(
                imp.target.span,
                &format!("impl for unknown type '{}'", target_name),
            ));
        };

        if let Some(tname) = &imp.trait_name {
            let Some(&tdef) = trait_defs.get(tname.as_str()) else {
                return Err(err(
                    imp.span,
                    &format!("impl for unknown trait '{tname}'"),
                ));
            };
            validate_trait_impl_methods(tdef, imp)?;
            trait_impls.entry(tname.clone()).or_default().push(imp);
        }

        for method in &imp.methods {
            validate_generic_params_with_traits(&method.generic_params, &trait_defs)?;
            impl_entries
                .entry((target_key.clone(), method.name.clone()))
                .or_default()
                .push(ImplEntry {
                    impl_block: imp,
                    method,
                });
        }
    }

    for s in struct_defs.values() {
        validate_generic_bounds_exist(&s.generic_params, &trait_defs)?;
    }
    for e in enum_defs.values() {
        validate_generic_bounds_exist(&e.generic_params, &trait_defs)?;
    }
    for f in func_defs.values() {
        validate_generic_bounds_exist(&f.generic_params, &trait_defs)?;
    }

    let main_fn = func_defs
        .get("main")
        .copied()
        .ok_or_else(|| "missing entry point: expected `fun main() { ... }`".to_string())?;
    if !main_fn.generic_params.is_empty() {
        return Err(err(main_fn.span, "'main' cannot have generic parameters"));
    }
    if !main_fn.params.is_empty() {
        return Err(err(main_fn.span, "'main' must take 0 parameters"));
    }

    let mut mono = MonoCtx {
        trait_impls: &trait_impls,
        struct_defs: &struct_defs,
        enum_defs: &enum_defs,
        func_defs: &func_defs,
        extern_funcs: &extern_funcs,
        impl_entries: &impl_entries,
        mono_structs: Vec::new(),
        mono_enums: Vec::new(),
        mono_lists: Vec::new(),
        mono_arena_refs: Vec::new(),
        mono_maps: Vec::new(),
        mono_handles: Vec::new(),
        mono_pools: Vec::new(),
        mono_shares: Vec::new(),
        mono_weaks: Vec::new(),
        mono_mutexes: Vec::new(),
        mono_rwlocks: Vec::new(),
        mono_threads: Vec::new(),
        mono_channels: Vec::new(),
        mono_senders: Vec::new(),
        mono_receivers: Vec::new(),
        mono_futures: Vec::new(),
        mono_functions: Vec::new(),
        struct_cache: HashMap::new(),
        enum_cache: HashMap::new(),
        list_cache: HashMap::new(),
        arena_ref_cache: HashMap::new(),
        map_cache: HashMap::new(),
        handle_cache: HashMap::new(),
        pool_cache: HashMap::new(),
        shared_cache: HashMap::new(),
        weak_cache: HashMap::new(),
        mutex_cache: HashMap::new(),
        rwlock_cache: HashMap::new(),
        thread_cache: HashMap::new(),
        channel_cache: HashMap::new(),
        sender_cache: HashMap::new(),
        receiver_cache: HashMap::new(),
        func_cache: HashMap::new(),
        method_cache: HashMap::new(),
        depth: 0,
    };

    let main_sig = mono.instantiate_function("main", &[], main_fn.span)?;
    if !matches!(main_sig.return_type, Type::Void | Type::Int) {
        return Err(format!(
            "'main' must return Void or Int, found {}",
            mono.format_type(main_sig.return_type)
        ));
    }

    // Eagerly typecheck all non-generic functions and concrete `impl` methods even if uncalled by `main`.
    for f in &program.functions {
        if f.generic_params.is_empty() && f.name != "main" {
            mono.instantiate_function(&f.name, &[], f.span)?;
        }
    }
    for imp in &program.impls {
        if imp.generic_params.is_empty() {
            let target_ty = mono.resolve_type_ref(&imp.target, &HashMap::new())?;
            for m in &imp.methods {
                if m.generic_params.is_empty() {
                    mono.find_impl_method(target_ty, &m.name, &[], m.span)?;
                }
            }
        }
    }

    // Instantiate `drop(mut self)` destructors for all monomorphized structs and enums.
    let mut checked_structs = 0usize;
    let mut checked_enums = 0usize;
    while checked_structs < mono.mono_structs.len() || checked_enums < mono.mono_enums.len() {
        while checked_structs < mono.mono_structs.len() {
            let sid = StructId(checked_structs);
            checked_structs += 1;
            if let Some(sig) =
                mono.find_impl_method(Type::Struct(sid), "drop", &[], Span { line: 0, col: 0 })?
            {
                if !sig.has_self
                    || sig.self_mode != Some(ParamMode::Mut)
                    || sig.params.len() != 1
                    || sig.return_type != Type::Void
                {
                    return Err(format!(
                        "`drop` on '{}' must have signature `fun drop(mut self)`",
                        mono.mono_structs[sid.0].display_name
                    ));
                }
                mono.mono_structs[sid.0].drop_fn = Some(sig.c_name);
            }
        }
        while checked_enums < mono.mono_enums.len() {
            let eid = EnumId(checked_enums);
            checked_enums += 1;
            if let Some(sig) =
                mono.find_impl_method(Type::Enum(eid), "drop", &[], Span { line: 0, col: 0 })?
            {
                if !sig.has_self
                    || sig.self_mode != Some(ParamMode::Mut)
                    || sig.params.len() != 1
                    || sig.return_type != Type::Void
                {
                    return Err(format!(
                        "`drop` on '{}' must have signature `fun drop(mut self)`",
                        mono.mono_enums[eid.0].display_name
                    ));
                }
                mono.mono_enums[eid.0].drop_fn = Some(sig.c_name);
            }
        }
    }

    let decl_order = mono.topo_sort_decls()?;

    // Compute `needs_drop` bottom-up in topological dependency order.
    for &decl in &decl_order {
        match decl {
            TypeDecl::Struct(sid) => {
                let has_custom = mono.mono_structs[sid.0].drop_fn.is_some();
                let field_drop = mono.mono_structs[sid.0]
                    .fields
                    .iter()
                    .any(|f| type_needs_drop(f.ty, &mono.mono_structs, &mono.mono_enums));
                mono.mono_structs[sid.0].needs_drop = has_custom || field_drop;
            }
            TypeDecl::Enum(eid) => {
                let has_custom = mono.mono_enums[eid.0].drop_fn.is_some();
                let variant_drop = mono.mono_enums[eid.0].variants.iter().any(|v| {
                    v.fields
                        .iter()
                        .any(|&t| type_needs_drop(t, &mono.mono_structs, &mono.mono_enums))
                });
                mono.mono_enums[eid.0].needs_drop = has_custom || variant_drop;
            }
            TypeDecl::List(_)
            | TypeDecl::Map(_)
            | TypeDecl::Pool(_)
            | TypeDecl::Shared(_)
            | TypeDecl::Weak(_)
            | TypeDecl::Mutex(_)
            | TypeDecl::RwLock(_)
            | TypeDecl::Thread(_)
            | TypeDecl::Channel(_)
            | TypeDecl::Sender(_)
            | TypeDecl::Receiver(_)
            | TypeDecl::Future(_) => {}
        }
    }

    let warnings = mono.compute_shared_cycle_warnings();

    Ok(TypedProgram {
        externs: typed_externs,
        structs: mono.mono_structs,
        enums: mono.mono_enums,
        lists: mono.mono_lists,
        arena_refs: mono.mono_arena_refs,
        maps: mono.mono_maps,
        handles: mono.mono_handles,
        pools: mono.mono_pools,
        shares: mono.mono_shares,
        weaks: mono.mono_weaks,
        mutexes: mono.mono_mutexes,
        rwlocks: mono.mono_rwlocks,
        threads: mono.mono_threads,
        channels: mono.mono_channels,
        senders: mono.mono_senders,
        receivers: mono.mono_receivers,
        futures: mono.mono_futures,
        decl_order,
        functions: mono.mono_functions,
        warnings,
    })
}

fn type_needs_drop(ty: Type, structs: &[MonoStructDef], enums: &[MonoEnumDef]) -> bool {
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
        | Type::File
        | Type::AtomicInt
        | Type::AtomicBool => true,
        Type::Struct(sid) => structs[sid.0].needs_drop,
        Type::Enum(eid) => enums[eid.0].needs_drop,
        _ => false,
    }
}

pub(super) fn builtin_enums() -> Vec<EnumDef> {
    let sp = Span { line: 0, col: 0 };
    vec![
        EnumDef {
            name: "Option".to_string(),
            generic_params: vec![GenericParam {
                name: "T".to_string(),
                bounds: Vec::new(),
                span: sp,
            }],
            variants: vec![
                VariantDef {
                    name: "Some".to_string(),
                    fields: vec![TypeRef {
                        kind: TypeRefKind::Named {
                            name: "T".to_string(),
                            args: vec![],
                        },
                        span: sp,
                    }],
                    span: sp,
                },
                VariantDef {
                    name: "None".to_string(),
                    fields: vec![],
                    span: sp,
                },
            ],
            span: sp,
        },
        EnumDef {
            name: "Result".to_string(),
            generic_params: vec![
                GenericParam {
                    name: "T".to_string(),
                    bounds: Vec::new(),
                    span: sp,
                },
                GenericParam {
                    name: "E".to_string(),
                    bounds: Vec::new(),
                    span: sp,
                },
            ],
            variants: vec![
                VariantDef {
                    name: "Ok".to_string(),
                    fields: vec![TypeRef {
                        kind: TypeRefKind::Named {
                            name: "T".to_string(),
                            args: vec![],
                        },
                        span: sp,
                    }],
                    span: sp,
                },
                VariantDef {
                    name: "Err".to_string(),
                    fields: vec![TypeRef {
                        kind: TypeRefKind::Named {
                            name: "E".to_string(),
                            args: vec![],
                        },
                        span: sp,
                    }],
                    span: sp,
                },
            ],
            span: sp,
        },
    ]
}

pub(super) fn is_reserved_type(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "Int64"
            | "Int32"
            | "Int16"
            | "Int8"
            | "UInt64"
            | "UInt32"
            | "UInt16"
            | "UInt8"
            | "Float"
            | "Float64"
            | "Float32"
            | "Bool"
            | "String"
            | "List"
            | "Map"
            | "Pool"
            | "Handle"
            | "Shared"
            | "Weak"
            | "Mutex"
            | "RwLock"
            | "Thread"
            | "Channel"
            | "Sender"
            | "Receiver"
            | "Span"
            | "Arena"
            | "ArenaRef"
            | "Ptr"
            | "File"
            | "CInt"
            | "CUsize"
            | "CStr"
            | "Void"
    )
}

pub(super) fn is_builtin_constraint(name: &str) -> bool {
    matches!(name, "Send" | "Copy" | "TrivialDrop" | "Eq" | "Clone")
}

pub(super) fn validate_generic_bounds_exist(
    params: &[GenericParam],
    trait_defs: &HashMap<String, &TraitDef>,
) -> Result<(), String> {
    for p in params {
        for b in &p.bounds {
            if !is_builtin_constraint(b) && !trait_defs.contains_key(b.as_str()) {
                return Err(err(
                    p.span,
                    &format!(
                        "unknown trait or constraint '{b}' on generic parameter '{}'",
                        p.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn validate_generic_params_with_traits(
    params: &[GenericParam],
    trait_defs: &HashMap<String, &TraitDef>,
) -> Result<(), String> {
    validate_generic_params(params)?;
    validate_generic_bounds_exist(params, trait_defs)
}

fn validate_trait_impl_methods(tdef: &TraitDef, imp: &ImplBlock) -> Result<(), String> {
    let impl_by_name: HashMap<&str, &Function> =
        imp.methods.iter().map(|m| (m.name.as_str(), m)).collect();
    let req_names: HashSet<&str> = tdef.methods.iter().map(|m| m.name.as_str()).collect();
    for m in &imp.methods {
        if !req_names.contains(m.name.as_str()) {
            return Err(err(
                m.span,
                &format!("method '{}' is not a member of trait '{}'", m.name, tdef.name),
            ));
        }
    }
    for req in &tdef.methods {
        let Some(got) = impl_by_name.get(req.name.as_str()) else {
            return Err(err(
                imp.span,
                &format!(
                    "impl of trait '{}' is missing method '{}'",
                    tdef.name, req.name
                ),
            ));
        };
        if got.params.len() != req.params.len() {
            return Err(err(
                got.span,
                &format!(
                    "method '{}' in impl of '{}' has {} parameter(s), expected {}",
                    req.name,
                    tdef.name,
                    got.params.len(),
                    req.params.len()
                ),
            ));
        }
        for (gp, rp) in got.params.iter().zip(req.params.iter()) {
            if gp.mode != rp.mode || gp.is_self != rp.is_self {
                return Err(err(
                    gp.span,
                    &format!(
                        "parameter '{}' in method '{}' does not match trait '{}' signature",
                        gp.name, req.name, tdef.name
                    ),
                ));
            }
            if !gp.is_self && !opt_type_ref_eq(&gp.ty, &rp.ty) {
                return Err(err(
                    gp.span,
                    &format!(
                        "parameter '{}' type in method '{}' does not match trait '{}' signature",
                        gp.name, req.name, tdef.name
                    ),
                ));
            }
        }
        if !opt_type_ref_eq(&got.return_type, &req.return_type) {
            return Err(err(
                got.span,
                &format!(
                    "return type of method '{}' does not match trait '{}' signature",
                    req.name, tdef.name
                ),
            ));
        }
    }
    Ok(())
}

fn opt_type_ref_eq(a: &Option<TypeRef>, b: &Option<TypeRef>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => type_ref_eq(x, y),
        _ => false,
    }
}

fn type_ref_eq(a: &TypeRef, b: &TypeRef) -> bool {
    match (&a.kind, &b.kind) {
        (
            TypeRefKind::Named { name: na, args: aa },
            TypeRefKind::Named { name: nb, args: ab },
        ) => {
            na == nb
                && aa.len() == ab.len()
                && aa.iter().zip(ab.iter()).all(|(x, y)| type_ref_eq(x, y))
        }
        (
            TypeRefKind::Callback {
                params: pa,
                return_type: ra,
            },
            TypeRefKind::Callback {
                params: pb,
                return_type: rb,
            },
        ) => {
            pa.len() == pb.len()
                && pa
                    .iter()
                    .zip(pb.iter())
                    .all(|(x, y)| x.mode == y.mode && type_ref_eq(&x.ty, &y.ty))
                && match (ra.as_deref(), rb.as_deref()) {
                    (None, None) => true,
                    (Some(x), Some(y)) => type_ref_eq(x, y),
                    _ => false,
                }
        }
        _ => false,
    }
}

pub(super) fn validate_generic_params(params: &[GenericParam]) -> Result<(), String> {
    let mut seen = HashSet::new();
    for p in params {
        if is_reserved_type(&p.name) {
            return Err(err(
                p.span,
                &format!("generic parameter cannot use reserved name '{}'", p.name),
            ));
        }
        if !seen.insert(p.name.as_str()) {
            return Err(err(
                p.span,
                &format!("duplicate generic parameter '{}'", p.name),
            ));
        }
    }
    Ok(())
}

pub(super) fn resolve_extern_abi_type(ty_ref: &TypeRef, allow_void: bool) -> Result<(ExternAbiType, Type), String> {
    let (name, args) = match &ty_ref.kind {
        TypeRefKind::Named { name, args } => (name.as_str(), args),
        TypeRefKind::Callback { .. } => {
            return Err(err(ty_ref.span, "extern functions cannot take callback parameters"));
        }
    };
    if !args.is_empty() {
        return Err(err(
            ty_ref.span,
            &format!("extern FFI type '{name}' cannot take generic arguments"),
        ));
    }
    match name {
        "Int" | "Int64" => Ok((ExternAbiType::Int, Type::Int)),
        "CInt" => Ok((ExternAbiType::CInt, Type::Int)),
        "CUsize" => Ok((ExternAbiType::CUsize, Type::Int)),
        "Float" | "Float64" => Ok((ExternAbiType::Float, Type::Float)),
        "Bool" => Ok((ExternAbiType::Bool, Type::Bool)),
        "Ptr" => Ok((ExternAbiType::Ptr, Type::Ptr)),
        "CStr" => {
            if allow_void {
                // Returning `const char *` maps to `Ptr` in Noor (`Ptr.to_string()` inside `unsafe`).
                Ok((ExternAbiType::CStr, Type::Ptr))
            } else {
                Ok((ExternAbiType::CStr, Type::Ptr))
            }
        }
        "Void" if allow_void => Ok((ExternAbiType::Void, Type::Void)),
        other => Err(err(
            ty_ref.span,
            &format!("unsupported extern FFI type '{other}' (expected Int, CInt, CUsize, Float, Bool, Ptr, or CStr)"),
        )),
    }
}

pub(super) fn err(span: Span, msg: &str) -> String {
    format!("line {}, col {}: {msg}", span.line, span.col)
}

pub(super) fn pattern_is_irrefutable(pat: &TypedPattern) -> bool {
    matches!(pat, TypedPattern::Wildcard | TypedPattern::Binding { .. })
}

/// Extracts a field- and index-sensitive place path (`root.field_a[i].field_b`) from an expression.
pub(super) fn extract_place(expr: &Expr) -> Option<PlacePath> {
    match &expr.kind {
        ExprKind::Var(name) => Some(PlacePath {
            root: name.clone(),
            segments: Vec::new(),
        }),
        ExprKind::FieldAccess { base, field } => {
            let mut parent = extract_place(base)?;
            parent.segments.push(PlaceSegment::Field(field.clone()));
            Some(parent)
        }
        ExprKind::Index { base, .. } => {
            let mut parent = extract_place(base)?;
            parent.segments.push(PlaceSegment::Index);
            Some(parent)
        }
        _ => None,
    }
}

pub(super) fn format_place_or_expr(expr: &Expr) -> String {
    match extract_place(expr) {
        Some(p) if p.segments.is_empty() => p.root,
        Some(p) => {
            let mut out = p.root;
            for seg in p.segments {
                match seg {
                    PlaceSegment::Field(f) => {
                        out.push('.');
                        out.push_str(&f);
                    }
                    PlaceSegment::Index => out.push_str("[_]"),
                }
            }
            out
        }
        None => "<expr>".to_string(),
    }
}

pub(super) fn places_overlap(a: &PlacePath, b: &PlacePath) -> bool {
    if a.root != b.root {
        return false;
    }
    let min_len = a.segments.len().min(b.segments.len());
    for (sa, sb) in a.segments[..min_len].iter().zip(b.segments[..min_len].iter()) {
        match (sa, sb) {
            (PlaceSegment::Field(fa), PlaceSegment::Field(fb)) => {
                if fa != fb {
                    return false;
                }
            }
            // Indexed collection elements on the same prefix are treated as potentially aliased.
            _ => {}
        }
    }
    true
}

pub(super) fn reject_non_field_type_ref(ty_ref: &TypeRef) -> Result<(), String> {
    match &ty_ref.kind {
        TypeRefKind::Callback { .. } => Err(err(
            ty_ref.span,
            "callback types (`fun(...)`) cannot be stored, returned, or used as value types; they are only allowed as function parameters",
        )),
        TypeRefKind::Named { name, args } => {
            if name == "Arena" {
                return Err(err(
                    ty_ref.span,
                    "scoped `Arena` cannot be stored in structs, enums, or containers",
                ));
            }
            for a in args {
                reject_non_field_type_ref(a)?;
            }
            Ok(())
        }
    }
}

pub(super) fn check_place_aliasing(args: &[PlaceArg]) -> Result<(), String> {
    if !args.iter().any(|a| a.is_mut) {
        return Ok(());
    }

    for i in 0..args.len() {
        let Some(p1) = &args[i].place else {
            continue;
        };
        for j in (i + 1)..args.len() {
            if args[i].group == args[j].group {
                continue;
            }
            if !args[i].is_mut && !args[j].is_mut {
                continue;
            }
            let Some(p2) = &args[j].place else {
                continue;
            };
            if places_overlap(p1, p2) {
                return Err(err(
                    args[j].span,
                    &format!(
                        "aliasing violation: '{}' conflicts with '{}' in the same call",
                        args[j].label, args[i].label
                    ),
                ));
            }
        }
    }

    Ok(())
}



#[cfg(test)]
mod tests;
