use super::*;

mod analysis;
mod traits;


#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum TargetTypeKey {
    Struct(StructId),
    Enum(EnumId),
}

pub(super) struct MonoCtx<'a> {
    pub(super) trait_defs: &'a HashMap<String, &'a TraitDef>,
    pub(super) trait_impls: &'a HashMap<String, Vec<&'a ImplBlock>>,
    pub(super) struct_defs: &'a HashMap<String, StructDef>,
    pub(super) enum_defs: &'a HashMap<String, EnumDef>,
    pub(super) func_defs: &'a HashMap<String, &'a Function>,
    pub(super) extern_funcs: &'a HashMap<String, TypedExternFunc>,
    pub(super) const_values: &'a HashMap<String, ConstValue>,
    pub(super) impl_entries: &'a HashMap<(ImplTargetKey, String), Vec<ImplEntry<'a>>>,
    pub(super) module_files: &'a [String],

    pub(super) mono_structs: Vec<MonoStructDef>,
    pub(super) mono_enums: Vec<MonoEnumDef>,
    pub(super) mono_lists: Vec<MonoListDef>,
    pub(super) mono_arena_refs: Vec<MonoArenaRefDef>,
    pub(super) mono_maps: Vec<MonoMapDef>,
    pub(super) mono_handles: Vec<MonoHandleDef>,
    pub(super) mono_pools: Vec<MonoPoolDef>,
    pub(super) mono_shares: Vec<MonoSharedDef>,
    pub(super) mono_weaks: Vec<MonoWeakDef>,
    pub(super) mono_mutexes: Vec<MonoMutexDef>,
    pub(super) mono_rwlocks: Vec<MonoRwLockDef>,
    pub(super) mono_threads: Vec<MonoThreadDef>,
    pub(super) mono_channels: Vec<MonoChannelDef>,
    pub(super) mono_senders: Vec<MonoSenderDef>,
    pub(super) mono_receivers: Vec<MonoReceiverDef>,
    pub(super) mono_futures: Vec<MonoFutureDef>,
    pub(super) mono_dyn_traits: Vec<MonoDynTraitDef>,
    pub(super) mono_vtables: Vec<MonoVTableDef>,
    pub(super) mono_box_closures: Vec<MonoBoxClosureDef>,
    pub(super) mono_functions: Vec<TypedFunction>,

    pub(super) struct_cache: HashMap<(String, Vec<Type>), StructId>,
    pub(super) enum_cache: HashMap<(String, Vec<Type>), EnumId>,
    pub(super) list_cache: HashMap<Type, ListId>,
    pub(super) arena_ref_cache: HashMap<Type, ArenaRefId>,
    pub(super) map_cache: HashMap<(Type, Type), MapId>,
    pub(super) handle_cache: HashMap<Type, HandleId>,
    pub(super) pool_cache: HashMap<Type, PoolId>,
    pub(super) shared_cache: HashMap<Type, SharedId>,
    pub(super) weak_cache: HashMap<Type, WeakId>,
    pub(super) mutex_cache: HashMap<Type, MutexId>,
    pub(super) rwlock_cache: HashMap<Type, RwLockId>,
    pub(super) thread_cache: HashMap<Type, ThreadId>,
    pub(super) channel_cache: HashMap<Type, ChannelId>,
    pub(super) sender_cache: HashMap<Type, SenderId>,
    pub(super) receiver_cache: HashMap<Type, ReceiverId>,
    pub(super) dyn_trait_cache: HashMap<String, DynTraitId>,
    pub(super) vtable_cache: HashMap<(DynTraitId, Type), usize>,
    pub(super) box_closure_cache: HashMap<CallbackSig, BoxClosureId>,
    pub(super) func_cache: HashMap<(String, Vec<Type>), FuncSig>,
    pub(super) method_cache: HashMap<(TargetTypeKey, String, Vec<Type>), FuncSig>,
    pub(super) json_encode_cache: HashMap<Type, String>,
    pub(super) json_decode_cache: HashMap<Type, String>,
    pub(super) depth: usize,
}

impl<'a> MonoCtx<'a> {
    pub(super) fn ensure_yield_future(&mut self) -> FutureId {
        if let Some(f) = self
            .mono_futures
            .iter()
            .find(|f| f.kind == FutureKind::Yield)
        {
            return f.id;
        }
        let id = FutureId(self.mono_futures.len());
        self.mono_futures.push(MonoFutureDef {
            id,
            c_name: "Async_builtin_yield".to_string(),
            display_name: "Task<Void>".to_string(),
            out_ty: Type::Void,
            kind: FutureKind::Yield,
        });
        id
    }

    pub(super) fn ensure_sleep_future(&mut self) -> FutureId {
        if let Some(f) = self
            .mono_futures
            .iter()
            .find(|f| f.kind == FutureKind::Sleep)
        {
            return f.id;
        }
        let id = FutureId(self.mono_futures.len());
        self.mono_futures.push(MonoFutureDef {
            id,
            c_name: "Async_builtin_sleep".to_string(),
            display_name: "Task<Void>".to_string(),
            out_ty: Type::Void,
            kind: FutureKind::Sleep,
        });
        id
    }

    pub(super) fn ensure_join_future(&mut self, f1: FutureId, f2: FutureId) -> FutureId {
        if let Some(f) = self
            .mono_futures
            .iter()
            .find(|f| f.kind == FutureKind::Join(f1, f2))
        {
            return f.id;
        }
        let id = FutureId(self.mono_futures.len());
        self.mono_futures.push(MonoFutureDef {
            id,
            c_name: format!("Async_join_{}_{}", f1.0, f2.0),
            display_name: "Task<Void>".to_string(),
            out_ty: Type::Void,
            kind: FutureKind::Join(f1, f2),
        });
        id
    }

