use super::*;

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
pub struct DynTraitId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoxClosureId(pub usize);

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
    AtomicInt,
    AtomicBool,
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
    DynTrait(DynTraitId),
    BoxDynTrait(DynTraitId),
    BoxClosure(BoxClosureId),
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
                    | Type::DynTrait(_)
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternAbiType {
    Int,
    Int32,
    Int16,
    Int8,
    UInt64,
    UInt32,
    UInt16,
    UInt8,
    CInt,
    CUsize,
    Float,
    Float32,
    Bool,
    Ptr,
    CStr,
    Struct(StructId),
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
    DynTrait(DynTraitId),
    BoxClosure(BoxClosureId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoDynMethod {
    pub name: String,
    pub self_mode: ParamMode,
    pub params: Vec<(ParamMode, Type)>,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoDynTraitDef {
    pub id: DynTraitId,
    pub trait_name: String,
    pub type_args: Vec<Type>,
    pub display_name: String,
    pub c_name: String,
    pub methods: Vec<MonoDynMethod>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoVTableDef {
    pub id: usize,
    pub dyn_id: DynTraitId,
    pub concrete_ty: Type,
    pub c_name: String,
    pub method_c_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoBoxClosureDef {
    pub id: BoxClosureId,
    pub display_name: String,
    pub c_name: String,
    pub sig: CallbackSig,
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
    pub dyn_traits: Vec<MonoDynTraitDef>,
    pub vtables: Vec<MonoVTableDef>,
    pub box_closures: Vec<MonoBoxClosureDef>,
    pub decl_order: Vec<TypeDecl>,
    pub functions: Vec<TypedFunction>,
    pub warnings: Vec<String>,
    pub module_files: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallbackParamSig {
    pub mode: ParamMode,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
pub struct TypedMatchExprArm {
    pub pattern: TypedPattern,
    pub guard: Option<TypedExpr>,
    pub stmts: Vec<TypedStmt>,
    pub value: Option<TypedExpr>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinOp {
    // Span
    SpanNew,
    SpanStart,
    SpanLen,
    // String
    StringConcat,
    StringLen,
    StringSlice,
    StringTrySlice,
    StringContains,
    StringStartsWith,
    StringCompare,
    StringEndsWith,
    StringTrim,
    StringSplit,
    StringByteAt,
    StringFindByte,
    StringFind,
    StringFromByte,
    StringFromBytes,
    // Primitive to_string
    IntToString,
    UIntToString,
    FloatToString,
    BoolToString,
    // Arena (non-typed-element)
    ArenaNew,
    ArenaAllocStr,
    ArenaSlice,
    ArenaBytesUsed,
    // Ptr
    PtrNull,
    PtrIsNull,
    PtrOffset,
    PtrReadByte,
    PtrWriteByte,
    PtrReadInt,
    PtrWriteInt,
    PtrToString,
    PtrToStringLen,
    // File & IO
    FileOpen,
    FileReadAll,
    FileReadLine,
    FileWriteStr,
    FileFlush,
    FileClose,
    ReadFile,
    WriteFile,
    StdinReadLine,
    ProgramArgs,
    // Atomics
    AtomicIntNew,
    AtomicIntLoad,
    AtomicIntStore,
    AtomicIntSwap,
    AtomicIntFetchAdd,
    AtomicIntFetchSub,
    AtomicIntCmpExch,
    AtomicBoolNew,
    AtomicBoolLoad,
    AtomicBoolStore,
    AtomicBoolSwap,
    AtomicBoolCmpExch,
}

impl BuiltinOp {
    pub fn returns_owned(self) -> bool {
        matches!(
            self,
            Self::StringConcat
                | Self::StringSlice
                | Self::StringTrySlice
                | Self::StringTrim
                | Self::StringSplit
                | Self::StringFromByte
                | Self::StringFromBytes
                | Self::IntToString
                | Self::UIntToString
                | Self::FloatToString
                | Self::BoolToString
                | Self::ArenaSlice
                | Self::PtrToString
                | Self::PtrToStringLen
                | Self::FileOpen
                | Self::FileReadAll
                | Self::FileReadLine
                | Self::FileWriteStr
                | Self::ReadFile
                | Self::WriteFile
                | Self::StdinReadLine
                | Self::ProgramArgs
                | Self::AtomicIntNew
                | Self::AtomicBoolNew
        )
    }

    pub fn is_atomic(self) -> bool {
        matches!(
            self,
            Self::AtomicIntNew
                | Self::AtomicIntLoad
                | Self::AtomicIntStore
                | Self::AtomicIntSwap
                | Self::AtomicIntFetchAdd
                | Self::AtomicIntFetchSub
                | Self::AtomicIntCmpExch
                | Self::AtomicBoolNew
                | Self::AtomicBoolLoad
                | Self::AtomicBoolStore
                | Self::AtomicBoolSwap
                | Self::AtomicBoolCmpExch
        )
    }

    pub fn is_file_io(self) -> bool {
        matches!(
            self,
            Self::FileOpen
                | Self::FileReadAll
                | Self::FileReadLine
                | Self::FileWriteStr
                | Self::FileFlush
                | Self::FileClose
                | Self::ReadFile
                | Self::WriteFile
                | Self::StdinReadLine
        )
    }

    pub fn is_ptr_runtime(self) -> bool {
        matches!(
            self,
            Self::PtrOffset
                | Self::PtrReadByte
                | Self::PtrWriteByte
                | Self::PtrReadInt
                | Self::PtrWriteInt
                | Self::PtrToString
                | Self::PtrToStringLen
        )
    }

    pub fn uses_span_runtime(self) -> bool {
        matches!(
            self,
            Self::SpanNew
                | Self::StringSlice
                | Self::StringTrySlice
                | Self::ArenaAllocStr
                | Self::ArenaSlice
        )
    }

    pub fn is_to_string(self) -> bool {
        matches!(
            self,
            Self::IntToString | Self::UIntToString | Self::FloatToString | Self::BoolToString
        )
    }
}

impl TypedExpr {
    pub(crate) fn builtin(op: BuiltinOp, args: Vec<TypedExpr>, ty: Type) -> Self {
        Self {
            ty,
            kind: TypedExprKind::BuiltinCall { op, args },
        }
    }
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
    ListWithCapacity {
        list_id: ListId,
        cap: Box<TypedExpr>,
    },
    ListLit {
        list_id: ListId,
        items: Vec<TypedExpr>,
    },
    Index {
        base: Box<TypedExpr>,
        index: Box<TypedExpr>,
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
    ListReserve {
        list: Box<TypedExpr>,
        additional: Box<TypedExpr>,
    },
    ListClear {
        list: Box<TypedExpr>,
    },
    ListTruncate {
        list: Box<TypedExpr>,
        new_len: Box<TypedExpr>,
    },
    ListTryGet {
        list: Box<TypedExpr>,
        index: Box<TypedExpr>,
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
    IfExpr {
        cond: Box<TypedExpr>,
        then_expr: Box<TypedExpr>,
        else_expr: Box<TypedExpr>,
    },
    MatchExpr {
        expr: Box<TypedExpr>,
        arms: Vec<TypedMatchExprArm>,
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
    ListWithSplitMut {
        list: Box<TypedExpr>,
        mid: Box<TypedExpr>,
        list_ty: Type,
        callback: Box<TypedExpr>,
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
    MapKeys {
        map: Box<TypedExpr>,
        map_id: MapId,
        list_id: ListId,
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
    MapTryGet {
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
    PoolTryGet {
        pool: Box<TypedExpr>,
        handle: Box<TypedExpr>,
        option_enum: EnumId,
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
        non_blocking: bool,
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
        non_blocking: bool,
    },
    Print {
        arg: Box<TypedExpr>,
    },
    Println {
        arg: Box<TypedExpr>,
    },
    Assert {
        cond: Box<TypedExpr>,
        msg: String,
    },
    StringWithCstr {
        s: Box<TypedExpr>,
        callback: Box<TypedExpr>,
    },
    StringWithBytes {
        s: Box<TypedExpr>,
        callback: Box<TypedExpr>,
        list_id: ListId,
    },
    ExternCall {
        name: String,
        args: Vec<TypedExpr>,
        arg_abis: Vec<ExternAbiType>,
        ret_abi: ExternAbiType,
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
    BuiltinCall {
        op: BuiltinOp,
        args: Vec<TypedExpr>,
    },
    DynCoerce {
        dyn_id: DynTraitId,
        vtable_idx: usize,
        expr: Box<TypedExpr>,
    },
    BoxDynNew {
        dyn_id: DynTraitId,
        vtable_idx: usize,
        expr: Box<TypedExpr>,
    },
    DynMethodCall {
        dyn_id: DynTraitId,
        method_idx: usize,
        receiver: Box<TypedExpr>,
        args: Vec<TypedCallArg>,
    },
    ClosureNew {
        closure_id: BoxClosureId,
        params: Vec<TypedCallbackParam>,
        captures: Vec<CaptureSpec>,
        body: Vec<TypedStmt>,
        return_type: Type,
    },
    ClosureCall {
        callee: Box<TypedExpr>,
        closure_id: BoxClosureId,
        args: Vec<TypedCallArg>,
    },
}
