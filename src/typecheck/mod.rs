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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnumId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArenaRefId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MapId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HandleId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PoolId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SharedId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WeakId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MutexId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RwLockId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThreadId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SenderId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReceiverId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FutureId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Int32,
    Int16,
    Int8,
    UInt64,
    UInt32,
    UInt16,
    UInt8,
    Float,
    Float32,
    Bool,
    String,
    Span,
    Arena,
    Ptr,
    File,
    Void,
    Struct(StructId),
    Enum(EnumId),
    List(ListId),
    ArenaRef(ArenaRefId),
    Map(MapId),
    Handle(HandleId),
    Pool(PoolId),
    Shared(SharedId),
    Weak(WeakId),
    Mutex(MutexId),
    RwLock(RwLockId),
    Thread(ThreadId),
    Channel(ChannelId),
    Sender(SenderId),
    Receiver(ReceiverId),
    Future(FutureId),
}

impl Type {
    pub fn is_signed_int(self) -> bool {
        matches!(self, Type::Int | Type::Int32 | Type::Int16 | Type::Int8)
    }

    pub fn is_unsigned_int(self) -> bool {
        matches!(
            self,
            Type::UInt64 | Type::UInt32 | Type::UInt16 | Type::UInt8
        )
    }

    pub fn is_int(self) -> bool {
        self.is_signed_int() || self.is_unsigned_int()
    }

    pub fn is_float(self) -> bool {
        matches!(self, Type::Float | Type::Float32)
    }

    pub fn is_numeric(self) -> bool {
        self.is_int() || self.is_float()
    }

