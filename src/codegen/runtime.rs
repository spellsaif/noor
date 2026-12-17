use std::collections::HashSet;
use std::fmt::Write;

use super::*;

pub(super) fn emit_panic_macro_and_fn(out: &mut String) {
    out.push_str(include_str!("runtime/panic.c"));
}

pub(super) fn emit_string_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/string.c"));
}

pub(super) fn emit_ptr_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/ptr.c"));
}

pub(super) fn emit_span_runtime(out: &mut String, has_string: bool) {
    out.push_str(include_str!("runtime/span.c"));
    if has_string {
        out.push_str(include_str!("runtime/span_str.c"));
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_arena_runtime(out: &mut String, has_string: bool) {
    out.push_str(include_str!("runtime/arena.c"));
    if has_string {
        out.push_str(include_str!("runtime/arena_str.c"));
    }
    writeln!(out).unwrap();
}

pub(super) fn abi_c_type(abi: ExternAbiType) -> &'static str {
    match abi {
        ExternAbiType::Int => "long long",
        ExternAbiType::CInt => "int",
        ExternAbiType::CUsize => "noor_usize",
        ExternAbiType::Float => "double",
        ExternAbiType::Bool => "_Bool",
        ExternAbiType::Ptr => "void *",
        ExternAbiType::CStr => "const char *",
        ExternAbiType::Void => "void",
    }
}

pub(super) fn any_ir_expr_matches(expr: &IrExpr, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    if pred(expr) {
        return true;
    }
    match &expr.kind {
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
        | IrExprKind::Clone { expr: base }
        | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
        | IrExprKind::StringLen { expr: base }
        | IrExprKind::ListLen { expr: base }
        | IrExprKind::SpanStart { expr: base }
        | IrExprKind::SpanLen { expr: base }
        | IrExprKind::ArenaBytesUsed { arena: base }
        | IrExprKind::PtrIsNull { ptr: base }
        | IrExprKind::PtrReadByte { ptr: base }
        | IrExprKind::PtrReadInt { ptr: base }
        | IrExprKind::PtrToString { ptr: base }
        | IrExprKind::IntToString { expr: base }
        | IrExprKind::FileReadAll { file: base }
        | IrExprKind::FileReadLine { file: base, .. }
        | IrExprKind::FileFlush { file: base }
        | IrExprKind::FileClose { file: base }
        | IrExprKind::ReadFile { path: base, .. }
        | IrExprKind::EnumVariantTagIs { expr: base, .. }
        | IrExprKind::EnumVariantField { expr: base, .. }
        | IrExprKind::ListPop { list: base, .. }
        | IrExprKind::MapLen { expr: base }
        | IrExprKind::PoolLen { expr: base }
        | IrExprKind::ThreadJoin { thread: base }
        | IrExprKind::ChannelSender { channel: base, .. }
        | IrExprKind::ChannelReceiver { channel: base, .. }
        | IrExprKind::ChannelRecv { channel: base, .. }
        | IrExprKind::ChannelClose { channel: base }
        | IrExprKind::SenderClose { sender: base }
        | IrExprKind::ReceiverRecv { receiver: base, .. }
        | IrExprKind::SharedDowngrade { expr: base, .. }
        | IrExprKind::SharedStrongCount { expr: base }
        | IrExprKind::SharedWeakCount { expr: base }
        | IrExprKind::WeakUpgrade { weak: base, .. }
        | IrExprKind::MutexNew { val: base, .. }
        | IrExprKind::MutexGet { expr: base }
        | IrExprKind::RwLockNew { val: base, .. }
        | IrExprKind::RwLockGet { expr: base }
        | IrExprKind::SharedWith { shared: base, .. }
        | IrExprKind::MutexLock { mutex: base, .. }
        | IrExprKind::RwLockRead { rwlock: base, .. }
        | IrExprKind::RwLockWrite { rwlock: base, .. } => any_ir_expr_matches(base, pred),
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::SpanNew { start: left, len: right }
        | IrExprKind::PtrOffset { ptr: left, bytes: right }
        | IrExprKind::PtrWriteByte { ptr: left, byte: right }
        | IrExprKind::PtrWriteInt { ptr: left, val: right }
        | IrExprKind::PtrToStringLen { ptr: left, len: right }
        | IrExprKind::FileOpen { path: left, mode: right, .. }
        | IrExprKind::FileWriteStr { file: left, s: right, .. }
        | IrExprKind::WriteFile { path: left, contents: right, .. }
        | IrExprKind::Index { base: left, index: right }
        | IrExprKind::ListPush { list: left, item: right }
        | IrExprKind::ArenaAllocStr { arena: left, s: right }
        | IrExprKind::ArenaSlice { arena: left, span: right }
        | IrExprKind::ArenaAlloc { arena: left, val: right, .. }
        | IrExprKind::ArenaGet { arena: left, r: right, .. }
        | IrExprKind::MapContains { map: left, key: right }
        | IrExprKind::MapRemove { map: left, key: right, .. }
        | IrExprKind::PoolInsert { pool: left, val: right, .. }
        | IrExprKind::PoolContains { pool: left, handle: right }
        | IrExprKind::PoolRemove { pool: left, handle: right, .. }
        | IrExprKind::PoolGet { pool: left, handle: right }
        | IrExprKind::ChannelSend { channel: left, val: right }
        | IrExprKind::SenderSend { sender: left, val: right } => {
            any_ir_expr_matches(left, pred) || any_ir_expr_matches(right, pred)
        }
        IrExprKind::StringWithCstr { s: a, .. } => any_ir_expr_matches(a, pred),
        IrExprKind::MapWith { map: a, key: b, .. }
        | IrExprKind::MapWithMut { map: a, key: b, .. }
        | IrExprKind::PoolWith { pool: a, handle: b, .. }
        | IrExprKind::PoolWithMut { pool: a, handle: b, .. }
        | IrExprKind::ArenaWithMut { arena: a, r: b, .. } => {
            any_ir_expr_matches(a, pred) || any_ir_expr_matches(b, pred)
        }
        IrExprKind::ListLit { items, .. } | IrExprKind::EnumLit { fields: items, .. } | IrExprKind::ExternCall { args: items, .. } => {
            items.iter().any(|e| any_ir_expr_matches(e, pred))
        }
        IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| any_ir_expr_matches(&f.value, pred)),
        IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => args.iter().any(|a| {
            matches!(a, IrCallArg::Value { expr, .. } if any_ir_expr_matches(expr, pred))
        }),
        IrExprKind::SpawnThread { captures, .. } => captures.iter().any(|c| any_ir_expr_matches(&c.value, pred)),
        IrExprKind::ListSwap { list, i, j } => {
            any_ir_expr_matches(list, pred) || any_ir_expr_matches(i, pred) || any_ir_expr_matches(j, pred)
        }
        IrExprKind::ListWithPairMut { list, i, j, .. } => {
            any_ir_expr_matches(list, pred)
                || any_ir_expr_matches(i, pred)
                || any_ir_expr_matches(j, pred)
        }
        IrExprKind::ArenaSet { arena, r, val, .. } => {
            any_ir_expr_matches(arena, pred) || any_ir_expr_matches(r, pred) || any_ir_expr_matches(val, pred)
        }
        IrExprKind::MapInsert { map, key, val } | IrExprKind::MapUpsert { map, key, default_val: val, .. } => {
            any_ir_expr_matches(map, pred) || any_ir_expr_matches(key, pred) || any_ir_expr_matches(val, pred)
        }
        IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => {
            any_ir_expr_matches(pool, pred)
                || any_ir_expr_matches(h1, pred)
                || any_ir_expr_matches(h2, pred)
        }
        _ => false,
    }
}

