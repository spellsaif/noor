use super::*;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum TargetTypeKey {
    Struct(StructId),
    Enum(EnumId),
}

pub(super) struct MonoCtx<'a> {
    pub(super) trait_impls: &'a HashMap<String, Vec<&'a ImplBlock>>,
    pub(super) struct_defs: &'a HashMap<String, StructDef>,
    pub(super) enum_defs: &'a HashMap<String, EnumDef>,
    pub(super) func_defs: &'a HashMap<String, &'a Function>,
    pub(super) extern_funcs: &'a HashMap<String, TypedExternFunc>,
    pub(super) impl_entries: &'a HashMap<(ImplTargetKey, String), Vec<ImplEntry<'a>>>,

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
    pub(super) func_cache: HashMap<(String, Vec<Type>), FuncSig>,
    pub(super) method_cache: HashMap<(TargetTypeKey, String, Vec<Type>), FuncSig>,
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
                    "callback types (`fun(...)`) cannot be stored, returned, or used as value types; they are only allowed as function parameters",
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
            other => Err(err(ty_ref.span, &format!("unknown type '{other}'"))),
        }
    }

    pub(super) fn instantiate_struct(
        &mut self,
        name: &str,
        args: &[Type],
        span: Span,
    ) -> Result<StructId, String> {
        if args.iter().any(|&t| t == Type::Arena) {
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
                Type::Future(_) => false,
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
        }
    }

    pub(super) fn check_generic_bounds(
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

    pub(super) fn is_eq_type(&self, ty: Type) -> bool {
        match ty {
            _ if ty.is_numeric() => true,
            Type::Bool | Type::String | Type::Span | Type::Ptr | Type::Handle(_) => true,
            Type::Struct(sid) => self.mono_structs[sid.0].fields.iter().all(|f| self.is_eq_type(f.ty)),
            _ => false,
        }
    }

    pub(super) fn is_clone_type(&self, ty: Type) -> bool {
        match ty {
            Type::File | Type::Mutex(_) | Type::RwLock(_) | Type::Thread(_) | Type::Arena => false,
            Type::Struct(sid) => self.mono_structs[sid.0].fields.iter().all(|f| self.is_clone_type(f.ty)),
            Type::Enum(eid) => self.mono_enums[eid.0]
                .variants
                .iter()
                .all(|v| v.fields.iter().all(|&f| self.is_clone_type(f))),
            _ => true,
        }
    }

    pub(super) fn type_implements_trait(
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
                    .map(|gp| *env.get(&gp.name).unwrap())
                    .collect();
                if self.check_generic_bounds(&imp.generic_params, &imp_args, span).is_ok() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn instantiate_enum(
        &mut self,
        name: &str,
        args: &[Type],
        span: Span,
    ) -> Result<EnumId, String> {
        if args.iter().any(|&t| t == Type::Arena) {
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

    pub(super) fn instantiate_function(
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
        let body = FuncChecker::check_function(self, func, &sig, &type_env)?;
        self.depth -= 1;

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

    pub(super) fn find_impl_method(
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
            .map(|gp| *type_env.get(&gp.name).unwrap())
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

    pub(super) fn match_target_type_args(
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
            if let Some((pat_name, pat_args)) = pat.as_named() {
                if impl_params.contains(pat_name) && pat_args.is_empty() {
                    if let Some(&prev) = env.get(pat_name) {
                        if prev != conc {
                            return false;
                        }
                    } else {
                        env.insert(pat_name.to_string(), conc);
                    }
                    continue;
                }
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

    pub(super) fn build_func_sig(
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

    pub(super) fn topo_sort_decls(&self) -> Result<Vec<TypeDecl>, String> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Visit {
            Unvisited,
            Visiting,
            Done,
        }

        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum Node {
            Struct(usize),
            Enum(usize),
            List(usize),
            Map(usize),
            Pool(usize),
            Shared(usize),
            Weak(usize),
            Mutex(usize),
            RwLock(usize),
            Thread(usize),
            Channel(usize),
            Sender(usize),
            Receiver(usize),
            Future(usize),
        }

        fn dfs(
            node: Node,
            structs: &[MonoStructDef],
            enums: &[MonoEnumDef],
            state: &mut HashMap<Node, Visit>,
            order: &mut Vec<TypeDecl>,
        ) -> Result<(), String> {
            match state.get(&node).copied().unwrap_or(Visit::Unvisited) {
                Visit::Done => return Ok(()),
                Visit::Visiting => {
                    let name = match node {
                        Node::Struct(i) => structs[i].display_name.as_str(),
                        Node::Enum(i) => enums[i].display_name.as_str(),
                        Node::List(_) => "List",
                        Node::Map(_) => "Map",
                        Node::Pool(_) => "Pool",
                        Node::Shared(_) => "Shared",
                        Node::Weak(_) => "Weak",
                        Node::Mutex(_) => "Mutex",
                        Node::RwLock(_) => "RwLock",
                        Node::Thread(_) => "Thread",
                        Node::Channel(_) => "Channel",
                        Node::Sender(_) => "Sender",
                        Node::Receiver(_) => "Receiver",
                        Node::Future(_) => "Task",
                    };
                    return Err(format!(
                        "recursive type definition '{name}' has infinite size by value"
                    ));
                }
                Visit::Unvisited => {}
            }

            state.insert(node, Visit::Visiting);
            match node {
                Node::Struct(i) => {
                    for f in &structs[i].fields {
                        match f.ty {
                            Type::Struct(sid) => dfs(Node::Struct(sid.0), structs, enums, state, order)?,
                            Type::Enum(eid) => dfs(Node::Enum(eid.0), structs, enums, state, order)?,
                            Type::List(lid) => dfs(Node::List(lid.0), structs, enums, state, order)?,
                            Type::Map(mid) => dfs(Node::Map(mid.0), structs, enums, state, order)?,
                            Type::Pool(pid) => dfs(Node::Pool(pid.0), structs, enums, state, order)?,
                            Type::Shared(sc) => dfs(Node::Shared(sc.0), structs, enums, state, order)?,
                            Type::Weak(wc) => dfs(Node::Weak(wc.0), structs, enums, state, order)?,
                            Type::Mutex(mc) => dfs(Node::Mutex(mc.0), structs, enums, state, order)?,
                            Type::RwLock(rc) => dfs(Node::RwLock(rc.0), structs, enums, state, order)?,
                            Type::Thread(tc) => dfs(Node::Thread(tc.0), structs, enums, state, order)?,
                            Type::Channel(cc) => dfs(Node::Channel(cc.0), structs, enums, state, order)?,
                            Type::Sender(sc) => dfs(Node::Sender(sc.0), structs, enums, state, order)?,
                            Type::Receiver(rc) => dfs(Node::Receiver(rc.0), structs, enums, state, order)?,
                            Type::Future(fc) => dfs(Node::Future(fc.0), structs, enums, state, order)?,
                            _ => {}
                        }
                    }
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Struct(StructId(i)));
                }
                Node::Enum(i) => {
                    for v in &enums[i].variants {
                        for &ty in &v.fields {
                            match ty {
                                Type::Struct(sid) => {
                                    dfs(Node::Struct(sid.0), structs, enums, state, order)?
                                }
                                Type::Enum(eid) => {
                                    dfs(Node::Enum(eid.0), structs, enums, state, order)?
                                }
                                Type::List(lid) => {
                                    dfs(Node::List(lid.0), structs, enums, state, order)?
                                }
                                Type::Map(mid) => {
                                    dfs(Node::Map(mid.0), structs, enums, state, order)?
                                }
                                Type::Pool(pid) => {
                                    dfs(Node::Pool(pid.0), structs, enums, state, order)?
                                }
                                Type::Shared(sc) => {
                                    dfs(Node::Shared(sc.0), structs, enums, state, order)?
                                }
                                Type::Weak(wc) => {
                                    dfs(Node::Weak(wc.0), structs, enums, state, order)?
                                }
                                Type::Mutex(mc) => {
                                    dfs(Node::Mutex(mc.0), structs, enums, state, order)?
                                }
                                Type::RwLock(rc) => {
                                    dfs(Node::RwLock(rc.0), structs, enums, state, order)?
                                }
                                Type::Thread(tc) => {
                                    dfs(Node::Thread(tc.0), structs, enums, state, order)?
                                }
                                Type::Channel(cc) => {
                                    dfs(Node::Channel(cc.0), structs, enums, state, order)?
                                }
                                Type::Sender(sc) => {
                                    dfs(Node::Sender(sc.0), structs, enums, state, order)?
                                }
                                Type::Receiver(rc) => {
                                    dfs(Node::Receiver(rc.0), structs, enums, state, order)?
                                }
                                Type::Future(fc) => {
                                    dfs(Node::Future(fc.0), structs, enums, state, order)?
                                }
                                _ => {}
                            }
                        }
                    }
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Enum(EnumId(i)));
                }
                Node::List(i) => {
                    // List<T> holds a heap pointer `T*`, so it has no value-size cycle with `T`.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::List(ListId(i)));
                }
                Node::Map(i) => {
                    // Map<K, V> holds a heap pointer `Slot*`, so it has no value-size cycle with K or V.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Map(MapId(i)));
                }
                Node::Pool(i) => {
                    // Pool<T> holds heap pointers (`slots`, `values`, `dense_to_slot`), so no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Pool(PoolId(i)));
                }
                Node::Shared(i) => {
                    // Shared<T> holds a heap pointer `Ctrl*`, so it has no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Shared(SharedId(i)));
                }
                Node::Weak(i) => {
                    // Weak<T> holds a heap pointer `Ctrl*`, so it has no value-size cycle.
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Weak(WeakId(i)));
                }
                Node::Mutex(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Mutex(MutexId(i)));
                }
                Node::RwLock(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::RwLock(RwLockId(i)));
                }
                Node::Thread(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Thread(ThreadId(i)));
                }
                Node::Channel(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Channel(ChannelId(i)));
                }
                Node::Sender(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Sender(SenderId(i)));
                }
                Node::Receiver(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Receiver(ReceiverId(i)));
                }
                Node::Future(i) => {
                    state.insert(node, Visit::Done);
                    order.push(TypeDecl::Future(FutureId(i)));
                }
            }
            Ok(())
        }

        let mut state = HashMap::new();
        let mut order = Vec::with_capacity(
            self.mono_structs.len()
                + self.mono_enums.len()
                + self.mono_lists.len()
                + self.mono_maps.len()
                + self.mono_pools.len()
                + self.mono_shares.len()
                + self.mono_weaks.len()
                + self.mono_mutexes.len()
                + self.mono_rwlocks.len()
                + self.mono_threads.len()
                + self.mono_channels.len()
                + self.mono_senders.len()
                + self.mono_receivers.len(),
        );
        for i in 0..self.mono_lists.len() {
            dfs(
                Node::List(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_maps.len() {
            dfs(
                Node::Map(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_pools.len() {
            dfs(
                Node::Pool(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_shares.len() {
            dfs(
                Node::Shared(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_weaks.len() {
            dfs(
                Node::Weak(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_mutexes.len() {
            dfs(Node::Mutex(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_rwlocks.len() {
            dfs(Node::RwLock(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_threads.len() {
            dfs(Node::Thread(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_channels.len() {
            dfs(Node::Channel(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_senders.len() {
            dfs(Node::Sender(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_receivers.len() {
            dfs(Node::Receiver(i), &self.mono_structs, &self.mono_enums, &mut state, &mut order)?;
        }
        for i in 0..self.mono_structs.len() {
            dfs(
                Node::Struct(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        for i in 0..self.mono_enums.len() {
            dfs(
                Node::Enum(i),
                &self.mono_structs,
                &self.mono_enums,
                &mut state,
                &mut order,
            )?;
        }
        Ok(order)
    }

    pub(super) fn compute_shared_cycle_warnings(&self) -> Vec<String> {
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum CycleNode {
            Struct(usize),
            Enum(usize),
            List(usize),
            Map(usize),
            Pool(usize),
            Shared(usize),
            Mutex(usize),
            RwLock(usize),
            Channel(usize),
            Sender(usize),
            Receiver(usize),
        }

        let strong_target = |ty: Type| -> Option<CycleNode> {
            match ty {
                Type::Struct(sid) => Some(CycleNode::Struct(sid.0)),
                Type::Enum(eid) => Some(CycleNode::Enum(eid.0)),
                Type::List(lid) => Some(CycleNode::List(lid.0)),
                Type::Map(mid) => Some(CycleNode::Map(mid.0)),
                Type::Pool(pid) => Some(CycleNode::Pool(pid.0)),
                Type::Shared(sc) => Some(CycleNode::Shared(sc.0)),
                Type::Mutex(mc) => Some(CycleNode::Mutex(mc.0)),
                Type::RwLock(rc) => Some(CycleNode::RwLock(rc.0)),
                Type::Channel(cc) => Some(CycleNode::Channel(cc.0)),
                Type::Sender(sc) => Some(CycleNode::Sender(sc.0)),
                Type::Receiver(rc) => Some(CycleNode::Receiver(rc.0)),
                // `Weak<T>`, `Handle<T>`, and `ArenaRef<T>` are non-owning and break strong cycles.
                _ => None,
            }
        };

        let mut nodes = Vec::new();
        let mut node_idx = HashMap::new();
        let mut push_node = |n: CycleNode| {
            let id = nodes.len();
            nodes.push(n);
            node_idx.insert(n, id);
        };
        for i in 0..self.mono_structs.len() {
            push_node(CycleNode::Struct(i));
        }
        for i in 0..self.mono_enums.len() {
            push_node(CycleNode::Enum(i));
        }
        for i in 0..self.mono_lists.len() {
            push_node(CycleNode::List(i));
        }
        for i in 0..self.mono_maps.len() {
            push_node(CycleNode::Map(i));
        }
        for i in 0..self.mono_pools.len() {
            push_node(CycleNode::Pool(i));
        }
        for i in 0..self.mono_shares.len() {
            push_node(CycleNode::Shared(i));
        }
        for i in 0..self.mono_mutexes.len() {
            push_node(CycleNode::Mutex(i));
        }
        for i in 0..self.mono_rwlocks.len() {
            push_node(CycleNode::RwLock(i));
        }
        for i in 0..self.mono_channels.len() {
            push_node(CycleNode::Channel(i));
        }
        for i in 0..self.mono_senders.len() {
            push_node(CycleNode::Sender(i));
        }
        for i in 0..self.mono_receivers.len() {
            push_node(CycleNode::Receiver(i));
        }

        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for (u, &node) in nodes.iter().enumerate() {
            let mut add_edge = |ty: Type| {
                if let Some(target) = strong_target(ty) {
                    if let Some(&v) = node_idx.get(&target) {
                        if !adj[u].contains(&v) {
                            adj[u].push(v);
                        }
                    }
                }
            };
            match node {
                CycleNode::Struct(i) => {
                    for f in &self.mono_structs[i].fields {
                        add_edge(f.ty);
                    }
                }
                CycleNode::Enum(i) => {
                    for v in &self.mono_enums[i].variants {
                        for &ty in &v.fields {
                            add_edge(ty);
                        }
                    }
                }
                CycleNode::List(i) => add_edge(self.mono_lists[i].elem_ty),
                CycleNode::Map(i) => {
                    add_edge(self.mono_maps[i].key_ty);
                    add_edge(self.mono_maps[i].val_ty);
                }
                CycleNode::Pool(i) => add_edge(self.mono_pools[i].elem_ty),
                CycleNode::Shared(i) => add_edge(self.mono_shares[i].elem_ty),
                CycleNode::Mutex(i) => add_edge(self.mono_mutexes[i].elem_ty),
                CycleNode::RwLock(i) => add_edge(self.mono_rwlocks[i].elem_ty),
                CycleNode::Channel(i) => add_edge(self.mono_channels[i].elem_ty),
                CycleNode::Sender(i) => add_edge(self.mono_senders[i].elem_ty),
                CycleNode::Receiver(i) => add_edge(self.mono_receivers[i].elem_ty),
            }
        }

        struct Tarjan<'a> {
            adj: &'a [Vec<usize>],
            next_index: usize,
            index: Vec<Option<usize>>,
            lowlink: Vec<usize>,
            on_stack: Vec<bool>,
            stack: Vec<usize>,
            sccs: Vec<Vec<usize>>,
        }

        impl<'a> Tarjan<'a> {
            fn strongconnect(&mut self, v: usize) {
                let idx = self.next_index;
                self.next_index += 1;
                self.index[v] = Some(idx);
                self.lowlink[v] = idx;
                self.stack.push(v);
                self.on_stack[v] = true;

                for &w in &self.adj[v] {
                    if self.index[w].is_none() {
                        self.strongconnect(w);
                        self.lowlink[v] = self.lowlink[v].min(self.lowlink[w]);
                    } else if self.on_stack[w] {
                        let w_idx = self.index[w].expect("visited node index");
                        self.lowlink[v] = self.lowlink[v].min(w_idx);
                    }
                }

                if self.lowlink[v] == idx {
                    let mut scc = Vec::new();
                    while let Some(w) = self.stack.pop() {
                        self.on_stack[w] = false;
                        scc.push(w);
                        if w == v {
                            break;
                        }
                    }
                    self.sccs.push(scc);
                }
            }
        }

        let mut tarjan = Tarjan {
            adj: &adj,
            next_index: 0,
            index: vec![None; nodes.len()],
            lowlink: vec![0; nodes.len()],
            on_stack: vec![false; nodes.len()],
            stack: Vec::new(),
            sccs: Vec::new(),
        };
        for v in 0..nodes.len() {
            if tarjan.index[v].is_none() {
                tarjan.strongconnect(v);
            }
        }

        let node_name = |node: CycleNode| -> String {
            match node {
                CycleNode::Struct(i) => self.mono_structs[i].display_name.clone(),
                CycleNode::Enum(i) => self.mono_enums[i].display_name.clone(),
                CycleNode::List(i) => self.mono_lists[i].display_name.clone(),
                CycleNode::Map(i) => self.mono_maps[i].display_name.clone(),
                CycleNode::Pool(i) => self.mono_pools[i].display_name.clone(),
                CycleNode::Shared(i) => self.mono_shares[i].display_name.clone(),
                CycleNode::Mutex(i) => self.mono_mutexes[i].display_name.clone(),
                CycleNode::RwLock(i) => self.mono_rwlocks[i].display_name.clone(),
                CycleNode::Channel(i) => self.mono_channels[i].display_name.clone(),
                CycleNode::Sender(i) => self.mono_senders[i].display_name.clone(),
                CycleNode::Receiver(i) => self.mono_receivers[i].display_name.clone(),
            }
        };

        let mut warnings = Vec::new();
        for mut scc in tarjan.sccs {
            let is_cycle = scc.len() > 1 || (scc.len() == 1 && adj[scc[0]].contains(&scc[0]));
            let involves_shared = scc
                .iter()
                .any(|&idx| matches!(nodes[idx], CycleNode::Shared(_)));
            if is_cycle && involves_shared {
                scc.sort_unstable();
                let involved: Vec<String> = scc.iter().map(|&idx| node_name(nodes[idx])).collect();
                warnings.push(format!(
                    "potential strong reference cycle involving Shared types: {}; break strong cycles with Weak<T> or Pool<T>/Handle<T> to avoid memory leaks",
                    involved.join(", ")
                ));
            }
        }
        warnings
    }

    pub(super) fn unify_type_ref(
        &mut self,
        pattern: &TypeRef,
        concrete: Type,
        generic_names: &HashSet<&str>,
        inferred: &mut HashMap<String, Type>,
        outer_env: &HashMap<String, Type>,
    ) -> Result<(), String> {
        let Some((pat_name, pat_args)) = pattern.as_named() else {
            return Ok(());
        };
        if generic_names.contains(pat_name) && pat_args.is_empty() {
            if let Some(&existing) = inferred.get(pat_name) {
                if existing != concrete {
                    return Err(err(
                        pattern.span,
                        &format!(
                            "conflicting inferred types for generic parameter '{}': {} vs {}",
                            pat_name,
                            self.format_type(existing),
                            self.format_type(concrete)
                        ),
                    ));
                }
            } else {
                inferred.insert(pat_name.to_string(), concrete);
            }
            return Ok(());
        }

        match (pat_name, concrete) {
            ("Int" | "Int64", Type::Int)
            | ("Int32", Type::Int32)
            | ("Int16", Type::Int16)
            | ("Int8", Type::Int8)
            | ("UInt64", Type::UInt64)
            | ("UInt32", Type::UInt32)
            | ("UInt16", Type::UInt16)
            | ("UInt8", Type::UInt8)
            | ("Float" | "Float64", Type::Float)
            | ("Float32", Type::Float32)
            | ("Bool", Type::Bool)
            | ("String", Type::String)
            | ("Span", Type::Span)
            | ("Ptr", Type::Ptr)
            | ("File", Type::File)
            | ("Arena", Type::Arena) => Ok(()),
            ("List", Type::List(lid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_lists[lid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Map", Type::Map(mid)) => {
                if pat_args.len() == 2 {
                    let key_ty = self.mono_maps[mid.0].key_ty;
                    let val_ty = self.mono_maps[mid.0].val_ty;
                    self.unify_type_ref(&pat_args[0], key_ty, generic_names, inferred, outer_env)?;
                    self.unify_type_ref(&pat_args[1], val_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Handle", Type::Handle(hid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_handles[hid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Pool", Type::Pool(pid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_pools[pid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("ArenaRef", Type::ArenaRef(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_arena_refs[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Shared", Type::Shared(sid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_shares[sid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Weak", Type::Weak(wid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_weaks[wid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Mutex", Type::Mutex(mid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_mutexes[mid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("RwLock", Type::RwLock(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_rwlocks[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Thread", Type::Thread(tid)) => {
                if pat_args.len() == 1 {
                    let ret_ty = self.mono_threads[tid.0].ret_ty;
                    self.unify_type_ref(&pat_args[0], ret_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Channel", Type::Channel(cid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_channels[cid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Sender", Type::Sender(sid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_senders[sid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            ("Receiver", Type::Receiver(rid)) => {
                if pat_args.len() == 1 {
                    let elem_ty = self.mono_receivers[rid.0].elem_ty;
                    self.unify_type_ref(&pat_args[0], elem_ty, generic_names, inferred, outer_env)?;
                }
                Ok(())
            }
            (name, Type::Struct(sid)) if self.struct_defs.contains_key(name) => {
                let (raw_name, conc_args) = self
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == sid).then(|| (n.clone(), a.clone())))
                    .expect("struct in cache");
                if raw_name == name && pat_args.len() == conc_args.len() {
                    for (pa, &ca) in pat_args.iter().zip(conc_args.iter()) {
                        self.unify_type_ref(pa, ca, generic_names, inferred, outer_env)?;
                    }
                }
                Ok(())
            }
            (name, Type::Enum(eid)) if self.enum_defs.contains_key(name) => {
                let (raw_name, conc_args) = self
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                    .expect("enum in cache");
                if raw_name == name && pat_args.len() == conc_args.len() {
                    for (pa, &ca) in pat_args.iter().zip(conc_args.iter()) {
                        self.unify_type_ref(pa, ca, generic_names, inferred, outer_env)?;
                    }
                }
                Ok(())
            }
            _ => {
                let _ = outer_env;
                Ok(())
            }
        }
    }
}
