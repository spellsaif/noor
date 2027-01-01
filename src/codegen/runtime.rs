use std::collections::HashSet;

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
    emitln!(out);
}

pub(super) fn emit_arena_runtime(out: &mut String, has_string: bool) {
    out.push_str(include_str!("runtime/arena.c"));
    if has_string {
        out.push_str(include_str!("runtime/arena_str.c"));
    }
    emitln!(out);
}

pub(super) fn abi_c_type(abi: ExternAbiType, program: &IrProgram) -> String {
    match abi {
        ExternAbiType::Int => "long long".to_string(),
        ExternAbiType::Int32 => "int".to_string(),
        ExternAbiType::Int16 => "short".to_string(),
        ExternAbiType::Int8 => "signed char".to_string(),
        ExternAbiType::UInt64 => "unsigned long long".to_string(),
        ExternAbiType::UInt32 => "unsigned int".to_string(),
        ExternAbiType::UInt16 => "unsigned short".to_string(),
        ExternAbiType::UInt8 => "unsigned char".to_string(),
        ExternAbiType::CInt => "int".to_string(),
        ExternAbiType::CUsize => "noor_usize".to_string(),
        ExternAbiType::Float => "double".to_string(),
        ExternAbiType::Float32 => "float".to_string(),
        ExternAbiType::Bool => "_Bool".to_string(),
        ExternAbiType::Ptr => "void *".to_string(),
        ExternAbiType::CStr => "const char *".to_string(),
        ExternAbiType::Struct(sid) => format!("noor_{}", program.structs[sid.0].c_name),
        ExternAbiType::Void => "void".to_string(),
    }
}

pub(super) fn program_has_expr(program: &IrProgram, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    crate::ir::visit::any_in_program(program, &mut |e| pred(e))
}

pub(super) fn uses_atomics(program: &IrProgram) -> bool {
    program.structs.iter().any(|s| s.fields.iter().any(|f| matches!(f.ty, Type::AtomicInt | Type::AtomicBool)))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.iter().any(|t| matches!(t, Type::AtomicInt | Type::AtomicBool))))
        || program.lists.iter().any(|l| matches!(l.elem_ty, Type::AtomicInt | Type::AtomicBool))
        || program.shares.iter().any(|s| matches!(s.elem_ty, Type::AtomicInt | Type::AtomicBool))
        || program_has_expr(program, &|e| {
            matches!(e.ty, Type::AtomicInt | Type::AtomicBool) || matches!(e.kind, IrExprKind::BuiltinCall { op, .. } if op.is_atomic())
        })
}

pub(super) fn emit_atomics_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/atomics.c"));
}

pub(super) fn uses_file(program: &IrProgram) -> bool {
    program.structs.iter().any(|s| s.fields.iter().any(|f| f.ty == Type::File))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::File)))
        || program.lists.iter().any(|l| l.elem_ty == Type::File)
        || program_has_expr(program, &|e| {
            e.ty == Type::File || matches!(e.kind, IrExprKind::BuiltinCall { op, .. } if op.is_file_io())
        })
}

pub(super) fn uses_ptr_ops(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::BuiltinCall { op, .. } if op.is_ptr_runtime()))
}

pub(super) fn uses_args(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::BuiltinCall { op: BuiltinOp::ProgramArgs, .. }))
}

pub(super) fn uses_with_cstr(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::StringWithCstr { .. }))
}

pub(super) fn with_bytes_list_id(program: &IrProgram) -> Option<ListId> {
    let mut found = None;
    let _ = crate::ir::visit::any_in_program(program, &mut |e| {
        if let IrExprKind::StringWithBytes { list_id, .. } = e.kind {
            found = Some(list_id);
            true
        } else {
            false
        }
    });
    found
}