pub(super) fn any_stmt_expr_matches(stmts: &[IrStmt], pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    stmts.iter().any(|s| match s {
        IrStmt::Let { value, .. } | IrStmt::DropTemp { expr: value } | IrStmt::Expr(value) => {
            any_ir_expr_matches(value, pred)
        }
        IrStmt::Assign { target, value, .. } => {
            any_ir_expr_matches(target, pred) || any_ir_expr_matches(value, pred)
        }
        IrStmt::Return { value, drops } => {
            value.as_ref().is_some_and(|(e, _)| any_ir_expr_matches(e, pred))
                || any_stmt_expr_matches(drops, pred)
        }
        IrStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            any_ir_expr_matches(cond, pred)
                || any_stmt_expr_matches(then_body, pred)
                || else_body.as_deref().is_some_and(|b| any_stmt_expr_matches(b, pred))
        }
        IrStmt::While { cond, body } => {
            any_ir_expr_matches(cond, pred) || any_stmt_expr_matches(body, pred)
        }
        IrStmt::For { iter, body, .. } => {
            any_ir_expr_matches(iter, pred) || any_stmt_expr_matches(body, pred)
        }
        IrStmt::ForRange {
            start, end, body, ..
        } => {
            any_ir_expr_matches(start, pred)
                || any_ir_expr_matches(end, pred)
                || any_stmt_expr_matches(body, pred)
        }
        IrStmt::Match { expr, arms, .. } => {
            any_ir_expr_matches(expr, pred)
                || arms.iter().any(|a| {
                    a.guard.as_ref().is_some_and(|g| any_ir_expr_matches(g, pred))
                        || any_stmt_expr_matches(&a.body, pred)
                })
        }
        IrStmt::Scope(body)
        | IrStmt::SyncScope { body, .. }
        | IrStmt::AsyncScope { body, .. } => any_stmt_expr_matches(body, pred),
        _ => false,
    })
}

pub(super) fn program_has_expr(program: &IrProgram, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    program.functions.iter().any(|f| any_stmt_expr_matches(&f.body, pred))
        || program.callbacks.iter().any(|c| any_stmt_expr_matches(&c.body, pred))
        || program.lifted_threads.iter().any(|t| any_stmt_expr_matches(&t.body, pred))
        || program.lifted_scope_spawns.iter().any(|s| any_stmt_expr_matches(&s.body, pred))
}

pub(super) fn uses_file(program: &IrProgram) -> bool {
    program.structs.iter().any(|s| s.fields.iter().any(|f| f.ty == Type::File))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::File)))
        || program.lists.iter().any(|l| l.elem_ty == Type::File)
        || program_has_expr(program, &|e| {
            e.ty == Type::File
                || matches!(
                    e.kind,
                    IrExprKind::FileOpen { .. }
                        | IrExprKind::FileReadAll { .. }
                        | IrExprKind::FileReadLine { .. }
                        | IrExprKind::FileWriteStr { .. }
                        | IrExprKind::FileFlush { .. }
                        | IrExprKind::FileClose { .. }
                        | IrExprKind::ReadFile { .. }
                        | IrExprKind::WriteFile { .. }
                        | IrExprKind::StdinReadLine { .. }
                )
        })
}

pub(super) fn uses_ptr_ops(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| {
        matches!(
            e.kind,
            IrExprKind::PtrOffset { .. }
                | IrExprKind::PtrReadByte { .. }
                | IrExprKind::PtrWriteByte { .. }
                | IrExprKind::PtrReadInt { .. }
                | IrExprKind::PtrWriteInt { .. }
                | IrExprKind::PtrToString { .. }
                | IrExprKind::PtrToStringLen { .. }
        )
    })
}

pub(super) fn uses_args(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::ProgramArgs { .. }))
}

pub(super) fn uses_with_cstr(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::StringWithCstr { .. }))
}