    pub(super) fn ensure_select_future(&mut self, f1: FutureId, f2: FutureId) -> FutureId {
        if let Some(f) = self
            .mono_futures
            .iter()
            .find(|f| f.kind == FutureKind::Select(f1, f2))
        {
            return f.id;
        }
        let id = FutureId(self.mono_futures.len());
        self.mono_futures.push(MonoFutureDef {
            id,
            c_name: format!("Async_select_{}_{}", f1.0, f2.0),
            display_name: "Task<Int>".to_string(),
            out_ty: Type::Int,
            kind: FutureKind::Select(f1, f2),
        });
        id
    }

    pub(super) fn format_type(&self, ty: Type) -> String {
        match ty {
            Type::Int => "Int".to_string(),
            Type::Int32 => "Int32".to_string(),
            Type::Int16 => "Int16".to_string(),
            Type::Int8 => "Int8".to_string(),
            Type::UInt64 => "UInt64".to_string(),
            Type::UInt32 => "UInt32".to_string(),
            Type::UInt16 => "UInt16".to_string(),
            Type::UInt8 => "UInt8".to_string(),
            Type::Float => "Float".to_string(),
            Type::Float32 => "Float32".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::String => "String".to_string(),
            Type::Span => "Span".to_string(),
            Type::Arena => "Arena".to_string(),
            Type::Ptr => "Ptr".to_string(),
            Type::File => "File".to_string(),
            Type::AtomicInt => "AtomicInt".to_string(),
            Type::AtomicBool => "AtomicBool".to_string(),
            Type::Void => "Void".to_string(),
            Type::Struct(id) => self.mono_structs[id.0].display_name.clone(),
            Type::Enum(id) => self.mono_enums[id.0].display_name.clone(),
            Type::List(id) => self.mono_lists[id.0].display_name.clone(),
            Type::ArenaRef(id) => self.mono_arena_refs[id.0].display_name.clone(),
            Type::Map(id) => self.mono_maps[id.0].display_name.clone(),
            Type::Handle(id) => self.mono_handles[id.0].display_name.clone(),
            Type::Pool(id) => self.mono_pools[id.0].display_name.clone(),
            Type::Shared(id) => self.mono_shares[id.0].display_name.clone(),
            Type::Weak(id) => self.mono_weaks[id.0].display_name.clone(),
            Type::Mutex(id) => self.mono_mutexes[id.0].display_name.clone(),
            Type::RwLock(id) => self.mono_rwlocks[id.0].display_name.clone(),
            Type::Thread(id) => self.mono_threads[id.0].display_name.clone(),
            Type::Channel(id) => self.mono_channels[id.0].display_name.clone(),
            Type::Sender(id) => self.mono_senders[id.0].display_name.clone(),
            Type::Receiver(id) => self.mono_receivers[id.0].display_name.clone(),
            Type::Future(id) => self.mono_futures[id.0].display_name.clone(),
            Type::DynTrait(id) => format!("dyn {}", self.mono_dyn_traits[id.0].display_name),
            Type::BoxDynTrait(id) => format!("Box<dyn {}>", self.mono_dyn_traits[id.0].display_name),
            Type::BoxClosure(id) => self.mono_box_closures[id.0].display_name.clone(),
        }
    }

    pub(super) fn mangle_suffix(&self, args: &[Type]) -> String {
        if args.is_empty() {
            String::new()
        } else {
            let parts = args
                .iter()
                .map(|t| match t {
                    Type::Int => "Int".to_string(),
                    Type::Int32 => "Int32".to_string(),
                    Type::Int16 => "Int16".to_string(),
                    Type::Int8 => "Int8".to_string(),
                    Type::UInt64 => "UInt64".to_string(),
                    Type::UInt32 => "UInt32".to_string(),
                    Type::UInt16 => "UInt16".to_string(),
                    Type::UInt8 => "UInt8".to_string(),
                    Type::Float => "Float".to_string(),
                    Type::Float32 => "Float32".to_string(),
                    Type::Bool => "Bool".to_string(),
                    Type::String => "String".to_string(),
                    Type::Span => "Span".to_string(),
                    Type::Arena => "Arena".to_string(),
                    Type::Ptr => "Ptr".to_string(),
                    Type::File => "File".to_string(),
                    Type::AtomicInt => "AtomicInt".to_string(),
                    Type::AtomicBool => "AtomicBool".to_string(),
                    Type::Void => "Void".to_string(),
                    Type::Struct(id) => self.mono_structs[id.0].c_name.clone(),
                    Type::Enum(id) => self.mono_enums[id.0].c_name.clone(),
                    Type::List(id) => self.mono_lists[id.0].c_name.clone(),
                    Type::ArenaRef(id) => self.mono_arena_refs[id.0].c_name.clone(),
                    Type::Map(id) => self.mono_maps[id.0].c_name.clone(),
                    Type::Handle(id) => self.mono_handles[id.0].c_name.clone(),
                    Type::Pool(id) => self.mono_pools[id.0].c_name.clone(),
                    Type::Shared(id) => self.mono_shares[id.0].c_name.clone(),
                    Type::Weak(id) => self.mono_weaks[id.0].c_name.clone(),
                    Type::Mutex(id) => self.mono_mutexes[id.0].c_name.clone(),
                    Type::RwLock(id) => self.mono_rwlocks[id.0].c_name.clone(),
                    Type::Thread(id) => self.mono_threads[id.0].c_name.clone(),
                    Type::Channel(id) => self.mono_channels[id.0].c_name.clone(),
                    Type::Sender(id) => self.mono_senders[id.0].c_name.clone(),
                    Type::Receiver(id) => self.mono_receivers[id.0].c_name.clone(),
                    Type::Future(id) => self.mono_futures[id.0].c_name.clone(),
                    Type::DynTrait(id) => self.mono_dyn_traits[id.0].c_name.clone(),
                    Type::BoxDynTrait(id) => format!("box_{}", self.mono_dyn_traits[id.0].c_name),
                    Type::BoxClosure(id) => self.mono_box_closures[id.0].c_name.clone(),
                })
                .collect::<Vec<_>>()
                .join("_");
            format!("__{parts}")
        }
    }