    pub fn is_copy(self) -> bool {
        self.is_numeric()
            || matches!(
                self,
                Type::Bool
                    | Type::Span
                    | Type::Ptr
                    | Type::ArenaRef(_)
                    | Type::Handle(_)
                    | Type::Void
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternAbiType {
    Int,
    CInt,
    CUsize,
    Float,
    Bool,
    Ptr,
    CStr,
    Void,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExternFunc {
    pub name: String,
    pub params: Vec<(String, ExternAbiType, Type)>,
    pub return_abi: ExternAbiType,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoArenaRefDef {
    pub id: ArenaRefId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDecl {
    Struct(StructId),
    Enum(EnumId),
    List(ListId),
    Map(MapId),
    Pool(PoolId),
    Shared(SharedId),
    Weak(WeakId),
    Mutex(MutexId),
    RwLock(RwLockId),
    Thread(ThreadId),
    Channel(ChannelId),
    Sender(SenderId),
    Receiver(ReceiverId),
    Future(FutureId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FutureKind {
    User,
    Yield,
    Sleep,
    Join(FutureId, FutureId),
    Select(FutureId, FutureId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoFutureDef {
    pub id: FutureId,
    pub c_name: String,
    pub display_name: String,
    pub out_ty: Type,
    pub kind: FutureKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoMutexDef {
    pub id: MutexId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoRwLockDef {
    pub id: RwLockId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoThreadDef {
    pub id: ThreadId,
    pub c_name: String,
    pub display_name: String,
    pub ret_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoChannelDef {
    pub id: ChannelId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub sender_id: SenderId,
    pub receiver_id: ReceiverId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoSenderDef {
    pub id: SenderId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub channel_id: ChannelId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoReceiverDef {
    pub id: ReceiverId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub channel_id: ChannelId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoSharedDef {
    pub id: SharedId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub weak_id: WeakId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoWeakDef {
    pub id: WeakId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub shared_id: SharedId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoHandleDef {
    pub id: HandleId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoPoolDef {
    pub id: PoolId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
    pub handle_id: HandleId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoListDef {
    pub id: ListId,
    pub c_name: String,
    pub display_name: String,
    pub elem_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoMapDef {
    pub id: MapId,
    pub c_name: String,
    pub display_name: String,
    pub key_ty: Type,
    pub val_ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoStructDef {
    pub id: StructId,
    pub c_name: String,
    pub display_name: String,
    pub fields: Vec<MonoFieldDef>,
    pub drop_fn: Option<String>,
    pub needs_drop: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoFieldDef {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoEnumDef {
    pub id: EnumId,
    pub base_name: String,
    pub type_args: Vec<Type>,
    pub c_name: String,
    pub display_name: String,
    pub variants: Vec<MonoVariantDef>,
    pub drop_fn: Option<String>,
    pub needs_drop: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonoVariantDef {
    pub name: String,
    pub fields: Vec<Type>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedProgram {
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
    pub functions: Vec<TypedFunction>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFunction {
    pub name: String,
    pub c_name: String,
    pub is_async: bool,
    pub future_id: Option<FutureId>,
    pub params: Vec<TypedParam>,
    pub return_type: Type,
    pub body: Vec<TypedStmt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackParamSig {
    pub mode: ParamMode,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackSig {
    pub params: Vec<CallbackParamSig>,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FuncParamSig {
    Value {
        mode: ParamMode,
        name: String,
        ty: Type,
    },
    Callback {
        name: String,
        sig: CallbackSig,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptureSpec {
    pub name: String,
    pub ty: Option<Type>,
    pub callback_sig: Option<CallbackSig>,
    pub is_mut: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedCallbackParam {
    pub mode: ParamMode,
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedParam {
    Value {
        mode: ParamMode,
        name: String,
        ty: Type,
    },
    Callback {
        name: String,
        sig: CallbackSig,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedStmt {
    Let {
        name: String,
        ty: Type,
        value: TypedExpr,
    },
    Assign {
        target: TypedExpr,
        op: AssignOp,
        value: TypedExpr,
    },
    Return {
        value: Option<TypedExpr>,
    },
    If {
        cond: TypedExpr,
        then_body: Vec<TypedStmt>,
        else_body: Option<Vec<TypedStmt>>,
    },
    While {
        cond: TypedExpr,
        body: Vec<TypedStmt>,
    },
    For {
        mutable: bool,
        var_name: String,
        elem_ty: Type,
        iter: TypedExpr,
        body: Vec<TypedStmt>,
    },
    ForRange {
        mutable: bool,
        var_name: String,
        start: TypedExpr,
        end: TypedExpr,
        body: Vec<TypedStmt>,
    },
    ForNext {
        mutable: bool,
        var_name: String,
        elem_ty: Type,
        iter: TypedExpr,
        next_fn_c_name: String,
        opt_enum_id: EnumId,
        body: Vec<TypedStmt>,
    },
    Match {
        expr: TypedExpr,
        arms: Vec<TypedMatchArm>,
    },
    With {
        var_name: String,
        init: TypedExpr,
        body: Vec<TypedStmt>,
    },
    Scope {
        body: Vec<TypedStmt>,
        is_async: bool,
    },
    Spawn {
        captures: Vec<CaptureSpec>,
        body: Vec<TypedStmt>,
        is_async: bool,
    },
    Unsafe {
        body: Vec<TypedStmt>,
    },
    Break,
    Continue,
    Expr(TypedExpr),
    Line(Span),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedMatchArm {
    pub pattern: TypedPattern,
    pub guard: Option<TypedExpr>,
    pub body: Vec<TypedStmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedPattern {
    Wildcard,
    Binding {
        name: String,
        ty: Type,
    },
    Int(i64),
    Bool(bool),
    String(String),
    Or(Vec<TypedPattern>),
    Variant {
        enum_id: EnumId,
        variant_idx: usize,
        bindings: Vec<TypedPattern>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedCallArg {
    Value {
        mode: ParamMode,
        expr: TypedExpr,
    },
    Callback {
        expr: TypedExpr,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFieldInit {
    pub name: String,
    pub value: TypedExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    StringLit(String),
    Var {
        name: String,
        is_mut_param: bool,
    },
    ListNew {
        list_id: ListId,
    },
    ListLit {
        list_id: ListId,
        items: Vec<TypedExpr>,
    },
    Index {
        base: Box<TypedExpr>,
        index: Box<TypedExpr>,
    },
    StringConcat {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
    },
    StringLen {
        expr: Box<TypedExpr>,
    },
    ListLen {
        expr: Box<TypedExpr>,
    },
    ListPush {
        list: Box<TypedExpr>,
        item: Box<TypedExpr>,
    },
    ListPop {
        list: Box<TypedExpr>,
        option_enum: EnumId,
    },
    ListSwap {
        list: Box<TypedExpr>,
        i: Box<TypedExpr>,
        j: Box<TypedExpr>,
    },
    FieldAccess {
        base: Box<TypedExpr>,
        field: String,
    },
    StructLit {
        struct_id: StructId,
        fields: Vec<TypedFieldInit>,
    },
    EnumLit {
        enum_id: EnumId,
        variant_idx: usize,
        fields: Vec<TypedExpr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<TypedExpr>,
    },
    Cast {
        expr: Box<TypedExpr>,
        target_ty: Type,
    },
    Move {
        expr: Box<TypedExpr>,
    },
    Clone {
        expr: Box<TypedExpr>,
    },
    Binary {
        left: Box<TypedExpr>,
        op: BinaryOp,
        right: Box<TypedExpr>,
    },
    NullCoalesce {
        expr: Box<TypedExpr>,
        fallback: Box<TypedExpr>,
        enum_id: EnumId,
    },
    Call {
        c_callee: String,
        args: Vec<TypedCallArg>,
    },
    Callback {
        params: Vec<TypedCallbackParam>,
        return_type: Type,
        captures: Vec<CaptureSpec>,
        body: Vec<TypedStmt>,
    },
    CallbackParam {
        name: String,
        sig: CallbackSig,
    },
    CallbackCall {
        callee: String,
        args: Vec<TypedCallArg>,
    },
    ListWithPairMut {
        list: Box<TypedExpr>,
        i: Box<TypedExpr>,
        j: Box<TypedExpr>,
        elem_ty: Type,
        callback: Box<TypedExpr>,
    },
    SpanNew {
        start: Box<TypedExpr>,
        len: Box<TypedExpr>,
    },
    SpanStart {
        expr: Box<TypedExpr>,
    },
    SpanLen {
        expr: Box<TypedExpr>,
    },
    StringSlice {
        s: Box<TypedExpr>,
        span: Box<TypedExpr>,
    },
    ArenaNew,
    ArenaAllocStr {
        arena: Box<TypedExpr>,
        s: Box<TypedExpr>,
    },
    ArenaSlice {
        arena: Box<TypedExpr>,
        span: Box<TypedExpr>,
    },
    ArenaBytesUsed {
        arena: Box<TypedExpr>,
    },
    ArenaAlloc {
        arena: Box<TypedExpr>,
        elem_ty: Type,
        ref_id: ArenaRefId,
        val: Box<TypedExpr>,
    },
    ArenaGet {
        arena: Box<TypedExpr>,
        elem_ty: Type,
        r: Box<TypedExpr>,
    },
    ArenaSet {
        arena: Box<TypedExpr>,
        elem_ty: Type,
        r: Box<TypedExpr>,
        val: Box<TypedExpr>,
    },
    ArenaWithMut {
        arena: Box<TypedExpr>,
        elem_ty: Type,
        r: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    MapNew {
        map_id: MapId,
    },
    MapLen {
        expr: Box<TypedExpr>,
    },
    MapContains {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
    },
    MapInsert {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        val: Box<TypedExpr>,
    },
    MapRemove {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        option_enum: EnumId,
    },
    MapWith {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    MapWithMut {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    MapUpsert {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        default_val: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    PoolNew {
        pool_id: PoolId,
    },
    PoolLen {
        expr: Box<TypedExpr>,
    },
    PoolInsert {
        pool: Box<TypedExpr>,
        val: Box<TypedExpr>,
        handle_id: HandleId,
    },
    PoolContains {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
    },
    PoolRemove {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
        option_enum: EnumId,
    },
    PoolGet {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
    },
    PoolWith {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    PoolWithMut {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    SharedNew {
        shared_id: SharedId,
        val: Box<TypedExpr>,
    },
    SharedWith {
        shared: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    SharedGet {
        expr: Box<TypedExpr>,
    },
    SharedDowngrade {
        expr: Box<TypedExpr>,
        weak_id: WeakId,
    },
    SharedStrongCount {
        expr: Box<TypedExpr>,
    },
    SharedWeakCount {
        expr: Box<TypedExpr>,
    },
    WeakUpgrade {
        weak: Box<TypedExpr>,
        shared_id: SharedId,
        option_enum: EnumId,
    },
    WeakStrongCount {
        expr: Box<TypedExpr>,
    },
    WeakWeakCount {
        expr: Box<TypedExpr>,
    },
    PoolWithPairMut {
        pool: Box<TypedExpr>,
        h1: Box<TypedExpr>,
        h2: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    MutexNew {
        mutex_id: MutexId,
        val: Box<TypedExpr>,
    },
    MutexLock {
        mutex: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    MutexGet {
        expr: Box<TypedExpr>,
    },
    RwLockNew {
        rwlock_id: RwLockId,
        val: Box<TypedExpr>,
    },
    RwLockRead {
        rwlock: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    RwLockWrite {
        rwlock: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    RwLockGet {
        expr: Box<TypedExpr>,
    },
    SpawnThread {
        thread_id: ThreadId,
        captures: Vec<CaptureSpec>,
        body: Vec<TypedStmt>,
        return_type: Type,
    },
    ThreadJoin {
        thread: Box<TypedExpr>,
    },
    ChannelNew {
        channel_id: ChannelId,
    },
    ChannelBounded {
        channel_id: ChannelId,
        cap: Box<TypedExpr>,
    },
    ChannelSender {
        channel: Box<TypedExpr>,
        sender_id: SenderId,
    },
    ChannelReceiver {
        channel: Box<TypedExpr>,
        receiver_id: ReceiverId,
    },
    ChannelSend {
        channel: Box<TypedExpr>,
        val: Box<TypedExpr>,
    },
    ChannelRecv {
        channel: Box<TypedExpr>,
        option_enum: EnumId,
    },
    ChannelClose {
        channel: Box<TypedExpr>,
    },
    SenderSend {
        sender: Box<TypedExpr>,
        val: Box<TypedExpr>,
    },
    SenderClose {
        sender: Box<TypedExpr>,
    },
    ReceiverRecv {
        receiver: Box<TypedExpr>,
        option_enum: EnumId,
    },
    Println {
        arg: Box<TypedExpr>,
    },
    Assert {
        cond: Box<TypedExpr>,
        msg: String,
    },
    StringByteAt {
        s: Box<TypedExpr>,
        index: Box<TypedExpr>,
    },
    StringWithCstr {
        s: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    PtrNull,
    PtrIsNull {
        ptr: Box<TypedExpr>,
    },
    PtrOffset {
        ptr: Box<TypedExpr>,
        bytes: Box<TypedExpr>,
    },
    PtrReadByte {
        ptr: Box<TypedExpr>,
    },
    PtrWriteByte {
        ptr: Box<TypedExpr>,
        byte: Box<TypedExpr>,
    },
    PtrReadInt {
        ptr: Box<TypedExpr>,
    },
    PtrWriteInt {
        ptr: Box<TypedExpr>,
        val: Box<TypedExpr>,
    },
    PtrToString {
        ptr: Box<TypedExpr>,
    },
    PtrToStringLen {
        ptr: Box<TypedExpr>,
        len: Box<TypedExpr>,
    },
    IntToString {
        expr: Box<TypedExpr>,
    },
    ExternCall {
        name: String,
        args: Vec<TypedExpr>,
        arg_abis: Vec<ExternAbiType>,
        ret_abi: ExternAbiType,
    },
    FileOpen {
        path: Box<TypedExpr>,
        mode: Box<TypedExpr>,
        result_enum: EnumId,
    },
    FileReadAll {
        file: Box<TypedExpr>,
    },
    FileReadLine {
        file: Box<TypedExpr>,
        option_enum: EnumId,
    },
    FileWriteStr {
        file: Box<TypedExpr>,
        s: Box<TypedExpr>,
        result_enum: EnumId,
    },
    FileFlush {
        file: Box<TypedExpr>,
    },
    FileClose {
        file: Box<TypedExpr>,
    },
    ReadFile {
        path: Box<TypedExpr>,
        result_enum: EnumId,
    },
    WriteFile {
        path: Box<TypedExpr>,
        contents: Box<TypedExpr>,
        result_enum: EnumId,
    },
    StdinReadLine {
        option_enum: EnumId,
    },
    ProgramArgs {
        list_id: ListId,
    },
    TryResult {
        expr: Box<TypedExpr>,
        src_enum: EnumId,
        dst_enum: EnumId,
        ok_ty: Type,
        err_ty: Type,
    },
    TryOption {
        expr: Box<TypedExpr>,
        src_enum: EnumId,
        dst_enum: EnumId,
        some_ty: Type,
    },
    Await {
        future: Box<TypedExpr>,
        future_id: FutureId,
    },
    BlockOn {
        future: Box<TypedExpr>,
        future_id: FutureId,
    },
    YieldNow {
        future_id: FutureId,
    },
    SleepMs {
        ms: Box<TypedExpr>,
        future_id: FutureId,
    },
    JoinFutures {
        f1: Box<TypedExpr>,
        f2: Box<TypedExpr>,
        f1_id: FutureId,
        f2_id: FutureId,
        future_id: FutureId,
    },
    SelectFutures {
        f1: Box<TypedExpr>,
        f2: Box<TypedExpr>,
        f1_id: FutureId,
        f2_id: FutureId,
        future_id: FutureId,
    },
    SpawnTask {
        future: Box<TypedExpr>,
        future_id: FutureId,
    },
}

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
        | Type::File => true,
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
mod tests {
    use super::*;
    use crate::{lexer::tokenize, parser::parse};

    fn check_src(src: &str) -> Result<TypedProgram, String> {
        let tokens = tokenize(src)?;
        let program = parse(tokens)?;
        check(&program)
    }

    #[test]
    fn monomorphizes_generic_struct_impl_and_function() {
        let src = r#"
            struct Box<T> { value: T, }

            impl<T> Box<T> {
                fun new(value: T) Box<T> {
                    return Box<T> { value: value };
                }

                fun get(in self) T {
                    return self.value;
                }
            }

            fun identity<T>(x: T) T {
                return x;
            }

            fun main() {
                let a = Box<Int>.new(identity(42));
                let b = Box { value: true };
                println(a.get());
                println(b.get());
            }
        "#;
        let typed = check_src(src).unwrap();
        assert_eq!(typed.structs.len(), 2);
        assert!(typed.structs.iter().any(|s| s.c_name == "Box__Int"));
        assert!(typed.structs.iter().any(|s| s.c_name == "Box__Bool"));
    }

    #[test]
    fn checks_enum_match_and_exhaustiveness() {
        let ok_src = r#"
            fun unwrap_or(opt: Option<Int>, fallback: Int) Int {
                match opt {
                    case Option.Some(v) { return v; }
                    case None { return fallback; }
                }
            }

            fun main() {
                let a = Some(10);
                let b: Option<Int> = None;
                println(unwrap_or(a, 0));
                println(unwrap_or(b, 99));
            }
        "#;
        assert!(check_src(ok_src).is_ok());

        let bad_src = r#"
            fun main() {
                let a = Some(10);
                match a {
                    case Some(v) { println(v); }
                }
            }
        "#;
        let err = check_src(bad_src).unwrap_err();
        assert!(err.contains("non-exhaustive `match`"));
        assert!(err.contains("None"));
    }

    #[test]
    fn allows_disjoint_struct_field_mut_borrows() {
        let src = r#"
            struct Profile { age: Int, score: Float, }
            struct Settings { level: Int, }
            struct User { profile: Profile, settings: Settings, }

            fun update_pair(mut age: Int, mut level: Int) {
                age += 1;
                level += 1;
            }

            fun main() {
                mut user = User {
                    profile: Profile { age: 20, score: 9.5 },
                    settings: Settings { level: 1 },
                };
                update_pair(mut user.profile.age, mut user.settings.level);
                println(user.profile.age);
            }
        "#;
        assert!(check_src(src).is_ok());
    }

    #[test]
    fn rejects_overlapping_struct_field_aliasing() {
        let src = r#"
            struct Profile { age: Int, }
            struct User { profile: Profile, }

            fun inspect(mut u: User, p: Profile) {
                u.profile.age = p.age + 1;
            }

            fun main() {
                mut user = User { profile: Profile { age: 20 } };
                inspect(mut user, user.profile);
            }
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("aliasing violation"));
    }

    #[test]
    fn rejects_recursive_value_struct() {
        let src = r#"
            struct Node { value: Int, next: Node, }
            fun main() {
                let n: Option<Node> = None;
            }
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("recursive type definition"));
    }

    #[test]
    fn rejects_recursive_value_enum() {
        let src = r#"
            enum IntList { Cons(Int, IntList), Nil, }
            fun main() {
                let x = IntList.Nil;
            }
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("recursive type definition"));
    }

    #[test]
    fn rejects_missing_return_on_all_paths() {
        let err = check_src(
            "fun f(x: Int) Int { if x > 0 { return 1; } } fun main() { f(1); }",
        )
        .unwrap_err();
        assert!(err.contains("not all control paths return a value"));
    }

    #[test]
    fn rejects_same_root_indexed_mut_aliasing_but_allows_disjoint_list_fields() {
        let bad = r#"
            fun swap_ints(mut a: Int, mut b: Int) {}
            fun main() {
                mut data = [1, 2, 3];
                swap_ints(mut data[0], mut data[1]);
            }
        "#;
        let err = check_src(bad).unwrap_err();
        assert!(err.contains("aliasing violation"));

        let ok = r#"
            struct Holder { a: List<Int>, b: List<Int>, }
            fun swap_ints(mut a: Int, mut b: Int) {}
            fun main() {
                mut h = Holder { a: [1, 2], b: [3, 4] };
                swap_ints(mut h.a[0], mut h.b[0]);
            }
        "#;
        assert!(check_src(ok).is_ok());
    }

    #[test]
    fn rejects_escaping_callback_types_and_literals() {
        let let_cb = r#"
            fun main() {
                let f = fun(x) { println(x); };
            }
        "#;
        assert!(check_src(let_cb).is_err());

        let struct_cb = r#"
            struct Bad { cb: fun(Int), }
            fun main() {}
        "#;
        assert!(check_src(struct_cb).is_err());

        let list_cb = r#"
            fun main() {
                let xs = List<fun(Int)>.new();
            }
        "#;
        assert!(check_src(list_cb).is_err());

        let return_cb_ty = r#"
            fun bad() fun(Int) {}
            fun main() {}
        "#;
        assert!(check_src(return_cb_ty).is_err());

        let return_cb_param = r#"
            fun bad(cb: fun(Int)) Int {
                let x = cb;
                return 0;
            }
            fun main() {}
        "#;
        assert!(check_src(return_cb_param).is_err());
    }

    #[test]
    fn checks_callback_captures_aliasing_and_field_disjointness() {
        let bad_with_pair = r#"
            fun main() {
                mut xs = [1, 2, 3];
                xs.with_pair_mut(0, 1, fun(mut a, mut b) {
                    xs.push(4);
                });
            }
        "#;
        let err1 = check_src(bad_with_pair).unwrap_err();
        assert!(err1.contains("aliasing violation"));

        let bad_sibling_mut = r#"
            fun apply(mut x: Int, cb: fun(mut Int)) { cb(mut x); }
            fun main() {
                mut v = 5;
                apply(mut v, fun(mut a) {
                    v += 1;
                    a += 1;
                });
            }
        "#;
        let err2 = check_src(bad_sibling_mut).unwrap_err();
        assert!(err2.contains("aliasing violation"));

        let bad_two_cbs = r#"
            fun both(a: fun(), b: fun()) { a(); b(); }
            fun main() {
                mut v = 0;
                both(fun() { v += 1; }, fun() { println(v); });
            }
        "#;
        let err3 = check_src(bad_two_cbs).unwrap_err();
        assert!(err3.contains("aliasing violation"));

        let ok_disjoint_fields = r#"
            struct Pair { x: Int, y: Int, }
            fun apply(mut a: Int, cb: fun(mut Int)) { cb(mut a); }
            fun main() {
                mut p = Pair { x: 10, y: 20 };
                apply(mut p.x, fun(mut a) {
                    a += p.y;
                });
            }
        "#;
        assert!(check_src(ok_disjoint_fields).is_ok());
    }

    #[test]
    fn tarjan_scc_warns_only_on_strong_shared_cycles() {
        let cyclic_src = r#"
            struct NodeA {
                val: Int,
                b: Option<Shared<NodeB>>,
            }
            struct NodeB {
                a: Shared<NodeA>,
            }
            fun main() {
                let a = Shared.new(NodeA { val: 1, b: None });
                let b = Shared.new(NodeB { a: a.clone() });
                println(b.strong_count());
            }
        "#;
        let typed_cyclic = check_src(cyclic_src).expect("valid types despite cycle warning");
        assert_eq!(typed_cyclic.warnings.len(), 1);
        assert!(typed_cyclic.warnings[0].contains("potential strong reference cycle"));
        assert!(typed_cyclic.warnings[0].contains("NodeA"));
        assert!(typed_cyclic.warnings[0].contains("Shared<NodeB>"));

        let acyclic_weak_src = r#"
            struct Parent {
                name: String,
            }
            struct Child {
                id: Int,
                parent: Weak<Parent>,
                sibling: Option<Weak<Child>>,
            }
            fun main() {
                let p = Shared.new(Parent { name: "root".clone() });
                let pw = p.downgrade();
                let c = Shared.new(Child { id: 7, parent: move pw, sibling: None });
                println(c.strong_count());
            }
        "#;
        let typed_acyclic = check_src(acyclic_weak_src).expect("weak breaks cycle cleanly");
        assert!(
            typed_acyclic.warnings.is_empty(),
            "unexpected cycle warnings: {:?}",
            typed_acyclic.warnings
        );
    }
}