pub(super) fn emit_file_runtime_helpers(out: &mut String, program: &IrProgram) {
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_read_fp_all(FILE *fp) {{"
    )
    .unwrap();
    writeln!(out, "    noor_usize cap = 256ULL, len = 0ULL;").unwrap();
    writeln!(out, "    char *buf = (char *)malloc(cap);").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    for (;;) {{").unwrap();
    writeln!(
        out,
        "        noor_usize n = fread(buf + len, 1ULL, cap - len, fp);"
    )
    .unwrap();
    writeln!(out, "        len += n;").unwrap();
    writeln!(out, "        if (len < cap) break;").unwrap();
    writeln!(out, "        cap *= 2ULL;").unwrap();
    writeln!(out, "        char *nb = (char *)realloc(buf, cap);").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        buf = nb;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(
        out,
        "    noor_String s = noor_str_from_bytes(buf, (unsigned long long)len);"
    )
    .unwrap();
    writeln!(out, "    free(buf);").unwrap();
    writeln!(out, "    return s;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_file_read_all(noor_File f) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot read from closed File\");"
    )
    .unwrap();
    writeln!(out, "    return noor_read_fp_all((FILE *)f.fp);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_file_flush(noor_File f) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot flush closed File\");"
    )
    .unwrap();
    writeln!(out, "    fflush((FILE *)f.fp);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_read_stream_line(FILE *fp, noor_String *out_s) {{"
    )
    .unwrap();
    writeln!(out, "    noor_usize cap = 64ULL, len = 0ULL;").unwrap();
    writeln!(out, "    char *buf = (char *)malloc(cap);").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    int ch;").unwrap();
    writeln!(out, "    while ((ch = fgetc(fp)) != EOF) {{").unwrap();
    writeln!(out, "        if (ch == '\\n') break;").unwrap();
    writeln!(out, "        if (len == cap) {{").unwrap();
    writeln!(out, "            cap *= 2ULL;").unwrap();
    writeln!(out, "            char *nb = (char *)realloc(buf, cap);").unwrap();
    writeln!(
        out,
        "            if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "            buf = nb;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        buf[len++] = (char)ch;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    if (len == 0ULL && ch == EOF) {{ free(buf); return 0; }}").unwrap();
    writeln!(out, "    if (len > 0ULL && buf[len - 1ULL] == '\\r') len--;").unwrap();
    writeln!(
        out,
        "    *out_s = noor_str_from_bytes(buf, (unsigned long long)len);"
    )
    .unwrap();
    writeln!(out, "    free(buf);").unwrap();
    writeln!(out, "    return 1;").unwrap();
    writeln!(out, "}}").unwrap();

    let mut emitted_file_open = HashSet::new();
    let mut emitted_file_write = HashSet::new();
    let mut emitted_file_line = HashSet::new();
    let mut emitted_read_file = HashSet::new();
    let mut emitted_write_file = HashSet::new();
    let mut emitted_stdin_line = HashSet::new();

    for e in &program.enums {
        let ec = &e.c_name;
        if e.base_name == "Result" && e.type_args == [Type::File, Type::String] {
            if emitted_file_open.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_open_{ec}(noor_String path, noor_String mode) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    char *cm = noor_dup_cstr(mode);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, cm);").unwrap();
                writeln!(out, "    free(cm);").unwrap();
                writeln!(out, "    if (fp) {{ free(cp); return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (noor_File){{ fp }} }} }} }}; }}").unwrap();
                writeln!(out, "    noor_String msg = noor_str_concat(noor_str_from_bytes(\"failed to open: \", 16ULL), path);").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = msg }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Result" && e.type_args == [Type::Int, Type::String] {
            if emitted_file_write.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_write_str_{ec}(noor_File *f, noor_String s) {{"
                )
                .unwrap();
                writeln!(out, "    if (NOOR_UNLIKELY(!f->fp)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"file is closed\", 14ULL) }} }} }};").unwrap();
                writeln!(out, "    long long n = noor_str_len(&s);").unwrap();
                writeln!(out, "    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&s), 1ULL, (noor_usize)n, (FILE *)f->fp) : 0ULL;").unwrap();
                writeln!(out, "    if ((long long)w != n) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
            if emitted_write_file.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_write_file_{ec}(noor_String path, noor_String contents) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, \"wb\");").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for writing\", 31ULL) }} }} }};").unwrap();
                writeln!(out, "    long long n = noor_str_len(&contents);").unwrap();
                writeln!(out, "    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&contents), 1ULL, (noor_usize)n, fp) : 0ULL;").unwrap();
                writeln!(out, "    int cerr = fclose(fp);").unwrap();
                writeln!(out, "    if ((long long)w != n || cerr != 0) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Result" && e.type_args == [Type::String, Type::String] {
            if emitted_read_file.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_read_file_{ec}(noor_String path) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, \"rb\");").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for reading\", 31ULL) }} }} }};").unwrap();
                writeln!(out, "    noor_String text = noor_read_fp_all(fp);").unwrap();
                writeln!(out, "    fclose(fp);").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = text }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Option" && e.type_args == [Type::String] {
            if emitted_file_line.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_read_line_{ec}(noor_File *f) {{"
                )
                .unwrap();
                writeln!(out, "    if (NOOR_UNLIKELY(!f->fp)) noor_panic(\"cannot read from closed File\");").unwrap();
                writeln!(out, "    noor_String line;").unwrap();
                writeln!(out, "    if (!noor_read_stream_line((FILE *)f->fp, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
            if emitted_stdin_line.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_stdin_read_line_{ec}(void) {{"
                )
                .unwrap();
                writeln!(out, "    noor_String line;").unwrap();
                writeln!(out, "    if (!noor_read_stream_line(stdin, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        }
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_args_runtime_helpers(out: &mut String, program: &IrProgram) {
    for l in &program.lists {
        if l.elem_ty == Type::String {
            let lc = &l.c_name;
            writeln!(
                out,
                "NOOR_UNUSED static inline noor_{lc} noor_program_args_{lc}(void) {{"
            )
            .unwrap();
            writeln!(out, "    noor_{lc} out = noor_list_new_{lc}();").unwrap();
            writeln!(out, "    for (int i = 0; i < __noor_argc; i++) {{").unwrap();
            writeln!(out, "        const char *s = __noor_argv[i];").unwrap();
            writeln!(out, "        unsigned long long n = 0ULL; while (s[n] != '\\0') n++;").unwrap();
            writeln!(out, "        noor_list_push_{lc}(&out, noor_str_from_bytes(s, n));").unwrap();
            writeln!(out, "    }}").unwrap();
            writeln!(out, "    return out;").unwrap();
            writeln!(out, "}}").unwrap();
        }
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_net_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#ifdef _MSC_VER
#pragma comment(lib, "ws2_32.lib")
#endif
static void __noor_net_wsa_init(void) {
    static int done = 0;
    if (!done) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) == 0) done = 1;
    }
}
int noor_net_tcp_connect(const char *host, int port) {
    __noor_net_wsa_init();
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    if (connect(fd, (const struct sockaddr *)&sa, (int)sizeof(sa)) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    __noor_net_wsa_init();
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char *)&opt, (int)sizeof(opt));
    if (bind(fd, (const struct sockaddr *)&sa, (int)sizeof(sa)) != 0) {
        closesocket(fd);
        return -1;
    }
    if (listen(fd, 128) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    int len = (int)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname((SOCKET)fd, (struct sockaddr *)&sa, &len) != 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    SOCKET c = accept((SOCKET)fd, 0, 0);
    return (c == INVALID_SOCKET) ? -1 : (int)c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    return (long long)recv((SOCKET)fd, (char *)buf, (int)len, 0);
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
    return (long long)send((SOCKET)fd, (const char *)buf, (int)len, 0);
}
int noor_net_tcp_close(int fd) {
    return closesocket((SOCKET)fd);
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    SOCKET c = accept((SOCKET)fd, 0, 0);
    if (c == INVALID_SOCKET) {
        return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2 : -1;
    }
    u_long mode = 1;
    ioctlsocket(c, FIONBIO, &mode);
    return (int)c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
    int n = recv((SOCKET)fd, (char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
    int n = send((SOCKET)fd, (const char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
#else
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
int noor_net_tcp_connect(const char *host, int port) {
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    if (connect(fd, (const struct sockaddr *)&sa, (socklen_t)sizeof(sa)) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &opt, (socklen_t)sizeof(opt));
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    if (bind(fd, (const struct sockaddr *)&sa, (socklen_t)sizeof(sa)) < 0) {
        close(fd);
        return -1;
    }
    if (listen(fd, 128) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    socklen_t len = (socklen_t)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname(fd, (struct sockaddr *)&sa, &len) < 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    int c = accept(fd, 0, 0);
#ifdef SO_NOSIGPIPE
    if (c >= 0) {
        int nosig = 1;
        setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
    }
#endif
    return c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    return (long long)recv(fd, buf, len, 0);
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
#ifdef MSG_NOSIGNAL
    return (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    return (long long)send(fd, buf, len, 0);
#endif
}
int noor_net_tcp_close(int fd) {
    return close(fd);
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    int c = accept(fd, 0, 0);
    if (c < 0) {
        return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2 : -1;
    }
    int fl = fcntl(c, F_GETFL, 0);
    if (fl >= 0) fcntl(c, F_SETFL, fl | O_NONBLOCK);
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    return c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
#ifdef MSG_DONTWAIT
    long long n = (long long)recv(fd, buf, len, MSG_DONTWAIT);
#else
    long long n = (long long)recv(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
#if defined(MSG_NOSIGNAL) && defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL | MSG_DONTWAIT);
#elif defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_DONTWAIT);
#elif defined(MSG_NOSIGNAL)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    long long n = (long long)send(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
#endif
"#,
    );
}

pub(super) fn emit_time_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
long long noor_time_now_ms(void) {
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    unsigned long long t = (((unsigned long long)ft.dwHighDateTime) << 32) | (unsigned long long)ft.dwLowDateTime;
    return (long long)((t - 116444736000000000ULL) / 10000ULL);
}
long long noor_time_monotonic_ms(void) {
    LARGE_INTEGER freq, now;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&now);
    return (long long)((now.QuadPart / freq.QuadPart) * 1000LL
        + ((now.QuadPart % freq.QuadPart) * 1000LL) / freq.QuadPart);
}
void noor_time_sleep_ms(long long ms) {
    if (ms > 0) Sleep((DWORD)ms);
}
#else
#include <time.h>
long long noor_time_now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (long long)ts.tv_sec * 1000LL + (long long)(ts.tv_nsec / 1000000LL);
}
long long noor_time_monotonic_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000LL + (long long)(ts.tv_nsec / 1000000LL);
}
void noor_time_sleep_ms(long long ms) {
    if (ms > 0) {
        struct timespec req;
        req.tv_sec = ms / 1000LL;
        req.tv_nsec = (ms % 1000LL) * 1000000LL;
        nanosleep(&req, 0);
    }
}
#endif
"#,
    );
}

pub(super) fn emit_fs_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <direct.h>
#include <stdio.h>
int noor_fs_exists(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return attr != INVALID_FILE_ATTRIBUTES ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && !(attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return _mkdir(path);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return _rmdir(path);
}
#else
#include <sys/stat.h>
#include <unistd.h>
#include <stdio.h>
int noor_fs_exists(const char *path) {
    struct stat st;
    return stat(path, &st) == 0 ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISREG(st.st_mode)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return mkdir(path, 0755);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return rmdir(path);
}
#endif
"#,
    );
}

pub(super) fn uses_pthread(program: &IrProgram) -> bool {
    !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
        || !program.lifted_threads.is_empty()
        || !program.lifted_scope_spawns.is_empty()
}

pub(super) fn uses_string_or_list(program: &IrProgram) -> bool {
    !program.lists.is_empty()
        || !program.maps.is_empty()
        || !program.pools.is_empty()
        || !program.handles.is_empty()
        || !program.shares.is_empty()
        || !program.weaks.is_empty()
        || !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
        || program_has_expr(program, &|e| matches!(e.kind, IrExprKind::Assert { .. }))
        || !program.arena_refs.is_empty()
        || uses_span(program)
        || uses_arena(program)
        || uses_string(program)
}

pub(super) fn uses_span(program: &IrProgram) -> bool {
    fn ty_has_span(ty: Type) -> bool {
        ty == Type::Span
    }
    fn expr_has_span(expr: &IrExpr) -> bool {
        if ty_has_span(expr.ty) {
            return true;
        }
        match &expr.kind {
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base }
            | IrExprKind::SpanStart { expr: base }
            | IrExprKind::SpanLen { expr: base }
            | IrExprKind::ArenaBytesUsed { arena: base } => expr_has_span(base),
            IrExprKind::ListLit { items, .. } => items.iter().any(expr_has_span),
            IrExprKind::Index { base, index } => expr_has_span(base) || expr_has_span(index),
            IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_has_span(&f.value)),
            IrExprKind::EnumLit { fields, .. } => fields.iter().any(expr_has_span),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => expr_has_span(left) || expr_has_span(right),
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                args.iter().any(|a| match a {
                    IrCallArg::Value { expr, .. } => expr_has_span(expr),
                    _ => false,
                })
            }
            IrExprKind::SpanNew { .. }
            | IrExprKind::StringSlice { .. }
            | IrExprKind::ArenaAllocStr { .. }
            | IrExprKind::ArenaSlice { .. } => true,
            _ => false,
        }
    }
    fn stmts_have_span(stmts: &[IrStmt]) -> bool {
        stmts.iter().any(|s| match s {
            IrStmt::Let { ty, value, .. } => ty_has_span(*ty) || expr_has_span(value),
            IrStmt::Assign { target, value, .. } => expr_has_span(target) || expr_has_span(value),
            IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => expr_has_span(expr),
            IrStmt::Return { value, drops } => {
                value.as_ref().is_some_and(|(e, t)| ty_has_span(*t) || expr_has_span(e))
                    || stmts_have_span(drops)
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                expr_has_span(cond)
                    || stmts_have_span(then_body)
                    || else_body.as_deref().is_some_and(stmts_have_span)
            }
            IrStmt::While { cond, body } => expr_has_span(cond) || stmts_have_span(body),
            IrStmt::ForRange {
                start, end, body, ..
            } => expr_has_span(start) || expr_has_span(end) || stmts_have_span(body),
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => ty_has_span(*elem_ty) || expr_has_span(iter) || stmts_have_span(body),
            IrStmt::Match {
                expr,
                scrutinee_ty,
                arms,
                ..
            } => {
                ty_has_span(*scrutinee_ty)
                    || expr_has_span(expr)
                    || arms.iter().any(|a| stmts_have_span(&a.body))
            }
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => stmts_have_span(body),
            _ => false,
        })
    }

    program
        .structs
        .iter()
        .any(|s| s.fields.iter().any(|f| f.ty == Type::Span))
        || program
            .enums
            .iter()
            .any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::Span)))
        || program.lists.iter().any(|l| l.elem_ty == Type::Span)
        || program
            .maps
            .iter()
            .any(|m| m.key_ty == Type::Span || m.val_ty == Type::Span)
        || program.pools.iter().any(|p| p.elem_ty == Type::Span)
        || program.handles.iter().any(|h| h.elem_ty == Type::Span)
        || program.arena_refs.iter().any(|a| a.elem_ty == Type::Span)
        || program.functions.iter().any(|f| {
            ty_has_span(f.return_type) || stmts_have_span(&f.body)
        })
        || program
            .callbacks
            .iter()
            .any(|cb| ty_has_span(cb.return_type) || stmts_have_span(&cb.body))
}

pub(super) fn uses_arena(program: &IrProgram) -> bool {
    fn stmts_have_arena(stmts: &[IrStmt]) -> bool {
        stmts.iter().any(|s| match s {
            IrStmt::Let { ty, value, .. } => {
                *ty == Type::Arena || matches!(value.kind, IrExprKind::ArenaNew)
            }
            IrStmt::If {
                then_body,
                else_body,
                ..
            } => stmts_have_arena(then_body) || else_body.as_deref().is_some_and(stmts_have_arena),
            IrStmt::While { body, .. }
            | IrStmt::For { body, .. }
            | IrStmt::ForRange { body, .. }
            | IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => {
                stmts_have_arena(body)
            }
            IrStmt::Match { arms, .. } => arms.iter().any(|a| stmts_have_arena(&a.body)),
            _ => false,
        })
    }
    !program.arena_refs.is_empty()
        || program.functions.iter().any(|f| {
            f.params
                .iter()
                .any(|p| matches!(p, IrParam::Value { ty: Type::Arena, .. }))
                || stmts_have_arena(&f.body)
        })
        || program
            .callbacks
            .iter()
            .any(|cb| stmts_have_arena(&cb.body))
}


pub(super) fn emit_arena_ref_helpers(
    out: &mut String,
    ar: &crate::typecheck::MonoArenaRefDef,
    program: &IrProgram,
) {
    let rc = &ar.c_name;
    let elem_c = c_type(ar.elem_ty, program);
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{rc} noor_arena_alloc_{rc}(noor_Arena a, {elem_c} val) {{"
    )
    .unwrap();
    writeln!(out, "    noor_{rc} r = {{ 0ULL, 0U, 0U }};").unwrap();
    writeln!(
        out,
        "    {elem_c} *slot = ({elem_c} *)noor_arena_alloc_raw(a, sizeof({elem_c}), __alignof__({elem_c}), &r.gen, &r.chunk, &r.off);"
    )
    .unwrap();
    writeln!(out, "    *slot = val;").unwrap();
    writeln!(out, "    return r;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline {elem_c} *noor_arena_ptr_{rc}(noor_Arena a, noor_{rc} r) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    noor_ArenaState *st = a.state; if (NOOR_UNLIKELY(!st || r.gen == 0ULL || r.gen != st->gen || (noor_usize)r.chunk >= st->num_chunks || (noor_usize)r.off + sizeof({elem_c}) > st->chunks[r.chunk].used)) noor_panic(\"stale or invalid ArenaRef\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return ({elem_c} *)(st->chunks[r.chunk].data + r.off);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_arena_set_{rc}(noor_Arena a, noor_{rc} r, {elem_c} val) {{"
    )
    .unwrap();
    writeln!(out, "    *noor_arena_ptr_{rc}(a, r) = val;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_arena_with_mut_{rc}(noor_Arena a, noor_{rc} r, void *__env, void (*__cb)(void *, {elem_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    {elem_c} *p = noor_arena_ptr_{rc}(a, r);").unwrap();
    writeln!(out, "    __cb(__env, p);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}



pub(super) fn uses_string(program: &IrProgram) -> bool {
    fn ty_has_str(ty: Type) -> bool {
        ty == Type::String
    }
    fn expr_has_str(expr: &IrExpr) -> bool {
        if ty_has_str(expr.ty) {
            return true;
        }
        match &expr.kind {
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base } => expr_has_str(base),
            IrExprKind::ListLit { items, .. } => items.iter().any(expr_has_str),
            IrExprKind::Index { base, index } => expr_has_str(base) || expr_has_str(index),
            IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_has_str(&f.value)),
            IrExprKind::EnumLit { fields, .. } => fields.iter().any(expr_has_str),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => expr_has_str(left) || expr_has_str(right),
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => args.iter().any(|a| match a {
                IrCallArg::Value { expr, .. } => expr_has_str(expr),
                IrCallArg::CallbackLiteral { .. } | IrCallArg::CallbackParam { .. } => false,
            }),
            IrExprKind::ListPush { list, item } => expr_has_str(list) || expr_has_str(item),
            IrExprKind::ListPop { list, .. } => expr_has_str(list),
            IrExprKind::ListSwap { list, i, j } => {
                expr_has_str(list) || expr_has_str(i) || expr_has_str(j)
            }
            IrExprKind::ListWithPairMut {
                list,
                i,
                j,
                elem_ty,
                ..
            } => ty_has_str(*elem_ty) || expr_has_str(list) || expr_has_str(i) || expr_has_str(j),
            IrExprKind::StringSlice { s, span } => expr_has_str(s) || expr_has_str(span),
            IrExprKind::ArenaAllocStr { arena, s } => expr_has_str(arena) || expr_has_str(s),
            IrExprKind::ArenaSlice { arena, span } => expr_has_str(arena) || expr_has_str(span),
            IrExprKind::ArenaBytesUsed { arena } => expr_has_str(arena),
            IrExprKind::ArenaAlloc { arena, val, .. } => expr_has_str(arena) || expr_has_str(val),
            IrExprKind::ArenaGet { arena, r, .. } => expr_has_str(arena) || expr_has_str(r),
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                expr_has_str(arena) || expr_has_str(r) || expr_has_str(val)
            }
            IrExprKind::ArenaWithMut { arena, r, .. } => expr_has_str(arena) || expr_has_str(r),
            IrExprKind::SpanNew { start, len } => expr_has_str(start) || expr_has_str(len),
            IrExprKind::SpanStart { expr }
            | IrExprKind::SpanLen { expr }
            | IrExprKind::MapLen { expr } => expr_has_str(expr),
            IrExprKind::MapContains { map, key }
            | IrExprKind::MapRemove { map, key, .. }
            | IrExprKind::MapWith { map, key, .. }
            | IrExprKind::MapWithMut { map, key, .. } => expr_has_str(map) || expr_has_str(key),
            IrExprKind::MapInsert { map, key, val } => {
                expr_has_str(map) || expr_has_str(key) || expr_has_str(val)
            }
            IrExprKind::MapUpsert {
                map,
                key,
                default_val,
                ..
            } => expr_has_str(map) || expr_has_str(key) || expr_has_str(default_val),
            IrExprKind::PoolLen { expr } => expr_has_str(expr),
            IrExprKind::PoolInsert { pool, val, .. } => expr_has_str(pool) || expr_has_str(val),
            IrExprKind::PoolContains { pool, handle }
            | IrExprKind::PoolRemove { pool, handle, .. }
            | IrExprKind::PoolGet { pool, handle }
            | IrExprKind::PoolWith { pool, handle, .. }
            | IrExprKind::PoolWithMut { pool, handle, .. } => {
                expr_has_str(pool) || expr_has_str(handle)
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => {
                expr_has_str(pool) || expr_has_str(h1) || expr_has_str(h2)
            }
            IrExprKind::MutexNew { val, .. }
            | IrExprKind::RwLockNew { val, .. } => expr_has_str(val),
            IrExprKind::ChannelSend { channel: a, val: b }
            | IrExprKind::SenderSend { sender: a, val: b } => expr_has_str(a) || expr_has_str(b),
            IrExprKind::MutexLock { mutex: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockRead { rwlock: e, .. }
            | IrExprKind::RwLockWrite { rwlock: e, .. }
            | IrExprKind::RwLockGet { expr: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. }
            | IrExprKind::SharedGet { expr: e }
            | IrExprKind::SharedDowngrade { expr: e, .. }
            | IrExprKind::SharedStrongCount { expr: e }
            | IrExprKind::SharedWeakCount { expr: e }
            | IrExprKind::WeakUpgrade { weak: e, .. }
            | IrExprKind::WeakStrongCount { expr: e }
            | IrExprKind::WeakWeakCount { expr: e } => expr_has_str(e),
            IrExprKind::SharedNew { val, .. } => expr_has_str(val),
            IrExprKind::SharedWith { shared, .. } => expr_has_str(shared),
            IrExprKind::SpawnThread { captures, .. } => {
                captures.iter().any(|c| ty_has_str(c.ty) || expr_has_str(&c.value))
            }
            _ => false,
        }
    }
    fn stmts_have_str(stmts: &[IrStmt]) -> bool {
        stmts.iter().any(|s| match s {
            IrStmt::Let { ty, value, .. } => ty_has_str(*ty) || expr_has_str(value),
            IrStmt::Assign { target, value, .. } => expr_has_str(target) || expr_has_str(value),
            IrStmt::DropDirect { ty, .. } | IrStmt::DropIfFlag { ty, .. } => ty_has_str(*ty),
            IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => expr_has_str(expr),
            IrStmt::Return { value, drops } => {
                value.as_ref().is_some_and(|(e, t)| ty_has_str(*t) || expr_has_str(e))
                    || stmts_have_str(drops)
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                expr_has_str(cond)
                    || stmts_have_str(then_body)
                    || else_body.as_deref().is_some_and(stmts_have_str)
            }
            IrStmt::While { cond, body } => expr_has_str(cond) || stmts_have_str(body),
            IrStmt::ForRange {
                start, end, body, ..
            } => expr_has_str(start) || expr_has_str(end) || stmts_have_str(body),
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => ty_has_str(*elem_ty) || expr_has_str(iter) || stmts_have_str(body),
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => stmts_have_str(body),
            IrStmt::Match {
                expr,
                scrutinee_ty,
                arms,
                ..
            } => {
                ty_has_str(*scrutinee_ty)
                    || expr_has_str(expr)
                    || arms.iter().any(|a| stmts_have_str(&a.body))
            }
            _ => false,
        })
    }

    fn param_has_str(p: &IrParam) -> bool {
        match p {
            IrParam::Value { ty, .. } => ty_has_str(*ty),
            IrParam::Callback { sig, .. } => {
                ty_has_str(sig.return_type) || sig.params.iter().any(|cp| ty_has_str(cp.ty))
            }
        }
    }

    program
        .structs
        .iter()
        .any(|s| s.fields.iter().any(|f| f.ty == Type::String))
        || program
            .enums
            .iter()
            .any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::String)))
        || program.lists.iter().any(|l| l.elem_ty == Type::String)
        || program
            .maps
            .iter()
            .any(|m| m.key_ty == Type::String || m.val_ty == Type::String)
        || program.pools.iter().any(|p| p.elem_ty == Type::String)
        || program.handles.iter().any(|h| h.elem_ty == Type::String)
        || program.shares.iter().any(|s| s.elem_ty == Type::String)
        || program.weaks.iter().any(|w| w.elem_ty == Type::String)
        || program.mutexes.iter().any(|m| m.elem_ty == Type::String)
        || program.rwlocks.iter().any(|r| r.elem_ty == Type::String)
        || program.threads.iter().any(|t| t.ret_ty == Type::String)
        || program.channels.iter().any(|c| c.elem_ty == Type::String)
        || program.functions.iter().any(|f| {
            ty_has_str(f.return_type)
                || f.params.iter().any(param_has_str)
                || stmts_have_str(&f.body)
        })
        || program.callbacks.iter().any(|cb| {
            ty_has_str(cb.return_type)
                || cb.params.iter().any(param_has_str)
                || stmts_have_str(&cb.body)
        })
        || program.lifted_threads.iter().any(|th| {
            ty_has_str(th.return_type)
                || th.captures.iter().any(|(_, _, t)| ty_has_str(*t))
                || stmts_have_str(&th.body)
        })
        || program.lifted_scope_spawns.iter().any(|sp| {
            sp.captures.iter().any(|(_, c)| match &c.kind {
                IrCaptureKind::Value { ty, .. } => ty_has_str(*ty),
                IrCaptureKind::Callback { .. } => false,
            }) || stmts_have_str(&sp.body)
        })
}

pub(super) fn collect_used_clones(program: &IrProgram) -> HashSet<Type> {
    fn mark_type(ty: Type, program: &IrProgram, set: &mut HashSet<Type>) {
        if !matches!(
            ty,
            Type::String
                | Type::Struct(_)
                | Type::Enum(_)
                | Type::List(_)
                | Type::Map(_)
                | Type::Pool(_)
                | Type::Shared(_)
                | Type::Weak(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
        ) || !set.insert(ty)
        {
            return;
        }
        match ty {
            Type::Struct(sid) => {
                for f in &program.structs[sid.0].fields {
                    mark_type(f.ty, program, set);
                }
            }
            Type::Enum(eid) => {
                for v in &program.enums[eid.0].variants {
                    for &fty in &v.fields {
                        mark_type(fty, program, set);
                    }
                }
            }
            Type::List(lid) => {
                mark_type(program.lists[lid.0].elem_ty, program, set);
            }
            Type::Map(mid) => {
                let m = &program.maps[mid.0];
                mark_type(m.key_ty, program, set);
                mark_type(m.val_ty, program, set);
            }
            Type::Pool(pid) => {
                mark_type(program.pools[pid.0].elem_ty, program, set);
            }
            _ => {}
        }
    }

    fn scan_expr(expr: &IrExpr, program: &IrProgram, set: &mut HashSet<Type>) {
        match &expr.kind {
            IrExprKind::Clone { expr: inner } => {
                mark_type(inner.ty, program, set);
                scan_expr(inner, program, set);
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base } => scan_expr(base, program, set),
            IrExprKind::ListLit { items, .. } => {
                for i in items {
                    scan_expr(i, program, set);
                }
            }
            IrExprKind::Index { base, index } => {
                scan_expr(base, program, set);
                scan_expr(index, program, set);
            }
            IrExprKind::StructLit { fields, .. } => {
                for f in fields {
                    scan_expr(&f.value, program, set);
                }
            }
            IrExprKind::EnumLit { fields, .. } => {
                for f in fields {
                    scan_expr(f, program, set);
                }
            }
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                scan_expr(left, program, set);
                scan_expr(right, program, set);
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                for a in args {
                    if let IrCallArg::Value { expr, .. } = a {
                        scan_expr(expr, program, set);
                    }
                }
            }
            IrExprKind::ListPush { list, item } => {
                scan_expr(list, program, set);
                scan_expr(item, program, set);
            }
            IrExprKind::ListPop { list, .. }
            | IrExprKind::Await { future: list, .. }
            | IrExprKind::BlockOn { future: list, .. }
            | IrExprKind::SpawnTask { future: list, .. }
            | IrExprKind::SleepMs { ms: list, .. } => scan_expr(list, program, set),
            IrExprKind::JoinFutures { f1, f2, .. }
            | IrExprKind::SelectFutures { f1, f2, .. } => {
                scan_expr(f1, program, set);
                scan_expr(f2, program, set);
            }
            IrExprKind::ListSwap { list, i, j } | IrExprKind::ListWithPairMut { list, i, j, .. } => {
                scan_expr(list, program, set);
                scan_expr(i, program, set);
                scan_expr(j, program, set);
            }
            IrExprKind::StringSlice { s, span } => {
                scan_expr(s, program, set);
                scan_expr(span, program, set);
            }
            IrExprKind::ArenaAllocStr { arena, s } => {
                scan_expr(arena, program, set);
                scan_expr(s, program, set);
            }
            IrExprKind::ArenaSlice { arena, span } => {
                scan_expr(arena, program, set);
                scan_expr(span, program, set);
            }
            IrExprKind::ArenaAlloc { arena, val, .. } => {
                scan_expr(arena, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::ArenaGet { arena, r, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
            }
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::ArenaWithMut { arena, r, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
            }
            IrExprKind::MapLen { expr } => scan_expr(expr, program, set),
            IrExprKind::MapContains { map, key }
            | IrExprKind::MapRemove { map, key, .. }
            | IrExprKind::MapWith { map, key, .. }
            | IrExprKind::MapWithMut { map, key, .. } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
            }
            IrExprKind::MapInsert { map, key, val } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::MapUpsert {
                map,
                key,
                default_val,
                ..
            } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
                scan_expr(default_val, program, set);
            }
            IrExprKind::PoolLen { expr } => scan_expr(expr, program, set),
            IrExprKind::PoolInsert { pool, val, .. } => {
                scan_expr(pool, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::PoolContains { pool, handle }
            | IrExprKind::PoolRemove { pool, handle, .. }
            | IrExprKind::PoolGet { pool, handle }
            | IrExprKind::PoolWith { pool, handle, .. }
            | IrExprKind::PoolWithMut { pool, handle, .. } => {
                scan_expr(pool, program, set);
                scan_expr(handle, program, set);
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => {
                scan_expr(pool, program, set);
                scan_expr(h1, program, set);
                scan_expr(h2, program, set);
            }
            IrExprKind::SharedNew { val, .. } => scan_expr(val, program, set),
            IrExprKind::SharedWith { shared, .. } => scan_expr(shared, program, set),
            IrExprKind::SharedGet { expr }
            | IrExprKind::SharedDowngrade { expr, .. }
            | IrExprKind::SharedStrongCount { expr }
            | IrExprKind::SharedWeakCount { expr }
            | IrExprKind::WeakStrongCount { expr }
            | IrExprKind::WeakWeakCount { expr } => scan_expr(expr, program, set),
            IrExprKind::WeakUpgrade { weak, .. } => scan_expr(weak, program, set),
            IrExprKind::MutexNew { val, .. } | IrExprKind::RwLockNew { val, .. } => {
                scan_expr(val, program, set)
            }
            IrExprKind::MutexLock { mutex: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockRead { rwlock: e, .. }
            | IrExprKind::RwLockWrite { rwlock: e, .. }
            | IrExprKind::RwLockGet { expr: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. } => scan_expr(e, program, set),
            IrExprKind::ChannelSend { channel: a, val: b }
            | IrExprKind::SenderSend { sender: a, val: b } => {
                scan_expr(a, program, set);
                scan_expr(b, program, set);
            }
            IrExprKind::SpawnThread { captures, .. } => {
                for c in captures {
                    scan_expr(&c.value, program, set);
                }
            }
            _ => {}
        }
    }

    fn scan_stmts(stmts: &[IrStmt], program: &IrProgram, set: &mut HashSet<Type>) {
        for s in stmts {
            match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    scan_expr(value, program, set);
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => scan_expr(expr, program, set),
                IrStmt::Return { value, drops } => {
                    if let Some((e, _)) = value {
                        scan_expr(e, program, set);
                    }
                    scan_stmts(drops, program, set);
                }
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    scan_expr(cond, program, set);
                    scan_stmts(then_body, program, set);
                    if let Some(eb) = else_body {
                        scan_stmts(eb, program, set);
                    }
                }
                IrStmt::While { cond, body } => {
                    scan_expr(cond, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::For { iter, body, .. } => {
                    scan_expr(iter, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::ForRange {
                    start, end, body, ..
                } => {
                    scan_expr(start, program, set);
                    scan_expr(end, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => {
                    scan_stmts(body, program, set);
                }
                IrStmt::Match { expr, arms, .. } => {
                    scan_expr(expr, program, set);
                    for arm in arms {
                        scan_stmts(&arm.body, program, set);
                    }
                }
                _ => {}
            }
        }
    }

    let mut set = HashSet::new();
    for cb in &program.callbacks {
        scan_stmts(&cb.body, program, &mut set);
    }
    for th in &program.lifted_threads {
        scan_stmts(&th.body, program, &mut set);
    }
    for sp in &program.lifted_scope_spawns {
        scan_stmts(&sp.body, program, &mut set);
    }
    for f in &program.functions {
        scan_stmts(&f.body, program, &mut set);
    }
    set
}

pub(super) fn is_handle_niche_option(e: &MonoEnumDef) -> Option<Type> {
    if e.drop_fn.is_none()
        && e.c_name.starts_with("Option__")
        && e.variants.len() == 2
        && e.variants[0].name == "Some"
        && e.variants[0].fields.len() == 1
        && matches!(e.variants[0].fields[0], Type::Handle(_))
        && e.variants[1].name == "None"
        && e.variants[1].fields.is_empty()
    {
        Some(e.variants[0].fields[0])
    } else {
        None
    }
}