pub(super) fn emit_file_runtime_helpers(out: &mut String, program: &IrProgram) {
    emit!(out, "NOOR_UNUSED static inline noor_String noor_read_fp_all(FILE *fp) {{
    noor_usize cap = 256ULL, len = 0ULL;
    char *buf = (char *)malloc(cap);
    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");
    for (;;) {{
        noor_usize n = fread(buf + len, 1ULL, cap - len, fp);
        len += n;
        if (len < cap) break;
        cap *= 2ULL;
        char *nb = (char *)realloc(buf, cap);
        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");
        buf = nb;
    }}
    noor_String s = noor_str_from_bytes(buf, (unsigned long long)len);
    free(buf);
    return s;
}}
");

    emit!(out, "NOOR_UNUSED static inline noor_String noor_file_read_all(noor_File f) {{
    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot read from closed File\");
    return noor_read_fp_all((FILE *)f.fp);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_file_flush(noor_File f) {{
    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot flush closed File\");
    fflush((FILE *)f.fp);
}}
");

    emit!(out, "NOOR_UNUSED static inline _Bool noor_read_stream_line(FILE *fp, noor_String *out_s) {{
    noor_usize cap = 64ULL, len = 0ULL;
    char *buf = (char *)malloc(cap);
    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");
    int ch;
    while ((ch = fgetc(fp)) != EOF) {{
        if (ch == '\\n') break;
        if (len == cap) {{
            cap *= 2ULL;
            char *nb = (char *)realloc(buf, cap);
            if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");
            buf = nb;
        }}
        buf[len++] = (char)ch;
    }}
    if (len == 0ULL && ch == EOF) {{ free(buf); return 0; }}
    if (len > 0ULL && buf[len - 1ULL] == '\\r') len--;
    *out_s = noor_str_from_bytes(buf, (unsigned long long)len);
    free(buf);
    return 1;
}}
");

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
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_file_open_{ec}(noor_String path, noor_String mode) {{
    char *cp = noor_dup_cstr(path);
    char *cm = noor_dup_cstr(mode);
    FILE *fp = fopen(cp, cm);
    free(cm);
    if (fp) {{ free(cp); return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (noor_File){{ fp }} }} }} }}; }}
    noor_String msg = noor_str_concat(noor_str_from_bytes(\"failed to open: \", 16ULL), path);
    free(cp);
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = msg }} }} }};
}}
");
            }
        } else if e.base_name == "Result" && e.type_args == [Type::Int, Type::String] {
            if emitted_file_write.insert(e.id) {
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_file_write_str_{ec}(noor_File *f, noor_String s) {{
    if (NOOR_UNLIKELY(!f->fp)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"file is closed\", 14ULL) }} }} }};
    long long n = noor_str_len(&s);
    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&s), 1ULL, (noor_usize)n, (FILE *)f->fp) : 0ULL;
    if ((long long)w != n) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};
}}
");
            }
            if emitted_write_file.insert(e.id) {
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_write_file_{ec}(noor_String path, noor_String contents) {{
    char *cp = noor_dup_cstr(path);
    FILE *fp = fopen(cp, \"wb\");
    free(cp);
    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for writing\", 31ULL) }} }} }};
    long long n = noor_str_len(&contents);
    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&contents), 1ULL, (noor_usize)n, fp) : 0ULL;
    int cerr = fclose(fp);
    if ((long long)w != n || cerr != 0) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};
}}
");
            }
        } else if e.base_name == "Result" && e.type_args == [Type::String, Type::String] {
            if emitted_read_file.insert(e.id) {
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_read_file_{ec}(noor_String path) {{
    char *cp = noor_dup_cstr(path);
    FILE *fp = fopen(cp, \"rb\");
    free(cp);
    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for reading\", 31ULL) }} }} }};
    noor_String text = noor_read_fp_all(fp);
    fclose(fp);
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = text }} }} }};
}}
");
            }
        } else if e.base_name == "Option" && e.type_args == [Type::String] {
            if emitted_file_line.insert(e.id) {
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_file_read_line_{ec}(noor_File *f) {{
    if (NOOR_UNLIKELY(!f->fp)) noor_panic(\"cannot read from closed File\");
    noor_String line;
    if (!noor_read_stream_line((FILE *)f->fp, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};
}}
");
            }
            if emitted_stdin_line.insert(e.id) {
                emit!(out, "NOOR_UNUSED static inline noor_{ec} noor_stdin_read_line_{ec}(void) {{
    noor_String line;
    if (!noor_read_stream_line(stdin, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};
    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};
}}
");
            }
        }
    }
    emitln!(out);
}

