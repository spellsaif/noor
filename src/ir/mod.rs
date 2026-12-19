use std::collections::{HashMap, HashSet};

mod drops;
mod lower;
pub mod verify;
pub mod visit;

use drops::*;
use lower::*;

use crate::ast::{AssignOp, BinaryOp, ParamMode, Span, UnaryOp};
use crate::typecheck::{
    ArenaRefId, CallbackSig, ChannelId, EnumId, ExternAbiType, FutureId, HandleId, ListId, MapId,
    MonoArenaRefDef, MonoChannelDef, MonoEnumDef, MonoFutureDef, MonoHandleDef, MonoListDef,
    MonoMapDef, MonoMutexDef, MonoPoolDef, MonoReceiverDef, MonoRwLockDef, MonoSenderDef,
    MonoSharedDef, MonoStructDef, MonoThreadDef, MonoWeakDef, MutexId, PoolId, ReceiverId,
    RwLockId, SenderId,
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
    pub source_file: Option<String>,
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
    pub futures: Vec<MonoFutureDef>,
    pub decl_order: Vec<TypeDecl>,
    pub callbacks: Vec<IrLiftedCallback>,
    pub lifted_threads: Vec<IrLiftedThread>,
    pub lifted_scope_spawns: Vec<IrLiftedScopeSpawn>,
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrLiftedScopeSpawn {
    pub id: usize,
    pub fn_c_name: String,
    pub env_c_type: String,
    pub captures: Vec<(String, IrCapture)>,
    pub body: Vec<IrStmt>,
    pub param_drop_flags: Vec<(FlagKey, String)>,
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
    pub is_async: bool,
    pub future_id: Option<FutureId>,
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
    ForRange {
        var_c_name: String,
        start: IrExpr,
        end: IrExpr,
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
    SyncScope {
        scope_var: String,
        body: Vec<IrStmt>,
    },
    SyncScopeSpawn {
        scope_var: String,
        lifted_id: usize,
        captures: Vec<IrCapture>,
    },
    SyncScopeJoin {
        scope_var: String,
    },
    AsyncScope {
        scope_var: String,
        body: Vec<IrStmt>,
    },
    AsyncScopeSpawn {
        scope_var: String,
        future_id: FutureId,
        fn_c_name: String,
        captures: Vec<IrCapture>,
    },
    AsyncScopeJoin {
        scope_var: String,
    },
    Expr(IrExpr),
    Line(Span),
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub guard: Option<IrExpr>,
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
    Or(Vec<IrPattern>),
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
    ZeroInit,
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
    Cast {
        expr: Box<IrExpr>,
        target_ty: Type,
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
    ListTryGet {
        list: Box<IrExpr>,
        index: Box<IrExpr>,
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
    ListWithSplitMut {
        list: Box<IrExpr>,
        mid: Box<IrExpr>,
        list_ty: Type,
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
    StringTrySlice {
        s: Box<IrExpr>,
        span: Box<IrExpr>,
        option_enum: EnumId,
    },
    StringContains {
        s: Box<IrExpr>,
        arg: Box<IrExpr>,
    },
    StringStartsWith {
        s: Box<IrExpr>,
        arg: Box<IrExpr>,
    },
    StringCompare {
        s: Box<IrExpr>,
        arg: Box<IrExpr>,
    },
    StringEndsWith {
        s: Box<IrExpr>,
        arg: Box<IrExpr>,
    },
    StringTrim {
        s: Box<IrExpr>,
    },
    StringSplit {
        s: Box<IrExpr>,
        arg: Box<IrExpr>,
        list_id: ListId,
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
    MapKeys {
        map: Box<IrExpr>,
        map_id: MapId,
        list_id: ListId,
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
    MapTryGet {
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
    PoolTryGet {
        pool: Box<IrExpr>,
        handle: Box<IrExpr>,
        option_enum: EnumId,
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
        non_blocking: bool,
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
        non_blocking: bool,
    },
    Clone {
        expr: Box<IrExpr>,
    },
    Print {
        arg: Box<IrExpr>,
    },
    Println {
        arg: Box<IrExpr>,
    },
    Assert {
        cond: Box<IrExpr>,
        msg: String,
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
    UIntToString {
        expr: Box<IrExpr>,
    },
    FloatToString {
        expr: Box<IrExpr>,
    },
    BoolToString {
        expr: Box<IrExpr>,
    },
    StringFromByte {
        byte: Box<IrExpr>,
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
    Await {
        future: Box<IrExpr>,
        future_id: FutureId,
    },
    BlockOn {
        future: Box<IrExpr>,
        future_id: FutureId,
    },
    YieldNow {
        future_id: FutureId,
    },
    SleepMs {
        ms: Box<IrExpr>,
        future_id: FutureId,
    },
    JoinFutures {
        f1: Box<IrExpr>,
        f2: Box<IrExpr>,
        f1_id: FutureId,
        f2_id: FutureId,
        future_id: FutureId,
    },
    SelectFutures {
        f1: Box<IrExpr>,
        f2: Box<IrExpr>,
        f1_id: FutureId,
        f2_id: FutureId,
        future_id: FutureId,
    },
    SpawnTask {
        future: Box<IrExpr>,
        future_id: FutureId,
    },
    AtomicIntNew {
        val: Box<IrExpr>,
    },
    AtomicIntLoad {
        atom: Box<IrExpr>,
    },
    AtomicIntStore {
        atom: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    AtomicIntSwap {
        atom: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    AtomicIntFetchAdd {
        atom: Box<IrExpr>,
        delta: Box<IrExpr>,
    },
    AtomicIntFetchSub {
        atom: Box<IrExpr>,
        delta: Box<IrExpr>,
    },
    AtomicIntCmpExch {
        atom: Box<IrExpr>,
        expected: Box<IrExpr>,
        desired: Box<IrExpr>,
    },
    AtomicBoolNew {
        val: Box<IrExpr>,
    },
    AtomicBoolLoad {
        atom: Box<IrExpr>,
    },
    AtomicBoolStore {
        atom: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    AtomicBoolSwap {
        atom: Box<IrExpr>,
        val: Box<IrExpr>,
    },
    AtomicBoolCmpExch {
        atom: Box<IrExpr>,
        expected: Box<IrExpr>,
        desired: Box<IrExpr>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum InitState {
    Owned,
    Moved,
    MaybeMoved,
    Partial(Vec<(String, InitState)>),
}

#[derive(Clone)]
pub(super) struct LocalMeta {
    name: String,
    c_name: String,
    ty: Type,
    is_borrowed_param: bool,
    is_mut_param: bool,
    needs_drop: bool,
}

#[derive(Clone)]
pub(super) struct PlaceInfo {
    local: LocalId,
    path: Vec<String>,
    label: String,
}

pub(super) struct LoopExitStates {
    continue_states: Vec<HashMap<LocalId, InitState>>,
    break_states: Vec<HashMap<LocalId, InitState>>,
}

pub fn lower_and_check(program: &TypedProgram) -> Result<IrProgram, String> {
    let mut callbacks = Vec::new();
    let mut next_cb_id = 0usize;
    let mut lifted_threads = Vec::new();
    let mut next_thread_id = 0usize;
    let mut lifted_scope_spawns = Vec::new();
    let mut next_scope_spawn_id = 0usize;
    let mut futures = program.futures.clone();
    let mut extra_functions = Vec::new();
    let mut ir_functions = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        ir_functions.push(lower_function(
            func,
            &program.structs,
            &program.enums,
            &mut futures,
            &mut extra_functions,
            &mut callbacks,
            &mut next_cb_id,
            &mut lifted_threads,
            &mut next_thread_id,
            &mut lifted_scope_spawns,
            &mut next_scope_spawn_id,
        )?);
    }
    ir_functions.extend(extra_functions);

    callbacks.sort_by_key(|c| c.id);
    lifted_threads.sort_by_key(|t| t.id);
    lifted_scope_spawns.sort_by_key(|s| s.id);
    let ir_program = IrProgram {
        source_file: None,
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
        futures,
        decl_order: program.decl_order.clone(),
        callbacks,
        lifted_threads,
        lifted_scope_spawns,
        functions: ir_functions,
    };
    verify::verify(&ir_program)?;
    Ok(ir_program)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_function(
    func: &TypedFunction,
    structs: &[MonoStructDef],
    enums: &[MonoEnumDef],
    futures_out: &mut Vec<MonoFutureDef>,
    extra_functions_out: &mut Vec<IrFunction>,
    callbacks_out: &mut Vec<IrLiftedCallback>,
    next_cb_id: &mut usize,
    lifted_threads_out: &mut Vec<IrLiftedThread>,
    next_thread_id: &mut usize,
    lifted_scope_spawns_out: &mut Vec<IrLiftedScopeSpawn>,
    next_scope_spawn_id: &mut usize,
) -> Result<IrFunction, String> {
    let mut ctx = LowerCtx {
        func_name: &func.name,
        structs,
        enums,
        futures_out,
        extra_functions_out,
        callbacks_out,
        next_cb_id,
        lifted_threads_out,
        next_thread_id,
        lifted_scope_spawns_out,
        next_scope_spawn_id,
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
        current_span: Span { line: 0, col: 0 },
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

    // Collect drop flags checked by `DropIfFlag`, plus all leaf drop flags in async functions
    // so task cancellation accurately drops only live (unmoved) locals and struct fields.
    let mut active_flags: HashSet<String> = HashSet::new();
    collect_active_flags(&body, &mut active_flags);
    if func.is_async {
        for idx in 0..ctx.locals.len() {
            for (_, fname) in ctx.all_flag_decls_for_local(LocalId(idx)) {
                active_flags.insert(fname);
            }
        }
    }

    // Prune unused `SetDropFlag` instructions and attach active flag declarations to their `Let` / params / arms.
    prune_unused_flags(&mut body, &active_flags);

    let mut param_drop_flags = Vec::new();
    for p in &ir_params {
        if let IrParam::Value { local, mode, .. } = p
            && *mode == ParamMode::Move {
                for (fk, fname) in ctx.all_flag_decls_for_local(*local) {
                    if active_flags.contains(&fname) {
                        param_drop_flags.push((fk, fname));
                    }
                }
            }
    }
    attach_let_and_arm_flags(&mut body, &ctx, &active_flags);

    Ok(IrFunction {
        name: func.name.clone(),
        c_name: func.c_name.clone(),
        is_async: func.is_async,
        future_id: func.future_id,
        params: ir_params,
        return_type: func.return_type,
        body,
        param_drop_flags,
    })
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
        let IrStmt::Let { drop_flags, .. } = main_fn
            .body
            .iter()
            .find(|s| matches!(s, IrStmt::Let { .. }))
            .unwrap()
        else {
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
        let IrStmt::Let { drop_flags: df2, .. } = main_fn2
            .body
            .iter()
            .find(|s| matches!(s, IrStmt::Let { .. }))
            .unwrap()
        else {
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