    pub(super) fn display_with_args(&self, base: &str, args: &[Type]) -> String {
        if args.is_empty() {
            base.to_string()
        } else {
            let inner = args
                .iter()
                .map(|t| self.format_type(*t))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{base}<{inner}>")
        }
    }

    pub(super) fn resolve_type_ref(
        &mut self,
        ty_ref: &TypeRef,
        type_env: &HashMap<String, Type>,
    ) -> Result<Type, String> {
        let (name, args) = match &ty_ref.kind {
            TypeRefKind::Named { name, args } => (name, args),
            TypeRefKind::Callback { .. } => {
                return Err(err(
                    ty_ref.span,
                    "callback types (`fun(...)`) cannot be stored, returned, or used as value types; use `Box<fun(...)>` for owned escaping closures",
                ));
            }
            TypeRefKind::DynTrait { .. } => {
                return Err(err(
                    ty_ref.span,
                    "non-escaping `dyn` trait types can only be used as function parameters (`in dyn Trait` or `mut dyn Trait`); use `Box<dyn Trait>` to store or return them",
                ));
            }
        };

        if let Some(&bound) = type_env.get(name) {
            if !args.is_empty() {
                return Err(err(
                    ty_ref.span,
                    &format!("generic type parameter '{}' cannot take type arguments", name),
                ));
            }
            return Ok(bound);
        }

        match name.as_str() {
            "Int" | "Int64" | "Int32" | "Int16" | "Int8" | "UInt64" | "UInt32" | "UInt16"
            | "UInt8" | "Float" | "Float64" | "Float32" => {
                if !args.is_empty() {
                    return Err(err(
                        ty_ref.span,
                        &format!("'{name}' does not take type arguments"),
                    ));
                }
                Ok(match name.as_str() {
                    "Int" | "Int64" => Type::Int,
                    "Int32" => Type::Int32,
                    "Int16" => Type::Int16,
                    "Int8" => Type::Int8,
                    "UInt64" => Type::UInt64,
                    "UInt32" => Type::UInt32,
                    "UInt16" => Type::UInt16,
                    "UInt8" => Type::UInt8,
                    "Float" | "Float64" => Type::Float,
                    "Float32" => Type::Float32,
                    _ => unreachable!(),
                })
            }
            "Bool" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Bool' does not take type arguments"));
                }
                Ok(Type::Bool)
            }
            "String" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'String' does not take type arguments"));
                }
                Ok(Type::String)
            }
            "Box"
                if !self.struct_defs.contains_key("Box")
                    || (args.len() == 1
                        && matches!(
                            args[0].kind,
                            TypeRefKind::DynTrait { .. } | TypeRefKind::Callback { .. }
                        )) =>
            {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Box' expects 1 type argument, found {}", args.len()),
                    ));
                }
                match &args[0].kind {
                    TypeRefKind::DynTrait { name: tname, args: targs } => {
                        let dyn_id = self.instantiate_dyn_trait(tname, targs, args[0].span)?;
                        Ok(Type::BoxDynTrait(dyn_id))
                    }
                    TypeRefKind::Callback { params: cb_params_spec, return_type: cb_ret_opt } => {
                        let mut cb_params = Vec::with_capacity(cb_params_spec.len());
                        for cp in cb_params_spec {
                            let cty = match &cp.ty.kind {
                                TypeRefKind::DynTrait { name: tname, args: targs } => {
                                    if cp.mode == ParamMode::Move {
                                        return Err(err(
                                            cp.span,
                                            "non-escaping `dyn` parameter only supports `in` or `mut`",
                                        ));
                                    }
                                    Type::DynTrait(self.instantiate_dyn_trait(tname, targs, cp.ty.span)?)
                                }
                                _ => self.resolve_type_ref(&cp.ty, type_env)?,
                            };
                            cb_params.push(CallbackParamSig { mode: cp.mode, ty: cty });
                        }
                        let cb_ret = match cb_ret_opt {
                            Some(r) => {
                                let resolved = self.resolve_type_ref(r, type_env)?;
                                if resolved == Type::Arena {
                                    return Err(err(r.span, "closures cannot return scoped `Arena`"));
                                }
                                resolved
                            }
                            None => Type::Void,
                        };
                        let cid = self.instantiate_box_closure(CallbackSig {
                            params: cb_params,
                            return_type: cb_ret,
                        });
                        Ok(Type::BoxClosure(cid))
                    }
                    _ => Err(err(
                        args[0].span,
                        "`Box<...>` expects `Box<dyn Trait>` or `Box<fun(...)>`",
                    )),
                }
            }
            "List" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'List' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(
                        args[0].span,
                        "cannot store scoped `Arena` inside `List`",
                    ));
                }
                let lid = self.instantiate_list(elem_ty);
                Ok(Type::List(lid))
            }
            "Map" => {
                if args.len() != 2 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Map' expects 2 type arguments, found {}", args.len()),
                    ));
                }
                let key_ty = self.resolve_type_ref(&args[0], type_env)?;
                let val_ty = self.resolve_type_ref(&args[1], type_env)?;
                let mid = self.instantiate_map(key_ty, val_ty, ty_ref.span)?;
                Ok(Type::Map(mid))
            }
            "Handle" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Handle' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot form `Handle<Arena>`"));
                }
                let hid = self.instantiate_handle(elem_ty);
                Ok(Type::Handle(hid))
            }
            "Pool" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Pool' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot store scoped `Arena` inside `Pool`"));
                }
                let pid = self.instantiate_pool(elem_ty);
                Ok(Type::Pool(pid))
            }
            "Shared" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Shared' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot store scoped `Arena` inside `Shared`"));
                }
                let sid = self.instantiate_shared(elem_ty);
                Ok(Type::Shared(sid))
            }
            "Weak" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Weak' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot form `Weak<Arena>`"));
                }
                let wid = self.instantiate_weak(elem_ty);
                Ok(Type::Weak(wid))
            }
            "Mutex" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Mutex' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot store scoped `Arena` inside `Mutex`"));
                }
                if elem_ty == Type::Void {
                    return Err(err(args[0].span, "cannot store `Void` inside `Mutex`"));
                }
                Ok(Type::Mutex(self.instantiate_mutex(elem_ty)))
            }
            "RwLock" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'RwLock' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena {
                    return Err(err(args[0].span, "cannot store scoped `Arena` inside `RwLock`"));
                }
                if elem_ty == Type::Void {
                    return Err(err(args[0].span, "cannot store `Void` inside `RwLock`"));
                }
                Ok(Type::RwLock(self.instantiate_rwlock(elem_ty)))
            }
            "Thread" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Thread' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let ret_ty = if matches!(&args[0].kind, TypeRefKind::Named { name, args: sub } if name == "Void" && sub.is_empty())
                {
                    Type::Void
                } else {
                    self.resolve_type_ref(&args[0], type_env)?
                };
                if !self.is_send(ret_ty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "cannot return non-Send type '{}' from `Thread`",
                            self.format_type(ret_ty)
                        ),
                    ));
                }
                Ok(Type::Thread(self.instantiate_thread(ret_ty)))
            }
            "Channel" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Channel' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena || elem_ty == Type::Void || !self.is_send(elem_ty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "`Channel` element type '{}' must be `Send` and non-Void",
                            self.format_type(elem_ty)
                        ),
                    ));
                }
                Ok(Type::Channel(self.instantiate_channel(elem_ty)))
            }
            "Sender" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Sender' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena || elem_ty == Type::Void || !self.is_send(elem_ty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "`Sender` element type '{}' must be `Send` and non-Void",
                            self.format_type(elem_ty)
                        ),
                    ));
                }
                Ok(Type::Sender(self.instantiate_sender(elem_ty)))
            }
            "Receiver" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'Receiver' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if elem_ty == Type::Arena || elem_ty == Type::Void || !self.is_send(elem_ty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "`Receiver` element type '{}' must be `Send` and non-Void",
                            self.format_type(elem_ty)
                        ),
                    ));
                }
                Ok(Type::Receiver(self.instantiate_receiver(elem_ty)))
            }
            "Span" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Span' does not take type arguments"));
                }
                Ok(Type::Span)
            }
            "Arena" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Arena' does not take type arguments"));
                }
                Ok(Type::Arena)
            }
            "Ptr" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Ptr' does not take type arguments"));
                }
                Ok(Type::Ptr)
            }
            "File" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'File' does not take type arguments"));
                }
                Ok(Type::File)
            }
            "AtomicInt" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'AtomicInt' does not take type arguments"));
                }
                Ok(Type::AtomicInt)
            }
            "AtomicBool" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'AtomicBool' does not take type arguments"));
                }
                Ok(Type::AtomicBool)
            }
            "ArenaRef" => {
                if args.len() != 1 {
                    return Err(err(
                        ty_ref.span,
                        &format!("'ArenaRef' expects 1 type argument, found {}", args.len()),
                    ));
                }
                let elem_ty = self.resolve_type_ref(&args[0], type_env)?;
                if !self.is_trivial_drop(elem_ty, ty_ref.span)? {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "`ArenaRef` requires a TrivialDrop type, found '{}'",
                            self.format_type(elem_ty)
                        ),
                    ));
                }
                let rid = self.instantiate_arena_ref(elem_ty);
                Ok(Type::ArenaRef(rid))
            }
            "Void" => Err(err(
                ty_ref.span,
                "'Void' is not a value type; omit the return type for void functions",
            )),
            name if self.struct_defs.contains_key(name) => {
                let mut resolved_args = Vec::with_capacity(args.len());
                for a in args {
                    resolved_args.push(self.resolve_type_ref(a, type_env)?);
                }
                let sid = self.instantiate_struct(name, &resolved_args, ty_ref.span)?;
                Ok(Type::Struct(sid))
            }
            name if self.enum_defs.contains_key(name) => {
                let mut resolved_args = Vec::with_capacity(args.len());
                for a in args {
                    resolved_args.push(self.resolve_type_ref(a, type_env)?);
                }
                let eid = self.instantiate_enum(name, &resolved_args, ty_ref.span)?;
                Ok(Type::Enum(eid))
            }
            other => {
                const BUILTIN_TYPES: &[&str] = &[
                    "Int", "Float", "Bool", "String", "Byte", "Ptr", "Void",
                    "List", "Map", "Set", "Option", "Result", "Pool", "Arena",
                    "Span", "File", "Channel", "Mutex", "Shared", "Weak",
                    "AtomicInt", "AtomicBool", "Task",
                ];
                let sug = crate::diag::closest_match(
                    other,
                    BUILTIN_TYPES
                        .iter()
                        .copied()
                        .chain(self.struct_defs.keys().map(String::as_str))
                        .chain(self.enum_defs.keys().map(String::as_str)),
                );
                Err(err(
                    ty_ref.span,
                    &crate::diag::with_suggestion(format!("unknown type '{other}'"), sug),
                ))
            }
        }
    }

    pub(super) fn instantiate_struct(
        &mut self,
        name: &str,
        args: &[Type],
        span: Span,
    ) -> Result<StructId, String> {
        if args.contains(&Type::Arena) {
            return Err(err(span, "scoped `Arena` cannot be used as a struct generic argument"));
        }
        let key = (name.to_string(), args.to_vec());
        if let Some(&id) = self.struct_cache.get(&key) {
            return Ok(id);
        }

        let def = self
            .struct_defs
            .get(name)
            .ok_or_else(|| err(span, &format!("unknown struct '{name}'")))?
            .clone();

        if args.len() != def.generic_params.len() {
            return Err(err(
                span,
                &format!(
                    "struct '{name}' expects {} type argument(s), found {}",
                    def.generic_params.len(),
                    args.len()
                ),
            ));
        }
        self.check_generic_bounds(&def.generic_params, args, span)?;

        if self.depth >= 64 {
            return Err(err(span, "monomorphization depth limit exceeded"));
        }

        let id = StructId(self.mono_structs.len());
        let c_name = format!("{name}{}", self.mangle_suffix(args));
        let display_name = self.display_with_args(name, args);
        self.mono_structs.push(MonoStructDef {
            id,
            c_name,
            display_name,
            fields: Vec::new(),
            drop_fn: None,
            needs_drop: false,
        });
        self.struct_cache.insert(key, id);

        let type_env: HashMap<String, Type> = def
            .generic_params
            .iter()
            .zip(args.iter())
            .map(|(p, t)| (p.name.clone(), *t))
            .collect();

        self.depth += 1;
        let mut fields = Vec::with_capacity(def.fields.len());
        for f in &def.fields {
            let ty = self.resolve_type_ref(&f.ty, &type_env)?;
            fields.push(MonoFieldDef {
                name: f.name.clone(),
                ty,
            });
        }
        self.depth -= 1;

        self.mono_structs[id.0].fields = fields;
        Ok(id)
    }

    pub(super) fn instantiate_list(&mut self, elem_ty: Type) -> ListId {
        if let Some(&id) = self.list_cache.get(&elem_ty) {
            return id;
        }
        let id = ListId(self.mono_lists.len());
        let c_name = format!("List{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("List", &[elem_ty]);
        self.mono_lists.push(MonoListDef {
            id,
            c_name,
            display_name,
            elem_ty,
        });
        self.list_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn instantiate_arena_ref(&mut self, elem_ty: Type) -> ArenaRefId {
        if let Some(&id) = self.arena_ref_cache.get(&elem_ty) {
            return id;
        }
        let id = ArenaRefId(self.mono_arena_refs.len());
        let c_name = format!("ArenaRef{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("ArenaRef", &[elem_ty]);
        self.mono_arena_refs.push(MonoArenaRefDef {
            id,
            c_name,
            display_name,
            elem_ty,
        });
        self.arena_ref_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn is_hashable_key(ty: Type) -> bool {
        ty.is_int()
            || matches!(
                ty,
                Type::Bool | Type::String | Type::Span | Type::ArenaRef(_) | Type::Handle(_)
            )
    }

    pub(super) fn instantiate_handle(&mut self, elem_ty: Type) -> HandleId {
        if let Some(&id) = self.handle_cache.get(&elem_ty) {
            return id;
        }
        let id = HandleId(self.mono_handles.len());
        let c_name = format!("Handle{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("Handle", &[elem_ty]);
        self.mono_handles.push(MonoHandleDef {
            id,
            c_name,
            display_name,
            elem_ty,
        });
        self.handle_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn instantiate_pool(&mut self, elem_ty: Type) -> PoolId {
        if let Some(&id) = self.pool_cache.get(&elem_ty) {
            return id;
        }
        let handle_id = self.instantiate_handle(elem_ty);
        let id = PoolId(self.mono_pools.len());
        let c_name = format!("Pool{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("Pool", &[elem_ty]);
        self.mono_pools.push(MonoPoolDef {
            id,
            c_name,
            display_name,
            elem_ty,
            handle_id,
        });
        self.pool_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn instantiate_shared(&mut self, elem_ty: Type) -> SharedId {
        if let Some(&id) = self.shared_cache.get(&elem_ty) {
            return id;
        }
        let sid = SharedId(self.mono_shares.len());
        let wid = WeakId(self.mono_weaks.len());
        let suffix = self.mangle_suffix(&[elem_ty]);
        let s_c_name = format!("Shared{suffix}");
        let w_c_name = format!("Weak{suffix}");
        let s_display = self.display_with_args("Shared", &[elem_ty]);
        let w_display = self.display_with_args("Weak", &[elem_ty]);
        self.mono_shares.push(MonoSharedDef {
            id: sid,
            c_name: s_c_name,
            display_name: s_display,
            elem_ty,
            weak_id: wid,
        });
        self.mono_weaks.push(MonoWeakDef {
            id: wid,
            c_name: w_c_name,
            display_name: w_display,
            elem_ty,
            shared_id: sid,
        });
        self.shared_cache.insert(elem_ty, sid);
        self.weak_cache.insert(elem_ty, wid);
        sid
    }

    pub(super) fn instantiate_weak(&mut self, elem_ty: Type) -> WeakId {
        if let Some(&id) = self.weak_cache.get(&elem_ty) {
            return id;
        }
        let sid = self.instantiate_shared(elem_ty);
        self.mono_shares[sid.0].weak_id
    }

    pub(super) fn is_send(&self, ty: Type) -> bool {
        fn check(ctx: &MonoCtx<'_>, ty: Type, visiting: &mut HashSet<Type>) -> bool {
            match ty {
                Type::Int
                | Type::Int32
                | Type::Int16
                | Type::Int8
                | Type::UInt64
                | Type::UInt32
                | Type::UInt16
                | Type::UInt8
                | Type::Float
                | Type::Float32
                | Type::Bool
                | Type::String
                | Type::Span
                | Type::File
                | Type::AtomicInt
                | Type::AtomicBool
                | Type::Void => true,
                Type::Arena | Type::ArenaRef(_) | Type::Ptr => false,
                Type::Handle(_) => true,
                Type::Struct(sid) => {
                    if !visiting.insert(ty) {
                        return true;
                    }
                    ctx.mono_structs[sid.0]
                        .fields
                        .iter()
                        .all(|f| check(ctx, f.ty, visiting))
                }
                Type::Enum(eid) => {
                    if !visiting.insert(ty) {
                        return true;
                    }
                    ctx.mono_enums[eid.0]
                        .variants
                        .iter()
                        .all(|v| v.fields.iter().all(|&t| check(ctx, t, visiting)))
                }
                Type::List(lid) => check(ctx, ctx.mono_lists[lid.0].elem_ty, visiting),
                Type::Map(mid) => {
                    let m = &ctx.mono_maps[mid.0];
                    check(ctx, m.key_ty, visiting) && check(ctx, m.val_ty, visiting)
                }
                Type::Pool(pid) => check(ctx, ctx.mono_pools[pid.0].elem_ty, visiting),
                Type::Shared(sc) => check(ctx, ctx.mono_shares[sc.0].elem_ty, visiting),
                Type::Weak(wc) => check(ctx, ctx.mono_weaks[wc.0].elem_ty, visiting),
                Type::Mutex(mc) => check(ctx, ctx.mono_mutexes[mc.0].elem_ty, visiting),
                Type::RwLock(rc) => check(ctx, ctx.mono_rwlocks[rc.0].elem_ty, visiting),
                Type::Thread(tc) => check(ctx, ctx.mono_threads[tc.0].ret_ty, visiting),
                Type::Channel(cc) => check(ctx, ctx.mono_channels[cc.0].elem_ty, visiting),
                Type::Sender(sc) => check(ctx, ctx.mono_senders[sc.0].elem_ty, visiting),
                Type::Receiver(rc) => check(ctx, ctx.mono_receivers[rc.0].elem_ty, visiting),
                Type::Future(_) | Type::DynTrait(_) | Type::BoxDynTrait(_) | Type::BoxClosure(_) => false,
            }
        }
        let mut visiting = HashSet::new();
        check(self, ty, &mut visiting)
    }

    pub(super) fn non_cloneable_reason(&self, ty: Type) -> Option<&'static str> {
        fn find(ctx: &MonoCtx<'_>, ty: Type, visiting: &mut HashSet<Type>) -> Option<&'static str> {
            match ty {
                Type::Void => Some("cannot clone `Void`"),
                Type::Arena => Some("cannot clone scoped `Arena`"),
                Type::File => Some("cannot clone `File` handle"),
                Type::AtomicInt => Some("cannot clone `AtomicInt`; wrap it in `Shared<AtomicInt>` instead"),
                Type::AtomicBool => Some("cannot clone `AtomicBool`; wrap it in `Shared<AtomicBool>` instead"),
                Type::Mutex(_) => Some("cannot clone `Mutex`; wrap it in `Shared<Mutex<T>>` instead"),
                Type::RwLock(_) => Some("cannot clone `RwLock`; wrap it in `Shared<RwLock<T>>` instead"),
                Type::Thread(_) => Some("cannot clone `Thread` join handle"),
                Type::Future(_) => Some("cannot clone `Task` state machine"),
                Type::Shared(_) | Type::Weak(_) | Type::Channel(_) | Type::Sender(_) | Type::Receiver(_) => {
                    // Cloning the smart handle increments refcount without cloning inner `T`.
                    None
                }
                Type::Struct(sid) => {
                    if !visiting.insert(ty) {
                        return None;
                    }
                    for f in &ctx.mono_structs[sid.0].fields {
                        if let Some(r) = find(ctx, f.ty, visiting) {
                            return Some(r);
                        }
                    }
                    None
                }
                Type::Enum(eid) => {
                    if !visiting.insert(ty) {
                        return None;
                    }
                    for v in &ctx.mono_enums[eid.0].variants {
                        for &fty in &v.fields {
                            if let Some(r) = find(ctx, fty, visiting) {
                                return Some(r);
                            }
                        }
                    }
                    None
                }
                Type::List(lid) => find(ctx, ctx.mono_lists[lid.0].elem_ty, visiting),
                Type::Map(mid) => {
                    let m = &ctx.mono_maps[mid.0];
                    find(ctx, m.key_ty, visiting).or_else(|| find(ctx, m.val_ty, visiting))
                }
                Type::Pool(pid) => find(ctx, ctx.mono_pools[pid.0].elem_ty, visiting),
                _ => None,
            }
        }
        let mut visiting = HashSet::new();
        find(self, ty, &mut visiting)
    }

    pub(super) fn instantiate_mutex(&mut self, elem_ty: Type) -> MutexId {
        if let Some(&id) = self.mutex_cache.get(&elem_ty) {
            return id;
        }
        let id = MutexId(self.mono_mutexes.len());
        let c_name = format!("Mutex{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("Mutex", &[elem_ty]);
        self.mono_mutexes.push(MonoMutexDef {
            id,
            c_name,
            display_name,
            elem_ty,
        });
        self.mutex_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn instantiate_rwlock(&mut self, elem_ty: Type) -> RwLockId {
        if let Some(&id) = self.rwlock_cache.get(&elem_ty) {
            return id;
        }
        let id = RwLockId(self.mono_rwlocks.len());
        let c_name = format!("RwLock{}", self.mangle_suffix(&[elem_ty]));
        let display_name = self.display_with_args("RwLock", &[elem_ty]);
        self.mono_rwlocks.push(MonoRwLockDef {
            id,
            c_name,
            display_name,
            elem_ty,
        });
        self.rwlock_cache.insert(elem_ty, id);
        id
    }

    pub(super) fn instantiate_thread(&mut self, ret_ty: Type) -> ThreadId {
        if let Some(&id) = self.thread_cache.get(&ret_ty) {
            return id;
        }
        let id = ThreadId(self.mono_threads.len());
        let c_name = format!("Thread{}", self.mangle_suffix(&[ret_ty]));
        let display_name = self.display_with_args("Thread", &[ret_ty]);
        self.mono_threads.push(MonoThreadDef {
            id,
            c_name,
            display_name,
            ret_ty,
        });
        self.thread_cache.insert(ret_ty, id);
        id
    }

    pub(super) fn instantiate_channel(&mut self, elem_ty: Type) -> ChannelId {
        if let Some(&id) = self.channel_cache.get(&elem_ty) {
            return id;
        }
        let cid = ChannelId(self.mono_channels.len());
        let sid = SenderId(self.mono_senders.len());
        let rid = ReceiverId(self.mono_receivers.len());
        let suffix = self.mangle_suffix(&[elem_ty]);
        self.mono_channels.push(MonoChannelDef {
            id: cid,
            c_name: format!("Channel{suffix}"),
            display_name: self.display_with_args("Channel", &[elem_ty]),
            elem_ty,
            sender_id: sid,
            receiver_id: rid,
        });
        self.mono_senders.push(MonoSenderDef {
            id: sid,
            c_name: format!("Sender{suffix}"),
            display_name: self.display_with_args("Sender", &[elem_ty]),
            elem_ty,
            channel_id: cid,
        });
        self.mono_receivers.push(MonoReceiverDef {
            id: rid,
            c_name: format!("Receiver{suffix}"),
            display_name: self.display_with_args("Receiver", &[elem_ty]),
            elem_ty,
            channel_id: cid,
        });
        self.channel_cache.insert(elem_ty, cid);
        self.sender_cache.insert(elem_ty, sid);
        self.receiver_cache.insert(elem_ty, rid);
        cid
    }

    pub(super) fn instantiate_sender(&mut self, elem_ty: Type) -> SenderId {
        if let Some(&id) = self.sender_cache.get(&elem_ty) {
            return id;
        }
        let cid = self.instantiate_channel(elem_ty);
        self.mono_channels[cid.0].sender_id
    }

    pub(super) fn instantiate_receiver(&mut self, elem_ty: Type) -> ReceiverId {
        if let Some(&id) = self.receiver_cache.get(&elem_ty) {
            return id;
        }
        let cid = self.instantiate_channel(elem_ty);
        self.mono_channels[cid.0].receiver_id
    }

    pub(super) fn instantiate_map(&mut self, key_ty: Type, val_ty: Type, span: Span) -> Result<MapId, String> {
        if !Self::is_hashable_key(key_ty) {
            return Err(err(
                span,
                &format!(
                    "`Map` key type must be Int, Bool, String, Span, or ArenaRef, found '{}'",
                    self.format_type(key_ty)
                ),
            ));
        }
        if val_ty == Type::Arena {
            return Err(err(span, "cannot store scoped `Arena` inside `Map`"));
        }
        if let Some(&id) = self.map_cache.get(&(key_ty, val_ty)) {
            return Ok(id);
        }
        let id = MapId(self.mono_maps.len());
        let c_name = format!("Map{}", self.mangle_suffix(&[key_ty, val_ty]));
        let display_name = self.display_with_args("Map", &[key_ty, val_ty]);
        self.mono_maps.push(MonoMapDef {
            id,
            c_name,
            display_name,
            key_ty,
            val_ty,
        });
        self.map_cache.insert((key_ty, val_ty), id);
        Ok(id)
    }

    pub(super) fn is_trivial_drop(&mut self, ty: Type, span: Span) -> Result<bool, String> {
        let mut visiting = HashSet::new();
        self.is_trivial_drop_inner(ty, span, &mut visiting)
    }

    pub(super) fn is_trivial_drop_inner(
        &mut self,
        ty: Type,
        span: Span,
        visiting: &mut HashSet<Type>,
    ) -> Result<bool, String> {
        match ty {
            Type::Int
            | Type::Int32
            | Type::Int16
            | Type::Int8
            | Type::UInt64
            | Type::UInt32
            | Type::UInt16
            | Type::UInt8
            | Type::Float
            | Type::Float32
            | Type::Bool
            | Type::Span
            | Type::Ptr
            | Type::ArenaRef(_)
            | Type::Handle(_) => Ok(true),
            Type::String
            | Type::File
            | Type::AtomicInt
            | Type::AtomicBool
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
            | Type::Void => {
                Ok(false)
            }
            Type::Struct(sid) => {
                if !visiting.insert(ty) {
                    return Ok(true);
                }
                if self.find_impl_method(ty, "drop", &[], span)?.is_some() {
                    visiting.remove(&ty);
                    return Ok(false);
                }
                let field_types: Vec<Type> = self.mono_structs[sid.0]
                    .fields
                    .iter()
                    .map(|f| f.ty)
                    .collect();
                for fty in field_types {
                    if !self.is_trivial_drop_inner(fty, span, visiting)? {
                        visiting.remove(&ty);
                        return Ok(false);
                    }
                }
                visiting.remove(&ty);
                Ok(true)
            }
            Type::Enum(eid) => {
                if !visiting.insert(ty) {
                    return Ok(true);
                }
                if self.find_impl_method(ty, "drop", &[], span)?.is_some() {
                    visiting.remove(&ty);
                    return Ok(false);
                }
                let v_fields: Vec<Type> = self.mono_enums[eid.0]
                    .variants
                    .iter()
                    .flat_map(|v| v.fields.iter().copied())
                    .collect();
                for fty in v_fields {
                    if !self.is_trivial_drop_inner(fty, span, visiting)? {
                        visiting.remove(&ty);
                        return Ok(false);
                    }
                }
                visiting.remove(&ty);
                Ok(true)
            }
            Type::DynTrait(_) => Ok(true),
            Type::BoxDynTrait(_) | Type::BoxClosure(_) => Ok(false),
        }
    }

    pub(super) fn instantiate_dyn_trait(
        &mut self,
        trait_name: &str,
        type_args: &[TypeRef],
        span: Span,
    ) -> Result<DynTraitId, String> {
        if !type_args.is_empty() {
            return Err(err(
                span,
                &format!("trait '{trait_name}' does not take generic type arguments"),
            ));
        }
        if let Some(&id) = self.dyn_trait_cache.get(trait_name) {
            return Ok(id);
        }
        let Some(tdef) = self.trait_defs.get(trait_name).cloned() else {
            return Err(err(span, &format!("unknown trait '{trait_name}'")));
        };
        let empty_env = HashMap::new();
        let mut methods = Vec::with_capacity(tdef.methods.len());
        for m in &tdef.methods {
            let Some(first) = m.params.first() else {
                return Err(err(
                    span,
                    &format!(
                        "trait '{trait_name}' is not object-safe: method '{}' has no `self` receiver",
                        m.name
                    ),
                ));
            };
            if first.name != "self" {
                return Err(err(
                    span,
                    &format!(
                        "trait '{trait_name}' is not object-safe: method '{}' must take `in self` or `mut self`",
                        m.name
                    ),
                ));
            }
            if first.mode == ParamMode::Move {
                return Err(err(
                    span,
                    &format!(
                        "trait '{trait_name}' is not object-safe: method '{}' takes `move self` (only `in self` or `mut self` allowed on `dyn`)",
                        m.name
                    ),
                ));
            }
            let mut m_params = Vec::with_capacity(m.params.len().saturating_sub(1));
            for p in &m.params[1..] {
                let Some(pty) = &p.ty else {
                    return Err(err(p.span, "trait method parameter requires a type"));
                };
                if matches!(pty.kind, TypeRefKind::Callback { .. }) {
                    return Err(err(
                        span,
                        &format!(
                            "trait '{trait_name}' is not object-safe: method '{}' has a scoped callback parameter",
                            m.name
                        ),
                    ));
                }
                let resolved = match &pty.kind {
                    TypeRefKind::DynTrait { name: dn, args: da } => {
                        Type::DynTrait(self.instantiate_dyn_trait(dn, da, pty.span)?)
                    }
                    _ => self.resolve_type_ref(pty, &empty_env)?,
                };
                m_params.push((p.mode, resolved));
            }
            let ret_ty = match &m.return_type {
                Some(rt) => self.resolve_type_ref(rt, &empty_env)?,
                None => Type::Void,
            };
            methods.push(MonoDynMethod {
                name: m.name.clone(),
                self_mode: first.mode,
                params: m_params,
                return_type: ret_ty,
            });
        }
        let id = DynTraitId(self.mono_dyn_traits.len());
        let c_name = format!("noor_dyn_{}", trait_name.replace('.', "_"));
        self.mono_dyn_traits.push(MonoDynTraitDef {
            id,
            trait_name: trait_name.to_string(),
            type_args: Vec::new(),
            display_name: trait_name.to_string(),
            c_name,
            methods,
        });
        self.dyn_trait_cache.insert(trait_name.to_string(), id);
        Ok(id)
    }

    pub(super) fn instantiate_vtable(
        &mut self,
        dyn_id: DynTraitId,
        concrete_ty: Type,
        span: Span,
    ) -> Result<usize, String> {
        if let Some(&vid) = self.vtable_cache.get(&(dyn_id, concrete_ty)) {
            return Ok(vid);
        }
        let trait_name = self.mono_dyn_traits[dyn_id.0].trait_name.clone();
        if !self.type_implements_trait(concrete_ty, &trait_name, span)? {
            return Err(err(
                span,
                &format!(
                    "type '{}' does not implement trait '{trait_name}'",
                    self.format_type(concrete_ty)
                ),
            ));
        }
        let dyn_methods = self.mono_dyn_traits[dyn_id.0].methods.clone();
        let mut method_c_names = Vec::with_capacity(dyn_methods.len());
        for m in &dyn_methods {
            let Some(sig) = self.find_impl_method(concrete_ty, &m.name, &[], span)? else {
                return Err(err(
                    span,
                    &format!(
                        "type '{}' is missing method '{}' required by trait '{trait_name}'",
                        self.format_type(concrete_ty),
                        m.name
                    ),
                ));
            };
            method_c_names.push(sig.c_name);
        }
        let vid = self.mono_vtables.len();
        let dyn_c = self.mono_dyn_traits[dyn_id.0].c_name.clone();
        let c_name = format!("{dyn_c}_vt_{vid}");
        self.mono_vtables.push(MonoVTableDef {
            id: vid,
            dyn_id,
            concrete_ty,
            c_name,
            method_c_names,
        });
        self.vtable_cache.insert((dyn_id, concrete_ty), vid);
        Ok(vid)
    }

    pub(super) fn instantiate_box_closure(&mut self, sig: CallbackSig) -> BoxClosureId {
        if let Some(&id) = self.box_closure_cache.get(&sig) {
            return id;
        }
        let id = BoxClosureId(self.mono_box_closures.len());
        let ps: Vec<String> = sig
            .params
            .iter()
            .map(|p| {
                let m = match p.mode {
                    ParamMode::In => "in ",
                    ParamMode::Mut => "mut ",
                    ParamMode::Move => "move ",
                };
                format!("{m}{}", self.format_type(p.ty))
            })
            .collect();
        let ret_s = if sig.return_type == Type::Void {
            String::new()
        } else {
            format!(" {}", self.format_type(sig.return_type))
        };
        let display_name = format!("Box<fun({}){ret_s}>", ps.join(", "));
        let c_name = format!("noor_fn_{}", id.0);
        self.mono_box_closures.push(MonoBoxClosureDef {
            id,
            display_name,
            c_name,
            sig: sig.clone(),
        });
        self.box_closure_cache.insert(sig, id);
        id
    }

}