pub(super) fn emit_args_runtime_helpers(out: &mut String, program: &IrProgram) {
    for l in &program.lists {
        if l.elem_ty == Type::String {
            let lc = &l.c_name;
            emit!(out, "NOOR_UNUSED static inline noor_{lc} noor_program_args_{lc}(void) {{
    noor_{lc} out = noor_list_new_{lc}();
    for (int i = 0; i < __noor_argc; i++) {{
        const char *s = __noor_argv[i];
        unsigned long long n = 0ULL; while (s[n] != '\\0') n++;
        noor_list_push_{lc}(&out, noor_str_from_bytes(s, n));
    }}
    return out;
}}
");
        }
    }
    emitln!(out);
}

pub(super) fn emit_net_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/net.c"));
}

pub(super) fn emit_time_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/time.c"));
}

pub(super) fn emit_io_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/io.c"));
}

pub(super) fn emit_fs_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/fs.c"));
}


pub(super) fn emit_env_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/env.c"));
}

pub(super) fn emit_process_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/process.c"));
}

pub(super) fn emit_math_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/math.c"));
}

pub(super) fn emit_rand_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/rand.c"));
}

pub(super) fn emit_bytes_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/bytes.c"));
}

pub(super) fn emit_crypto_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/crypto.c"));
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
    fn stmts_have_span(stmts: &[IrStmt]) -> bool {
        crate::ir::visit::find_in_stmts(
            stmts,
            &mut |s| match s {
                IrStmt::Let { ty, .. } if ty_has_span(*ty) => Some(()),
                IrStmt::Return { value: Some((_, t)), .. } if ty_has_span(*t) => Some(()),
                IrStmt::For { elem_ty, .. } if ty_has_span(*elem_ty) => Some(()),
                IrStmt::Match { scrutinee_ty, .. } if ty_has_span(*scrutinee_ty) => Some(()),
                _ => None,
            },
            &mut |e| {
                (ty_has_span(e.ty) || matches!(e.kind, IrExprKind::BuiltinCall { op, .. } if op.uses_span_runtime()))
                .then_some(())
            },
        )
        .is_some()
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
        crate::ir::visit::find_in_stmts(
            stmts,
            &mut |s| match s {
                IrStmt::Let { ty, value, .. }
                    if *ty == Type::Arena || matches!(value.kind, IrExprKind::BuiltinCall { op: BuiltinOp::ArenaNew, .. }) =>
                {
                    Some(())
                }
                _ => None,
            },
            &mut |_| None,
        )
        .is_some()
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
    emit!(out, "NOOR_UNUSED static inline noor_{rc} noor_arena_alloc_{rc}(noor_Arena a, {elem_c} val) {{
    noor_{rc} r = {{ 0ULL, 0U, 0U }};
    {elem_c} *slot = ({elem_c} *)noor_arena_alloc_raw(a, sizeof({elem_c}), __alignof__({elem_c}), &r.gen, &r.chunk, &r.off);
    *slot = val;
    return r;
}}
");

    emit!(out, "NOOR_UNUSED static inline {elem_c} *noor_arena_ptr_{rc}(noor_Arena a, noor_{rc} r) {{
    noor_ArenaState *st = a.state; if (NOOR_UNLIKELY(!st || r.gen == 0ULL || r.gen != st->gen || (noor_usize)r.chunk >= st->num_chunks || (noor_usize)r.off + sizeof({elem_c}) > st->chunks[r.chunk].used)) noor_panic(\"stale or invalid ArenaRef\");
    return ({elem_c} *)(st->chunks[r.chunk].data + r.off);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_arena_set_{rc}(noor_Arena a, noor_{rc} r, {elem_c} val) {{
    *noor_arena_ptr_{rc}(a, r) = val;
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_arena_with_mut_{rc}(noor_Arena a, noor_{rc} r, void *__env, void (*__cb)(void *, {elem_c} *)) {{
    {elem_c} *p = noor_arena_ptr_{rc}(a, r);
    __cb(__env, p);
}}

");
}



pub(super) fn uses_string(program: &IrProgram) -> bool {
    let has_str_type = program.structs.iter().any(|s| s.fields.iter().any(|f| f.ty == Type::String))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::String)))
        || program.lists.iter().any(|l| l.elem_ty == Type::String)
        || program.maps.iter().any(|m| m.key_ty == Type::String || m.val_ty == Type::String)
        || program.pools.iter().any(|p| p.elem_ty == Type::String)
        || program.handles.iter().any(|h| h.elem_ty == Type::String)
        || program.shares.iter().any(|sh| sh.elem_ty == Type::String)
        || program.weaks.iter().any(|w| program.shares[w.shared_id.0].elem_ty == Type::String)
        || program.mutexes.iter().any(|m| m.elem_ty == Type::String)
        || program.rwlocks.iter().any(|r| r.elem_ty == Type::String)
        || program.channels.iter().any(|c| c.elem_ty == Type::String)
        || program.threads.iter().any(|t| t.ret_ty == Type::String)
        || program.functions.iter().any(|f| {
            f.return_type == Type::String
                || f.params.iter().any(|p| matches!(p, IrParam::Value { ty: Type::String, .. }))
        })
        || program.callbacks.iter().any(|cb| {
            cb.return_type == Type::String
                || cb.params.iter().any(|p| matches!(p, IrParam::Value { ty: Type::String, .. }))
                || cb.captures.iter().any(|c| matches!(c.kind, IrCaptureKind::Value { ty: Type::String, .. }))
        })
        || program.lifted_threads.iter().any(|th| {
            th.return_type == Type::String
                || th.captures.iter().any(|(_, _, ty)| *ty == Type::String)
        })
        || program.lifted_scope_spawns.iter().any(|sp| {
            sp.captures.iter().any(|(_, c)| matches!(c.kind, IrCaptureKind::Value { ty: Type::String, .. }))
        });
    if has_str_type {
        return true;
    }
    crate::ir::visit::find_in_program(
        program,
        &mut |st| match st {
            IrStmt::Let { ty: Type::String, .. }
            | IrStmt::Return { value: Some((_, Type::String)), .. }
            | IrStmt::For { elem_ty: Type::String, .. }
            | IrStmt::Match { scrutinee_ty: Type::String, .. } => Some(()),
            _ => None,
        },
        &mut |e| {
            (e.ty == Type::String
                || matches!(e.kind, IrExprKind::ListWithPairMut { elem_ty: Type::String, .. }))
            .then_some(())
        },
    )
    .is_some()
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
            Type::List(lid) => mark_type(program.lists[lid.0].elem_ty, program, set),
            Type::Map(mid) => {
                let m = &program.maps[mid.0];
                mark_type(m.key_ty, program, set);
                mark_type(m.val_ty, program, set);
            }
            Type::Pool(pid) => mark_type(program.pools[pid.0].elem_ty, program, set),
            _ => {}
        }
    }

    let mut set = HashSet::new();
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None::<()>,
        &mut |e| {
            if let IrExprKind::Clone { expr: inner } = &e.kind {
                mark_type(inner.ty, program, &mut set);
            }
            None
        },
    );
    set
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NicheOptionKind {
    Handle(Type),
    ArenaRef(Type),
}

impl NicheOptionKind {
    pub(super) fn inner_ty(self) -> Type {
        match self {
            Self::Handle(ty) | Self::ArenaRef(ty) => ty,
        }
    }

    pub(super) fn zero_gen(self) -> &'static str {
        match self {
            Self::Handle(_) => "0U",
            Self::ArenaRef(_) => "0ULL",
        }
    }
}

pub(super) fn niche_option_kind(e: &MonoEnumDef) -> Option<NicheOptionKind> {
    if e.drop_fn.is_none()
        && e.c_name.starts_with("Option__")
        && e.variants.len() == 2
        && e.variants[0].name == "Some"
        && e.variants[0].fields.len() == 1
        && e.variants[1].name == "None"
        && e.variants[1].fields.is_empty()
    {
        match e.variants[0].fields[0] {
            ty @ Type::Handle(_) => Some(NicheOptionKind::Handle(ty)),
            ty @ Type::ArenaRef(_) => Some(NicheOptionKind::ArenaRef(ty)),
            _ => None,
        }
    } else {
        None
    }
}


pub(super) fn emit_tls_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/tls.c"));
}
