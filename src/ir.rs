use std::collections::{HashMap, HashSet};

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::typecheck::{
    ArenaRefId, CallbackSig, ChannelId, EnumId, ExternAbiType, HandleId, ListId, MapId,
    MonoArenaRefDef, MonoChannelDef, MonoEnumDef, MonoHandleDef, MonoListDef, MonoMapDef,
    MonoMutexDef, MonoPoolDef, MonoReceiverDef, MonoRwLockDef, MonoSenderDef, MonoSharedDef,
    MonoStructDef, MonoThreadDef, MonoWeakDef, MutexId, PoolId, ReceiverId, RwLockId, SenderId,
    SharedId, StructId, ThreadId, Type, TypeDecl, TypedCallArg, TypedExpr, TypedExprKind,
    TypedExternFunc, TypedFieldInit, TypedFunction, TypedMatchArm, TypedParam, TypedPattern,
    TypedProgram, TypedStmt, WeakId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlagKey {
    pub local: LocalId,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrProgram {
    pub externs: Vec<TypedExternFunc>,
    pub structs: Vec<MonoStructDef>,
    pub enums: Vec<MonoEnumDef>,
    pub lists: Vec<MonoListDef>,
    pub arena_refs: Vec<MonoArenaRefDef>,
    pub maps: Vec<MonoMapDef>,
    pub handles: Vec<MonoHandleDef>,
    pub pools: Vec<MonoPoolDef>,
    pub shares: Vec<MonoSharedDef>,
    pub weaks: Vec<MonoWeakDef>,
    pub mutexes: Vec<MonoMutexDef>,
    pub rwlocks: Vec<MonoRwLockDef>,
    pub threads: Vec<MonoThreadDef>,
    pub channels: Vec<MonoChannelDef>,
    pub senders: Vec<MonoSenderDef>,
    pub receivers: Vec<MonoReceiverDef>,
    pub decl_order: Vec<TypeDecl>,
    pub callbacks: Vec<IrLiftedCallback>,
    pub lifted_threads: Vec<IrLiftedThread>,
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrThreadCaptureArg {
    pub field_name: String,
    pub value: IrExpr,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrLiftedThread {
    pub id: usize,
    pub thread_id: ThreadId,
    pub fn_c_name: String,
    pub env_c_type: String,
    pub return_type: Type,
    pub captures: Vec<(String, String, Type)>,
    pub body: Vec<IrStmt>,
    pub param_drop_flags: Vec<(FlagKey, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrCaptureKind {
    Value { ty: Type, is_mut: bool },
    Callback { sig: CallbackSig },
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrCapture {
    pub outer_c_name: String,
    pub field_name: String,
    pub kind: IrCaptureKind,
    pub outer_is_mut_param: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrLiftedCallback {
    pub id: usize,
    pub fn_c_name: String,
    pub env_c_type: String,
    pub params: Vec<IrParam>,
    pub return_type: Type,
    pub captures: Vec<IrCapture>,
    pub body: Vec<IrStmt>,
    pub param_drop_flags: Vec<(FlagKey, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrFunction {
    pub name: String,
    pub c_name: String,
    pub params: Vec<IrParam>,
    pub return_type: Type,
    pub body: Vec<IrStmt>,
    pub param_drop_flags: Vec<(FlagKey, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrParam {
    Value {
        local: LocalId,
        c_name: String,
        mode: ParamMode,
        ty: Type,
    },
    Callback {
        name: String,
        c_name: String,
        sig: CallbackSig,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrStmt {
    Let {
        local: LocalId,
        c_name: String,
        ty: Type,
        value: IrExpr,
        drop_flags: Vec<(FlagKey, String)>,
    },
    Assign {
        target: IrExpr,
        op: AssignOp,
        value: IrExpr,
        drop_old: bool,
    },
    SetDropFlag {
        flag_name: String,
        active: bool,
    },
    DropDirect {
        local_c_name: String,
        path: Vec<String>,
        ty: Type,
    },
    DropIfFlag {
        flag_name: String,
        local_c_name: String,
        path: Vec<String>,
        ty: Type,
    },
    DropTemp {
        expr: IrExpr,
    },
    Return {
        value: Option<(IrExpr, Type)>,
        drops: Vec<IrStmt>,
    },
    If {
        cond: IrExpr,
        then_body: Vec<IrStmt>,
        else_body: Option<Vec<IrStmt>>,
    },
    While {
        cond: IrExpr,
        body: Vec<IrStmt>,
    },
    For {
        var_c_name: String,
        mutable: bool,
        elem_ty: Type,
        iter: IrExpr,
        drop_temp_iter: bool,
        body: Vec<IrStmt>,
    },
    Match {
        expr: IrExpr,
        scrutinee_ty: Type,
        move_scrutinee: bool,
        arms: Vec<IrMatchArm>,
    },
    Break,
    Continue,
    Scope(Vec<IrStmt>),
    Expr(IrExpr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub arm_drop_flags: Vec<(FlagKey, String)>,
    pub body: Vec<IrStmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrPattern {
    Wildcard,
    Binding {
        local: LocalId,
        c_name: String,
        ty: Type,
        moved_in: bool,
    },
    Int(i64),
    Bool(bool),
    String(String),
    Variant {
        enum_id: EnumId,
        variant_idx: usize,
        bindings: Vec<IrPattern>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrCallArg {
    Value {
        mode: ParamMode,
        expr: IrExpr,
    },
    CallbackLiteral {
        cb_id: usize,
        captures: Vec<IrCapture>,
    },
    CallbackParam {
        c_name: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrFieldInit {
    pub name: String,
    pub value: IrExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrExpr {
    pub kind: IrExprKind,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    StringLit(String),
    Var {
        c_name: String,
        is_mut_param: bool,
    },
    ListNew {
        list_id: ListId,
    },
    ListLit {
        list_id: ListId,
        items: Vec<IrExpr>,
    },
    Index {
        base: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    FieldAccess {
        base: Box<IrExpr>,
        field: String,
    },
    StructLit {
        struct_id: StructId,
        fields: Vec<IrFieldInit>,
    },
    EnumLit {
        enum_id: EnumId,
        variant_idx: usize,
        fields: Vec<IrExpr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<IrExpr>,
    },
    Binary {
        left: Box<IrExpr>,
        op: BinaryOp,
        right: Box<IrExpr>,
    },
    StringConcat {
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },
    StringLen {
        expr: Box<IrExpr>,
    },
    ListLen {
        expr: Box<IrExpr>,
    },
    ListPush {
        list: Box<IrExpr>,
        item: Box<IrExpr>,
    },
    ListPop {
        list: Box<IrExpr>,
        option_enum: EnumId,
    },
    ListSwap {
        list: Box<IrExpr>,
        i: Box<IrExpr>,
        j: Box<IrExpr>,
    },
    Call {
        c_callee: String,
        args: Vec<IrCallArg>,
    },
    CallbackCall {
        callee_c: String,
        args: Vec<IrCallArg>,
    },
    ListWithPairMut {
        list: Box<IrExpr>,
        i: Box<IrExpr>,
        j: Box<IrExpr>,
        elem_ty: Type,
        callback: Box<IrCallArg>,
    },
    SpanNew {
        start: Box<IrExpr>,
        len: Box<IrExpr>,
    },
    SpanStart {
        expr: Box<IrExpr>,
    },
    SpanLen {
        expr: Box<IrExpr>,
    },
    StringSlice {
        s: Box<IrExpr>,
        span: Box<IrExpr>,
    },
    ArenaNew,
    ArenaAllocStr {
        arena: Box<IrExpr>,
        s: Box<IrExpr>,
    },
    ArenaSlice {
        arena: Box<IrExpr>,
        span: Box<IrExpr>,
    },
    ArenaBytesUsed {
        arena: Box<IrExpr>,
    },
    ArenaAlloc {
        arena: Box<IrExpr>,
        elem_ty: Type,
        ref_id: ArenaRefId,
        val: Box<IrExpr>,
    },
    ArenaGet {
        arena: Box<IrExpr>,
        elem_ty: Type,
        r: Box<IrExpr>,
    },
    ArenaSet {
        arena: Box<IrExpr>,
        elem_ty: Type,
        r: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    ArenaWithMut {
        arena: Box<IrExpr>,
        elem_ty: Type,
        r: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    MapNew {
        map_id: MapId,
    },
    MapLen {
        expr: Box<IrExpr>,
    },
    MapContains {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
    },
    MapInsert {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    MapRemove {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
        option_enum: EnumId,
    },
    MapWith {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    MapWithMut {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    MapUpsert {
        map: Box<IrExpr>,
        key: Box<IrExpr>,
        default_val: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    PoolNew {
        pool_id: PoolId,
    },
    PoolLen {
        expr: Box<IrExpr>,
    },
    PoolInsert {
        pool: Box<IrExpr>,
        val: Box<IrExpr>,
        handle_id: HandleId,
    },
    PoolContains {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
    },
    PoolRemove {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
        option_enum: EnumId,
    },
    PoolGet {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
    },
    PoolWith {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    PoolWithMut {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    PoolWithPairMut {
        pool: Box<IrExpr>,
        h1: Box<IrExpr>,
        h2: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    SharedNew {
        shared_id: SharedId,
        val: Box<IrExpr>,
    },
    SharedWith {
        shared: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    SharedGet {
        expr: Box<IrExpr>,
    },
    SharedDowngrade {
        expr: Box<IrExpr>,
        weak_id: WeakId,
    },
    SharedStrongCount {
        expr: Box<IrExpr>,
    },
    SharedWeakCount {
        expr: Box<IrExpr>,
    },
    WeakUpgrade {
        weak: Box<IrExpr>,
        shared_id: SharedId,
        option_enum: EnumId,
    },
    WeakStrongCount {
        expr: Box<IrExpr>,
    },
    WeakWeakCount {
        expr: Box<IrExpr>,
    },
    MutexNew {
        mutex_id: MutexId,
        val: Box<IrExpr>,
    },
    MutexLock {
        mutex: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    MutexGet {
        expr: Box<IrExpr>,
    },
    RwLockNew {
        rwlock_id: RwLockId,
        val: Box<IrExpr>,
    },
    RwLockRead {
        rwlock: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    RwLockWrite {
        rwlock: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    RwLockGet {
        expr: Box<IrExpr>,
    },
    SpawnThread {
        lifted_id: usize,
        thread_id: ThreadId,
        captures: Vec<IrThreadCaptureArg>,
    },
    ThreadJoin {
        thread: Box<IrExpr>,
    },
    ChannelNew {
        channel_id: ChannelId,
    },
    ChannelBounded {
        channel_id: ChannelId,
        cap: Box<IrExpr>,
    },
    ChannelSender {
        channel: Box<IrExpr>,
        sender_id: SenderId,
    },
    ChannelReceiver {
        channel: Box<IrExpr>,
        receiver_id: ReceiverId,
    },
    ChannelSend {
        channel: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    ChannelRecv {
        channel: Box<IrExpr>,
        option_enum: EnumId,
    },
    ChannelClose {
        channel: Box<IrExpr>,
    },
    SenderSend {
        sender: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    SenderClose {
        sender: Box<IrExpr>,
    },
    ReceiverRecv {
        receiver: Box<IrExpr>,
        option_enum: EnumId,
    },
    Clone {
        expr: Box<IrExpr>,
    },
    Println {
        arg: Box<IrExpr>,
    },
    StringByteAt {
        s: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    StringWithCstr {
        s: Box<IrExpr>,
        callback: Box<IrCallArg>,
    },
    PtrNull,
    PtrIsNull {
        ptr: Box<IrExpr>,
    },
    PtrOffset {
        ptr: Box<IrExpr>,
        bytes: Box<IrExpr>,
    },
    PtrReadByte {
        ptr: Box<IrExpr>,
    },
    PtrWriteByte {
        ptr: Box<IrExpr>,
        byte: Box<IrExpr>,
    },
    PtrReadInt {
        ptr: Box<IrExpr>,
    },
    PtrWriteInt {
        ptr: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    PtrToString {
        ptr: Box<IrExpr>,
    },
    PtrToStringLen {
        ptr: Box<IrExpr>,
        len: Box<IrExpr>,
    },
    IntToString {
        expr: Box<IrExpr>,
    },
    ExternCall {
        name: String,
        args: Vec<IrExpr>,
        arg_abis: Vec<ExternAbiType>,
        ret_abi: ExternAbiType,
    },
    FileOpen {
        path: Box<IrExpr>,
        mode: Box<IrExpr>,
        result_enum: EnumId,
    },
    FileReadAll {
        file: Box<IrExpr>,
    },
    FileReadLine {
        file: Box<IrExpr>,
        option_enum: EnumId,
    },
    FileWriteStr {
        file: Box<IrExpr>,
        s: Box<IrExpr>,
        result_enum: EnumId,
    },
    FileFlush {
        file: Box<IrExpr>,
    },
    FileClose {
        file: Box<IrExpr>,
    },
    ReadFile {
        path: Box<IrExpr>,
        result_enum: EnumId,
    },
    WriteFile {
        path: Box<IrExpr>,
        contents: Box<IrExpr>,
        result_enum: EnumId,
    },
    StdinReadLine {
        option_enum: EnumId,
    },
    ProgramArgs {
        list_id: ListId,
    },
    EnumVariantTagIs {
        expr: Box<IrExpr>,
        tag: usize,
    },
    EnumVariantField {
        expr: Box<IrExpr>,
        variant_idx: usize,
        field_idx: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum InitState {
    Owned,
    Moved,
    MaybeMoved,
    Partial(Vec<(String, InitState)>),
}

#[derive(Clone)]
struct LocalMeta {
    name: String,
    c_name: String,
    ty: Type,
    is_borrowed_param: bool,
    is_mut_param: bool,
    needs_drop: bool,
}

#[derive(Clone)]
struct PlaceInfo {
    local: LocalId,
    path: Vec<String>,
    label: String,
}

struct LoopExitStates {
    continue_states: Vec<HashMap<LocalId, InitState>>,
    break_states: Vec<HashMap<LocalId, InitState>>,
}

pub fn lower_and_check(program: &TypedProgram) -> Result<IrProgram, String> {
    let mut callbacks = Vec::new();
    let mut next_cb_id = 0usize;
    let mut lifted_threads = Vec::new();
    let mut next_thread_id = 0usize;
    let mut ir_functions = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        ir_functions.push(lower_function(
            func,
            &program.structs,
            &program.enums,
            &mut callbacks,
            &mut next_cb_id,
            &mut lifted_threads,
            &mut next_thread_id,
        )?);
    }

    callbacks.sort_by_key(|c| c.id);
    lifted_threads.sort_by_key(|t| t.id);
    Ok(IrProgram {
        externs: program.externs.clone(),
        structs: program.structs.clone(),
        enums: program.enums.clone(),
        lists: program.lists.clone(),
        arena_refs: program.arena_refs.clone(),
        maps: program.maps.clone(),
        handles: program.handles.clone(),
        pools: program.pools.clone(),
        shares: program.shares.clone(),
        weaks: program.weaks.clone(),
        mutexes: program.mutexes.clone(),
        rwlocks: program.rwlocks.clone(),
        threads: program.threads.clone(),
        channels: program.channels.clone(),
        senders: program.senders.clone(),
        receivers: program.receivers.clone(),
        decl_order: program.decl_order.clone(),
        callbacks,
        lifted_threads,
        functions: ir_functions,
    })
}

fn lower_function(
    func: &TypedFunction,
    structs: &[MonoStructDef],
    enums: &[MonoEnumDef],
    callbacks_out: &mut Vec<IrLiftedCallback>,
    next_cb_id: &mut usize,
    lifted_threads_out: &mut Vec<IrLiftedThread>,
    next_thread_id: &mut usize,
) -> Result<IrFunction, String> {
    let mut ctx = LowerCtx {
        func_name: &func.name,
        structs,
        enums,
        callbacks_out,
        next_cb_id,
        lifted_threads_out,
        next_thread_id,
        callback_params: HashMap::new(),
        locals: Vec::new(),
        used_c_names: HashSet::new(),
        scopes: vec![Vec::new()],
        name_scopes: vec![HashMap::new()],
        states: HashMap::new(),
        loop_stack: Vec::new(),
        active_for_borrows: HashMap::new(),
        temp_counter: 0,
        suppress_flag_writes: false,
        in_flight_try_drops: Vec::new(),
    };

    let mut ir_params = Vec::with_capacity(func.params.len());
    for p in &func.params {
        match p {
            TypedParam::Value { mode, name, ty } => {
                let is_borrowed = *mode != ParamMode::Move;
                let is_mut_param = *mode == ParamMode::Mut;
                let id = ctx.alloc_local(name.clone(), *ty, is_borrowed, is_mut_param);
                let c_name = ctx.locals[id.0].c_name.clone();
                if !is_borrowed {
                    ctx.states.insert(id, InitState::Owned);
                }
                ir_params.push(IrParam::Value {
                    local: id,
                    c_name,
                    mode: *mode,
                    ty: *ty,
                });
            }
            TypedParam::Callback { name, sig } => {
                let base_c = format!("noor_{name}");
                ctx.used_c_names.insert(base_c.clone());
                ctx.callback_params.insert(name.clone(), base_c.clone());
                ir_params.push(IrParam::Callback {
                    name: name.clone(),
                    c_name: base_c,
                    sig: sig.clone(),
                });
            }
        }
    }

    let (mut body, terminated) = ctx.lower_block(&func.body, false)?;
    if !terminated {
        let root_scope = ctx.scopes[0].clone();
        let drops = ctx.emit_drops_for_locals(&root_scope);
        body.extend(drops);
    }

    // Collect only the drop flags actually checked by `DropIfFlag`.
    let mut active_flags: HashSet<String> = HashSet::new();
    collect_active_flags(&body, &mut active_flags);

    // Prune unused `SetDropFlag` instructions and attach active flag declarations to their `Let` / params / arms.
    prune_unused_flags(&mut body, &active_flags);

    let mut param_drop_flags = Vec::new();
    for p in &ir_params {
        if let IrParam::Value { local, mode, .. } = p {
            if *mode == ParamMode::Move {
                for (fk, fname) in ctx.all_flag_decls_for_local(*local) {
                    if active_flags.contains(&fname) {
                        param_drop_flags.push((fk, fname));
                    }
                }
            }
        }
    }
    attach_let_and_arm_flags(&mut body, &ctx, &active_flags);

    Ok(IrFunction {
        name: func.name.clone(),
        c_name: func.c_name.clone(),
        params: ir_params,
        return_type: func.return_type,
        body,
        param_drop_flags,
    })
}

struct LowerCtx<'a> {
    func_name: &'a str,
    structs: &'a [MonoStructDef],
    enums: &'a [MonoEnumDef],
    callbacks_out: &'a mut Vec<IrLiftedCallback>,
    next_cb_id: &'a mut usize,
    lifted_threads_out: &'a mut Vec<IrLiftedThread>,
    next_thread_id: &'a mut usize,
    callback_params: HashMap<String, String>,
    locals: Vec<LocalMeta>,
    used_c_names: HashSet<String>,
    scopes: Vec<Vec<LocalId>>,
    name_scopes: Vec<HashMap<String, LocalId>>,
    states: HashMap<LocalId, InitState>,
    loop_stack: Vec<(usize, LoopExitStates)>,
    active_for_borrows: HashMap<LocalId, usize>,
    temp_counter: usize,
    suppress_flag_writes: bool,
    in_flight_try_drops: Vec<(IrExpr, Type)>,
}

impl<'a> LowerCtx<'a> {
    fn type_needs_drop(&self, ty: Type) -> bool {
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
            | Type::Arena
            | Type::File => true,
            Type::Struct(sid) => self.structs[sid.0].needs_drop,
            Type::Enum(eid) => self.enums[eid.0].needs_drop,
            _ => false,
        }
    }

    fn next_temp_name(&mut self, prefix: &str) -> String {
        let id = self.temp_counter;
        self.temp_counter += 1;
        format!("{prefix}_{id}")
    }

    fn has_custom_drop(&self, ty: Type) -> bool {
        match ty {
            Type::Struct(sid) => self.structs[sid.0].drop_fn.is_some(),
            Type::Enum(eid) => self.enums[eid.0].drop_fn.is_some(),
            _ => false,
        }
    }

    fn alloc_local(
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

    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        for scope in self.name_scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some(id);
            }
        }
        None
    }

    fn flag_name(&self, local: LocalId, path: &[String]) -> String {
        if path.is_empty() {
            format!("__noor_drop_{}", local.0)
        } else {
            format!("__noor_drop_{}_{}", local.0, path.join("_"))
        }
    }

    fn all_flag_decls_for_local(&self, local: LocalId) -> Vec<(FlagKey, String)> {
        let meta = &self.locals[local.0];
        if !meta.needs_drop {
            return Vec::new();
        }
        let mut out = Vec::new();
        self.collect_leaf_drop_paths(local, Vec::new(), meta.ty, &mut out);
        out
    }

    fn collect_leaf_drop_paths(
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

    fn emit_set_flags_for_place(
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

    fn lower_block(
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

    fn lower_stmt(&mut self, stmt: &TypedStmt, out: &mut Vec<IrStmt>) -> Result<bool, String> {
        match stmt {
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
                            "in function '{}': cannot reassign '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root_local.0].name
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

    fn lower_match(
        &mut self,
        expr: &TypedExpr,
        arms: &[TypedMatchArm],
        out: &mut Vec<IrStmt>,
    ) -> Result<bool, String> {
        let moves_scrutinee = arms.iter().any(|arm| pattern_binds_non_copy(&arm.pattern));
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
                        "in function '{}': cannot move out of borrowed binding '{}' inside `match` (use `.clone()`)",
                        self.func_name, place.label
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

    fn lower_pattern(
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

    fn lower_expr(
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
                            "in function '{}': cannot move field '{field}' out of indexed or temporary value",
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
                        "in function '{}': cannot move out of indexed List element (use `.pop()` or `.swap()`)",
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
                            "in function '{}': cannot call `.push()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot call `.pop()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot call `.swap()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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

            TypedExprKind::Binary { left, op, right } => {
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let ir_left = self.lower_expr(left, false, pre, post_writes, temp_drops)?;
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
                            "in function '{}': cannot call `.insert()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot call `.remove()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                        "in function '{}': cannot move out of Pool element (use `.remove()`, `.with()`, or `.clone()`)",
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
                            "in function '{}': cannot call `.with_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot call `.with_pair_mut()` on '{}' while it is borrowed by a `for` loop",
                            self.func_name, self.locals[root.0].name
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
                            "in function '{}': cannot capture '{}' in `spawn_thread` while it is borrowed by a `for` loop",
                            self.func_name, c.name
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
                        callbacks_out: self.callbacks_out,
                        next_cb_id: self.next_cb_id,
                        lifted_threads_out: self.lifted_threads_out,
                        next_thread_id: self.next_thread_id,
                        callback_params: HashMap::new(),
                        locals: Vec::new(),
                        used_c_names: HashSet::new(),
                        scopes: vec![Vec::new()],
                        name_scopes: vec![HashMap::new()],
                        states: HashMap::new(),
                        loop_stack: Vec::new(),
                        active_for_borrows: HashMap::new(),
                        temp_counter: 0,
                        suppress_flag_writes: false,
                        in_flight_try_drops: Vec::new(),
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

    fn lower_call_args(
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
                                    "in function '{}': cannot pass '{}' as `mut` while it is borrowed by a `for` loop",
                                    self.func_name, self.locals[root.0].name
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

    fn lower_callback_arg(&mut self, expr: &TypedExpr) -> Result<IrCallArg, String> {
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
                                "in function '{}': cannot mutably capture '{}' while it is borrowed by a `for` loop",
                                self.func_name, c.name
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
                        callbacks_out: self.callbacks_out,
                        next_cb_id: self.next_cb_id,
                        lifted_threads_out: self.lifted_threads_out,
                        next_thread_id: self.next_thread_id,
                        callback_params: HashMap::new(),
                        locals: Vec::new(),
                        used_c_names: HashSet::new(),
                        scopes: vec![Vec::new()],
                        name_scopes: vec![HashMap::new()],
                        states: HashMap::new(),
                        loop_stack: Vec::new(),
                        active_for_borrows: HashMap::new(),
                        temp_counter: 0,
                        suppress_flag_writes: false,
                        in_flight_try_drops: Vec::new(),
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

    fn extract_root_for_assign(&self, expr: &TypedExpr) -> Option<(LocalId, bool)> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => Some((self.lookup_local(name)?, false)),
            TypedExprKind::FieldAccess { base, .. } => self.extract_root_for_assign(base),
            TypedExprKind::Index { base, .. } => {
                let (root, _) = self.extract_root_for_assign(base)?;
                Some((root, true))
            }
            _ => None,
        }
    }

    fn lower_place_expr(
        &mut self,
        expr: &TypedExpr,
        pre: &mut Vec<IrStmt>,
        post_writes: &mut Vec<IrStmt>,
        temp_drops: &mut Vec<IrStmt>,
    ) -> Result<IrExpr, String> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => {
                let id = self.lookup_local(name).expect("typechecked variable");
                let meta = &self.locals[id.0];
                Ok(IrExpr {
                    kind: IrExprKind::Var {
                        c_name: meta.c_name.clone(),
                        is_mut_param: meta.is_mut_param,
                    },
                    ty: expr.ty,
                })
            }
            TypedExprKind::FieldAccess { base, field } => {
                let ir_base = self.lower_place_expr(base, pre, post_writes, temp_drops)?;
                Ok(IrExpr {
                    kind: IrExprKind::FieldAccess {
                        base: Box::new(ir_base),
                        field: field.clone(),
                    },
                    ty: expr.ty,
                })
            }
            TypedExprKind::Index { base, index } => {
                let ir_base = self.lower_place_expr(base, pre, post_writes, temp_drops)?;
                let ir_idx = self.lower_expr(index, false, pre, post_writes, temp_drops)?;
                Ok(IrExpr {
                    kind: IrExprKind::Index {
                        base: Box::new(ir_base),
                        index: Box::new(ir_idx),
                    },
                    ty: expr.ty,
                })
            }
            _ => unreachable!("expected place expression"),
        }
    }

    fn extract_place(&self, expr: &TypedExpr) -> Option<PlaceInfo> {
        match &expr.kind {
            TypedExprKind::Var { name, .. } => {
                let id = self.lookup_local(name)?;
                Some(PlaceInfo {
                    local: id,
                    path: Vec::new(),
                    label: name.clone(),
                })
            }
            TypedExprKind::FieldAccess { base, field } => {
                let mut parent = self.extract_place(base)?;
                parent.path.push(field.clone());
                parent.label = format!("{}.{field}", parent.label);
                Some(parent)
            }
            _ => None,
        }
    }

    fn ensure_place_readable(&self, place: &PlaceInfo) -> Result<(), String> {
        let meta = &self.locals[place.local.0];
        if meta.is_borrowed_param {
            return Ok(());
        }
        let Some(state) = self.states.get(&place.local) else {
            return Ok(());
        };
        if !path_is_fully_owned(state, &place.path) {
            return Err(format!(
                "in function '{}': use of moved or partially moved value '{}'",
                self.func_name, place.label
            ));
        }
        Ok(())
    }

    fn move_place(
        &mut self,
        place: &PlaceInfo,
        ty: Type,
        post_writes: &mut Vec<IrStmt>,
    ) -> Result<(), String> {
        if self.active_for_borrows.get(&place.local).copied().unwrap_or(0) > 0 {
            return Err(format!(
                "in function '{}': cannot move '{}' while it is borrowed by a `for` loop",
                self.func_name, place.label
            ));
        }
        let meta = &self.locals[place.local.0];
        if meta.is_borrowed_param {
            return Err(format!(
                "in function '{}': cannot move out of borrowed parameter or captured variable '{}' (use `.clone()`)",
                self.func_name, place.label
            ));
        }

        // Reject partial move out of a struct that implements custom `drop`.
        if !place.path.is_empty() {
            let mut cur_ty = meta.ty;
            for seg in &place.path {
                if self.has_custom_drop(cur_ty) {
                    return Err(format!(
                        "in function '{}': cannot partially move '{}' because '{}' implements custom `drop`",
                        self.func_name, place.label, meta.name
                    ));
                }
                let Type::Struct(sid) = cur_ty else {
                    break;
                };
                cur_ty = self.structs[sid.0]
                    .fields
                    .iter()
                    .find(|f| f.name == *seg)
                    .unwrap()
                    .ty;
            }
        }

        let state = self
            .states
            .get_mut(&place.local)
            .expect("owned local has init state");

        if !path_is_fully_owned(state, &place.path) {
            return Err(format!(
                "in function '{}': use of moved value '{}'",
                self.func_name, place.label
            ));
        }

        mark_path_moved(state, &place.path, meta.ty, self.structs);
        self.emit_set_flags_for_place(place.local, &place.path, ty, false, post_writes);
        Ok(())
    }

    fn restore_place_state(&mut self, local: LocalId, path: &[String]) -> Result<(), String> {
        let meta = &self.locals[local.0];
        if meta.is_borrowed_param {
            return Ok(());
        }
        let state = self.states.get_mut(&local).expect("owned local state");
        set_path_owned(state, path, meta.ty, self.structs);
        Ok(())
    }

    fn emit_drops_for_locals(&self, locals: &[LocalId]) -> Vec<IrStmt> {
        let mut drops = Vec::new();
        for &id in locals.iter().rev() {
            let meta = &self.locals[id.0];
            if !meta.needs_drop {
                continue;
            }
            let Some(state) = self.states.get(&id) else {
                continue;
            };
            self.emit_drops_for_state(id, &meta.c_name, Vec::new(), meta.ty, state, &mut drops);
        }
        drops
    }

    fn emit_drops_for_place_overwrite(
        &self,
        local: LocalId,
        path: &[String],
        ty: Type,
    ) -> Vec<IrStmt> {
        let meta = &self.locals[local.0];
        if meta.is_borrowed_param || !self.type_needs_drop(ty) {
            return Vec::new();
        }
        let Some(root_state) = self.states.get(&local) else {
            return Vec::new();
        };
        let sub_state = get_sub_state(root_state, path);
        let mut drops = Vec::new();
        self.emit_drops_for_state(local, &meta.c_name, path.to_vec(), ty, &sub_state, &mut drops);
        drops
    }

    fn emit_drops_for_state(
        &self,
        local: LocalId,
        local_c_name: &str,
        path: Vec<String>,
        ty: Type,
        state: &InitState,
        out: &mut Vec<IrStmt>,
    ) {
        if !self.type_needs_drop(ty) {
            return;
        }
        match state {
            InitState::Moved => {}
            InitState::Owned => {
                out.push(IrStmt::DropDirect {
                    local_c_name: local_c_name.to_string(),
                    path,
                    ty,
                });
            }
            InitState::MaybeMoved => {
                if let Type::Struct(sid) = ty {
                    if self.structs[sid.0].drop_fn.is_none() {
                        for f in self.structs[sid.0].fields.iter().rev() {
                            let mut fp = path.clone();
                            fp.push(f.name.clone());
                            self.emit_drops_for_state(
                                local,
                                local_c_name,
                                fp,
                                f.ty,
                                &InitState::MaybeMoved,
                                out,
                            );
                        }
                        return;
                    }
                }
                let flag_name = self.flag_name(local, &path);
                out.push(IrStmt::DropIfFlag {
                    flag_name,
                    local_c_name: local_c_name.to_string(),
                    path,
                    ty,
                });
            }
            InitState::Partial(fields) => {
                let Type::Struct(sid) = ty else {
                    unreachable!("Partial state only on structs");
                };
                for (fname, fstate) in fields.iter().rev() {
                    let fty = self.structs[sid.0]
                        .fields
                        .iter()
                        .find(|f| f.name == *fname)
                        .unwrap()
                        .ty;
                    let mut fp = path.clone();
                    fp.push(fname.clone());
                    self.emit_drops_for_state(local, local_c_name, fp, fty, fstate, out);
                }
            }
        }
    }
}

fn pattern_binds_non_copy(pat: &TypedPattern) -> bool {
    match pat {
        TypedPattern::Binding { ty, .. } => !ty.is_copy(),
        TypedPattern::Variant { bindings, .. } => bindings.iter().any(pattern_binds_non_copy),
        _ => false,
    }
}

fn path_is_fully_owned(state: &InitState, path: &[String]) -> bool {
    if path.is_empty() {
        return match state {
            InitState::Owned => true,
            InitState::Moved | InitState::MaybeMoved => false,
            InitState::Partial(fields) => {
                fields.iter().all(|(_, s)| path_is_fully_owned(s, &[]))
            }
        };
    }

    match state {
        InitState::Owned => true,
        InitState::Moved | InitState::MaybeMoved => false,
        InitState::Partial(fields) => {
            let Some((_, sub)) = fields.iter().find(|(n, _)| n == &path[0]) else {
                return false;
            };
            path_is_fully_owned(sub, &path[1..])
        }
    }
}

fn get_sub_state(state: &InitState, path: &[String]) -> InitState {
    if path.is_empty() {
        return state.clone();
    }
    match state {
        InitState::Owned => InitState::Owned,
        InitState::Moved => InitState::Moved,
        InitState::MaybeMoved => InitState::MaybeMoved,
        InitState::Partial(fields) => {
            let (_, sub) = fields.iter().find(|(n, _)| n == &path[0]).unwrap();
            get_sub_state(sub, &path[1..])
        }
    }
}

fn expand_partial(ty: Type, base: &InitState, structs: &[MonoStructDef]) -> Vec<(String, InitState)> {
    let Type::Struct(sid) = ty else {
        unreachable!("expand_partial on non-struct");
    };
    let fill = match base {
        InitState::Owned => InitState::Owned,
        InitState::Moved => InitState::Moved,
        InitState::MaybeMoved => InitState::MaybeMoved,
        InitState::Partial(existing) => return existing.clone(),
    };
    structs[sid.0]
        .fields
        .iter()
        .map(|f| (f.name.clone(), fill.clone()))
        .collect()
}

fn mark_path_moved(
    state: &mut InitState,
    path: &[String],
    ty: Type,
    structs: &[MonoStructDef],
) {
    if path.is_empty() {
        *state = InitState::Moved;
        return;
    }
    let mut fields = expand_partial(ty, state, structs);
    let Type::Struct(sid) = ty else {
        unreachable!();
    };
    let field_ty = structs[sid.0]
        .fields
        .iter()
        .find(|f| f.name == path[0])
        .unwrap()
        .ty;
    let (_, sub) = fields.iter_mut().find(|(n, _)| n == &path[0]).unwrap();
    mark_path_moved(sub, &path[1..], field_ty, structs);

    if fields.iter().all(|(_, s)| *s == InitState::Moved) {
        *state = InitState::Moved;
    } else {
        *state = InitState::Partial(fields);
    }
}

fn set_path_owned(
    state: &mut InitState,
    path: &[String],
    ty: Type,
    structs: &[MonoStructDef],
) {
    if path.is_empty() {
        *state = InitState::Owned;
        return;
    }
    let mut fields = expand_partial(ty, state, structs);
    let Type::Struct(sid) = ty else {
        unreachable!();
    };
    let field_ty = structs[sid.0]
        .fields
        .iter()
        .find(|f| f.name == path[0])
        .unwrap()
        .ty;
    let (_, sub) = fields.iter_mut().find(|(n, _)| n == &path[0]).unwrap();
    set_path_owned(sub, &path[1..], field_ty, structs);

    if fields.iter().all(|(_, s)| *s == InitState::Owned) {
        *state = InitState::Owned;
    } else {
        *state = InitState::Partial(fields);
    }
}

fn merge_init_states(a: &InitState, b: &InitState) -> InitState {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (InitState::Partial(fa), _) => {
            let merged = fa
                .iter()
                .map(|(n, sa)| {
                    let sb = match b {
                        InitState::Partial(fb) => fb.iter().find(|(nb, _)| nb == n).unwrap().1.clone(),
                        other => other.clone(),
                    };
                    (n.clone(), merge_init_states(sa, &sb))
                })
                .collect();
            InitState::Partial(merged)
        }
        (_, InitState::Partial(fb)) => {
            let merged = fb
                .iter()
                .map(|(n, sb)| (n.clone(), merge_init_states(a, sb)))
                .collect();
            InitState::Partial(merged)
        }
        _ => InitState::MaybeMoved,
    }
}

fn merge_state_maps(
    a: &HashMap<LocalId, InitState>,
    b: &HashMap<LocalId, InitState>,
    _structs: &[MonoStructDef],
) -> HashMap<LocalId, InitState> {
    let mut out = HashMap::new();
    for (id, sa) in a {
        if let Some(sb) = b.get(id) {
            out.insert(*id, merge_init_states(sa, sb));
        }
    }
    out
}

fn collect_active_flags(stmts: &[IrStmt], flags: &mut HashSet<String>) {
    for stmt in stmts {
        match stmt {
            IrStmt::DropIfFlag { flag_name, .. } => {
                flags.insert(flag_name.clone());
            }
            IrStmt::Return { drops, .. } => collect_active_flags(drops, flags),
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                collect_active_flags(then_body, flags);
                if let Some(eb) = else_body {
                    collect_active_flags(eb, flags);
                }
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Scope(body) => {
                collect_active_flags(body, flags);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms {
                    collect_active_flags(&arm.body, flags);
                }
            }
            _ => {}
        }
    }
}

fn prune_unused_flags(stmts: &mut Vec<IrStmt>, active: &HashSet<String>) {
    stmts.retain(|s| match s {
        IrStmt::SetDropFlag { flag_name, .. } => active.contains(flag_name),
        _ => true,
    });
    for stmt in stmts.iter_mut() {
        match stmt {
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                prune_unused_flags(then_body, active);
                if let Some(eb) = else_body {
                    prune_unused_flags(eb, active);
                }
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Scope(body) => {
                prune_unused_flags(body, active);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms.iter_mut() {
                    prune_unused_flags(&mut arm.body, active);
                }
            }
            _ => {}
        }
    }
}

fn typed_expr_has_try(expr: &TypedExpr) -> bool {
    match &expr.kind {
        TypedExprKind::TryResult { .. } | TypedExprKind::TryOption { .. } => true,
        TypedExprKind::ListLit { items, .. } => items.iter().any(typed_expr_has_try),
        TypedExprKind::Index { base, index } => {
            typed_expr_has_try(base) || typed_expr_has_try(index)
        }
        TypedExprKind::StringConcat { left, right } | TypedExprKind::Binary { left, right, .. } => {
            typed_expr_has_try(left) || typed_expr_has_try(right)
        }
        TypedExprKind::StringLen { expr: e }
        | TypedExprKind::ListLen { expr: e }
        | TypedExprKind::ListPop { list: e, .. }
        | TypedExprKind::FieldAccess { base: e, .. }
        | TypedExprKind::Unary { expr: e, .. }
        | TypedExprKind::Move { expr: e }
        | TypedExprKind::Clone { expr: e }
        | TypedExprKind::SpanStart { expr: e }
        | TypedExprKind::SpanLen { expr: e }
        | TypedExprKind::ArenaBytesUsed { arena: e }
        | TypedExprKind::PtrIsNull { ptr: e }
        | TypedExprKind::PtrReadByte { ptr: e }
        | TypedExprKind::PtrReadInt { ptr: e }
        | TypedExprKind::PtrToString { ptr: e }
        | TypedExprKind::IntToString { expr: e }
        | TypedExprKind::FileReadAll { file: e }
        | TypedExprKind::FileReadLine { file: e, .. }
        | TypedExprKind::FileFlush { file: e }
        | TypedExprKind::FileClose { file: e }
        | TypedExprKind::ReadFile { path: e, .. }
        | TypedExprKind::Println { arg: e } => typed_expr_has_try(e),
        TypedExprKind::StringByteAt { s: a, index: b }
        | TypedExprKind::StringWithCstr { s: a, callback: b }
        | TypedExprKind::PtrOffset { ptr: a, bytes: b }
        | TypedExprKind::PtrWriteByte { ptr: a, byte: b }
        | TypedExprKind::PtrWriteInt { ptr: a, val: b }
        | TypedExprKind::PtrToStringLen { ptr: a, len: b }
        | TypedExprKind::FileOpen { path: a, mode: b, .. }
        | TypedExprKind::WriteFile { path: a, contents: b, .. }
        | TypedExprKind::SpanNew { start: a, len: b }
        | TypedExprKind::StringSlice { s: a, span: b } => {
            typed_expr_has_try(a) || typed_expr_has_try(b)
        }
        TypedExprKind::FileWriteStr { file: a, s: b, .. } => {
            typed_expr_has_try(a) || typed_expr_has_try(b)
        }
        TypedExprKind::Call { args, .. } | TypedExprKind::CallbackCall { args, .. } => args
            .iter()
            .any(|a| matches!(a, TypedCallArg::Value { expr, .. } if typed_expr_has_try(expr))),
        TypedExprKind::ExternCall { args, .. } | TypedExprKind::EnumLit { fields: args, .. } => {
            args.iter().any(typed_expr_has_try)
        }
        TypedExprKind::StructLit { fields, .. } => fields.iter().any(|f| typed_expr_has_try(&f.value)),
        _ => false,
    }
}

fn attach_let_and_arm_flags(
    stmts: &mut [IrStmt],
    ctx: &LowerCtx<'_>,
    active: &HashSet<String>,
) {
    for stmt in stmts.iter_mut() {
        match stmt {
            IrStmt::Let {
                local, drop_flags, ..
            } => {
                if local.0 < ctx.locals.len() {
                    for (fk, fname) in ctx.all_flag_decls_for_local(*local) {
                        if active.contains(&fname) {
                            drop_flags.push((fk, fname));
                        }
                    }
                }
            }
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => {
                attach_let_and_arm_flags(then_body, ctx, active);
                if let Some(eb) = else_body {
                    attach_let_and_arm_flags(eb, ctx, active);
                }
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Scope(body) => {
                attach_let_and_arm_flags(body, ctx, active);
            }
            IrStmt::Match { arms, .. } => {
                for arm in arms.iter_mut() {
                    let mut locals = Vec::new();
                    collect_pattern_moved_locals(&arm.pattern, &mut locals);
                    for lid in locals {
                        for (fk, fname) in ctx.all_flag_decls_for_local(lid) {
                            if active.contains(&fname) {
                                arm.arm_drop_flags.push((fk, fname));
                            }
                        }
                    }
                    attach_let_and_arm_flags(&mut arm.body, ctx, active);
                }
            }
            _ => {}
        }
    }
}

fn collect_pattern_moved_locals(pat: &IrPattern, out: &mut Vec<LocalId>) {
    match pat {
        IrPattern::Binding {
            local, moved_in, ..
        } => {
            if *moved_in {
                out.push(*local);
            }
        }
        IrPattern::Variant { bindings, .. } => {
            for b in bindings {
                collect_pattern_moved_locals(b, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::tokenize, parser::parse, typecheck::check};

    fn lower_src(src: &str) -> Result<IrProgram, String> {
        let tokens = tokenize(src)?;
        let program = parse(tokens)?;
        let typed = check(&program)?;
        lower_and_check(&typed)
    }

    #[test]
    fn rejects_use_after_move_and_double_move() {
        let src = r#"
            struct Box<T> { value: T, }
            fun consume(move b: Box<Int>) {
                println(b.value);
            }
            fun main() {
                let b = Box<Int> { value: 7 };
                consume(move b);
                println(b.value);
            }
        "#;
        let err = lower_src(src).unwrap_err();
        assert!(err.contains("use of moved value 'b.value'") || err.contains("use of moved"));
    }

    #[test]
    fn rejects_conditional_use_after_move_across_if() {
        let src = r#"
            struct Tracker { id: Int, }
            impl Tracker {
                fun drop(mut self) { println(self.id); }
            }
            fun consume(move t: Tracker) {}
            fun main() {
                let t = Tracker { id: 1 };
                if true {
                    consume(move t);
                }
                println(t.id);
            }
        "#;
        let err = lower_src(src).unwrap_err();
        assert!(err.contains("use of moved"));
    }

    #[test]
    fn emits_drop_flag_only_when_conditionally_moved() {
        let cond_src = r#"
            struct Tracker { id: Int, }
            impl Tracker {
                fun drop(mut self) { println(self.id); }
            }
            fun consume(move t: Tracker) {}
            fun main() {
                let t = Tracker { id: 1 };
                if true {
                    consume(move t);
                }
            }
        "#;
        let ir = lower_src(cond_src).unwrap();
        let main_fn = ir.functions.iter().find(|f| f.name == "main").unwrap();
        let IrStmt::Let { drop_flags, .. } = &main_fn.body[0] else {
            panic!("expected let");
        };
        assert_eq!(drop_flags.len(), 1);

        let uncond_src = r#"
            struct Tracker { id: Int, }
            impl Tracker {
                fun drop(mut self) { println(self.id); }
            }
            fun consume(move t: Tracker) {}
            fun main() {
                let t = Tracker { id: 1 };
                consume(move t);
            }
        "#;
        let ir2 = lower_src(uncond_src).unwrap();
        let main_fn2 = ir2.functions.iter().find(|f| f.name == "main").unwrap();
        let IrStmt::Let { drop_flags: df2, .. } = &main_fn2.body[0] else {
            panic!("expected let");
        };
        assert!(df2.is_empty());
    }

    #[test]
    fn allows_partial_move_and_rejects_moving_out_of_custom_drop() {
        let ok_src = r#"
            struct Item { id: Int, }
            struct Pair { a: Item, b: Item, }
            fun consume(move x: Item) {}
            fun main() {
                mut p = Pair { a: Item { id: 1 }, b: Item { id: 2 } };
                consume(move p.a);
                println(p.b.id);
                p.a = Item { id: 10 };
                println(p.a.id);
            }
        "#;
        assert!(lower_src(ok_src).is_ok());

        let bad_src = r#"
            struct Item { id: Int, }
            struct Guarded { a: Item, b: Item, }
            impl Guarded {
                fun drop(mut self) { println(self.b.id); }
            }
            fun consume(move x: Item) {}
            fun main() {
                let g = Guarded { a: Item { id: 1 }, b: Item { id: 2 } };
                consume(move g.a);
            }
        "#;
        let err = lower_src(bad_src).unwrap_err();
        assert!(err.contains("custom `drop`"));
    }

    #[test]
    fn rejects_move_inside_loop_without_break() {
        let bad_loop = r#"
            struct Item { id: Int, }
            fun consume(move x: Item) {}
            fun main() {
                let x = Item { id: 1 };
                mut i = 0;
                while i < 2 {
                    consume(move x);
                    i += 1;
                }
            }
        "#;
        assert!(lower_src(bad_loop).is_err());

        let ok_break_loop = r#"
            struct Item { id: Int, }
            fun consume(move x: Item) {}
            fun main() {
                let x = Item { id: 1 };
                mut i = 0;
                while i < 2 {
                    if i == 1 {
                        consume(move x);
                        break;
                    }
                    i += 1;
                }
            }
        "#;
        assert!(lower_src(ok_break_loop).is_ok());
    }

    #[test]
    fn allows_explicit_clone_without_moving() {
        let src = r#"
            struct Item { id: Int, }
            fun consume(move x: Item) { println(x.id); }
            fun main() {
                let x = Item { id: 42 };
                consume(x.clone());
                println(x.id);
            }
        "#;
        assert!(lower_src(src).is_ok());
    }

    #[test]
    fn rejects_moving_out_of_indexed_element_and_mutating_list_in_for() {
        let bad_index_move = r#"
            fun main() {
                let words = ["hello", "world"];
                let s = move words[0];
                println(s);
            }
        "#;
        let err1 = lower_src(bad_index_move).unwrap_err();
        assert!(err1.contains("cannot move out of indexed List element"));

        let bad_for_push = r#"
            fun main() {
                mut nums = [1, 2, 3];
                for x in nums {
                    nums.push(x);
                }
            }
        "#;
        let err2 = lower_src(bad_for_push).unwrap_err();
        assert!(err2.contains("borrowed by a `for` loop"));
    }

    #[test]
    fn rejects_moving_captured_outer_variable_inside_callback() {
        let bad_move_cap = r#"
            fun apply(mut x: Int, cb: fun(mut Int)) { cb(mut x); }
            fun consume(move s: String) {}
            fun main() {
                mut n = 1;
                let s = "hello-heap-string-over-twenty-three".clone();
                apply(mut n, fun(mut v) {
                    v += 1;
                    consume(move s);
                });
            }
        "#;
        let err = lower_src(bad_move_cap).unwrap_err();
        assert!(err.contains("cannot move out of borrowed parameter or captured variable"));

        let bad_for_capture_mut = r#"
            fun run_twice(cb: fun()) { cb(); cb(); }
            fun main() {
                mut xs = [1, 2, 3];
                for x in xs {
                    run_twice(fun() {
                        xs.push(x);
                    });
                }
            }
        "#;
        let err2 = lower_src(bad_for_capture_mut).unwrap_err();
        assert!(err2.contains("borrowed by a `for` loop"));
    }
}
