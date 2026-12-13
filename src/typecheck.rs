use std::collections::{HashMap, HashSet};

use crate::ast::{
    self, ArgMode, AssignOp, BinaryOp, Block, EnumDef, Expr, ExprKind, Function, GenericParam,
    ImplBlock, ParamMode, Pattern, PatternKind, Program, Span, Stmt, StructDef, TypeRef,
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
pub enum Type {
    Int,
    Float,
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
}

impl Type {
    pub fn is_copy(self) -> bool {
        matches!(
            self,
            Type::Int
                | Type::Float
                | Type::Bool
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
    pub decl_order: Vec<TypeDecl>,
    pub functions: Vec<TypedFunction>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFunction {
    pub name: String,
    pub c_name: String,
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
    Match {
        expr: TypedExpr,
        arms: Vec<TypedMatchArm>,
    },
    With {
        var_name: String,
        init: TypedExpr,
        body: Vec<TypedStmt>,
    },
    Unsafe {
        body: Vec<TypedStmt>,
    },
    Break,
    Continue,
    Expr(TypedExpr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedMatchArm {
    pub pattern: TypedPattern,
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
}

#[derive(Clone)]
struct FuncSig {
    c_name: String,
    has_self: bool,
    self_mode: Option<ParamMode>,
    params: Vec<FuncParamSig>,
    return_type: Type,
}

#[derive(Clone)]
enum BindingInfo {
    Value {
        ty: Type,
        mutable: bool,
        is_mut_param: bool,
    },
    Callback {
        sig: CallbackSig,
    },
}

struct CaptureFrame {
    scope_boundary: usize,
    vars: Vec<CaptureSpec>,
    places: Vec<PlaceArg>,
}

#[derive(Clone, PartialEq, Eq)]
enum PlaceSegment {
    Field(String),
    Index,
}

#[derive(Clone, PartialEq, Eq)]
struct PlacePath {
    root: String,
    segments: Vec<PlaceSegment>,
}

struct PlaceArg {
    group: usize,
    is_mut: bool,
    place: Option<PlacePath>,
    span: Span,
    label: String,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum ImplTargetKey {
    Struct(String),
    Enum(String),
}

struct ImplEntry<'a> {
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

    let mut struct_defs: HashMap<String, StructDef> = HashMap::new();
    let mut enum_defs: HashMap<String, EnumDef> = HashMap::new();
    let mut func_defs: HashMap<String, &Function> = HashMap::new();
    let mut extern_funcs: HashMap<String, TypedExternFunc> = HashMap::new();
    let mut typed_externs: Vec<TypedExternFunc> = Vec::new();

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
    for imp in &program.impls {
        validate_generic_params(&imp.generic_params)?;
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

        for method in &imp.methods {
            validate_generic_params(&method.generic_params)?;
            impl_entries
                .entry((target_key.clone(), method.name.clone()))
                .or_default()
                .push(ImplEntry {
                    impl_block: imp,
                    method,
                });
        }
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
            | TypeDecl::Receiver(_) => {}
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
        | Type::Arena
        | Type::File => true,
        Type::Struct(sid) => structs[sid.0].needs_drop,
        Type::Enum(eid) => enums[eid.0].needs_drop,
        _ => false,
    }
}

fn builtin_enums() -> Vec<EnumDef> {
    let sp = Span { line: 0, col: 0 };
    vec![
        EnumDef {
            name: "Option".to_string(),
            generic_params: vec![GenericParam {
                name: "T".to_string(),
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
                    span: sp,
                },
                GenericParam {
                    name: "E".to_string(),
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

fn is_reserved_type(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "Float"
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

fn validate_generic_params(params: &[GenericParam]) -> Result<(), String> {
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

fn resolve_extern_abi_type(ty_ref: &TypeRef, allow_void: bool) -> Result<(ExternAbiType, Type), String> {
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
        "Int" => Ok((ExternAbiType::Int, Type::Int)),
        "CInt" => Ok((ExternAbiType::CInt, Type::Int)),
        "CUsize" => Ok((ExternAbiType::CUsize, Type::Int)),
        "Float" => Ok((ExternAbiType::Float, Type::Float)),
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

fn err(span: Span, msg: &str) -> String {
    format!("line {}, col {}: {msg}", span.line, span.col)
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum TargetTypeKey {
    Struct(StructId),
    Enum(EnumId),
}

struct MonoCtx<'a> {
    struct_defs: &'a HashMap<String, StructDef>,
    enum_defs: &'a HashMap<String, EnumDef>,
    func_defs: &'a HashMap<String, &'a Function>,
    extern_funcs: &'a HashMap<String, TypedExternFunc>,
    impl_entries: &'a HashMap<(ImplTargetKey, String), Vec<ImplEntry<'a>>>,

    mono_structs: Vec<MonoStructDef>,
    mono_enums: Vec<MonoEnumDef>,
    mono_lists: Vec<MonoListDef>,
    mono_arena_refs: Vec<MonoArenaRefDef>,
    mono_maps: Vec<MonoMapDef>,
    mono_handles: Vec<MonoHandleDef>,
    mono_pools: Vec<MonoPoolDef>,
    mono_shares: Vec<MonoSharedDef>,
    mono_weaks: Vec<MonoWeakDef>,
    mono_mutexes: Vec<MonoMutexDef>,
    mono_rwlocks: Vec<MonoRwLockDef>,
    mono_threads: Vec<MonoThreadDef>,
    mono_channels: Vec<MonoChannelDef>,
    mono_senders: Vec<MonoSenderDef>,
    mono_receivers: Vec<MonoReceiverDef>,
    mono_functions: Vec<TypedFunction>,

    struct_cache: HashMap<(String, Vec<Type>), StructId>,
    enum_cache: HashMap<(String, Vec<Type>), EnumId>,
    list_cache: HashMap<Type, ListId>,
    arena_ref_cache: HashMap<Type, ArenaRefId>,
    map_cache: HashMap<(Type, Type), MapId>,
    handle_cache: HashMap<Type, HandleId>,
    pool_cache: HashMap<Type, PoolId>,
    shared_cache: HashMap<Type, SharedId>,
    weak_cache: HashMap<Type, WeakId>,
    mutex_cache: HashMap<Type, MutexId>,
    rwlock_cache: HashMap<Type, RwLockId>,
    thread_cache: HashMap<Type, ThreadId>,
    channel_cache: HashMap<Type, ChannelId>,
    sender_cache: HashMap<Type, SenderId>,
    receiver_cache: HashMap<Type, ReceiverId>,
    func_cache: HashMap<(String, Vec<Type>), FuncSig>,
    method_cache: HashMap<(TargetTypeKey, String, Vec<Type>), FuncSig>,
    depth: usize,
}

impl<'a> MonoCtx<'a> {
    fn format_type(&self, ty: Type) -> String {
        match ty {
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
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
        }
    }

    fn mangle_suffix(&self, args: &[Type]) -> String {
        if args.is_empty() {
            String::new()
        } else {
            let parts = args
                .iter()
                .map(|t| match t {
                    Type::Int => "Int".to_string(),
                    Type::Float => "Float".to_string(),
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
                })
                .collect::<Vec<_>>()
                .join("_");
            format!("__{parts}")
        }
    }

    fn display_with_args(&self, base: &str, args: &[Type]) -> String {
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

    fn resolve_type_ref(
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
            "Int" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Int' does not take type arguments"));
                }
                Ok(Type::Int)
            }
            "Float" => {
                if !args.is_empty() {
                    return Err(err(ty_ref.span, "'Float' does not take type arguments"));
                }
                Ok(Type::Float)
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

    fn instantiate_struct(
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

    fn instantiate_list(&mut self, elem_ty: Type) -> ListId {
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

    fn instantiate_arena_ref(&mut self, elem_ty: Type) -> ArenaRefId {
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

    fn is_hashable_key(ty: Type) -> bool {
        matches!(
            ty,
            Type::Int
                | Type::Bool
                | Type::String
                | Type::Span
                | Type::ArenaRef(_)
                | Type::Handle(_)
        )
    }

    fn instantiate_handle(&mut self, elem_ty: Type) -> HandleId {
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

    fn instantiate_pool(&mut self, elem_ty: Type) -> PoolId {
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

    fn instantiate_shared(&mut self, elem_ty: Type) -> SharedId {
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

    fn instantiate_weak(&mut self, elem_ty: Type) -> WeakId {
        if let Some(&id) = self.weak_cache.get(&elem_ty) {
            return id;
        }
        let sid = self.instantiate_shared(elem_ty);
        self.mono_shares[sid.0].weak_id
    }

    fn is_send(&self, ty: Type) -> bool {
        fn check(ctx: &MonoCtx<'_>, ty: Type, visiting: &mut HashSet<Type>) -> bool {
            match ty {
                Type::Int
                | Type::Float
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
            }
        }
        let mut visiting = HashSet::new();
        check(self, ty, &mut visiting)
    }

    fn non_cloneable_reason(&self, ty: Type) -> Option<&'static str> {
        fn find(ctx: &MonoCtx<'_>, ty: Type, visiting: &mut HashSet<Type>) -> Option<&'static str> {
            match ty {
                Type::Void => Some("cannot clone `Void`"),
                Type::Arena => Some("cannot clone scoped `Arena`"),
                Type::File => Some("cannot clone `File` handle"),
                Type::Mutex(_) => Some("cannot clone `Mutex`; wrap it in `Shared<Mutex<T>>` instead"),
                Type::RwLock(_) => Some("cannot clone `RwLock`; wrap it in `Shared<RwLock<T>>` instead"),
                Type::Thread(_) => Some("cannot clone `Thread` join handle"),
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

    fn instantiate_mutex(&mut self, elem_ty: Type) -> MutexId {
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

    fn instantiate_rwlock(&mut self, elem_ty: Type) -> RwLockId {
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

    fn instantiate_thread(&mut self, ret_ty: Type) -> ThreadId {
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

    fn instantiate_channel(&mut self, elem_ty: Type) -> ChannelId {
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

    fn instantiate_sender(&mut self, elem_ty: Type) -> SenderId {
        if let Some(&id) = self.sender_cache.get(&elem_ty) {
            return id;
        }
        let cid = self.instantiate_channel(elem_ty);
        self.mono_channels[cid.0].sender_id
    }

    fn instantiate_receiver(&mut self, elem_ty: Type) -> ReceiverId {
        if let Some(&id) = self.receiver_cache.get(&elem_ty) {
            return id;
        }
        let cid = self.instantiate_channel(elem_ty);
        self.mono_channels[cid.0].receiver_id
    }

    fn instantiate_map(&mut self, key_ty: Type, val_ty: Type, span: Span) -> Result<MapId, String> {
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

    fn is_trivial_drop(&mut self, ty: Type, span: Span) -> Result<bool, String> {
        let mut visiting = HashSet::new();
        self.is_trivial_drop_inner(ty, span, &mut visiting)
    }

    fn is_trivial_drop_inner(
        &mut self,
        ty: Type,
        span: Span,
        visiting: &mut HashSet<Type>,
    ) -> Result<bool, String> {
        match ty {
            Type::Int
            | Type::Float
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

    fn instantiate_enum(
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

    fn instantiate_function(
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

    fn find_impl_method(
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

        let Some((_imp, method, mut type_env)) = matched else {
            return Ok(None);
        };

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

    fn match_target_type_args(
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

    fn build_func_sig(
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

        Ok(FuncSig {
            c_name,
            has_self,
            self_mode,
            params,
            return_type,
        })
    }

    fn topo_sort_decls(&self) -> Result<Vec<TypeDecl>, String> {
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

    fn compute_shared_cycle_warnings(&self) -> Vec<String> {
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

    fn unify_type_ref(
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
            ("Int", Type::Int)
            | ("Float", Type::Float)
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

#[derive(Clone, Copy)]
enum ReturnTarget {
    Fixed(Type),
    Infer(Option<Type>),
}

struct FuncChecker<'a, 'b> {
    mono: &'a mut MonoCtx<'b>,
    sig: &'a FuncSig,
    type_env: &'a HashMap<String, Type>,
    scopes: Vec<HashMap<String, BindingInfo>>,
    loop_depth: usize,
    unsafe_depth: usize,
    return_targets: Vec<ReturnTarget>,
    capture_frames: Vec<CaptureFrame>,
    in_with_init: bool,
}

impl<'a, 'b> FuncChecker<'a, 'b> {
    fn check_function(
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

        let mut checker = Self {
            mono,
            sig,
            type_env,
            scopes: vec![root_scope],
            loop_depth: 0,
            unsafe_depth: 0,
            return_targets: vec![ReturnTarget::Fixed(sig.return_type)],
            capture_frames: Vec::new(),
            in_with_init: false,
        };

        let (body, definitely_returns) = checker.check_block(&func.body, false)?;
        if sig.return_type != Type::Void && !definitely_returns {
            return Err(err(
                func.span,
                &format!(
                    "function '{}' returns {} but not all control paths return a value",
                    func.name,
                    checker.mono.format_type(sig.return_type)
                ),
            ));
        }
        Ok(body)
    }

    fn lookup_binding(&self, name: &str) -> Option<(usize, &BindingInfo)> {
        for (idx, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(info) = scope.get(name) {
                return Some((idx, info));
            }
        }
        None
    }

    fn lookup_value_var(&self, name: &str, span: Span) -> Result<(usize, Type, bool, bool), String> {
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

    fn record_var_capture(&mut self, scope_idx: usize, spec: CaptureSpec) {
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

    fn record_place_capture(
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
                if is_mut {
                    if let Some(existing) = frame.vars.iter_mut().find(|c| c.name == place.root) {
                        existing.is_mut = true;
                    }
                }
            }
        }
    }

    fn record_place_access(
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

    fn insert_var(&mut self, name: String, info: BindingInfo) {
        self.scopes
            .last_mut()
            .expect("at least one scope")
            .insert(name, info);
    }

    fn check_block(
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
            let (ts, returns) = self.check_stmt(stmt)?;
            if returns {
                definitely_returns = true;
            }
            typed.push(ts);
        }

        if new_scope {
            self.scopes.pop();
        }

        Ok((typed, definitely_returns))
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<(TypedStmt, bool), String> {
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
                if let Some(exp) = expected {
                    if exp != typed_val.ty {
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
                        if !matches!(typed_target.ty, Type::Int | Type::Float) {
                            return Err(err(
                                *span,
                                &format!(
                                    "compound arithmetic assignment requires Int or Float, found {}",
                                    self.mono.format_type(typed_target.ty)
                                ),
                            ));
                        }
                    }
                    AssignOp::ModAssign => {
                        if typed_target.ty != Type::Int {
                            return Err(err(
                                *span,
                                &format!(
                                    "%= requires Int, found {}",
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
                let typed_iter = self.check_expr(iter, None)?;
                let elem_ty = match typed_iter.ty {
                    Type::List(lid) => self.mono.mono_lists[lid.0].elem_ty,
                    Type::Pool(pid) => self.mono.mono_pools[pid.0].elem_ty,
                    _ => {
                        return Err(err(
                            *span,
                            &format!(
                                "`for` loop requires List<T> or Pool<T>, found {}",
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
                body,
                span,
            } => {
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

    fn check_match(
        &mut self,
        expr: &Expr,
        arms: &[ast::MatchArm],
        span: Span,
    ) -> Result<(TypedStmt, bool), String> {
        if arms.is_empty() {
            return Err(err(span, "`match` must have at least one arm"));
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
        let mut all_arms_return = true;

        for arm in arms {
            if covered_all {
                return Err(err(arm.span, "unreachable match arm after wildcard/catch-all"));
            }

            self.scopes.push(HashMap::new());
            let typed_pat = self.check_pattern(&arm.pattern, scrutinee_ty)?;

            // Track coverage for exhaustiveness.
            match (&typed_pat, scrutinee_ty) {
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
                ) => {
                    if bindings.iter().all(pattern_is_irrefutable) {
                        if covered_variants[*variant_idx] {
                            return Err(err(arm.span, "duplicate match arm for enum variant"));
                        }
                        covered_variants[*variant_idx] = true;
                        if covered_variants.iter().all(|&c| c) {
                            covered_all = true;
                        }
                    }
                }
                _ => {}
            }

            let (arm_body, arm_returns) = self.check_block(&arm.body, false)?;
            self.scopes.pop();

            if !arm_returns {
                all_arms_return = false;
            }
            typed_arms.push(TypedMatchArm {
                pattern: typed_pat,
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

    fn check_pattern(&mut self, pat: &Pattern, expected: Type) -> Result<TypedPattern, String> {
        match &pat.kind {
            PatternKind::Wildcard => Ok(TypedPattern::Wildcard),
            PatternKind::Int(n) => {
                if expected != Type::Int {
                    return Err(err(
                        pat.span,
                        &format!(
                            "integer pattern cannot match {}",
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
                if !*mutable {
                    if let Type::Enum(eid) = expected {
                        if let Some((v_idx, v)) = self.mono.mono_enums[eid.0]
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
                    }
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
                        .find_map(|((n, _), &id)| (id == eid).then(|| n.as_str()))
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

    fn check_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Result<TypedExpr, String> {
        self.check_expr_inner(expr, expected, false)
    }

    fn check_expr_inner(
        &mut self,
        expr: &Expr,
        expected: Option<Type>,
        suppress_place_capture: bool,
    ) -> Result<TypedExpr, String> {
        match &expr.kind {
            ExprKind::Int(n) => Ok(TypedExpr {
                kind: TypedExprKind::Int(*n),
                ty: Type::Int,
            }),
            ExprKind::Float(f) => Ok(TypedExpr {
                kind: TypedExprKind::Float(*f),
                ty: Type::Float,
            }),
            ExprKind::Bool(b) => Ok(TypedExpr {
                kind: TypedExprKind::Bool(*b),
                ty: Type::Bool,
            }),
            ExprKind::String(s) => Ok(TypedExpr {
                kind: TypedExprKind::StringLit(s.clone()),
                ty: Type::String,
            }),
            ExprKind::ListLit { items } => {
                let expected_elem = match expected {
                    Some(Type::List(lid)) => Some(self.mono.mono_lists[lid.0].elem_ty),
                    _ => None,
                };
                if items.is_empty() {
                    let elem_ty = expected_elem.ok_or_else(|| {
                        err(
                            expr.span,
                            "cannot infer element type of empty list `[]`; annotate type `List<T>` or use `List<T>.new()`",
                        )
                    })?;
                    let lid = self.mono.instantiate_list(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListLit {
                            list_id: lid,
                            items: Vec::new(),
                        },
                        ty: Type::List(lid),
                    });
                }
                let first = self.check_expr(&items[0], expected_elem)?;
                let elem_ty = expected_elem.unwrap_or(first.ty);
                if first.ty != elem_ty {
                    return Err(err(
                        items[0].span,
                        &format!(
                            "list element expected {}, found {}",
                            self.mono.format_type(elem_ty),
                            self.mono.format_type(first.ty)
                        ),
                    ));
                }
                let mut typed_items = Vec::with_capacity(items.len());
                typed_items.push(first);
                for item in &items[1..] {
                    let ti = self.check_expr(item, Some(elem_ty))?;
                    if ti.ty != elem_ty {
                        return Err(err(
                            item.span,
                            &format!(
                                "list element expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(ti.ty)
                            ),
                        ));
                    }
                    typed_items.push(ti);
                }
                let lid = self.mono.instantiate_list(elem_ty);
                Ok(TypedExpr {
                    kind: TypedExprKind::ListLit {
                        list_id: lid,
                        items: typed_items,
                    },
                    ty: Type::List(lid),
                })
            }
            ExprKind::Index { base, index } => {
                let place_opt = extract_place(expr);
                if !suppress_place_capture {
                    if let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
                }
                let typed_base =
                    self.check_expr_inner(base, None, suppress_place_capture || place_opt.is_some())?;
                match typed_base.ty {
                    Type::List(lid) => {
                        let typed_idx = self.check_expr(index, Some(Type::Int))?;
                        if typed_idx.ty != Type::Int {
                            return Err(err(
                                index.span,
                                &format!(
                                    "list index must be Int, found {}",
                                    self.mono.format_type(typed_idx.ty)
                                ),
                            ));
                        }
                        let elem_ty = self.mono.mono_lists[lid.0].elem_ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Index {
                                base: Box::new(typed_base),
                                index: Box::new(typed_idx),
                            },
                            ty: elem_ty,
                        })
                    }
                    Type::Pool(pid) => {
                        let expected_handle = Type::Handle(self.mono.mono_pools[pid.0].handle_id);
                        let typed_idx = self.check_expr(index, Some(expected_handle))?;
                        if typed_idx.ty != expected_handle {
                            return Err(err(
                                index.span,
                                &format!(
                                    "pool index must be {}, found {}",
                                    self.mono.format_type(expected_handle),
                                    self.mono.format_type(typed_idx.ty)
                                ),
                            ));
                        }
                        let elem_ty = self.mono.mono_pools[pid.0].elem_ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::PoolGet {
                                pool: Box::new(typed_base),
                                handle: Box::new(typed_idx),
                            },
                            ty: elem_ty,
                        })
                    }
                    other => Err(err(
                        expr.span,
                        &format!(
                            "cannot index non-List/Pool type {}",
                            self.mono.format_type(other)
                        ),
                    )),
                }
            }
            ExprKind::Var(name) => {
                if let Some((scope_idx, info)) = self.lookup_binding(name) {
                    let info = info.clone();
                    match info {
                        BindingInfo::Value {
                            ty,
                            is_mut_param,
                            ..
                        } => {
                            self.record_var_capture(
                                scope_idx,
                                CaptureSpec {
                                    name: name.clone(),
                                    ty: Some(ty),
                                    callback_sig: None,
                                    is_mut: false,
                                },
                            );
                            if !suppress_place_capture {
                                self.record_place_capture(
                                    scope_idx,
                                    PlacePath {
                                        root: name.clone(),
                                        segments: Vec::new(),
                                    },
                                    false,
                                    expr.span,
                                    name.clone(),
                                );
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::Var {
                                    name: name.clone(),
                                    is_mut_param,
                                },
                                ty,
                            });
                        }
                        BindingInfo::Callback { .. } => {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "scoped callback parameter '{name}' cannot escape; call it or pass it directly as a callback argument"
                                ),
                            ));
                        }
                    }
                }
                // Support shorthand unit variant `None` when expected type is `Option<T>`.
                if name == "None" {
                    if let Some(Type::Enum(eid)) = expected {
                        let is_option = self
                            .mono
                            .enum_cache
                            .iter()
                            .any(|((n, _), &id)| id == eid && n == "Option");
                        if is_option {
                            let v_idx = self.mono.mono_enums[eid.0]
                                .variants
                                .iter()
                                .position(|v| v.name == "None")
                                .ok_or_else(|| err(expr.span, "enum 'Option' has no variant 'None'"))?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::EnumLit {
                                    enum_id: eid,
                                    variant_idx: v_idx,
                                    fields: Vec::new(),
                                },
                                ty: Type::Enum(eid),
                            });
                        }
                    }
                    return Err(err(
                        expr.span,
                        "cannot infer type for `None`; annotate the binding or use `Option<T>.None`",
                    ));
                }
                Err(err(expr.span, &format!("undefined variable '{name}'")))
            }
            ExprKind::FieldAccess { base, field } => {
                // Check qualified unit enum variant: `Status.Active` or `Option.None`.
                if let ExprKind::Var(name) = &base.kind {
                    if self.lookup_binding(name).is_none() && self.mono.enum_defs.contains_key(name)
                    {
                        return self.check_enum_variant_expr(
                            name,
                            &[],
                            field,
                            &[],
                            expected,
                            expr.span,
                        );
                    }
                }

                let place_opt = extract_place(expr);
                if !suppress_place_capture {
                    if let Some(place) = &place_opt {
                        self.record_place_access(
                            place,
                            false,
                            expr.span,
                            format_place_or_expr(expr),
                        )?;
                    }
                }
                let typed_base =
                    self.check_expr_inner(base, None, suppress_place_capture || place_opt.is_some())?;
                if typed_base.ty == Type::Span {
                    return match field.as_str() {
                        "start" => Ok(TypedExpr {
                            kind: TypedExprKind::SpanStart {
                                expr: Box::new(typed_base),
                            },
                            ty: Type::Int,
                        }),
                        "len" => Ok(TypedExpr {
                            kind: TypedExprKind::SpanLen {
                                expr: Box::new(typed_base),
                            },
                            ty: Type::Int,
                        }),
                        _ => Err(err(
                            expr.span,
                            &format!("`Span` has no field '{field}' (expected `start` or `len`)"),
                        )),
                    };
                }
                let Type::Struct(sid) = typed_base.ty else {
                    return Err(err(
                        expr.span,
                        &format!(
                            "cannot access field '{field}' on non-struct type {}",
                            self.mono.format_type(typed_base.ty)
                        ),
                    ));
                };
                let sdef = &self.mono.mono_structs[sid.0];
                let field_ty = sdef
                    .fields
                    .iter()
                    .find(|f| f.name == *field)
                    .map(|f| f.ty)
                    .ok_or_else(|| {
                        err(
                            expr.span,
                            &format!("struct '{}' has no field '{field}'", sdef.display_name),
                        )
                    })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::FieldAccess {
                        base: Box::new(typed_base),
                        field: field.clone(),
                    },
                    ty: field_ty,
                })
            }
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            } => self.check_struct_lit(name, type_args, fields, expected, expr.span),
            ExprKind::Unary { op, expr: inner } => {
                let typed_inner = self.check_expr(inner, expected)?;
                match op {
                    UnaryOp::Neg => {
                        if !matches!(typed_inner.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '-' requires Int or Float, found {}",
                                    self.mono.format_type(typed_inner.ty)
                                ),
                            ));
                        }
                        let ty = typed_inner.ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty,
                        })
                    }
                    UnaryOp::Not => {
                        if typed_inner.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '!' requires Bool, found {}",
                                    self.mono.format_type(typed_inner.ty)
                                ),
                            ));
                        }
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty: Type::Bool,
                        })
                    }
                }
            }
            ExprKind::Move { expr: inner } => {
                let typed_inner = self.check_expr(inner, expected)?;
                if typed_inner.ty == Type::Void {
                    return Err(err(expr.span, "cannot `move` a Void expression"));
                }
                if typed_inner.ty == Type::Arena {
                    return Err(err(expr.span, "scoped `Arena` cannot be moved"));
                }
                let ty = typed_inner.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Move {
                        expr: Box::new(typed_inner),
                    },
                    ty,
                })
            }
            ExprKind::Binary { left, op, right } => {
                let hint = match op {
                    BinaryOp::And | BinaryOp::Or => Some(Type::Bool),
                    _ => None,
                };
                let tl = self.check_expr(left, hint)?;
                let tr = self.check_expr(right, Some(tl.ty))?;

                if tl.ty != tr.ty {
                    return Err(err(
                        expr.span,
                        &format!(
                            "binary operator type mismatch: {} vs {}",
                            self.mono.format_type(tl.ty),
                            self.mono.format_type(tr.ty)
                        ),
                    ));
                }

                if *op == BinaryOp::Add && tl.ty == Type::String {
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringConcat {
                            left: Box::new(tl),
                            right: Box::new(tr),
                        },
                        ty: Type::String,
                    });
                }

                let result_ty = match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "arithmetic requires Int or Float, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::Mod => {
                        if tl.ty != Type::Int {
                            return Err(err(
                                expr.span,
                                &format!("'%' requires Int, found {}", self.mono.format_type(tl.ty)),
                            ));
                        }
                        Type::Int
                    }
                    BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "comparison requires Int or Float, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Neq => {
                        if !matches!(
                            tl.ty,
                            Type::Int
                                | Type::Float
                                | Type::Bool
                                | Type::String
                                | Type::Span
                                | Type::Ptr
                                | Type::ArenaRef(_)
                                | Type::Handle(_)
                        ) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "equality comparison not supported for {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if tl.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "logical operator requires Bool, found {}",
                                    self.mono.format_type(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                };

                Ok(TypedExpr {
                    kind: TypedExprKind::Binary {
                        left: Box::new(tl),
                        op: *op,
                        right: Box::new(tr),
                    },
                    ty: result_ty,
                })
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
            } => self.check_free_call(callee, type_args, args, expected, expr.span),
            ExprKind::MethodCall {
                receiver,
                receiver_type_args,
                method,
                type_args,
                args,
            } => self.check_method_or_assoc_call(
                receiver,
                receiver_type_args,
                method,
                type_args,
                args,
                expected,
                expr.span,
            ),
            ExprKind::Callback { .. } => Err(err(
                expr.span,
                "scoped callback literal (`fun(...) { ... }`) cannot escape; pass it directly as a callback argument",
            )),
            ExprKind::Try { expr: inner } => self.check_try_expr(inner, expr.span),
        }
    }

    fn check_try_expr(&mut self, inner: &Expr, span: Span) -> Result<TypedExpr, String> {
        let typed_inner = self.check_expr(inner, None)?;
        let Type::Enum(src_enum) = typed_inner.ty else {
            return Err(err(
                span,
                &format!(
                    "`?` operator requires `Result<T, E>` or `Option<T>`, found {}",
                    self.mono.format_type(typed_inner.ty)
                ),
            ));
        };
        let src_base = self.mono.mono_enums[src_enum.0].base_name.clone();
        let src_args = self.mono.mono_enums[src_enum.0].type_args.clone();

        let target = *self
            .return_targets
            .last()
            .unwrap_or(&ReturnTarget::Fixed(self.sig.return_type));
        let ret_ty = match target {
            ReturnTarget::Fixed(t) | ReturnTarget::Infer(Some(t)) => t,
            ReturnTarget::Infer(None) => {
                return Err(err(
                    span,
                    "cannot infer return type for `?` operator; specify `Result` or `Option` return type",
                ));
            }
        };

        match src_base.as_str() {
            "Result" if src_args.len() == 2 => {
                let ok_ty = src_args[0];
                let err_ty = src_args[1];
                let Type::Enum(dst_enum) = ret_ty else {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on `{}` requires enclosing function to return `Result<_, {}>`, found {}",
                            self.mono.format_type(typed_inner.ty),
                            self.mono.format_type(err_ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                };
                let dst_base = &self.mono.mono_enums[dst_enum.0].base_name;
                let dst_args = &self.mono.mono_enums[dst_enum.0].type_args;
                if dst_base != "Result" || dst_args.len() != 2 || dst_args[1] != err_ty {
                    return Err(err(
                        span,
                        &format!(
                            "`?` error type mismatch: expected `Result<_, {}>`, enclosing function returns {}",
                            self.mono.format_type(err_ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::TryResult {
                        expr: Box::new(typed_inner),
                        src_enum,
                        dst_enum,
                        ok_ty,
                        err_ty,
                    },
                    ty: ok_ty,
                })
            }
            "Option" if src_args.len() == 1 => {
                let some_ty = src_args[0];
                let Type::Enum(dst_enum) = ret_ty else {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on `{}` requires enclosing function to return `Option<_>`, found {}",
                            self.mono.format_type(typed_inner.ty),
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                };
                let dst_base = &self.mono.mono_enums[dst_enum.0].base_name;
                if dst_base != "Option" {
                    return Err(err(
                        span,
                        &format!(
                            "`?` on Option requires enclosing function to return `Option<_>`, found {}",
                            self.mono.format_type(ret_ty)
                        ),
                    ));
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::TryOption {
                        expr: Box::new(typed_inner),
                        src_enum,
                        dst_enum,
                        some_ty,
                    },
                    ty: some_ty,
                })
            }
            _ => Err(err(
                span,
                &format!(
                    "`?` operator requires `Result<T, E>` or `Option<T>`, found {}",
                    self.mono.format_type(typed_inner.ty)
                ),
            )),
        }
    }

    fn check_struct_lit(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        fields: &[ast::StructFieldInit],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let def = self
            .mono
            .struct_defs
            .get(name)
            .ok_or_else(|| err(span, &format!("unknown struct '{name}'")))?
            .clone();

        let mut seen = HashSet::new();
        for f in fields {
            if !seen.insert(f.name.as_str()) {
                return Err(err(
                    f.span,
                    &format!("duplicate field '{}' in '{name}' literal", f.name),
                ));
            }
            if !def.fields.iter().any(|df| df.name == f.name) {
                return Err(err(f.span, &format!("struct '{name}' has no field '{}'", f.name)));
            }
        }

        // Determine concrete type arguments for generic structs.
        let concrete_args: Vec<Type> = if !type_args.is_empty() || def.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            resolved
        } else {
            let generic_names: HashSet<&str> =
                def.generic_params.iter().map(|g| g.name.as_str()).collect();
            let mut inferred = HashMap::new();

            if let Some(Type::Struct(eid)) = expected {
                if let Some((exp_name, exp_args)) = self
                    .mono
                    .struct_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                {
                    if exp_name == name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }
                }
            }

            // Also infer from field initializer expressions.
            for f in fields {
                let df = def.fields.iter().find(|df| df.name == f.name).unwrap();
                let hint = self.mono.resolve_type_ref(&df.ty, &inferred).ok();
                let val = self.check_expr(&f.value, hint)?;
                self.mono.unify_type_ref(
                    &df.ty,
                    val.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }

            let mut out = Vec::with_capacity(def.generic_params.len());
            for gp in &def.generic_params {
                let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                    err(
                        span,
                        &format!(
                            "cannot infer generic parameter '{}' for struct '{name}'; specify '{name}<...> {{ ... }}'",
                            gp.name
                        ),
                    )
                })?;
                out.push(ty);
            }
            out
        };

        let sid = self.mono.instantiate_struct(name, &concrete_args, span)?;
        let sdef = self.mono.mono_structs[sid.0].clone();

        let mut inits: HashMap<String, TypedExpr> = HashMap::new();
        for f in fields {
            let expected_ty = sdef
                .fields
                .iter()
                .find(|df| df.name == f.name)
                .map(|df| df.ty)
                .expect("validated above");
            let typed_val = self.check_expr(&f.value, Some(expected_ty))?;
            if typed_val.ty != expected_ty {
                return Err(err(
                    f.span,
                    &format!(
                        "field '{}.{}' expected {}, found {}",
                        sdef.display_name,
                        f.name,
                        self.mono.format_type(expected_ty),
                        self.mono.format_type(typed_val.ty)
                    ),
                ));
            }
            inits.insert(f.name.clone(), typed_val);
        }

        let mut ordered = Vec::with_capacity(sdef.fields.len());
        for df in &sdef.fields {
            let val = inits.remove(&df.name).ok_or_else(|| {
                err(
                    span,
                    &format!("missing field '{}' in '{}' literal", df.name, sdef.display_name),
                )
            })?;
            ordered.push(TypedFieldInit {
                name: df.name.clone(),
                value: val,
            });
        }

        Ok(TypedExpr {
            kind: TypedExprKind::StructLit {
                struct_id: sid,
                fields: ordered,
            },
            ty: Type::Struct(sid),
        })
    }

    fn check_enum_variant_expr(
        &mut self,
        enum_name: &str,
        type_args: &[TypeRef],
        variant_name: &str,
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let def = self
            .mono
            .enum_defs
            .get(enum_name)
            .ok_or_else(|| err(span, &format!("unknown enum '{enum_name}'")))?
            .clone();

        let (v_idx, variant_def) = def
            .variants
            .iter()
            .enumerate()
            .find(|(_, v)| v.name == variant_name)
            .map(|(i, v)| (i, v.clone()))
            .ok_or_else(|| {
                err(
                    span,
                    &format!("enum '{enum_name}' has no variant '{variant_name}'"),
                )
            })?;

        if args.len() != variant_def.fields.len() {
            return Err(err(
                span,
                &format!(
                    "variant '{enum_name}.{variant_name}' expects {} argument(s), found {}",
                    variant_def.fields.len(),
                    args.len()
                ),
            ));
        }

        for arg in args {
            if arg.mode == ArgMode::Mut {
                return Err(err(
                    arg.span,
                    "enum variant constructors take values, not `mut` borrows",
                ));
            }
        }

        let concrete_args = if !type_args.is_empty() || def.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            resolved
        } else {
            let generic_names: HashSet<&str> =
                def.generic_params.iter().map(|g| g.name.as_str()).collect();
            let mut inferred = HashMap::new();

            if let Some(Type::Enum(eid)) = expected {
                if let Some((exp_name, exp_args)) = self
                    .mono
                    .enum_cache
                    .iter()
                    .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
                {
                    if exp_name == enum_name {
                        for (gp, ty) in def.generic_params.iter().zip(exp_args.iter()) {
                            inferred.insert(gp.name.clone(), *ty);
                        }
                    }
                }
            }

            for (arg, field_ref) in args.iter().zip(variant_def.fields.iter()) {
                let hint = self.mono.resolve_type_ref(field_ref, &inferred).ok();
                let val = self.check_expr(&arg.expr, hint)?;
                self.mono.unify_type_ref(
                    field_ref,
                    val.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }

            let mut out = Vec::with_capacity(def.generic_params.len());
            for gp in &def.generic_params {
                let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                    err(
                        span,
                        &format!(
                            "cannot infer generic parameter '{}' for '{enum_name}.{variant_name}'; use '{enum_name}<...>.{variant_name}'",
                            gp.name
                        ),
                    )
                })?;
                out.push(ty);
            }
            out
        };

        let eid = self.mono.instantiate_enum(enum_name, &concrete_args, span)?;
        let expected_fields = self.mono.mono_enums[eid.0].variants[v_idx].fields.clone();

        let mut typed_fields = Vec::with_capacity(args.len());
        for (arg, &fty) in args.iter().zip(expected_fields.iter()) {
            let val = self.check_expr(&arg.expr, Some(fty))?;
            if val.ty != fty {
                return Err(err(
                    arg.span,
                    &format!(
                        "argument for '{}.{variant_name}': expected {}, found {}",
                        self.mono.mono_enums[eid.0].display_name,
                        self.mono.format_type(fty),
                        self.mono.format_type(val.ty)
                    ),
                ));
            }
            typed_fields.push(val);
        }

        Ok(TypedExpr {
            kind: TypedExprKind::EnumLit {
                enum_id: eid,
                variant_idx: v_idx,
                fields: typed_fields,
            },
            ty: Type::Enum(eid),
        })
    }

    fn check_free_call(
        &mut self,
        callee: &str,
        type_args: &[TypeRef],
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        if let Some((scope_idx, BindingInfo::Callback { sig })) = self.lookup_binding(callee) {
            let sig = sig.clone();
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    "callback parameters do not take generic type arguments",
                ));
            }
            self.record_var_capture(
                scope_idx,
                CaptureSpec {
                    name: callee.to_string(),
                    ty: None,
                    callback_sig: Some(sig.clone()),
                    is_mut: false,
                },
            );
            let cb_params: Vec<FuncParamSig> = sig
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| FuncParamSig::Value {
                    mode: p.mode,
                    name: format!("arg{i}"),
                    ty: p.ty,
                })
                .collect();
            let typed_args = self.check_call_args(callee, &cb_params, args, None, span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::CallbackCall {
                    callee: callee.to_string(),
                    args: typed_args,
                },
                ty: sig.return_type,
            });
        }

        if callee == "println" {
            if !type_args.is_empty() {
                return Err(err(span, "`println` does not take generic type arguments"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`println` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(
                    args[0].span,
                    "`println` takes an `in` argument, not `mut` or `move`",
                ));
            }
            let typed_arg = self.check_expr(&args[0].expr, None)?;
            if !matches!(
                typed_arg.ty,
                Type::Int | Type::Float | Type::Bool | Type::String
            ) {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`println` supports Int, Float, Bool, or String, found {}",
                        self.mono.format_type(typed_arg.ty)
                    ),
                ));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Println {
                    arg: Box::new(typed_arg),
                },
                ty: Type::Void,
            });
        }

        if callee == "read_file" {
            if !type_args.is_empty() {
                return Err(err(span, "`read_file` does not take generic type arguments"));
            }
            let mut typed_args = self.check_call_args(
                "read_file",
                &[FuncParamSig::Value {
                    mode: ParamMode::In,
                    name: "path".to_string(),
                    ty: Type::String,
                }],
                args,
                None,
                span,
            )?;
            let path = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::String, Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::ReadFile {
                    path: Box::new(path),
                    result_enum,
                },
                ty: Type::Enum(result_enum),
            });
        }

        if callee == "write_file" {
            if !type_args.is_empty() {
                return Err(err(span, "`write_file` does not take generic type arguments"));
            }
            let mut typed_args = self.check_call_args(
                "write_file",
                &[
                    FuncParamSig::Value {
                        mode: ParamMode::In,
                        name: "path".to_string(),
                        ty: Type::String,
                    },
                    FuncParamSig::Value {
                        mode: ParamMode::In,
                        name: "contents".to_string(),
                        ty: Type::String,
                    },
                ],
                args,
                None,
                span,
            )?;
            let contents = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let path = match typed_args.pop().unwrap() {
                TypedCallArg::Value { expr, .. } => expr,
                TypedCallArg::Callback { .. } => unreachable!(),
            };
            let result_enum = self
                .mono
                .instantiate_enum("Result", &[Type::Int, Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::WriteFile {
                    path: Box::new(path),
                    contents: Box::new(contents),
                    result_enum,
                },
                ty: Type::Enum(result_enum),
            });
        }

        if callee == "read_line" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`read_line` expects 0 arguments"));
            }
            let option_enum = self
                .mono
                .instantiate_enum("Option", &[Type::String], span)?;
            return Ok(TypedExpr {
                kind: TypedExprKind::StdinReadLine { option_enum },
                ty: Type::Enum(option_enum),
            });
        }

        if callee == "args" {
            if !type_args.is_empty() || !args.is_empty() {
                return Err(err(span, "`args` expects 0 arguments"));
            }
            let list_id = self.mono.instantiate_list(Type::String);
            return Ok(TypedExpr {
                kind: TypedExprKind::ProgramArgs { list_id },
                ty: Type::List(list_id),
            });
        }

        if let Some(ext) = self.mono.extern_funcs.get(callee).cloned() {
            if self.unsafe_depth == 0 {
                return Err(err(
                    span,
                    &format!("calling extern C function '{}' requires an `unsafe {{ ... }}` block", callee),
                ));
            }
            if !type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("extern function '{}' does not take generic type arguments", callee),
                ));
            }
            let sig_params: Vec<FuncParamSig> = ext
                .params
                .iter()
                .map(|(pname, _, pty)| FuncParamSig::Value {
                    mode: ParamMode::In,
                    name: pname.clone(),
                    ty: *pty,
                })
                .collect();
            let typed_args = self.check_call_args(callee, &sig_params, args, None, span)?;
            let call_args: Vec<TypedExpr> = typed_args
                .into_iter()
                .map(|a| match a {
                    TypedCallArg::Value { expr, .. } => expr,
                    TypedCallArg::Callback { .. } => unreachable!(),
                })
                .collect();
            let arg_abis: Vec<ExternAbiType> = ext.params.iter().map(|(_, abi, _)| *abi).collect();
            return Ok(TypedExpr {
                kind: TypedExprKind::ExternCall {
                    name: ext.name,
                    args: call_args,
                    arg_abis,
                    ret_abi: ext.return_abi,
                },
                ty: ext.return_type,
            });
        }

        if callee == "spawn_thread" {
            if type_args.len() > 1 {
                return Err(err(span, "`spawn_thread` takes at most 1 return type argument"));
            }
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`spawn_thread` expects 1 callback argument (`fun() {{ ... }}`), found {}", args.len()),
                ));
            }
            if args[0].mode != ArgMode::In {
                return Err(err(
                    args[0].span,
                    "callback argument to `spawn_thread` does not take `mut` or `move`",
                ));
            }
            let (cb_params, body) = match &args[0].expr.kind {
                ExprKind::Callback { params, body } => (params, body),
                _ => {
                    return Err(err(
                        args[0].span,
                        "`spawn_thread` requires an inline closure literal (`fun() { ... }`)",
                    ));
                }
            };
            if !cb_params.is_empty() {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`spawn_thread` closure expects 0 parameters (`fun() {{ ... }}`), found {}",
                        cb_params.len()
                    ),
                ));
            }

            let target = if type_args.len() == 1 {
                let explicit = if matches!(&type_args[0].kind, TypeRefKind::Named { name, args: sub } if name == "Void" && sub.is_empty())
                {
                    Type::Void
                } else {
                    self.mono.resolve_type_ref(&type_args[0], self.type_env)?
                };
                ReturnTarget::Fixed(explicit)
            } else if let Some(Type::Thread(tid)) = expected {
                ReturnTarget::Fixed(self.mono.mono_threads[tid.0].ret_ty)
            } else {
                ReturnTarget::Infer(None)
            };

            let boundary = self.scopes.len();
            self.scopes.push(HashMap::new());
            self.capture_frames.push(CaptureFrame {
                scope_boundary: boundary,
                vars: Vec::new(),
                places: Vec::new(),
            });
            self.return_targets.push(target);
            let saved_loop = self.loop_depth;
            let saved_unsafe = self.unsafe_depth;
            self.loop_depth = 0;
            self.unsafe_depth = 0;

            let body_res = self.check_block(body, false);

            self.loop_depth = saved_loop;
            self.unsafe_depth = saved_unsafe;
            let popped_target = self.return_targets.pop().expect("return target");
            let frame = self.capture_frames.pop().expect("capture frame");
            self.scopes.pop();

            let (typed_body, definitely_returns) = body_res?;
            let ret_ty = match popped_target {
                ReturnTarget::Fixed(t) | ReturnTarget::Infer(Some(t)) => t,
                ReturnTarget::Infer(None) => Type::Void,
            };
            if ret_ty != Type::Void && !definitely_returns {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`spawn_thread` closure returns {} but not all control paths return a value",
                        self.mono.format_type(ret_ty)
                    ),
                ));
            }
            if ret_ty == Type::Arena || !self.mono.is_send(ret_ty) {
                return Err(err(
                    args[0].span,
                    &format!(
                        "cannot return non-Send type '{}' from `spawn_thread`",
                        self.mono.format_type(ret_ty)
                    ),
                ));
            }
            for cap in &frame.vars {
                let Some(cty) = cap.ty else {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "cannot capture non-escaping callback parameter '{}' inside `spawn_thread`",
                            cap.name
                        ),
                    ));
                };
                if !self.mono.is_send(cty) {
                    return Err(err(
                        args[0].span,
                        &format!(
                            "cannot capture non-Send value '{}' of type '{}' in `spawn_thread`",
                            cap.name,
                            self.mono.format_type(cty)
                        ),
                    ));
                }
            }
            let thread_id = self.mono.instantiate_thread(ret_ty);
            return Ok(TypedExpr {
                kind: TypedExprKind::SpawnThread {
                    thread_id,
                    captures: frame.vars,
                    body: typed_body,
                    return_type: ret_ty,
                },
                ty: Type::Thread(thread_id),
            });
        }

        // Prelude shorthand constructors: Some(x), Ok(x), Err(e) when not defined as user functions.
        if !self.mono.func_defs.contains_key(callee) {
            match callee {
                "Some" => {
                    return self.check_enum_variant_expr(
                        "Option", type_args, "Some", args, expected, span,
                    );
                }
                "Ok" => {
                    return self.check_enum_variant_expr(
                        "Result", type_args, "Ok", args, expected, span,
                    );
                }
                "Err" => {
                    return self.check_enum_variant_expr(
                        "Result", type_args, "Err", args, expected, span,
                    );
                }
                _ => {}
            }
        }

        let func = *self
            .mono
            .func_defs
            .get(callee)
            .ok_or_else(|| err(span, &format!("undefined function '{callee}'")))?;

        let concrete_args =
            self.resolve_call_type_args(func, type_args, args, expected, None, span)?;
        let sig = self
            .mono
            .instantiate_function(callee, &concrete_args, span)?;

        let typed_args = self.check_call_args(callee, &sig.params, args, None, span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }

    fn resolve_call_type_args(
        &mut self,
        func: &Function,
        explicit_args: &[TypeRef],
        call_args: &[ast::CallArg],
        expected: Option<Type>,
        impl_env: Option<&HashMap<String, Type>>,
        span: Span,
    ) -> Result<Vec<Type>, String> {
        if !explicit_args.is_empty() || func.generic_params.is_empty() {
            let mut resolved = Vec::with_capacity(explicit_args.len());
            for ta in explicit_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return Ok(resolved);
        }

        let generic_names: HashSet<&str> =
            func.generic_params.iter().map(|g| g.name.as_str()).collect();
        let mut inferred = impl_env.cloned().unwrap_or_default();

        if let (Some(ret_ref), Some(exp_ty)) = (&func.return_type, expected) {
            self.mono.unify_type_ref(
                ret_ref,
                exp_ty,
                &generic_names,
                &mut inferred,
                self.type_env,
            )?;
        }

        let non_self_params: Vec<&ast::Param> =
            func.params.iter().filter(|p| !p.is_self).collect();
        for (arg, param) in call_args.iter().zip(non_self_params.iter()) {
            if let Some(p_ty) = &param.ty {
                if matches!(p_ty.kind, TypeRefKind::Callback { .. }) {
                    continue;
                }
                let hint = self.mono.resolve_type_ref(p_ty, &inferred).ok();
                let typed = self.check_expr(&arg.expr, hint)?;
                self.mono.unify_type_ref(
                    p_ty,
                    typed.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }
        }

        let mut out = Vec::with_capacity(func.generic_params.len());
        for gp in &func.generic_params {
            let ty = inferred.get(&gp.name).copied().ok_or_else(|| {
                err(
                    span,
                    &format!(
                        "cannot infer generic parameter '{}' for '{}'; specify '{}<...>(...)'",
                        gp.name, func.name, func.name
                    ),
                )
            })?;
            out.push(ty);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn check_method_or_assoc_call(
        &mut self,
        receiver: &Expr,
        receiver_type_args: &[TypeRef],
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        // Associated function or enum variant constructor on a type name (`Struct.fn`, `Enum.Variant`, `List<T>.new`, `Span.new`, `Arena.new`).
        if let ExprKind::Var(name) = &receiver.kind {
            if self.lookup_binding(name).is_none() {
                if name == "Span" {
                    if method != "new" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`Span` only supports `Span.new(start, len)` as an associated constructor",
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        "Span.new",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "start".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "len".to_string(),
                                ty: Type::Int,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let len = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let start = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanNew {
                            start: Box::new(start),
                            len: Box::new(len),
                        },
                        ty: Type::Span,
                    });
                }

                if name == "Ptr" {
                    if method != "null"
                        || !receiver_type_args.is_empty()
                        || !method_type_args.is_empty()
                        || !args.is_empty()
                    {
                        return Err(err(span, "`Ptr` only supports `Ptr.null()` as an associated constructor"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrNull,
                        ty: Type::Ptr,
                    });
                }

                if name == "File" {
                    if method != "open" || !receiver_type_args.is_empty() || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`File` only supports `File.open(path, mode)` as an associated constructor",
                        ));
                    }
                    let mut typed_args = self.check_call_args(
                        "File.open",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "path".to_string(),
                                ty: Type::String,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "mode".to_string(),
                                ty: Type::String,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let mode = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let path = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let result_enum = self
                        .mono
                        .instantiate_enum("Result", &[Type::File, Type::String], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::FileOpen {
                            path: Box::new(path),
                            mode: Box::new(mode),
                            result_enum,
                        },
                        ty: Type::Enum(result_enum),
                    });
                }

                if name == "Arena" {
                    if method != "new"
                        || !receiver_type_args.is_empty()
                        || !method_type_args.is_empty()
                        || !args.is_empty()
                    {
                        return Err(err(
                            span,
                            "`Arena` only supports `Arena.new()` as an associated constructor",
                        ));
                    }
                    if !self.in_with_init {
                        return Err(err(
                            span,
                            "`Arena.new()` can only be used inside `with arena = Arena.new() { ... }`",
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaNew,
                        ty: Type::Arena,
                    });
                }

                if name == "List" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`List` only supports `List<T>.new()` as an associated constructor",
                        ));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'List' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::List(lid)) = expected {
                        self.mono.mono_lists[lid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `List.new()`; use `List<T>.new()`",
                        ));
                    };
                    if elem_ty == Type::Arena {
                        return Err(err(span, "cannot store scoped `Arena` inside `List`"));
                    }
                    let lid = self.mono.instantiate_list(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListNew { list_id: lid },
                        ty: Type::List(lid),
                    });
                }

                if name == "Map" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`Map` only supports `Map<K, V>.new()` as an associated constructor",
                        ));
                    }
                    let (key_ty, val_ty) = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 2 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Map' expects 2 type arguments, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        let k = self
                            .mono
                            .resolve_type_ref(&receiver_type_args[0], self.type_env)?;
                        let v = self
                            .mono
                            .resolve_type_ref(&receiver_type_args[1], self.type_env)?;
                        (k, v)
                    } else if let Some(Type::Map(mid)) = expected {
                        let m = &self.mono.mono_maps[mid.0];
                        (m.key_ty, m.val_ty)
                    } else {
                        return Err(err(
                            span,
                            "cannot infer key/value types for `Map.new()`; use `Map<K, V>.new()`",
                        ));
                    };
                    let mid = self.mono.instantiate_map(key_ty, val_ty, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapNew { map_id: mid },
                        ty: Type::Map(mid),
                    });
                }

                if name == "Pool" {
                    if method != "new" || !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(
                            span,
                            "`Pool` only supports `Pool<T>.new()` as an associated constructor",
                        ));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Pool' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        self.mono
                            .resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::Pool(pid)) = expected {
                        self.mono.mono_pools[pid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `Pool.new()`; use `Pool<T>.new()`",
                        ));
                    };
                    if elem_ty == Type::Arena {
                        return Err(err(span, "cannot store scoped `Arena` inside `Pool`"));
                    }
                    let pid = self.mono.instantiate_pool(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolNew { pool_id: pid },
                        ty: Type::Pool(pid),
                    });
                }

                if name == "Shared" {
                    if method != "new" || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            "`Shared` only supports `Shared<T>.new(val)` or `Shared.new(val)` as an associated constructor",
                        ));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Shared.new` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode == ArgMode::Mut {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Shared.new' is `move`, not `mut`",
                        ));
                    }
                    let explicit_or_expected_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!(
                                    "'Shared' expects 1 type argument, found {}",
                                    receiver_type_args.len()
                                ),
                            ));
                        }
                        Some(
                            self.mono
                                .resolve_type_ref(&receiver_type_args[0], self.type_env)?,
                        )
                    } else if let Some(Type::Shared(sid)) = expected {
                        Some(self.mono.mono_shares[sid.0].elem_ty)
                    } else {
                        None
                    };

                    let typed_val = self.check_expr(&args[0].expr, explicit_or_expected_ty)?;
                    if let Some(expected_ty) = explicit_or_expected_ty {
                        if typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of 'Shared.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
                        }
                    }
                    let elem_ty = typed_val.ty;
                    if elem_ty == Type::Arena {
                        return Err(err(
                            args[0].span,
                            "cannot store scoped `Arena` inside `Shared`",
                        ));
                    }
                    if elem_ty == Type::Void {
                        return Err(err(args[0].span, "cannot store `Void` inside `Shared`"));
                    }
                    let place = extract_place(&args[0].expr);
                    if args[0].mode == ArgMode::In && !elem_ty.is_copy() && place.is_some() {
                        return Err(err(
                            args[0].span,
                            "parameter 'val' of 'Shared.new' is `move`; pass it as `move <place>`",
                        ));
                    }
                    if let Some(p) = &place {
                        if !elem_ty.is_copy() {
                            self.record_place_access(
                                p,
                                true,
                                args[0].span,
                                format_place_or_expr(&args[0].expr),
                            )?;
                        }
                    }
                    let shared_id = self.mono.instantiate_shared(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedNew {
                            shared_id,
                            val: Box::new(typed_val),
                        },
                        ty: Type::Shared(shared_id),
                    });
                }

                if name == "Weak" {
                    return Err(err(
                        span,
                        "`Weak` cannot be constructed directly; call `.downgrade()` on a `Shared<T>`",
                    ));
                }

                if name == "Mutex" || name == "RwLock" {
                    let is_rw = name == "RwLock";
                    if method != "new" || !method_type_args.is_empty() {
                        return Err(err(
                            span,
                            &format!("`{name}` only supports `{name}<T>.new(val)` or `{name}.new(val)`"),
                        ));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`{name}.new` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode == ArgMode::Mut {
                        return Err(err(
                            args[0].span,
                            &format!("parameter 'val' of '{name}.new' is `move`, not `mut`"),
                        ));
                    }
                    let explicit_or_expected_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!("'{name}' expects 1 type argument, found {}", receiver_type_args.len()),
                            ));
                        }
                        Some(self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?)
                    } else if !is_rw {
                        if let Some(Type::Mutex(mid)) = expected {
                            Some(self.mono.mono_mutexes[mid.0].elem_ty)
                        } else {
                            None
                        }
                    } else if let Some(Type::RwLock(rid)) = expected {
                        Some(self.mono.mono_rwlocks[rid.0].elem_ty)
                    } else {
                        None
                    };
                    let typed_val = self.check_expr(&args[0].expr, explicit_or_expected_ty)?;
                    if let Some(expected_ty) = explicit_or_expected_ty {
                        if typed_val.ty != expected_ty {
                            return Err(err(
                                args[0].span,
                                &format!(
                                    "argument for 'val' of '{name}.new': expected {}, found {}",
                                    self.mono.format_type(expected_ty),
                                    self.mono.format_type(typed_val.ty)
                                ),
                            ));
                        }
                    }
                    let elem_ty = typed_val.ty;
                    if elem_ty == Type::Arena || elem_ty == Type::Void {
                        return Err(err(args[0].span, &format!("cannot store `{}` inside `{name}`", self.mono.format_type(elem_ty))));
                    }
                    let place = extract_place(&args[0].expr);
                    if args[0].mode == ArgMode::In && !elem_ty.is_copy() && place.is_some() {
                        return Err(err(
                            args[0].span,
                            &format!("parameter 'val' of '{name}.new' is `move`; pass it as `move <place>`"),
                        ));
                    }
                    if let Some(p) = &place {
                        if !elem_ty.is_copy() {
                            self.record_place_access(p, true, args[0].span, format_place_or_expr(&args[0].expr))?;
                        }
                    }
                    if !is_rw {
                        let mutex_id = self.mono.instantiate_mutex(elem_ty);
                        return Ok(TypedExpr {
                            kind: TypedExprKind::MutexNew {
                                mutex_id,
                                val: Box::new(typed_val),
                            },
                            ty: Type::Mutex(mutex_id),
                        });
                    } else {
                        let rwlock_id = self.mono.instantiate_rwlock(elem_ty);
                        return Ok(TypedExpr {
                            kind: TypedExprKind::RwLockNew {
                                rwlock_id,
                                val: Box::new(typed_val),
                            },
                            ty: Type::RwLock(rwlock_id),
                        });
                    }
                }

                if name == "Channel" {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Channel` constructors do not take method type arguments"));
                    }
                    let elem_ty = if !receiver_type_args.is_empty() {
                        if receiver_type_args.len() != 1 {
                            return Err(err(
                                span,
                                &format!("'Channel' expects 1 type argument, found {}", receiver_type_args.len()),
                            ));
                        }
                        self.mono.resolve_type_ref(&receiver_type_args[0], self.type_env)?
                    } else if let Some(Type::Channel(cid)) = expected {
                        self.mono.mono_channels[cid.0].elem_ty
                    } else {
                        return Err(err(
                            span,
                            "cannot infer element type for `Channel`; use `Channel<T>.new()` or `Channel<T>.bounded(cap)`",
                        ));
                    };
                    if elem_ty == Type::Arena || elem_ty == Type::Void || !self.mono.is_send(elem_ty) {
                        return Err(err(
                            span,
                            &format!(
                                "`Channel` element type '{}' must be `Send` and non-Void",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let cid = self.mono.instantiate_channel(elem_ty);
                    match method {
                        "new" => {
                            if !args.is_empty() {
                                return Err(err(span, "`Channel.new` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::ChannelNew { channel_id: cid },
                                ty: Type::Channel(cid),
                            });
                        }
                        "bounded" => {
                            let mut typed_args = self.check_call_args(
                                "Channel.bounded",
                                &[FuncParamSig::Value {
                                    mode: ParamMode::In,
                                    name: "cap".to_string(),
                                    ty: Type::Int,
                                }],
                                args,
                                None,
                                span,
                            )?;
                            let cap = match typed_args.pop().unwrap() {
                                TypedCallArg::Value { expr, .. } => expr,
                                TypedCallArg::Callback { .. } => unreachable!(),
                            };
                            return Ok(TypedExpr {
                                kind: TypedExprKind::ChannelBounded {
                                    channel_id: cid,
                                    cap: Box::new(cap),
                                },
                                ty: Type::Channel(cid),
                            });
                        }
                        _ => {
                            return Err(err(
                                span,
                                "`Channel` only supports `Channel<T>.new()` and `Channel<T>.bounded(cap)`",
                            ));
                        }
                    }
                }

                if name == "Sender" || name == "Receiver" || name == "Thread" {
                    return Err(err(
                        span,
                        &format!("`{name}` cannot be constructed directly"),
                    ));
                }

                if self.mono.enum_defs.contains_key(name) {
                    let is_variant = self.mono.enum_defs[name]
                        .variants
                        .iter()
                        .any(|v| v.name == method);
                    if is_variant {
                        if !method_type_args.is_empty() {
                            return Err(err(
                                span,
                                "put generic type arguments on the enum type (`Enum<T>.Variant`), not the variant",
                            ));
                        }
                        return self.check_enum_variant_expr(
                            name,
                            receiver_type_args,
                            method,
                            args,
                            expected,
                            span,
                        );
                    }

                    // Associated function on enum (e.g. `impl Option<T>`).
                    let eid = self.instantiate_named_enum(name, receiver_type_args, expected, span)?;
                    let target_ty = Type::Enum(eid);
                    return self.check_assoc_impl_call(
                        target_ty,
                        name,
                        method,
                        method_type_args,
                        args,
                        expected,
                        span,
                    );
                }

                if self.mono.struct_defs.contains_key(name) {
                    if receiver_type_args.is_empty()
                        && !self.mono.struct_defs[name].generic_params.is_empty()
                        && expected.is_none()
                    {
                        if let Some(inferred_sid) =
                            self.infer_assoc_struct_from_call(name, method, args, span)?
                        {
                            return self.check_assoc_impl_call(
                                Type::Struct(inferred_sid),
                                name,
                                method,
                                method_type_args,
                                args,
                                expected,
                                span,
                            );
                        }
                    }
                    let sid =
                        self.instantiate_named_struct(name, receiver_type_args, expected, span)?;
                    let target_ty = Type::Struct(sid);
                    return self.check_assoc_impl_call(
                        target_ty,
                        name,
                        method,
                        method_type_args,
                        args,
                        expected,
                        span,
                    );
                }
            }
        }

        // Instance method call: `expr.method(...)`.
        let typed_receiver = self.check_expr(receiver, None)?;
        let target_ty = typed_receiver.ty;
        let target_name = self.mono.format_type(target_ty);

        // Built-in `Int` methods.
        if target_ty == Type::Int && method_type_args.is_empty() {
            match method {
                "to_string" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Int.to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::IntToString {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Int' has no method '{method}'")));
                }
            }
        }

        // Built-in `String` methods.
        if target_ty == Type::String && method_type_args.is_empty() {
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`String.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`String.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "byte_at" => {
                    let mut typed_args = self.check_call_args(
                        "String.byte_at",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "index".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let index_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringByteAt {
                            s: Box::new(typed_receiver),
                            index: Box::new(index_arg),
                        },
                        ty: Type::Int,
                    });
                }
                "with_cstr" => {
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: Type::Ptr,
                        }],
                        return_type: Type::Void,
                    };
                    let self_place = extract_place(receiver).map(|p| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(p),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let mut typed_args = self.check_call_args(
                        "String.with_cstr",
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithCstr {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "slice" => {
                    let mut typed_args = self.check_call_args(
                        "String.slice",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "span".to_string(),
                            ty: Type::Span,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let span_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringSlice {
                            s: Box::new(typed_receiver),
                            span: Box::new(span_arg),
                        },
                        ty: Type::String,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'String' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Ptr` methods.
        if target_ty == Type::Ptr && method_type_args.is_empty() {
            match method {
                "is_null" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.is_null` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrIsNull {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Bool,
                    });
                }
                "offset" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.offset` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.offset",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "bytes".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let bytes = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrOffset {
                            ptr: Box::new(typed_receiver),
                            bytes: Box::new(bytes),
                        },
                        ty: Type::Ptr,
                    });
                }
                "read_byte" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.read_byte` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.read_byte` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrReadByte {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "write_byte" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.write_byte` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.write_byte",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "byte".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let byte = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrWriteByte {
                            ptr: Box::new(typed_receiver),
                            byte: Box::new(byte),
                        },
                        ty: Type::Void,
                    });
                }
                "read_int" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.read_int` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.read_int` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrReadInt {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "write_int" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.write_int` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.write_int",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "val".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrWriteInt {
                            ptr: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "to_string" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.to_string` requires an `unsafe { ... }` block"));
                    }
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.to_string` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrToString {
                            ptr: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "to_string_len" => {
                    if self.unsafe_depth == 0 {
                        return Err(err(span, "`Ptr.to_string_len` requires an `unsafe { ... }` block"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Ptr.to_string_len",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "len".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let len = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PtrToStringLen {
                            ptr: Box::new(typed_receiver),
                            len: Box::new(len),
                        },
                        ty: Type::String,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Ptr.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Ptr,
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Ptr' has no method '{method}'")));
                }
            }
        }

        // Built-in `File` methods.
        if target_ty == Type::File && method_type_args.is_empty() {
            match method {
                "read_all" => {
                    if !args.is_empty() {
                        return Err(err(span, "`File.read_all` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::FileReadAll {
                            file: Box::new(typed_receiver),
                        },
                        ty: Type::String,
                    });
                }
                "read_line" | "write_str" | "flush" | "close" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, &format!("`File.{method}` requires a mutable File binding"))
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `File.{method}` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    match method {
                        "read_line" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.read_line` expects 0 arguments"));
                            }
                            let option_enum = self
                                .mono
                                .instantiate_enum("Option", &[Type::String], span)?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileReadLine {
                                    file: Box::new(typed_receiver),
                                    option_enum,
                                },
                                ty: Type::Enum(option_enum),
                            });
                        }
                        "write_str" => {
                            let mut typed_args = self.check_call_args(
                                "File.write_str",
                                &[FuncParamSig::Value {
                                    mode: ParamMode::In,
                                    name: "s".to_string(),
                                    ty: Type::String,
                                }],
                                args,
                                Some(self_place),
                                span,
                            )?;
                            let s = match typed_args.pop().unwrap() {
                                TypedCallArg::Value { expr, .. } => expr,
                                TypedCallArg::Callback { .. } => unreachable!(),
                            };
                            let result_enum = self
                                .mono
                                .instantiate_enum("Result", &[Type::Int, Type::String], span)?;
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileWriteStr {
                                    file: Box::new(typed_receiver),
                                    s: Box::new(s),
                                    result_enum,
                                },
                                ty: Type::Enum(result_enum),
                            });
                        }
                        "flush" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.flush` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileFlush {
                                    file: Box::new(typed_receiver),
                                },
                                ty: Type::Void,
                            });
                        }
                        "close" => {
                            if !args.is_empty() {
                                return Err(err(span, "`File.close` expects 0 arguments"));
                            }
                            return Ok(TypedExpr {
                                kind: TypedExprKind::FileClose {
                                    file: Box::new(typed_receiver),
                                },
                                ty: Type::Void,
                            });
                        }
                        _ => unreachable!(),
                    }
                }
                "clone" => {
                    return Err(err(span, "cannot clone `File` handle"));
                }
                _ => {
                    return Err(err(span, &format!("type 'File' has no method '{method}'")));
                }
            }
        }

        // Built-in `Span` methods.
        if target_ty == Type::Span && method_type_args.is_empty() {
            match method {
                "start" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.start` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanStart {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SpanLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Span.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Span,
                    });
                }
                _ => {
                    return Err(err(span, &format!("type 'Span' has no method '{method}'")));
                }
            }
        }

        // Built-in `Arena` methods.
        if target_ty == Type::Arena {
            match method {
                "alloc_str" => {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Arena.alloc_str` does not take type arguments"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Arena.alloc_str",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "s".to_string(),
                            ty: Type::String,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let s_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaAllocStr {
                            arena: Box::new(typed_receiver),
                            s: Box::new(s_arg),
                        },
                        ty: Type::Span,
                    });
                }
                "byte_at" => {
                    let mut typed_args = self.check_call_args(
                        "String.byte_at",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "index".to_string(),
                            ty: Type::Int,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let index_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringByteAt {
                            s: Box::new(typed_receiver),
                            index: Box::new(index_arg),
                        },
                        ty: Type::Int,
                    });
                }
                "with_cstr" => {
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: Type::Ptr,
                        }],
                        return_type: Type::Void,
                    };
                    let self_place = extract_place(receiver).map(|p| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(p),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let mut typed_args = self.check_call_args(
                        "String.with_cstr",
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::StringWithCstr {
                            s: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "slice" => {
                    if !method_type_args.is_empty() {
                        return Err(err(span, "`Arena.slice` does not take type arguments"));
                    }
                    let mut typed_args = self.check_call_args(
                        "Arena.slice",
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "span".to_string(),
                            ty: Type::Span,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let span_arg = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaSlice {
                            arena: Box::new(typed_receiver),
                            span: Box::new(span_arg),
                        },
                        ty: Type::String,
                    });
                }
                "bytes_used" => {
                    if !method_type_args.is_empty() || !args.is_empty() {
                        return Err(err(span, "`Arena.bytes_used` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaBytesUsed {
                            arena: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "alloc" => {
                    if method_type_args.len() > 1 {
                        return Err(err(
                            span,
                            &format!(
                                "`Arena.alloc` expects at most 1 type argument, found {}",
                                method_type_args.len()
                            ),
                        ));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Arena.alloc` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode != ArgMode::In {
                        return Err(err(
                            args[0].span,
                            "`Arena.alloc` takes an `in` value (TrivialDrop types copy without `mut`/`move`)",
                        ));
                    }
                    let hint = if method_type_args.len() == 1 {
                        Some(
                            self.mono
                                .resolve_type_ref(&method_type_args[0], self.type_env)?,
                        )
                    } else {
                        None
                    };
                    let typed_val = self.check_expr(&args[0].expr, hint)?;
                    let elem_ty = hint.unwrap_or(typed_val.ty);
                    if typed_val.ty != elem_ty {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.alloc` argument mismatch: expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(typed_val.ty)
                            ),
                        ));
                    }
                    if !self.mono.is_trivial_drop(elem_ty, args[0].span)? {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.alloc` requires a TrivialDrop type, found '{}' (types owning heap memory or custom `drop` are not allowed in Arena)",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    let ref_id = self.mono.instantiate_arena_ref(elem_ty);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaAlloc {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            ref_id,
                            val: Box::new(typed_val),
                        },
                        ty: Type::ArenaRef(ref_id),
                    });
                }
                "get" => {
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.get` takes at most 1 type argument"));
                    }
                    if args.len() != 1 {
                        return Err(err(
                            span,
                            &format!("`Arena.get` expects 1 argument, found {}", args.len()),
                        ));
                    }
                    if args[0].mode != ArgMode::In {
                        return Err(err(args[0].span, "`Arena.get` expects an `in` ArenaRef argument"));
                    }
                    let typed_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = typed_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.get` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(typed_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.get` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaGet {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(typed_r),
                        },
                        ty: elem_ty,
                    });
                }
                "set" => {
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.set` takes at most 1 type argument"));
                    }
                    if args.len() != 2 {
                        return Err(err(
                            span,
                            &format!("`Arena.set` expects 2 arguments, found {}", args.len()),
                        ));
                    }
                    if args[0].mode != ArgMode::In {
                        return Err(err(args[0].span, "`Arena.set` expects an `in` ArenaRef argument"));
                    }
                    let typed_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = typed_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.set` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(typed_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.set` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
                    if args[1].mode != ArgMode::In {
                        return Err(err(args[1].span, "`Arena.set` value argument takes `in` mode"));
                    }
                    let typed_val = self.check_expr(&args[1].expr, Some(elem_ty))?;
                    if typed_val.ty != elem_ty {
                        return Err(err(
                            args[1].span,
                            &format!(
                                "`Arena.set` value mismatch: expected {}, found {}",
                                self.mono.format_type(elem_ty),
                                self.mono.format_type(typed_val.ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaSet {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(typed_r),
                            val: Box::new(typed_val),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    if method_type_args.len() > 1 {
                        return Err(err(span, "`Arena.with_mut` takes at most 1 type argument"));
                    }
                    if args.len() != 2 {
                        return Err(err(
                            span,
                            &format!(
                                "`Arena.with_mut` expects 2 arguments, found {}",
                                args.len()
                            ),
                        ));
                    }
                    if args[0].mode != ArgMode::In {
                        return Err(err(
                            args[0].span,
                            "`Arena.with_mut` first argument expects `in` ArenaRef",
                        ));
                    }
                    let peek_r = self.check_expr(&args[0].expr, None)?;
                    let Type::ArenaRef(rid) = peek_r.ty else {
                        return Err(err(
                            args[0].span,
                            &format!(
                                "`Arena.with_mut` expects `ArenaRef<T>`, found {}",
                                self.mono.format_type(peek_r.ty)
                            ),
                        ));
                    };
                    let elem_ty = self.mono.mono_arena_refs[rid.0].elem_ty;
                    if method_type_args.len() == 1 {
                        let exp = self
                            .mono
                            .resolve_type_ref(&method_type_args[0], self.type_env)?;
                        if exp != elem_ty {
                            return Err(err(
                                span,
                                &format!(
                                    "`Arena.with_mut` type argument mismatch: expected {}, found {}",
                                    self.mono.format_type(elem_ty),
                                    self.mono.format_type(exp)
                                ),
                            ));
                        }
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        "Arena.with_mut",
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "r".to_string(),
                                ty: Type::ArenaRef(rid),
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        None,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let r_expr = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ArenaWithMut {
                            arena: Box::new(typed_receiver),
                            elem_ty,
                            r: Box::new(r_expr),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type 'Arena' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `List<T>` methods.
        if let Type::List(lid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`List.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_lists[lid.0].elem_ty;
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "push" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.push` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.push` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.push"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "item".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let item = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListPush {
                            list: Box::new(typed_receiver),
                            item: Box::new(item),
                        },
                        ty: Type::Void,
                    });
                }
                "pop" => {
                    if !args.is_empty() {
                        return Err(err(span, "`List.pop` expects 0 arguments"));
                    }
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.pop` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.pop` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListPop {
                            list: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "swap" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`List.swap` requires a mutable List binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.swap` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.swap"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "i".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "j".to_string(),
                                ty: Type::Int,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let j = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let i = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListSwap {
                            list: Box::new(typed_receiver),
                            i: Box::new(i),
                            j: Box::new(j),
                        },
                        ty: Type::Void,
                    });
                }
                "with_pair_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`List.with_pair_mut` requires a mutable List binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `List.with_pair_mut` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                        ],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_pair_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "i".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "j".to_string(),
                                ty: Type::Int,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let j = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let i = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListWithPairMut {
                            list: Box::new(typed_receiver),
                            i: Box::new(i),
                            j: Box::new(j),
                            elem_ty,
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Map<K, V>` methods.
        if let Type::Map(mid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Map.{method}` does not take generic type arguments"),
                ));
            }
            let key_ty = self.mono.mono_maps[mid.0].key_ty;
            let val_ty = self.mono.mono_maps[mid.0].val_ty;
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Map.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "contains" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.contains"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "key".to_string(),
                            ty: key_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapContains {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                        },
                        ty: Type::Bool,
                    });
                }
                "insert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.insert` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.insert` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.insert"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "val".to_string(),
                                ty: val_ty,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapInsert {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "remove" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.remove` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.remove` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.remove"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "key".to_string(),
                            ty: key_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let opt_eid = self.mono.instantiate_enum("Option", &[val_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapRemove {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "with" => {
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: extract_place(receiver),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapWith {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Map.with_mut` requires a mutable Map binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.with_mut` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapWithMut {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "upsert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(receiver.span, "`Map.upsert` requires a mutable Map binding")
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Map.upsert` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: val_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.upsert"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "key".to_string(),
                                ty: key_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::Move,
                                name: "default_val".to_string(),
                                ty: val_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let default_val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let key = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MapUpsert {
                            map: Box::new(typed_receiver),
                            key: Box::new(key),
                            default_val: Box::new(default_val),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Pool<T>` methods.
        if let Type::Pool(pid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Pool.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_pools[pid.0].elem_ty;
            let handle_id = self.mono.mono_pools[pid.0].handle_id;
            let handle_ty = Type::Handle(handle_id);
            match method {
                "len" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Pool.len` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolLen {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Pool.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "contains" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.contains"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolContains {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: Type::Bool,
                    });
                }
                "get" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.get"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolGet {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                        },
                        ty: elem_ty,
                    });
                }
                "insert" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.insert` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.insert` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.insert"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "item".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolInsert {
                            pool: Box::new(typed_receiver),
                            val: Box::new(val),
                            handle_id,
                        },
                        ty: handle_ty,
                    });
                }
                "remove" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.remove` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.remove` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.remove"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::In,
                            name: "h".to_string(),
                            ty: handle_ty,
                        }],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolRemove {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "with" => {
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: extract_place(receiver),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWith {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.with_mut` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.with_mut` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWithMut {
                            pool: Box::new(typed_receiver),
                            handle: Box::new(h),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "with_pair_mut" => {
                    let place = extract_place(receiver).ok_or_else(|| {
                        err(
                            receiver.span,
                            "`Pool.with_pair_mut` requires a mutable Pool binding",
                        )
                    })?;
                    let (_, _, root_mutable, _) =
                        self.lookup_value_var(&place.root, receiver.span)?;
                    if !root_mutable {
                        return Err(err(
                            receiver.span,
                            &format!(
                                "cannot call `Pool.with_pair_mut` on immutable binding '{}'",
                                place.root
                            ),
                        ));
                    }
                    self.record_place_access(
                        &place,
                        true,
                        receiver.span,
                        format_place_or_expr(receiver),
                    )?;
                    let self_place = PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    };
                    let cb_sig = CallbackSig {
                        params: vec![
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                            CallbackParamSig {
                                mode: ParamMode::Mut,
                                ty: elem_ty,
                            },
                        ],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with_pair_mut"),
                        &[
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h1".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Value {
                                mode: ParamMode::In,
                                name: "h2".to_string(),
                                ty: handle_ty,
                            },
                            FuncParamSig::Callback {
                                name: "cb".to_string(),
                                sig: cb_sig,
                            },
                        ],
                        args,
                        Some(self_place),
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let h2 = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    let h1 = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::PoolWithPairMut {
                            pool: Box::new(typed_receiver),
                            h1: Box::new(h1),
                            h2: Box::new(h2),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Shared<T>` methods (immutable atomic reference counting).
        if let Type::Shared(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Shared.{method}` does not take generic type arguments"),
                ));
            }
            let elem_ty = self.mono.mono_shares[sid.0].elem_ty;
            let weak_id = self.mono.mono_shares[sid.0].weak_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "downgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.downgrade` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedDowngrade {
                            expr: Box::new(typed_receiver),
                            weak_id,
                        },
                        ty: Type::Weak(weak_id),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Shared.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Shared`; use `.with(|v| ...)` instead",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "with" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: false,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::In,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.with"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SharedWith {
                            shared: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Weak<T>` methods.
        if let Type::Weak(wid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(
                    span,
                    &format!("`Weak.{method}` does not take generic type arguments"),
                ));
            }
            let shared_id = self.mono.mono_weaks[wid.0].shared_id;
            let shared_ty = Type::Shared(shared_id);
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "upgrade" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.upgrade` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[shared_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakUpgrade {
                            weak: Box::new(typed_receiver),
                            shared_id,
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "strong_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.strong_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakStrongCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                "weak_count" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Weak.weak_count` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::WeakWeakCount {
                            expr: Box::new(typed_receiver),
                        },
                        ty: Type::Int,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Mutex<T>` methods.
        if let Type::Mutex(mid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Mutex.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_mutexes[mid.0].elem_ty;
            match method {
                "lock" => {
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: true,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: ParamMode::Mut,
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.lock"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MutexLock {
                            mutex: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        },
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Mutex.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `Mutex`; use `.lock(|mut v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::MutexGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `Mutex`; wrap it in `Shared<Mutex<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `RwLock<T>` methods.
        if let Type::RwLock(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`RwLock.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_rwlocks[rid.0].elem_ty;
            match method {
                "read" | "write" => {
                    let is_write = method == "write";
                    let self_place = extract_place(receiver).map(|place| PlaceArg {
                        group: 0,
                        is_mut: is_write,
                        place: Some(place),
                        span: receiver.span,
                        label: format_place_or_expr(receiver),
                    });
                    if let Some(p) = self_place.as_ref().and_then(|pa| pa.place.as_ref()) {
                        self.record_place_access(p, is_write, receiver.span, format_place_or_expr(receiver))?;
                    }
                    let cb_sig = CallbackSig {
                        params: vec![CallbackParamSig {
                            mode: if is_write { ParamMode::Mut } else { ParamMode::In },
                            ty: elem_ty,
                        }],
                        return_type: Type::Void,
                    };
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.{method}"),
                        &[FuncParamSig::Callback {
                            name: "cb".to_string(),
                            sig: cb_sig,
                        }],
                        args,
                        self_place,
                        span,
                    )?;
                    let callback = match typed_args.pop().unwrap() {
                        TypedCallArg::Callback { expr } => expr,
                        TypedCallArg::Value { .. } => unreachable!(),
                    };
                    let kind = if is_write {
                        TypedExprKind::RwLockWrite {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    } else {
                        TypedExprKind::RwLockRead {
                            rwlock: Box::new(typed_receiver),
                            callback: Box::new(callback),
                        }
                    };
                    return Ok(TypedExpr {
                        kind,
                        ty: Type::Void,
                    });
                }
                "get" => {
                    if !args.is_empty() {
                        return Err(err(span, "`RwLock.get` expects 0 arguments"));
                    }
                    if !elem_ty.is_copy() {
                        return Err(err(
                            span,
                            &format!(
                                "cannot copy non-Copy '{}' out of `RwLock`; use `.read(|v| ...)`",
                                self.mono.format_type(elem_ty)
                            ),
                        ));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::RwLockGet {
                            expr: Box::new(typed_receiver),
                        },
                        ty: elem_ty,
                    });
                }
                "clone" => {
                    return Err(err(
                        span,
                        "cannot clone `RwLock`; wrap it in `Shared<RwLock<T>>` instead",
                    ));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Thread<T>` methods.
        if let Type::Thread(tid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Thread.{method}` does not take generic type arguments")));
            }
            let ret_ty = self.mono.mono_threads[tid.0].ret_ty;
            match method {
                "join" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Thread.join` expects 0 arguments"));
                    }
                    if let Some(p) = extract_place(receiver) {
                        self.record_place_access(&p, true, receiver.span, format_place_or_expr(receiver))?;
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ThreadJoin {
                            thread: Box::new(typed_receiver),
                        },
                        ty: ret_ty,
                    });
                }
                "clone" => {
                    return Err(err(span, "cannot clone `Thread` join handle"));
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Channel<T>` methods.
        if let Type::Channel(cid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Channel.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_channels[cid.0].elem_ty;
            let sender_id = self.mono.mono_channels[cid.0].sender_id;
            let receiver_id = self.mono.mono_channels[cid.0].receiver_id;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "sender" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.sender` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelSender {
                            channel: Box::new(typed_receiver),
                            sender_id,
                        },
                        ty: Type::Sender(sender_id),
                    });
                }
                "receiver" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.receiver` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelReceiver {
                            channel: Box::new(typed_receiver),
                            receiver_id,
                        },
                        ty: Type::Receiver(receiver_id),
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelSend {
                            channel: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "recv" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.recv` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelRecv {
                            channel: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Channel.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ChannelClose {
                            channel: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Sender<T>` methods.
        if let Type::Sender(sid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Sender.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_senders[sid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "send" => {
                    let mut typed_args = self.check_call_args(
                        &format!("{target_name}.send"),
                        &[FuncParamSig::Value {
                            mode: ParamMode::Move,
                            name: "val".to_string(),
                            ty: elem_ty,
                        }],
                        args,
                        None,
                        span,
                    )?;
                    let val = match typed_args.pop().unwrap() {
                        TypedCallArg::Value { expr, .. } => expr,
                        TypedCallArg::Callback { .. } => unreachable!(),
                    };
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SenderSend {
                            sender: Box::new(typed_receiver),
                            val: Box::new(val),
                        },
                        ty: Type::Void,
                    });
                }
                "close" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Sender.close` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::SenderClose {
                            sender: Box::new(typed_receiver),
                        },
                        ty: Type::Void,
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }

        // Built-in `Receiver<T>` methods.
        if let Type::Receiver(rid) = target_ty {
            if !method_type_args.is_empty() {
                return Err(err(span, &format!("`Receiver.{method}` does not take generic type arguments")));
            }
            let elem_ty = self.mono.mono_receivers[rid.0].elem_ty;
            match method {
                "clone" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Receiver.clone` expects 0 arguments"));
                    }
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Clone {
                            expr: Box::new(typed_receiver),
                        },
                        ty: target_ty,
                    });
                }
                "recv" => {
                    if !args.is_empty() {
                        return Err(err(span, "`Receiver.recv` expects 0 arguments"));
                    }
                    let opt_eid = self.mono.instantiate_enum("Option", &[elem_ty], span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ReceiverRecv {
                            receiver: Box::new(typed_receiver),
                            option_enum: opt_eid,
                        },
                        ty: Type::Enum(opt_eid),
                    });
                }
                _ => {
                    return Err(err(
                        span,
                        &format!("type '{target_name}' has no method '{method}'"),
                    ));
                }
            }
        }
        let mut resolved_m_args = Vec::with_capacity(method_type_args.len());
        for ta in method_type_args {
            resolved_m_args.push(self.mono.resolve_type_ref(ta, self.type_env)?);
        }

        let found = self
            .mono
            .find_impl_method(target_ty, method, &resolved_m_args, span)?;

        // Built-in `.clone()` fallback when no custom `impl` method overrides it.
        if found.is_none() && method == "clone" && method_type_args.is_empty() && args.is_empty() {
            if let Some(reason) = self.mono.non_cloneable_reason(target_ty) {
                return Err(err(span, reason));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Clone {
                    expr: Box::new(typed_receiver),
                },
                ty: target_ty,
            });
        }

        let sig = found.ok_or_else(|| {
            err(
                span,
                &format!("type '{target_name}' has no method '{method}'"),
            )
        })?;

        if !sig.has_self {
            return Err(err(
                span,
                &format!(
                    "'{target_name}.{method}' is an associated function without `self`; call it on the type"
                ),
            ));
        }

        let self_mode = sig.self_mode.expect("has_self implies self_mode");
        let self_is_mut = self_mode == ParamMode::Mut;
        let recv_place = extract_place(receiver);

        if self_is_mut {
            let place = recv_place.as_ref().ok_or_else(|| {
                err(
                    receiver.span,
                    &format!(
                        "method '{target_name}.{method}' requires a mutable `self` place expression"
                    ),
                )
            })?;
            let (_, _, root_mutable, _) = self.lookup_value_var(&place.root, receiver.span)?;
            if !root_mutable {
                return Err(err(
                    receiver.span,
                    &format!(
                        "cannot call `mut self` method '{target_name}.{method}' on immutable binding '{}'",
                        place.root
                    ),
                ));
            }
            self.record_place_access(
                place,
                true,
                receiver.span,
                format_place_or_expr(receiver),
            )?;
        }

        let self_place_arg = PlaceArg {
            group: 0,
            is_mut: self_mode != ParamMode::In,
            place: recv_place,
            span: receiver.span,
            label: format_place_or_expr(receiver),
        };

        let full_name = format!("{target_name}.{method}");
        let mut typed_args = self.check_call_args(
            &full_name,
            &sig.params[1..],
            args,
            Some(self_place_arg),
            span,
        )?;

        let mut all_args = Vec::with_capacity(1 + typed_args.len());
        all_args.push(TypedCallArg::Value {
            mode: self_mode,
            expr: typed_receiver,
        });
        all_args.append(&mut typed_args);

        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: all_args,
            },
            ty: sig.return_type,
        })
    }

    fn infer_assoc_struct_from_call(
        &mut self,
        struct_name: &str,
        method_name: &str,
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<Option<StructId>, String> {
        let entries = match self
            .mono
            .impl_entries
            .get(&(ImplTargetKey::Struct(struct_name.to_string()), method_name.to_string()))
        {
            Some(e) if e.len() == 1 => e,
            _ => return Ok(None),
        };
        let entry = &entries[0];
        let imp = entry.impl_block;
        let method = entry.method;
        if imp.generic_params.is_empty() || method.params.iter().any(|p| p.is_self) {
            return Ok(None);
        }

        let generic_names: HashSet<&str> =
            imp.generic_params.iter().map(|g| g.name.as_str()).collect();
        let mut inferred = HashMap::new();
        for (arg, param) in args.iter().zip(method.params.iter()) {
            if let Some(p_ty) = &param.ty {
                let typed = self.check_expr(&arg.expr, None)?;
                self.mono.unify_type_ref(
                    p_ty,
                    typed.ty,
                    &generic_names,
                    &mut inferred,
                    self.type_env,
                )?;
            }
        }

        let Some((_, imp_target_args)) = imp.target.as_named() else {
            return Ok(None);
        };
        let mut target_args = Vec::with_capacity(imp_target_args.len());
        for ta in imp_target_args {
            let Ok(ty) = self.mono.resolve_type_ref(ta, &inferred) else {
                return Ok(None);
            };
            target_args.push(ty);
        }
        let sid = self.mono.instantiate_struct(struct_name, &target_args, span)?;
        Ok(Some(sid))
    }

    fn instantiate_named_struct(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        expected: Option<Type>,
        span: Span,
    ) -> Result<StructId, String> {
        if !type_args.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return self.mono.instantiate_struct(name, &resolved, span);
        }
        let expected_count = self.mono.struct_defs[name].generic_params.len();
        if expected_count == 0 {
            return self.mono.instantiate_struct(name, &[], span);
        }
        if let Some(Type::Struct(eid)) = expected {
            if let Some((exp_name, exp_args)) = self
                .mono
                .struct_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
            {
                if exp_name == name {
                    return self.mono.instantiate_struct(name, &exp_args, span);
                }
            }
        }
        Err(err(
            span,
            &format!("generic struct '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    fn instantiate_named_enum(
        &mut self,
        name: &str,
        type_args: &[TypeRef],
        expected: Option<Type>,
        span: Span,
    ) -> Result<EnumId, String> {
        if !type_args.is_empty() {
            let mut resolved = Vec::with_capacity(type_args.len());
            for ta in type_args {
                resolved.push(self.mono.resolve_type_ref(ta, self.type_env)?);
            }
            return self.mono.instantiate_enum(name, &resolved, span);
        }
        let expected_count = self.mono.enum_defs[name].generic_params.len();
        if expected_count == 0 {
            return self.mono.instantiate_enum(name, &[], span);
        }
        if let Some(Type::Enum(eid)) = expected {
            if let Some((exp_name, exp_args)) = self
                .mono
                .enum_cache
                .iter()
                .find_map(|((n, a), &id)| (id == eid).then(|| (n.clone(), a.clone())))
            {
                if exp_name == name {
                    return self.mono.instantiate_enum(name, &exp_args, span);
                }
            }
        }
        Err(err(
            span,
            &format!("generic enum '{name}' requires type arguments: '{name}<...>'"),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_assoc_impl_call(
        &mut self,
        target_ty: Type,
        type_name: &str,
        method: &str,
        method_type_args: &[TypeRef],
        args: &[ast::CallArg],
        _expected: Option<Type>,
        span: Span,
    ) -> Result<TypedExpr, String> {
        let mut resolved_m_args = Vec::with_capacity(method_type_args.len());
        for ta in method_type_args {
            resolved_m_args.push(self.mono.resolve_type_ref(ta, self.type_env)?);
        }

        let sig = self
            .mono
            .find_impl_method(target_ty, method, &resolved_m_args, span)?
            .ok_or_else(|| {
                err(
                    span,
                    &format!("type '{type_name}' has no associated function '{method}'"),
                )
            })?;

        if sig.has_self {
            return Err(err(
                span,
                &format!("'{type_name}.{method}' is a method taking `self`; call it on a value"),
            ));
        }

        let full_name = format!("{type_name}.{method}");
        let typed_args = self.check_call_args(&full_name, &sig.params, args, None, span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name,
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }

    fn check_call_args(
        &mut self,
        callee_label: &str,
        expected_params: &[FuncParamSig],
        args: &[ast::CallArg],
        receiver_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<Vec<TypedCallArg>, String> {
        if args.len() != expected_params.len() {
            return Err(err(
                span,
                &format!(
                    "function '{callee_label}' expects {} argument(s), found {}",
                    expected_params.len(),
                    args.len()
                ),
            ));
        }

        let mut place_args: Vec<PlaceArg> = Vec::with_capacity(args.len() + 1);
        if let Some(mut recv) = receiver_place {
            recv.group = 0;
            place_args.push(recv);
        }

        let mut typed_args = Vec::with_capacity(args.len());
        for (arg_idx, (arg, param)) in args.iter().zip(expected_params.iter()).enumerate() {
            let arg_group = arg_idx + 1;
            match param {
                FuncParamSig::Value {
                    mode: param_mode,
                    name: param_name,
                    ty: param_ty,
                } => match param_mode {
                    ParamMode::In => {
                        if arg.mode != ArgMode::In {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `in`; remove `mut`/`move` at call site"
                                ),
                            ));
                        }
                        let typed_expr = self.check_expr(&arg.expr, Some(*param_ty))?;
                        if typed_expr.ty != *param_ty {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                    self.mono.format_type(*param_ty),
                                    self.mono.format_type(typed_expr.ty)
                                ),
                            ));
                        }
                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: false,
                            place: extract_place(&arg.expr),
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::In,
                            expr: typed_expr,
                        });
                    }
                    ParamMode::Mut => {
                        if arg.mode != ArgMode::Mut {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `mut`; pass it as `mut <place>`"
                                ),
                            ));
                        }
                        let place = extract_place(&arg.expr).ok_or_else(|| {
                            err(
                                arg.span,
                                "`mut` argument must be a mutable variable or field path",
                            )
                        })?;
                        let (_, _, root_mutable, _) =
                            self.lookup_value_var(&place.root, arg.span)?;
                        if !root_mutable {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "cannot pass immutable binding '{}' as `mut` (declare with `let mut`)",
                                    place.root
                                ),
                            ));
                        }
                        self.record_place_access(
                            &place,
                            true,
                            arg.span,
                            format_place_or_expr(&arg.expr),
                        )?;

                        let typed_expr = self.check_expr(&arg.expr, Some(*param_ty))?;
                        if typed_expr.ty != *param_ty {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                    self.mono.format_type(*param_ty),
                                    self.mono.format_type(typed_expr.ty)
                                ),
                            ));
                        }

                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: true,
                            place: Some(place),
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::Mut,
                            expr: typed_expr,
                        });
                    }
                    ParamMode::Move => {
                        if arg.mode == ArgMode::Mut {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `move`, not `mut`"
                                ),
                            ));
                        }
                        let typed_expr = self.check_expr(&arg.expr, Some(*param_ty))?;
                        if typed_expr.ty != *param_ty {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                    self.mono.format_type(*param_ty),
                                    self.mono.format_type(typed_expr.ty)
                                ),
                            ));
                        }
                        let place = extract_place(&arg.expr);
                        if arg.mode == ArgMode::In && !typed_expr.ty.is_copy() && place.is_some() {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "parameter '{param_name}' of '{callee_label}' is `move`; pass it as `move <place>`"
                                ),
                            ));
                        }
                        if let Some(p) = &place {
                            if !typed_expr.ty.is_copy() {
                                self.record_place_access(
                                    p,
                                    true,
                                    arg.span,
                                    format_place_or_expr(&arg.expr),
                                )?;
                            }
                        }
                        place_args.push(PlaceArg {
                            group: arg_group,
                            is_mut: true,
                            place,
                            span: arg.span,
                            label: format_place_or_expr(&arg.expr),
                        });
                        typed_args.push(TypedCallArg::Value {
                            mode: ParamMode::Move,
                            expr: typed_expr,
                        });
                    }
                },
                FuncParamSig::Callback {
                    name: param_name,
                    sig: expected_cb,
                } => {
                    if arg.mode != ArgMode::In {
                        return Err(err(
                            arg.span,
                            &format!(
                                "callback parameter '{param_name}' of '{callee_label}' does not take `mut`/`move` at the call site"
                            ),
                        ));
                    }
                    match &arg.expr.kind {
                        ExprKind::Callback { params, body } => {
                            if params.len() != expected_cb.params.len() {
                                return Err(err(
                                    arg.expr.span,
                                    &format!(
                                        "callback for '{param_name}' expects {} parameter(s), found {}",
                                        expected_cb.params.len(),
                                        params.len()
                                    ),
                                ));
                            }

                            let mut seen = HashSet::new();
                            let mut typed_cb_params = Vec::with_capacity(params.len());
                            let boundary = self.scopes.len();
                            let mut cb_scope = HashMap::new();

                            for (p, ep) in params.iter().zip(expected_cb.params.iter()) {
                                if p.mode != ep.mode {
                                    let expected_str = match ep.mode {
                                        ParamMode::In => "in",
                                        ParamMode::Mut => "mut",
                                        ParamMode::Move => "move",
                                    };
                                    let found_str = match p.mode {
                                        ParamMode::In => "in",
                                        ParamMode::Mut => "mut",
                                        ParamMode::Move => "move",
                                    };
                                    return Err(err(
                                        p.span,
                                        &format!(
                                            "callback parameter '{}' mode mismatch: expected `{expected_str} {}`, found `{found_str}`",
                                            p.name,
                                            self.mono.format_type(ep.ty)
                                        ),
                                    ));
                                }
                                if !seen.insert(p.name.as_str()) {
                                    return Err(err(
                                        p.span,
                                        &format!("duplicate callback parameter '{}'", p.name),
                                    ));
                                }
                                let is_mut = p.mode == ParamMode::Mut;
                                cb_scope.insert(
                                    p.name.clone(),
                                    BindingInfo::Value {
                                        ty: ep.ty,
                                        mutable: is_mut,
                                        is_mut_param: is_mut,
                                    },
                                );
                                typed_cb_params.push(TypedCallbackParam {
                                    mode: p.mode,
                                    name: p.name.clone(),
                                    ty: ep.ty,
                                });
                            }

                            self.scopes.push(cb_scope);
                            self.capture_frames.push(CaptureFrame {
                                scope_boundary: boundary,
                                vars: Vec::new(),
                                places: Vec::new(),
                            });
                            self.return_targets.push(ReturnTarget::Fixed(expected_cb.return_type));
                            let saved_loop = self.loop_depth;
                            self.loop_depth = 0;

                            let body_res = self.check_block(body, false);

                            self.loop_depth = saved_loop;
                            self.return_targets.pop();
                            let frame = self.capture_frames.pop().expect("capture frame");
                            self.scopes.pop();

                            let (typed_body, definitely_returns) = body_res?;
                            if expected_cb.return_type != Type::Void && !definitely_returns {
                                return Err(err(
                                    arg.expr.span,
                                    &format!(
                                        "callback returns {} but not all control paths return a value",
                                        self.mono.format_type(expected_cb.return_type)
                                    ),
                                ));
                            }

                            let mut cap_places = frame.places;
                            for p in &mut cap_places {
                                p.group = arg_group;
                            }
                            place_args.extend(cap_places);
                            typed_args.push(TypedCallArg::Callback {
                                expr: TypedExpr {
                                    kind: TypedExprKind::Callback {
                                        params: typed_cb_params,
                                        return_type: expected_cb.return_type,
                                        captures: frame.vars,
                                        body: typed_body,
                                    },
                                    ty: Type::Void,
                                },
                            });
                        }
                        ExprKind::Var(cb_name) => {
                            let (scope_idx, found_sig) = match self.lookup_binding(cb_name) {
                                Some((idx, BindingInfo::Callback { sig })) => (idx, sig.clone()),
                                _ => {
                                    return Err(err(
                                        arg.span,
                                        &format!(
                                            "argument for callback parameter '{param_name}' of '{callee_label}' must be a scoped callback literal (`fun(...) {{ ... }}`) or callback parameter"
                                        ),
                                    ));
                                }
                            };
                            if found_sig != *expected_cb {
                                return Err(err(
                                    arg.span,
                                    &format!(
                                        "callback signature mismatch when forwarding '{cb_name}' to '{param_name}'"
                                    ),
                                ));
                            }
                            self.record_var_capture(
                                scope_idx,
                                CaptureSpec {
                                    name: cb_name.clone(),
                                    ty: None,
                                    callback_sig: Some(found_sig.clone()),
                                    is_mut: false,
                                },
                            );
                            typed_args.push(TypedCallArg::Callback {
                                expr: TypedExpr {
                                    kind: TypedExprKind::CallbackParam {
                                        name: cb_name.clone(),
                                        sig: found_sig,
                                    },
                                    ty: Type::Void,
                                },
                            });
                        }
                        _ => {
                            return Err(err(
                                arg.span,
                                &format!(
                                    "argument for callback parameter '{param_name}' of '{callee_label}' must be a scoped callback literal (`fun(...) {{ ... }}`) or callback parameter"
                                ),
                            ));
                        }
                    }
                }
            }
        }

        check_place_aliasing(&place_args)?;
        Ok(typed_args)
    }
}

fn pattern_is_irrefutable(pat: &TypedPattern) -> bool {
    matches!(pat, TypedPattern::Wildcard | TypedPattern::Binding { .. })
}

/// Extracts a field- and index-sensitive place path (`root.field_a[i].field_b`) from an expression.
fn extract_place(expr: &Expr) -> Option<PlacePath> {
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

fn format_place_or_expr(expr: &Expr) -> String {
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

fn places_overlap(a: &PlacePath, b: &PlacePath) -> bool {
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

fn reject_non_field_type_ref(ty_ref: &TypeRef) -> Result<(), String> {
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

fn check_place_aliasing(args: &[PlaceArg]) -> Result<(), String> {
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
