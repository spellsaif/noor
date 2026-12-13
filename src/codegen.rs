use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::ir::{
    IrCallArg, IrCaptureKind, IrExpr, IrExprKind, IrFunction, IrLiftedCallback, IrLiftedThread,
    IrParam, IrPattern, IrProgram, IrStmt,
};
use crate::typecheck::{
    CallbackSig, ChannelId, EnumId, ExternAbiType, MapId, MonoChannelDef, MonoEnumDef, MonoListDef,
    MonoMapDef, MonoMutexDef, MonoPoolDef, MonoReceiverDef, MonoRwLockDef, MonoSenderDef,
    MonoSharedDef, MonoStructDef, MonoThreadDef, MonoWeakDef, PoolId, Type, TypeDecl, WeakId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodegenOptions {
    pub emit_restrict: bool,
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self { emit_restrict: true }
    }
}

/// Generates minimal-header C code (forward declarations only) from lowered ownership IR.
pub fn emit_program(program: &IrProgram) -> String {
    emit_program_with_options(program, CodegenOptions::default())
}

pub fn emit_program_with_options(program: &IrProgram, opts: CodegenOptions) -> String {
    let mut out = String::new();

    if uses_pthread(program) {
        writeln!(out, "#include <pthread.h>").unwrap();
    }
    let has_file = uses_file(program);
    if has_file {
        writeln!(out, "#include <stdio.h>").unwrap();
    }
    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    let has_ptr_ops = uses_ptr_ops(program);
    let has_args = uses_args(program);
    let has_with_cstr = uses_with_cstr(program);
    let uses_alloc = uses_string_or_list(program)
        || has_file
        || has_ptr_ops
        || has_args
        || has_with_cstr;
    if uses_alloc {
        writeln!(out, "typedef __SIZE_TYPE__ noor_usize;").unwrap();
        writeln!(out, "#ifdef NOOR_USE_MIMALLOC").unwrap();
        writeln!(out, "extern void *mi_malloc(noor_usize size);").unwrap();
        writeln!(out, "extern void *mi_realloc(void *ptr, noor_usize size);").unwrap();
        writeln!(out, "extern void mi_free(void *ptr);").unwrap();
        writeln!(out, "#define malloc mi_malloc").unwrap();
        writeln!(out, "#define realloc mi_realloc").unwrap();
        writeln!(out, "#define free mi_free").unwrap();
        writeln!(out, "#else").unwrap();
        writeln!(out, "extern void *malloc(noor_usize size);").unwrap();
        writeln!(out, "extern void *realloc(void *ptr, noor_usize size);").unwrap();
        writeln!(out, "extern void free(void *ptr);").unwrap();
        writeln!(out, "#endif").unwrap();
        writeln!(out, "extern void *memcpy(void *dst, const void *src, noor_usize n);").unwrap();
        writeln!(out, "extern void *memset(void *dst, int c, noor_usize n);").unwrap();
        writeln!(out, "extern int memcmp(const void *a, const void *b, noor_usize n);").unwrap();
        if !has_file {
            writeln!(out, "extern int fflush(void *stream);").unwrap();
        }
        writeln!(out, "extern void abort(void);").unwrap();
        writeln!(out).unwrap();
        emit_panic_macro_and_fn(&mut out);
    } else if !program.decl_order.is_empty()
        || !program.callbacks.is_empty()
        || !program.arena_refs.is_empty()
        || !program.externs.is_empty()
    {
        if !program.externs.is_empty() {
            writeln!(out, "typedef __SIZE_TYPE__ noor_usize;").unwrap();
        }
        writeln!(out, "#if defined(__GNUC__) || defined(__clang__)").unwrap();
        writeln!(out, "#define NOOR_UNUSED __attribute__((unused))").unwrap();
        writeln!(out, "#else").unwrap();
        writeln!(out, "#define NOOR_UNUSED").unwrap();
        writeln!(out, "#endif").unwrap();
    }
    if has_args {
        writeln!(out, "static int __noor_argc = 0;").unwrap();
        writeln!(out, "static char **__noor_argv = (char **)0;").unwrap();
    }
    if !program.externs.is_empty() {
        writeln!(out).unwrap();
        for ext in &program.externs {
            let ret_c = abi_c_type(ext.return_abi);
            let params_c = if ext.params.is_empty() {
                "void".to_string()
            } else {
                ext.params
                    .iter()
                    .map(|(_, abi, _)| abi_c_type(*abi).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            writeln!(out, "extern {ret_c} {}({params_c});", ext.name).unwrap();
        }
    }
    writeln!(out).unwrap();

    if uses_string(program) || has_file || has_ptr_ops || has_args || has_with_cstr {
        emit_string_runtime(&mut out);
    }
    if has_file {
        writeln!(out, "typedef struct noor_File {{ void *fp; }} noor_File;").unwrap();
        writeln!(
            out,
            "NOOR_UNUSED static inline void noor_drop_File(noor_File *f) {{ if (f->fp) {{ fclose((FILE *)f->fp); f->fp = (void *)0; }} }}"
        )
        .unwrap();
        writeln!(out).unwrap();
    }
    if has_ptr_ops {
        emit_ptr_runtime(&mut out);
    }

    if uses_span(program) || uses_arena(program) {
        emit_span_runtime(&mut out, uses_string(program));
    }

    if uses_arena(program) {
        emit_arena_runtime(&mut out, uses_string(program));
    }

    // Forward typedefs for all concrete structs, enums, lists, and arena refs.
    for s in &program.structs {
        writeln!(out, "typedef struct noor_{0} noor_{0};", s.c_name).unwrap();
    }
    for e in &program.enums {
        writeln!(out, "typedef struct noor_{0} noor_{0};", e.c_name).unwrap();
    }
    for l in &program.lists {
        writeln!(out, "typedef struct noor_{0} noor_{0};", l.c_name).unwrap();
    }
    for m in &program.maps {
        writeln!(out, "typedef struct noor_{0}_Slot noor_{0}_Slot;", m.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} noor_{0};", m.c_name).unwrap();
    }
    for ar in &program.arena_refs {
        writeln!(
            out,
            "typedef struct {{ unsigned long long gen; unsigned int chunk; unsigned int off; }} noor_{};",
            ar.c_name
        )
        .unwrap();
    }
    for h in &program.handles {
        writeln!(
            out,
            "typedef struct {{ unsigned int idx; unsigned int gen; }} noor_{};",
            h.c_name
        )
        .unwrap();
    }
    for p in &program.pools {
        writeln!(out, "typedef struct noor_{0}_Slot noor_{0}_Slot;", p.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} noor_{0};", p.c_name).unwrap();
    }
    for s in &program.shares {
        let w = &program.weaks[s.weak_id.0];
        writeln!(out, "typedef struct noor_{0}_Ctrl noor_{0}_Ctrl;", s.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{0}_Ctrl *ctrl; }} noor_{0};", s.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{1}_Ctrl *ctrl; }} noor_{0};", w.c_name, s.c_name).unwrap();
    }
    for m in &program.mutexes {
        writeln!(out, "typedef struct noor_{0}_Inner noor_{0}_Inner;", m.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{0}_Inner *inner; }} noor_{0};", m.c_name).unwrap();
    }
    for r in &program.rwlocks {
        writeln!(out, "typedef struct noor_{0}_Inner noor_{0}_Inner;", r.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{0}_Inner *inner; }} noor_{0};", r.c_name).unwrap();
    }
    for t in &program.threads {
        writeln!(out, "typedef struct noor_{0}_State noor_{0}_State;", t.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{0}_State *state; }} noor_{0};", t.c_name).unwrap();
    }
    for c in &program.channels {
        let s = &program.senders[c.sender_id.0];
        let r = &program.receivers[c.receiver_id.0];
        writeln!(out, "typedef struct noor_{0}_Cell noor_{0}_Cell;", c.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0}_State noor_{0}_State;", c.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{0}_State *state; }} noor_{0};", c.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{1}_State *state; }} noor_{0};", s.c_name, c.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} {{ noor_{1}_State *state; }} noor_{0};", r.c_name, c.c_name).unwrap();
    }
    if !program.structs.is_empty()
        || !program.enums.is_empty()
        || !program.lists.is_empty()
        || !program.maps.is_empty()
        || !program.arena_refs.is_empty()
        || !program.handles.is_empty()
        || !program.pools.is_empty()
        || !program.shares.is_empty()
        || !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
    {
        writeln!(out).unwrap();
    }

    // Type definitions in topological dependency order.
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) => {
                let s = &program.structs[sid.0];
                writeln!(out, "struct noor_{} {{", s.c_name).unwrap();
                if s.fields.is_empty() {
                    writeln!(out, "    char _noor_empty;").unwrap();
                } else {
                    for f in &s.fields {
                        let f_ty = c_type(f.ty, program);
                        writeln!(out, "    {f_ty} noor_{};", f.name).unwrap();
                    }
                }
                writeln!(out, "}};").unwrap();
                writeln!(out).unwrap();
            }
            TypeDecl::Enum(eid) => {
                let e = &program.enums[eid.0];
                emit_enum_def(&mut out, e, program);
            }
            TypeDecl::List(lid) => {
                let l = &program.lists[lid.0];
                let elem_c = c_type(l.elem_ty, program);
                writeln!(out, "struct noor_{} {{", l.c_name).unwrap();
                writeln!(out, "    {elem_c} *data;").unwrap();
                writeln!(out, "    long long len;").unwrap();
                writeln!(out, "    long long cap;").unwrap();
                writeln!(out, "}};").unwrap();
                writeln!(out).unwrap();
            }
            TypeDecl::Map(mid) => {
                let m = &program.maps[mid.0];
                let key_c = c_type(m.key_ty, program);
                let val_c = c_type(m.val_ty, program);
                writeln!(out, "struct noor_{}_Slot {{", m.c_name).unwrap();
                if map_stores_hash(m.key_ty) {
                    writeln!(out, "    unsigned long long hash;").unwrap();
                }
                writeln!(out, "    {key_c} key;").unwrap();
                writeln!(out, "    {val_c} val;").unwrap();
                writeln!(out, "}};").unwrap();
                writeln!(out, "struct noor_{} {{", m.c_name).unwrap();
                writeln!(out, "    noor_{}_Slot *slots;", m.c_name).unwrap();
                writeln!(out, "    unsigned char *dists;").unwrap();
                writeln!(out, "    long long len;").unwrap();
                writeln!(out, "    long long cap;").unwrap();
                writeln!(out, "}};").unwrap();
                writeln!(out).unwrap();
            }
            TypeDecl::Pool(pid) => {
                let p = &program.pools[pid.0];
                let elem_c = c_type(p.elem_ty, program);
                writeln!(out, "struct noor_{}_Slot {{", p.c_name).unwrap();
                writeln!(out, "    unsigned int gen;").unwrap();
                writeln!(out, "    unsigned int dense_idx;").unwrap();
                writeln!(out, "}};").unwrap();
                writeln!(out, "struct noor_{} {{", p.c_name).unwrap();
                writeln!(out, "    noor_{}_Slot *slots;", p.c_name).unwrap();
                writeln!(out, "    {elem_c} *values;").unwrap();
                writeln!(out, "    unsigned int *dense_to_slot;").unwrap();
                writeln!(out, "    long long len;").unwrap();
                writeln!(out, "    long long dense_cap;").unwrap();
                writeln!(out, "    long long slot_len;").unwrap();
                writeln!(out, "    long long slot_cap;").unwrap();
                writeln!(out, "    unsigned int free_head;").unwrap();
                writeln!(out, "}};").unwrap();
                writeln!(out).unwrap();
            }
            TypeDecl::Shared(_)
            | TypeDecl::Weak(_)
            | TypeDecl::Mutex(_)
            | TypeDecl::RwLock(_)
            | TypeDecl::Thread(_)
            | TypeDecl::Channel(_)
            | TypeDecl::Sender(_)
            | TypeDecl::Receiver(_) => {}
        }
    }

    // Complete Shared<T>, Mutex<T>, RwLock<T>, Thread<T>, Channel<T> state structs after value types exist.
    for s in &program.shares {
        let elem_c = c_type(s.elem_ty, program);
        writeln!(out, "struct noor_{}_Ctrl {{", s.c_name).unwrap();
        writeln!(out, "    long long strong;").unwrap();
        writeln!(out, "    long long weak;").unwrap();
        writeln!(out, "    {elem_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for m in &program.mutexes {
        let elem_c = c_type(m.elem_ty, program);
        writeln!(out, "struct noor_{}_Inner {{", m.c_name).unwrap();
        writeln!(out, "    pthread_mutex_t mtx;").unwrap();
        writeln!(out, "    {elem_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for r in &program.rwlocks {
        let elem_c = c_type(r.elem_ty, program);
        writeln!(out, "struct noor_{}_Inner {{", r.c_name).unwrap();
        writeln!(out, "    pthread_rwlock_t rw;").unwrap();
        writeln!(out, "    {elem_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for t in &program.threads {
        writeln!(out, "struct noor_{}_State {{", t.c_name).unwrap();
        writeln!(out, "    pthread_t tid;").unwrap();
        writeln!(out, "    _Bool joined;").unwrap();
        if t.ret_ty != Type::Void {
            let ret_c = c_type(t.ret_ty, program);
            writeln!(out, "    _Bool has_ret;").unwrap();
            writeln!(out, "    {ret_c} ret;").unwrap();
        }
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for c in &program.channels {
        let elem_c = c_type(c.elem_ty, program);
        writeln!(out, "struct noor_{}_Cell {{", c.c_name).unwrap();
        writeln!(out, "    long long seq;").unwrap();
        writeln!(out, "    {elem_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out, "struct noor_{}_State {{", c.c_name).unwrap();
        writeln!(out, "    long long enq_pos;").unwrap();
        writeln!(out, "    char _pad1[56];").unwrap();
        writeln!(out, "    long long deq_pos;").unwrap();
        writeln!(out, "    char _pad2[56];").unwrap();
        writeln!(out, "    noor_{}_Cell *cells;", c.c_name).unwrap();
        writeln!(out, "    unsigned long long mask;").unwrap();
        writeln!(out, "    _Bool is_pow2;").unwrap();
        writeln!(out, "    long long wait_recv;").unwrap();
        writeln!(out, "    long long wait_send;").unwrap();
        writeln!(out, "    int closed_flag;").unwrap();
        writeln!(out, "    pthread_mutex_t mtx;").unwrap();
        writeln!(out, "    pthread_cond_t not_empty;").unwrap();
        writeln!(out, "    pthread_cond_t not_full;").unwrap();
        writeln!(out, "    {elem_c} *buf;").unwrap();
        writeln!(out, "    long long cap;").unwrap();
        writeln!(out, "    long long head;").unwrap();
        writeln!(out, "    long long len;").unwrap();
        writeln!(out, "    long long cap_limit;").unwrap();
        writeln!(out, "    long long refs;").unwrap();
        writeln!(out, "    long long sender_count;").unwrap();
        writeln!(out, "    _Bool closed;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for th in &program.lifted_threads {
        let st_c = &program.threads[th.thread_id.0].c_name;
        writeln!(out, "typedef struct {{").unwrap();
        writeln!(out, "    noor_{st_c}_State *state;").unwrap();
        for (_, field_name, ty) in &th.captures {
            let ct = c_type(*ty, program);
            writeln!(out, "    {ct} {field_name};").unwrap();
        }
        writeln!(out, "}} {};", th.env_c_type).unwrap();
        writeln!(out).unwrap();
    }

    // Callback capture environment structs.
    for cb in &program.callbacks {
        if !cb.captures.is_empty() {
            writeln!(out, "typedef struct {{").unwrap();
            for cap in &cb.captures {
                match &cap.kind {
                    IrCaptureKind::Value { ty, .. } => {
                        let ct = c_type(*ty, program);
                        writeln!(out, "    {ct} *{};", cap.field_name).unwrap();
                    }
                    IrCaptureKind::Callback { sig } => {
                        writeln!(out, "    void *{}__env;", cap.field_name).unwrap();
                        let fn_decl = emit_cb_fn_ptr_decl(
                            &format!("{}__fn", cap.field_name),
                            sig,
                            program,
                            opts,
                        );
                        writeln!(out, "    {fn_decl};").unwrap();
                    }
                }
            }
            writeln!(out, "}} {};", cb.env_c_type).unwrap();
            writeln!(out).unwrap();
        }
    }

    // Forward declarations for all user functions, callbacks, and thread entrypoints.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func, program, opts)).unwrap();
    }
    for cb in &program.callbacks {
        writeln!(out, "{};", emit_callback_signature(cb, program, opts)).unwrap();
    }
    for th in &program.lifted_threads {
        writeln!(out, "static void *{}(void *__raw);", th.fn_c_name).unwrap();
    }
    writeln!(out).unwrap();

    // Forward declarations for drop helpers (needed if List<Struct> and Struct drop reference each other).
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) if program.structs[sid.0].needs_drop => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.structs[sid.0].c_name).unwrap();
            }
            TypeDecl::Enum(eid) if program.enums[eid.0].needs_drop => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.enums[eid.0].c_name).unwrap();
            }
            TypeDecl::List(lid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.lists[lid.0].c_name).unwrap();
            }
            TypeDecl::Map(mid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.maps[mid.0].c_name).unwrap();
            }
            TypeDecl::Pool(pid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.pools[pid.0].c_name).unwrap();
            }
            TypeDecl::Shared(sid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.shares[sid.0].c_name).unwrap();
            }
            TypeDecl::Weak(wid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.weaks[wid.0].c_name).unwrap();
            }
            TypeDecl::Mutex(mid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.mutexes[mid.0].c_name).unwrap();
            }
            TypeDecl::RwLock(rid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.rwlocks[rid.0].c_name).unwrap();
            }
            TypeDecl::Thread(tid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.threads[tid.0].c_name).unwrap();
            }
            TypeDecl::Channel(cid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.channels[cid.0].c_name).unwrap();
            }
            TypeDecl::Sender(sid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.senders[sid.0].c_name).unwrap();
            }
            TypeDecl::Receiver(rid) => {
                writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.receivers[rid.0].c_name).unwrap();
            }
            _ => {}
        }
    }
    if !program.decl_order.is_empty() {
        writeln!(out).unwrap();
    }

    // Synthesized `drop` helpers.
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) => {
                let s = &program.structs[sid.0];
                if s.needs_drop {
                    emit_struct_drop_helper(&mut out, s, program);
                }
            }
            TypeDecl::Enum(eid) => {
                let e = &program.enums[eid.0];
                if e.needs_drop {
                    emit_enum_drop_helper(&mut out, e, program);
                }
            }
            TypeDecl::List(lid) => {
                let l = &program.lists[lid.0];
                emit_list_drop_helper(&mut out, l, program);
            }
            TypeDecl::Map(mid) => {
                let m = &program.maps[mid.0];
                emit_map_drop_helper(&mut out, m, program);
            }
            TypeDecl::Pool(pid) => {
                let p = &program.pools[pid.0];
                emit_pool_drop_helper(&mut out, p, program);
            }
            TypeDecl::Shared(sid) => {
                let s = &program.shares[sid.0];
                emit_shared_drop_helper(&mut out, s, program);
            }
            TypeDecl::Weak(wid) => {
                let w = &program.weaks[wid.0];
                emit_weak_drop_helper(&mut out, w, program);
            }
            TypeDecl::Mutex(mid) => {
                let m = &program.mutexes[mid.0];
                emit_mutex_drop_helper(&mut out, m, program);
            }
            TypeDecl::RwLock(rid) => {
                let r = &program.rwlocks[rid.0];
                emit_rwlock_drop_helper(&mut out, r, program);
            }
            TypeDecl::Thread(tid) => {
                let t = &program.threads[tid.0];
                emit_thread_drop_helper(&mut out, t, program);
            }
            TypeDecl::Channel(cid) => {
                let c = &program.channels[cid.0];
                emit_channel_free_and_drop_helper(&mut out, c, program);
            }
            TypeDecl::Sender(sid) => {
                let s = &program.senders[sid.0];
                emit_sender_drop_helper(&mut out, s, program);
            }
            TypeDecl::Receiver(rid) => {
                let r = &program.receivers[rid.0];
                emit_receiver_drop_helper(&mut out, r, program);
            }
        }
    }

    // Synthesized `clone` helpers only for types actually cloned (including transitive fields).
    let used_clones = collect_used_clones(program);
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) if used_clones.contains(&Type::Struct(*sid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.structs[sid.0].c_name).unwrap();
            }
            TypeDecl::Enum(eid) if used_clones.contains(&Type::Enum(*eid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.enums[eid.0].c_name).unwrap();
            }
            TypeDecl::List(lid) if used_clones.contains(&Type::List(*lid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.lists[lid.0].c_name).unwrap();
            }
            TypeDecl::Map(mid) if used_clones.contains(&Type::Map(*mid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.maps[mid.0].c_name).unwrap();
            }
            TypeDecl::Pool(pid) if used_clones.contains(&Type::Pool(*pid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.pools[pid.0].c_name).unwrap();
            }
            TypeDecl::Shared(sid) if used_clones.contains(&Type::Shared(*sid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.shares[sid.0].c_name).unwrap();
            }
            TypeDecl::Weak(wid) if used_clones.contains(&Type::Weak(*wid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.weaks[wid.0].c_name).unwrap();
            }
            TypeDecl::Channel(cid) if used_clones.contains(&Type::Channel(*cid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.channels[cid.0].c_name).unwrap();
            }
            TypeDecl::Sender(sid) if used_clones.contains(&Type::Sender(*sid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.senders[sid.0].c_name).unwrap();
            }
            TypeDecl::Receiver(rid) if used_clones.contains(&Type::Receiver(*rid)) => {
                writeln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.receivers[rid.0].c_name).unwrap();
            }
            _ => {}
        }
    }
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) if used_clones.contains(&Type::Struct(*sid)) => {
                let s = &program.structs[sid.0];
                emit_struct_clone_helper(&mut out, s, program);
            }
            TypeDecl::Enum(eid) if used_clones.contains(&Type::Enum(*eid)) => {
                let e = &program.enums[eid.0];
                emit_enum_clone_helper(&mut out, e, program);
            }
            TypeDecl::List(lid) if used_clones.contains(&Type::List(*lid)) => {
                let l = &program.lists[lid.0];
                emit_list_clone_helper(&mut out, l, program);
            }
            TypeDecl::Map(mid) if used_clones.contains(&Type::Map(*mid)) => {
                let m = &program.maps[mid.0];
                emit_map_clone_helper(&mut out, m, program);
            }
            TypeDecl::Pool(pid) if used_clones.contains(&Type::Pool(*pid)) => {
                let p = &program.pools[pid.0];
                emit_pool_clone_helper(&mut out, p, program);
            }
            TypeDecl::Shared(sid) if used_clones.contains(&Type::Shared(*sid)) => {
                let s = &program.shares[sid.0];
                emit_shared_clone_helper(&mut out, s);
            }
            TypeDecl::Weak(wid) if used_clones.contains(&Type::Weak(*wid)) => {
                let w = &program.weaks[wid.0];
                emit_weak_clone_helper(&mut out, w, program);
            }
            TypeDecl::Channel(cid) if used_clones.contains(&Type::Channel(*cid)) => {
                let c = &program.channels[cid.0];
                emit_channel_clone_helper(&mut out, c);
            }
            TypeDecl::Sender(sid) if used_clones.contains(&Type::Sender(*sid)) => {
                let s = &program.senders[sid.0];
                emit_sender_clone_helper(&mut out, s);
            }
            TypeDecl::Receiver(rid) if used_clones.contains(&Type::Receiver(*rid)) => {
                let r = &program.receivers[rid.0];
                emit_receiver_clone_helper(&mut out, r);
            }
            _ => {}
        }
    }

    // List runtime helpers (`new`, `push`, `pop`, `swap`, `with_pair_mut`, `at`).
    for l in &program.lists {
        emit_list_runtime_helpers(&mut out, l, program);
    }

    // Map<K, V> open-addressing Robin Hood runtime helpers.
    for m in &program.maps {
        emit_map_runtime_helpers(&mut out, m, program);
    }

    // Pool<T> 3-array generational SlotMap runtime helpers.
    for p in &program.pools {
        emit_pool_runtime_helpers(&mut out, p, program);
    }

    // Shared<T> / Weak<T> atomic refcounting runtime helpers.
    for s in &program.shares {
        emit_shared_runtime_helpers(&mut out, s, program);
    }
    for w in &program.weaks {
        emit_weak_runtime_helpers(&mut out, w, program);
    }

    // Mutex<T>, RwLock<T>, Thread<T>, Channel/Sender/Receiver runtime helpers.
    for m in &program.mutexes {
        emit_mutex_runtime_helpers(&mut out, m, program);
    }
    for r in &program.rwlocks {
        emit_rwlock_runtime_helpers(&mut out, r, program);
    }
    for t in &program.threads {
        emit_thread_join_helper(&mut out, t, program);
    }
    for c in &program.channels {
        emit_channel_runtime_helpers(&mut out, c, program);
    }
    for th in &program.lifted_threads {
        emit_thread_spawn_helper(&mut out, th, program);
    }

    // ArenaRef<T> typed runtime helpers.
    for ar in &program.arena_refs {
        emit_arena_ref_helpers(&mut out, ar, program);
    }

    if has_file {
        emit_file_runtime_helpers(&mut out, program);
    }
    if has_args {
        emit_args_runtime_helpers(&mut out, program);
    }

    // Lifted non-escaping scoped callback helpers & lifted thread entrypoints.
    for cb in &program.callbacks {
        emit_callback_def(&mut out, cb, program, opts);
        writeln!(out).unwrap();
    }
    for th in &program.lifted_threads {
        emit_lifted_thread_def(&mut out, th, program);
        writeln!(out).unwrap();
    }

    // Function and method definitions.
    for func in &program.functions {
        emit_function(&mut out, func, program, opts);
        writeln!(out).unwrap();
    }

    // C entry point calling `noor_main`.
    let main_ret = program
        .functions
        .iter()
        .find(|f| f.c_name == "noor_main")
        .map(|f| f.return_type)
        .unwrap_or(Type::Void);

    if has_args {
        writeln!(out, "int main(int __argc, char **__argv) {{").unwrap();
        writeln!(out, "    __noor_argc = __argc;").unwrap();
        writeln!(out, "    __noor_argv = __argv;").unwrap();
    } else {
        writeln!(out, "int main(void) {{").unwrap();
    }
    if main_ret == Type::Int {
        writeln!(out, "    return (int)noor_main();").unwrap();
    } else {
        writeln!(out, "    noor_main();").unwrap();
        writeln!(out, "    return 0;").unwrap();
    }
    writeln!(out, "}}").unwrap();

    out
}

fn emit_panic_macro_and_fn(out: &mut String) {
    writeln!(out, "#if defined(__GNUC__) || defined(__clang__)").unwrap();
    writeln!(out, "#define NOOR_LIKELY(x) __builtin_expect(!!(x), 1)").unwrap();
    writeln!(out, "#define NOOR_UNLIKELY(x) __builtin_expect(!!(x), 0)").unwrap();
    writeln!(out, "#define NOOR_UNUSED __attribute__((unused))").unwrap();
    writeln!(out, "__attribute__((cold, noreturn))").unwrap();
    writeln!(out, "#else").unwrap();
    writeln!(out, "#define NOOR_LIKELY(x) (x)").unwrap();
    writeln!(out, "#define NOOR_UNLIKELY(x) (x)").unwrap();
    writeln!(out, "#define NOOR_UNUSED").unwrap();
    writeln!(out, "#endif").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_panic(const char *msg) {{").unwrap();
    writeln!(out, "    printf(\"noor panic: %s\\n\", msg);").unwrap();
    writeln!(out, "    fflush(0);").unwrap();
    writeln!(out, "    abort();").unwrap();
    writeln!(out, "}}").unwrap();
}

fn emit_string_runtime(out: &mut String) {
    // 24-byte Small-String Optimized (SSO) String:
    // byte 23 bit 7 == 0 => inline SSO (len = byte 23, data in bytes 0..22)
    // byte 23 bit 7 == 1 => heap buffer (`ptr`, `len`, flag `0x80` at byte 23)
    writeln!(out, "typedef struct noor_String {{").unwrap();
    writeln!(out, "    union {{").unwrap();
    writeln!(out, "        struct {{").unwrap();
    writeln!(out, "            char buf[23];").unwrap();
    writeln!(out, "            unsigned char meta;").unwrap();
    writeln!(out, "        }} sso;").unwrap();
    writeln!(out, "        struct {{").unwrap();
    writeln!(out, "            char *ptr;").unwrap();
    writeln!(out, "            unsigned long long len;").unwrap();
    writeln!(out, "            unsigned char _pad[7];").unwrap();
    writeln!(out, "            unsigned char flag;").unwrap();
    writeln!(out, "        }} heap;").unwrap();
    writeln!(out, "    }} u;").unwrap();
    writeln!(out, "}} noor_String;").unwrap();
    writeln!(
        out,
        "typedef char noor_assert_string_24[sizeof(noor_String) == 24 ? 1 : -1];"
    )
    .unwrap();
    writeln!(out).unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_str_len(const noor_String *s) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    return (s->u.sso.meta & 0x80u) ? (long long)s->u.heap.len : (long long)(s->u.sso.meta & 0x7fu);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline const char *noor_str_ptr(const noor_String *s) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    return (s->u.sso.meta & 0x80u) ? s->u.heap.ptr : s->u.sso.buf;"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_str_from_bytes(const char *src, unsigned long long len) {{"
    )
    .unwrap();
    writeln!(out, "    noor_String s;").unwrap();
    writeln!(out, "    if (len <= 23ULL) {{").unwrap();
    writeln!(
        out,
        "        if (len > 0ULL) memcpy(s.u.sso.buf, src, (noor_usize)len);"
    )
    .unwrap();
    writeln!(out, "        s.u.sso.meta = (unsigned char)len;").unwrap();
    writeln!(out, "    }} else {{").unwrap();
    writeln!(out, "        char *p = (char *)malloc((noor_usize)len);").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!p)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        memcpy(p, src, (noor_usize)len);").unwrap();
    writeln!(out, "        s.u.heap.ptr = p;").unwrap();
    writeln!(out, "        s.u.heap.len = len;").unwrap();
    writeln!(out, "        s.u.heap.flag = 0x80u;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return s;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_String(noor_String *s) {{"
    )
    .unwrap();
    writeln!(out, "    if (s->u.sso.meta & 0x80u) {{").unwrap();
    writeln!(out, "        free(s->u.heap.ptr);").unwrap();
    writeln!(out, "        s->u.sso.meta = 0;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_clone_String(noor_String s) {{"
    )
    .unwrap();
    writeln!(out, "    if (s.u.sso.meta & 0x80u) {{").unwrap();
    writeln!(
        out,
        "        return noor_str_from_bytes(s.u.heap.ptr, s.u.heap.len);"
    )
    .unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return s;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_str_concat(noor_String a, noor_String b) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    unsigned long long la = (unsigned long long)noor_str_len(&a);"
    )
    .unwrap();
    writeln!(
        out,
        "    unsigned long long lb = (unsigned long long)noor_str_len(&b);"
    )
    .unwrap();
    writeln!(out, "    unsigned long long total = la + lb;").unwrap();
    writeln!(out, "    noor_String out;").unwrap();
    writeln!(out, "    const char *pa = noor_str_ptr(&a);").unwrap();
    writeln!(out, "    const char *pb = noor_str_ptr(&b);").unwrap();
    writeln!(out, "    if (total <= 23ULL) {{").unwrap();
    writeln!(
        out,
        "        if (la > 0ULL) memcpy(out.u.sso.buf, pa, (noor_usize)la);"
    )
    .unwrap();
    writeln!(
        out,
        "        if (lb > 0ULL) memcpy(out.u.sso.buf + la, pb, (noor_usize)lb);"
    )
    .unwrap();
    writeln!(out, "        out.u.sso.meta = (unsigned char)total;").unwrap();
    writeln!(out, "    }} else {{").unwrap();
    writeln!(out, "        char *p = (char *)malloc((noor_usize)total);").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!p)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        if (la > 0ULL) memcpy(p, pa, (noor_usize)la);").unwrap();
    writeln!(out, "        if (lb > 0ULL) memcpy(p + la, pb, (noor_usize)lb);").unwrap();
    writeln!(out, "        out.u.heap.ptr = p;").unwrap();
    writeln!(out, "        out.u.heap.len = total;").unwrap();
    writeln!(out, "        out.u.heap.flag = 0x80u;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return out;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_str_eq(noor_String a, noor_String b) {{"
    )
    .unwrap();
    writeln!(out, "    long long la = noor_str_len(&a);").unwrap();
    writeln!(out, "    long long lb = noor_str_len(&b);").unwrap();
    writeln!(out, "    if (la != lb) return 0;").unwrap();
    writeln!(out, "    if (la == 0LL) return 1;").unwrap();
    writeln!(
        out,
        "    return memcmp(noor_str_ptr(&a), noor_str_ptr(&b), (noor_usize)la) == 0;"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_str_eq_lit(noor_String a, const char *lit, unsigned long long len) {{"
    )
    .unwrap();
    writeln!(out, "    if ((unsigned long long)noor_str_len(&a) != len) return 0;").unwrap();
    writeln!(out, "    if (len == 0ULL) return 1;").unwrap();
    writeln!(out, "    return memcmp(noor_str_ptr(&a), lit, (noor_usize)len) == 0;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_str_byte_at(const noor_String *s, long long idx) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    long long n = noor_str_len(s); if (NOOR_UNLIKELY(idx < 0LL || idx >= n)) noor_panic(\"String.byte_at index out of bounds\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return (long long)(unsigned char)noor_str_ptr(s)[idx];"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline char *noor_dup_cstr(noor_String s) {{"
    )
    .unwrap();
    writeln!(out, "    long long n = noor_str_len(&s);").unwrap();
    writeln!(out, "    char *buf = (char *)malloc((noor_usize)(n + 1LL));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(
        out,
        "    if (n > 0LL) memcpy(buf, noor_str_ptr(&s), (noor_usize)n);"
    )
    .unwrap();
    writeln!(out, "    buf[n] = '\\0';").unwrap();
    writeln!(out, "    return buf;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_str_with_cstr(noor_String s, void *__env, void (*__cb)(void *, void *)) {{"
    )
    .unwrap();
    writeln!(out, "    long long n = noor_str_len(&s);").unwrap();
    writeln!(out, "    if (n <= 23LL) {{").unwrap();
    writeln!(out, "        char stack_buf[24];").unwrap();
    writeln!(
        out,
        "        if (n > 0LL) memcpy(stack_buf, noor_str_ptr(&s), (noor_usize)n);"
    )
    .unwrap();
    writeln!(out, "        stack_buf[n] = '\\0';").unwrap();
    writeln!(out, "        __cb(__env, (void *)stack_buf);").unwrap();
    writeln!(out, "    }} else {{").unwrap();
    writeln!(out, "        char *heap_buf = noor_dup_cstr(s);").unwrap();
    writeln!(out, "        __cb(__env, (void *)heap_buf);").unwrap();
    writeln!(out, "        free(heap_buf);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_int_to_string(long long v) {{"
    )
    .unwrap();
    writeln!(out, "    char buf[32];").unwrap();
    writeln!(out, "    int pos = 32;").unwrap();
    writeln!(
        out,
        "    unsigned long long u = (v < 0LL) ? (unsigned long long)(-(v + 1LL)) + 1ULL : (unsigned long long)v;"
    )
    .unwrap();
    writeln!(out, "    do {{ buf[--pos] = (char)('0' + (int)(u % 10ULL)); u /= 10ULL; }} while (u != 0ULL);").unwrap();
    writeln!(out, "    if (v < 0LL) buf[--pos] = '-';").unwrap();
    writeln!(
        out,
        "    return noor_str_from_bytes(buf + pos, (unsigned long long)(32 - pos));"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn abi_c_type(abi: ExternAbiType) -> &'static str {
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

fn emit_ptr_runtime(out: &mut String) {
    writeln!(
        out,
        "NOOR_UNUSED static inline void *noor_ptr_offset(void *p, long long bytes) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p && bytes != 0LL)) noor_panic(\"null pointer offset\");"
    )
    .unwrap();
    writeln!(out, "    return p ? (void *)((char *)p + bytes) : (void *)0;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_ptr_read_byte(const void *p) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer dereference\");"
    )
    .unwrap();
    writeln!(out, "    return (long long)*(const unsigned char *)p;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_ptr_write_byte(void *p, long long b) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer dereference\");"
    )
    .unwrap();
    writeln!(out, "    *(unsigned char *)p = (unsigned char)b;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_ptr_read_int(const void *p) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer dereference\");"
    )
    .unwrap();
    writeln!(out, "    long long v; memcpy(&v, p, sizeof(long long)); return v;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_ptr_write_int(void *p, long long v) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer dereference\");"
    )
    .unwrap();
    writeln!(out, "    memcpy(p, &v, sizeof(long long));").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_ptr_to_string(const void *p) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer passed to Ptr.to_string\");"
    )
    .unwrap();
    writeln!(out, "    const char *s = (const char *)p;").unwrap();
    writeln!(out, "    unsigned long long n = 0ULL; while (s[n] != '\\0') n++;").unwrap();
    writeln!(out, "    return noor_str_from_bytes(s, n);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_ptr_to_string_len(const void *p, long long len) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(len < 0LL)) noor_panic(\"negative length passed to Ptr.to_string_len\");"
    )
    .unwrap();
    writeln!(out, "    if (len == 0LL) return noor_str_from_bytes(\"\", 0ULL);").unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!p)) noor_panic(\"null pointer passed to Ptr.to_string_len\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return noor_str_from_bytes((const char *)p, (unsigned long long)len);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn any_ir_expr_matches(expr: &IrExpr, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    if pred(expr) {
        return true;
    }
    match &expr.kind {
        IrExprKind::FieldAccess { base, .. }
        | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Clone { expr: base }
        | IrExprKind::Println { arg: base }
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

fn any_stmt_expr_matches(stmts: &[IrStmt], pred: &dyn Fn(&IrExpr) -> bool) -> bool {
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
        IrStmt::Match { expr, arms, .. } => {
            any_ir_expr_matches(expr, pred)
                || arms.iter().any(|a| any_stmt_expr_matches(&a.body, pred))
        }
        IrStmt::Scope(body) => any_stmt_expr_matches(body, pred),
        _ => false,
    })
}

fn program_has_expr(program: &IrProgram, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    program.functions.iter().any(|f| any_stmt_expr_matches(&f.body, pred))
        || program.callbacks.iter().any(|c| any_stmt_expr_matches(&c.body, pred))
        || program.lifted_threads.iter().any(|t| any_stmt_expr_matches(&t.body, pred))
}

fn uses_file(program: &IrProgram) -> bool {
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

fn uses_ptr_ops(program: &IrProgram) -> bool {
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

fn uses_args(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::ProgramArgs { .. }))
}

fn uses_with_cstr(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::StringWithCstr { .. }))
}

fn emit_file_runtime_helpers(out: &mut String, program: &IrProgram) {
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

fn emit_args_runtime_helpers(out: &mut String, program: &IrProgram) {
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

fn uses_pthread(program: &IrProgram) -> bool {
    !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
        || !program.lifted_threads.is_empty()
}

fn uses_string_or_list(program: &IrProgram) -> bool {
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
        || !program.arena_refs.is_empty()
        || uses_span(program)
        || uses_arena(program)
        || uses_string(program)
}

fn uses_span(program: &IrProgram) -> bool {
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
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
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
            IrStmt::Scope(body) => stmts_have_span(body),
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

fn uses_arena(program: &IrProgram) -> bool {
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
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Scope(body) => {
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

fn emit_span_runtime(out: &mut String, has_string: bool) {
    writeln!(
        out,
        "typedef struct {{ unsigned int start; unsigned int len; }} noor_Span;"
    )
    .unwrap();
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_Span noor_span_new(long long start, long long len) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(start < 0LL || len < 0LL || (unsigned long long)start > 0xFFFFFFFFULL || (unsigned long long)len > 0xFFFFFFFFULL)) noor_panic(\"invalid span\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return (noor_Span){{ (unsigned int)start, (unsigned int)len }};"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_span_eq(noor_Span a, noor_Span b) {{ return a.start == b.start && a.len == b.len; }}"
    )
    .unwrap();
    if has_string {
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_String noor_str_slice(const noor_String *s, noor_Span sp) {{"
        )
        .unwrap();
        writeln!(
            out,
            "    unsigned long long s_len = (unsigned long long)noor_str_len(s);"
        )
        .unwrap();
        writeln!(
            out,
            "    unsigned long long end = (unsigned long long)sp.start + (unsigned long long)sp.len;"
        )
        .unwrap();
        writeln!(
            out,
            "    if (NOOR_UNLIKELY(end > s_len)) noor_panic(\"span out of bounds\");"
        )
        .unwrap();
        writeln!(
            out,
            "    return noor_str_from_bytes(noor_str_ptr(s) + sp.start, (noor_usize)sp.len);"
        )
        .unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn emit_arena_runtime(out: &mut String, has_string: bool) {
    writeln!(out, "typedef struct {{ char *data; noor_usize used; noor_usize cap; }} noor_ArenaChunk;").unwrap();
    writeln!(out, "typedef struct {{ unsigned long long gen; noor_ArenaChunk *chunks; noor_usize num_chunks; noor_usize cap_chunks; char *str_buf; noor_usize str_used; noor_usize str_cap; }} noor_ArenaState;").unwrap();
    writeln!(out, "typedef struct {{ noor_ArenaState *state; }} noor_Arena;").unwrap();
    writeln!(out, "static unsigned long long __noor_arena_next_gen = 1ULL;").unwrap();
    writeln!(out, "NOOR_UNUSED static inline noor_Arena noor_arena_new(void) {{").unwrap();
    writeln!(out, "    noor_ArenaState *st = (noor_ArenaState *)malloc(sizeof(noor_ArenaState));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!st)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    st->gen = __atomic_fetch_add(&__noor_arena_next_gen, 1ULL, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "    st->chunks = 0; st->num_chunks = 0; st->cap_chunks = 0;").unwrap();
    writeln!(out, "    st->str_buf = 0; st->str_used = 0; st->str_cap = 0;").unwrap();
    writeln!(out, "    return (noor_Arena){{ st }};").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_arena(noor_Arena *a) {{").unwrap();
    writeln!(out, "    noor_ArenaState *st = a->state;").unwrap();
    writeln!(out, "    if (!st) return;").unwrap();
    writeln!(out, "    for (noor_usize i = 0; i < st->num_chunks; i++) free(st->chunks[i].data);").unwrap();
    writeln!(out, "    free(st->chunks);").unwrap();
    writeln!(out, "    free(st->str_buf);").unwrap();
    writeln!(out, "    st->gen = 0ULL;").unwrap();
    writeln!(out, "    free(st);").unwrap();
    writeln!(out, "    a->state = 0;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline long long noor_arena_bytes_used(noor_Arena a) {{").unwrap();
    writeln!(out, "    noor_ArenaState *st = a.state;").unwrap();
    writeln!(out, "    noor_usize total = st->str_used;").unwrap();
    writeln!(out, "    for (noor_usize i = 0; i < st->num_chunks; i++) total += st->chunks[i].used;").unwrap();
    writeln!(out, "    return (long long)total;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline char *noor_arena_alloc_raw(noor_Arena a, noor_usize size, noor_usize align, unsigned long long *out_gen, unsigned int *out_chunk, unsigned int *out_off) {{").unwrap();
    writeln!(out, "    noor_ArenaState *st = a.state;").unwrap();
    writeln!(out, "    if (st->num_chunks > 0) {{").unwrap();
    writeln!(out, "        noor_ArenaChunk *cur = &st->chunks[st->num_chunks - 1];").unwrap();
    writeln!(out, "        noor_usize off = (cur->used + align - 1) & ~(align - 1);").unwrap();
    writeln!(out, "        if (off + size <= cur->cap) {{").unwrap();
    writeln!(out, "            cur->used = off + size;").unwrap();
    writeln!(out, "            *out_gen = st->gen; *out_chunk = (unsigned int)(st->num_chunks - 1); *out_off = (unsigned int)off;").unwrap();
    writeln!(out, "            return cur->data + off;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    noor_usize slab_cap = (st->num_chunks == 0) ? 4096 : (st->chunks[st->num_chunks - 1].cap * 2);").unwrap();
    writeln!(out, "    if (slab_cap > 1048576) slab_cap = 1048576;").unwrap();
    writeln!(out, "    if (size > slab_cap) slab_cap = size;").unwrap();
    writeln!(out, "    if (st->num_chunks == st->cap_chunks) {{").unwrap();
    writeln!(out, "        noor_usize nc = (st->cap_chunks == 0) ? 4 : (st->cap_chunks * 2);").unwrap();
    writeln!(out, "        noor_ArenaChunk *arr = (noor_ArenaChunk *)realloc(st->chunks, nc * sizeof(noor_ArenaChunk));").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!arr)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        st->chunks = arr; st->cap_chunks = nc;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    char *buf = (char *)malloc(slab_cap);").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    noor_usize idx = st->num_chunks++;").unwrap();
    writeln!(out, "    st->chunks[idx] = (noor_ArenaChunk){{ buf, size, slab_cap }};").unwrap();
    writeln!(out, "    *out_gen = st->gen; *out_chunk = (unsigned int)idx; *out_off = 0U;").unwrap();
    writeln!(out, "    return buf;").unwrap();
    writeln!(out, "}}").unwrap();
    if has_string {
        writeln!(out, "NOOR_UNUSED static inline noor_Span noor_arena_alloc_str(noor_Arena a, const noor_String *s) {{").unwrap();
        writeln!(out, "    noor_ArenaState *st = a.state;").unwrap();
        writeln!(out, "    unsigned long long len = (unsigned long long)noor_str_len(s);").unwrap();
        writeln!(out, "    unsigned long long start = (unsigned long long)st->str_used;").unwrap();
        writeln!(out, "    if (NOOR_UNLIKELY(start + len > 0xFFFFFFFFULL)) noor_panic(\"arena string buffer overflow\");").unwrap();
        writeln!(out, "    if (st->str_used + (noor_usize)len > st->str_cap) {{").unwrap();
        writeln!(out, "        noor_usize nc = (st->str_cap == 0) ? 256 : st->str_cap;").unwrap();
        writeln!(out, "        while (nc < st->str_used + (noor_usize)len) nc *= 2;").unwrap();
        writeln!(out, "        char *nb = (char *)realloc(st->str_buf, nc);").unwrap();
        writeln!(out, "        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");").unwrap();
        writeln!(out, "        st->str_buf = nb; st->str_cap = nc;").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    if (len > 0ULL) memcpy(st->str_buf + st->str_used, noor_str_ptr(s), (noor_usize)len);").unwrap();
        writeln!(out, "    st->str_used += (noor_usize)len;").unwrap();
        writeln!(out, "    return (noor_Span){{ (unsigned int)start, (unsigned int)len }};").unwrap();
        writeln!(out, "}}").unwrap();
        writeln!(out, "NOOR_UNUSED static inline noor_String noor_arena_slice(noor_Arena a, noor_Span sp) {{").unwrap();
        writeln!(out, "    noor_ArenaState *st = a.state;").unwrap();
        writeln!(out, "    unsigned long long end = (unsigned long long)sp.start + (unsigned long long)sp.len;").unwrap();
        writeln!(out, "    if (NOOR_UNLIKELY(end > (unsigned long long)st->str_used)) noor_panic(\"span out of bounds\");").unwrap();
        writeln!(out, "    return noor_str_from_bytes(st->str_buf + sp.start, (noor_usize)sp.len);").unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn emit_arena_ref_helpers(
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



fn uses_string(program: &IrProgram) -> bool {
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
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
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
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => ty_has_str(*elem_ty) || expr_has_str(iter) || stmts_have_str(body),
            IrStmt::Scope(body) => stmts_have_str(body),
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
}

fn collect_used_clones(program: &IrProgram) -> HashSet<Type> {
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
            | IrExprKind::Println { arg: base }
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
            IrExprKind::ListPop { list, .. } => scan_expr(list, program, set),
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
                IrStmt::Scope(body) => {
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
    for f in &program.functions {
        scan_stmts(&f.body, program, &mut set);
    }
    set
}

fn is_handle_niche_option(e: &MonoEnumDef) -> Option<Type> {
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

fn emit_option_none_c(opt_eid: EnumId, program: &IrProgram) -> String {
    let e = &program.enums[opt_eid.0];
    let opt_c = &e.c_name;
    if is_handle_niche_option(e).is_some() {
        format!("((noor_{opt_c}){{ .idx = 0U, .gen = 0U }})")
    } else {
        format!("((noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }})")
    }
}

fn emit_option_some_c(opt_eid: EnumId, val_c: &str, program: &IrProgram) -> String {
    let e = &program.enums[opt_eid.0];
    let opt_c = &e.c_name;
    if let Some(handle_ty) = is_handle_niche_option(e) {
        let h_c_ty = c_type(handle_ty, program);
        format!(
            "(__extension__ ({{ {h_c_ty} __nh = ({val_c}); ((noor_{opt_c}){{ .idx = __nh.idx, .gen = __nh.gen }}); }}))"
        )
    } else {
        format!(
            "((noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = {val_c} }} }} }})"
        )
    }
}

fn emit_enum_def(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    if is_handle_niche_option(e).is_some() {
        // Niche optimization: generation 0 marks `None`, keeping `Option<Handle<T>>` 8 bytes.
        writeln!(out, "struct noor_{} {{", e.c_name).unwrap();
        writeln!(out, "    unsigned int idx;").unwrap();
        writeln!(out, "    unsigned int gen;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
        return;
    }

    writeln!(out, "typedef enum {{").unwrap();
    for (idx, v) in e.variants.iter().enumerate() {
        let comma = if idx + 1 < e.variants.len() { "," } else { "" };
        writeln!(out, "    noor_{}_Tag_{} = {idx}{comma}", e.c_name, v.name).unwrap();
    }
    writeln!(out, "}} noor_{}_Tag;", e.c_name).unwrap();
    writeln!(out).unwrap();

    let has_payload = e.variants.iter().any(|v| !v.fields.is_empty());
    writeln!(out, "struct noor_{} {{", e.c_name).unwrap();
    writeln!(out, "    noor_{}_Tag tag;", e.c_name).unwrap();
    if has_payload {
        writeln!(out, "    union {{").unwrap();
        for v in &e.variants {
            if v.fields.is_empty() {
                continue;
            }
            writeln!(out, "        struct {{").unwrap();
            for (i, &fty) in v.fields.iter().enumerate() {
                let c_ty = c_type(fty, program);
                writeln!(out, "            {c_ty} f{i};").unwrap();
            }
            writeln!(out, "        }} v_{};", v.name).unwrap();
        }
        writeln!(out, "    }} payload;").unwrap();
    }
    writeln!(out, "}};").unwrap();
    writeln!(out).unwrap();
}

fn drop_fn_name(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::String => "noor_drop_String".to_string(),
        Type::Arena => "noor_drop_arena".to_string(),
        Type::File => "noor_drop_File".to_string(),
        Type::Struct(sid) => format!("noor_drop_{}", program.structs[sid.0].c_name),
        Type::Enum(eid) => format!("noor_drop_{}", program.enums[eid.0].c_name),
        Type::List(lid) => format!("noor_drop_{}", program.lists[lid.0].c_name),
        Type::Map(mid) => format!("noor_drop_{}", program.maps[mid.0].c_name),
        Type::Pool(pid) => format!("noor_drop_{}", program.pools[pid.0].c_name),
        Type::Shared(sid) => format!("noor_drop_{}", program.shares[sid.0].c_name),
        Type::Weak(wid) => format!("noor_drop_{}", program.weaks[wid.0].c_name),
        Type::Mutex(mid) => format!("noor_drop_{}", program.mutexes[mid.0].c_name),
        Type::RwLock(rid) => format!("noor_drop_{}", program.rwlocks[rid.0].c_name),
        Type::Thread(tid) => format!("noor_drop_{}", program.threads[tid.0].c_name),
        Type::Channel(cid) => format!("noor_drop_{}", program.channels[cid.0].c_name),
        Type::Sender(sid) => format!("noor_drop_{}", program.senders[sid.0].c_name),
        Type::Receiver(rid) => format!("noor_drop_{}", program.receivers[rid.0].c_name),
        _ => unreachable!("type does not have a drop helper"),
    }
}

fn clone_fn_name(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::String => "noor_clone_String".to_string(),
        Type::Struct(sid) => format!("noor_clone_{}", program.structs[sid.0].c_name),
        Type::Enum(eid) => format!("noor_clone_{}", program.enums[eid.0].c_name),
        Type::List(lid) => format!("noor_clone_{}", program.lists[lid.0].c_name),
        Type::Map(mid) => format!("noor_clone_{}", program.maps[mid.0].c_name),
        Type::Pool(pid) => format!("noor_clone_{}", program.pools[pid.0].c_name),
        Type::Shared(sid) => format!("noor_clone_{}", program.shares[sid.0].c_name),
        Type::Weak(wid) => format!("noor_clone_{}", program.weaks[wid.0].c_name),
        Type::Channel(cid) => format!("noor_clone_{}", program.channels[cid.0].c_name),
        Type::Sender(sid) => format!("noor_clone_{}", program.senders[sid.0].c_name),
        Type::Receiver(rid) => format!("noor_clone_{}", program.receivers[rid.0].c_name),
        _ => unreachable!("type does not have a clone helper"),
    }
}

fn type_needs_drop(ty: Type, program: &IrProgram) -> bool {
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
        Type::Struct(sid) => program.structs[sid.0].needs_drop,
        Type::Enum(eid) => program.enums[eid.0].needs_drop,
        _ => false,
    }
}

fn type_needs_clone_helper(ty: Type) -> bool {
    matches!(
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
    )
}

fn emit_struct_drop_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        s.c_name
    )
    .unwrap();
    if let Some(custom) = &s.drop_fn {
        writeln!(out, "    {custom}(v);").unwrap();
    } else if !s.fields.iter().any(|f| type_needs_drop(f.ty, program)) {
        writeln!(out, "    (void)v;").unwrap();
    }
    for f in s.fields.iter().rev() {
        if type_needs_drop(f.ty, program) {
            let helper = drop_fn_name(f.ty, program);
            writeln!(out, "    {helper}(&v->noor_{});", f.name).unwrap();
        }
    }
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_enum_drop_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    if is_handle_niche_option(e).is_some() {
        return;
    }
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        e.c_name
    )
    .unwrap();
    if let Some(custom) = &e.drop_fn {
        writeln!(out, "    {custom}(v);").unwrap();
    }
    let droppable_variants: Vec<_> = e
        .variants
        .iter()
        .filter(|v| v.fields.iter().any(|&t| type_needs_drop(t, program)))
        .collect();
    if droppable_variants.is_empty() {
        if e.drop_fn.is_none() {
            writeln!(out, "    (void)v;").unwrap();
        }
    } else {
        for (idx, v) in droppable_variants.iter().enumerate() {
            let head = if idx == 0 { "if" } else { "} else if" };
            writeln!(
                out,
                "    {head} (v->tag == noor_{}_Tag_{}) {{",
                e.c_name, v.name
            )
            .unwrap();
            for (fi, &fty) in v.fields.iter().enumerate().rev() {
                if type_needs_drop(fty, program) {
                    let helper = drop_fn_name(fty, program);
                    writeln!(out, "        {helper}(&v->payload.v_{}.f{fi});", v.name).unwrap();
                }
            }
        }
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_list_drop_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        l.c_name
    )
    .unwrap();
    if type_needs_drop(l.elem_ty, program) {
        let helper = drop_fn_name(l.elem_ty, program);
        writeln!(out, "    for (long long i = v->len - 1LL; i >= 0LL; i--) {{").unwrap();
        writeln!(out, "        {helper}(&v->data[i]);").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "    free(v->data);").unwrap();
    writeln!(out, "    v->data = 0;").unwrap();
    writeln!(out, "    v->len = 0;").unwrap();
    writeln!(out, "    v->cap = 0;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_struct_clone_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    writeln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        s.c_name
    )
    .unwrap();
    for f in &s.fields {
        if type_needs_clone_helper(f.ty) {
            let helper = clone_fn_name(f.ty, program);
            writeln!(out, "    v.noor_{0} = {helper}(v.noor_{0});", f.name).unwrap();
        }
    }
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_enum_clone_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    writeln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        e.c_name
    )
    .unwrap();
    if is_handle_niche_option(e).is_some() {
        writeln!(out, "    return v;").unwrap();
        writeln!(out, "}}").unwrap();
        writeln!(out).unwrap();
        return;
    }
    let clone_variants: Vec<_> = e
        .variants
        .iter()
        .filter(|v| v.fields.iter().any(|&t| type_needs_clone_helper(t)))
        .collect();
    if !clone_variants.is_empty() {
        for (idx, v) in clone_variants.iter().enumerate() {
            let head = if idx == 0 { "if" } else { "} else if" };
            writeln!(
                out,
                "    {head} (v.tag == noor_{}_Tag_{}) {{",
                e.c_name, v.name
            )
            .unwrap();
            for (fi, &fty) in v.fields.iter().enumerate() {
                if type_needs_clone_helper(fty) {
                    let helper = clone_fn_name(fty, program);
                    writeln!(
                        out,
                        "        v.payload.v_{0}.f{fi} = {helper}(v.payload.v_{0}.f{fi});",
                        v.name
                    )
                    .unwrap();
                }
            }
        }
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_list_clone_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    let elem_c = c_type(l.elem_ty, program);
    writeln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        l.c_name
    )
    .unwrap();
    writeln!(out, "    noor_{} out = {{ 0, v.len, v.len }};", l.c_name).unwrap();
    writeln!(out, "    if (v.len > 0LL) {{").unwrap();
    writeln!(
        out,
        "        out.data = ({elem_c} *)malloc((noor_usize)v.len * sizeof({elem_c}));"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!out.data)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    if type_needs_clone_helper(l.elem_ty) {
        let helper = clone_fn_name(l.elem_ty, program);
        writeln!(out, "        for (long long i = 0LL; i < v.len; i++) {{").unwrap();
        writeln!(out, "            out.data[i] = {helper}(v.data[i]);").unwrap();
        writeln!(out, "        }}").unwrap();
    } else {
        writeln!(
            out,
            "        memcpy(out.data, v.data, (noor_usize)v.len * sizeof({elem_c}));"
        )
        .unwrap();
    }
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return out;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn map_stores_hash(key_ty: Type) -> bool {
    matches!(key_ty, Type::String)
}

fn emit_map_drop_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{mc}(noor_{mc} *v) {{"
    )
    .unwrap();
    writeln!(out, "    if (!v->slots) return;").unwrap();
    let drop_k = type_needs_drop(m.key_ty, program);
    let drop_v = type_needs_drop(m.val_ty, program);
    if drop_k || drop_v {
        writeln!(out, "    for (long long i = 0LL; i < v->cap; i++) {{").unwrap();
        writeln!(out, "        if (v->dists[i] != 0U) {{").unwrap();
        if drop_k {
            let hk = drop_fn_name(m.key_ty, program);
            writeln!(out, "            {hk}(&v->slots[i].key);").unwrap();
        }
        if drop_v {
            let hv = drop_fn_name(m.val_ty, program);
            writeln!(out, "            {hv}(&v->slots[i].val);").unwrap();
        }
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "    free(v->slots);").unwrap();
    writeln!(out, "    free(v->dists);").unwrap();
    writeln!(out, "    v->slots = 0; v->dists = 0; v->len = 0LL; v->cap = 0LL;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_map_clone_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    let stores_hash = map_stores_hash(m.key_ty);
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{mc} noor_clone_{mc}(noor_{mc} v) {{"
    )
    .unwrap();
    writeln!(out, "    noor_{mc} out = {{ 0, 0, v.len, v.cap }};").unwrap();
    writeln!(out, "    if (v.cap > 0LL) {{").unwrap();
    writeln!(
        out,
        "        out.slots = (noor_{mc}_Slot *)malloc((noor_usize)v.cap * sizeof(noor_{mc}_Slot));"
    )
    .unwrap();
    writeln!(
        out,
        "        out.dists = (unsigned char *)malloc((noor_usize)v.cap);"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!out.slots || !out.dists)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(
        out,
        "        memcpy(out.dists, v.dists, (noor_usize)v.cap);"
    )
    .unwrap();
    if !type_needs_clone_helper(m.key_ty) && !type_needs_clone_helper(m.val_ty) {
        writeln!(
            out,
            "        memcpy(out.slots, v.slots, (noor_usize)v.cap * sizeof(noor_{mc}_Slot));"
        )
        .unwrap();
    } else {
        writeln!(out, "        for (long long i = 0LL; i < v.cap; i++) {{").unwrap();
        writeln!(out, "            if (v.dists[i] != 0U) {{").unwrap();
        if stores_hash {
            writeln!(out, "                out.slots[i].hash = v.slots[i].hash;").unwrap();
        }
        if type_needs_clone_helper(m.key_ty) {
            let ck = clone_fn_name(m.key_ty, program);
            writeln!(out, "                out.slots[i].key = {ck}(v.slots[i].key);").unwrap();
        } else {
            writeln!(out, "                out.slots[i].key = v.slots[i].key;").unwrap();
        }
        if type_needs_clone_helper(m.val_ty) {
            let cv = clone_fn_name(m.val_ty, program);
            writeln!(out, "                out.slots[i].val = {cv}(v.slots[i].val);").unwrap();
        } else {
            writeln!(out, "                out.slots[i].val = v.slots[i].val;").unwrap();
        }
        writeln!(out, "            }}").unwrap();
        writeln!(out, "        }}").unwrap();
    }
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return out;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_pool_drop_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{pc}(noor_{pc} *p) {{"
    )
    .unwrap();
    if type_needs_drop(p.elem_ty, program) {
        let h = drop_fn_name(p.elem_ty, program);
        writeln!(out, "    for (long long i = 0LL; i < p->len; i++) {{").unwrap();
        writeln!(out, "        {h}(&p->values[i]);").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "    free(p->slots);").unwrap();
    writeln!(out, "    free(p->values);").unwrap();
    writeln!(out, "    free(p->dense_to_slot);").unwrap();
    writeln!(
        out,
        "    p->slots = 0; p->values = 0; p->dense_to_slot = 0; p->len = 0LL; p->dense_cap = 0LL; p->slot_len = 0LL; p->slot_cap = 0LL; p->free_head = 0xFFFFFFFFU;"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_pool_clone_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    let elem_c = c_type(p.elem_ty, program);
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{pc} noor_clone_{pc}(noor_{pc} v) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    noor_{pc} out = {{ 0, 0, 0, v.len, v.len, v.slot_len, v.slot_len, v.free_head }};"
    )
    .unwrap();
    writeln!(out, "    if (v.slot_len > 0LL) {{").unwrap();
    writeln!(
        out,
        "        out.slots = (noor_{pc}_Slot *)malloc((noor_usize)v.slot_len * sizeof(noor_{pc}_Slot));"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!out.slots)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(
        out,
        "        memcpy(out.slots, v.slots, (noor_usize)v.slot_len * sizeof(noor_{pc}_Slot));"
    )
    .unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    if (v.len > 0LL) {{").unwrap();
    writeln!(
        out,
        "        out.values = ({elem_c} *)malloc((noor_usize)v.len * sizeof({elem_c}));"
    )
    .unwrap();
    writeln!(
        out,
        "        out.dense_to_slot = (unsigned int *)malloc((noor_usize)v.len * sizeof(unsigned int));"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!out.values || !out.dense_to_slot)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(
        out,
        "        memcpy(out.dense_to_slot, v.dense_to_slot, (noor_usize)v.len * sizeof(unsigned int));"
    )
    .unwrap();
    if type_needs_clone_helper(p.elem_ty) {
        let ch = clone_fn_name(p.elem_ty, program);
        writeln!(out, "        for (long long i = 0LL; i < v.len; i++) {{").unwrap();
        writeln!(out, "            out.values[i] = {ch}(v.values[i]);").unwrap();
        writeln!(out, "        }}").unwrap();
    } else {
        writeln!(
            out,
            "        memcpy(out.values, v.values, (noor_usize)v.len * sizeof({elem_c}));"
        )
        .unwrap();
    }
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return out;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_shared_drop_helper(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
    let sc = &s.c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{sc}(noor_{sc} *v) {{"
    )
    .unwrap();
    writeln!(out, "    if (!v || !v->ctrl) return;").unwrap();
    writeln!(out, "    noor_{sc}_Ctrl *c = v->ctrl;").unwrap();
    writeln!(out, "    v->ctrl = 0;").unwrap();
    writeln!(
        out,
        "    if (__atomic_fetch_sub(&c->strong, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{"
    )
    .unwrap();
    if type_needs_drop(s.elem_ty, program) {
        let h = drop_fn_name(s.elem_ty, program);
        writeln!(out, "        {h}(&c->val);").unwrap();
    }
    writeln!(
        out,
        "        if (__atomic_fetch_sub(&c->weak, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{"
    )
    .unwrap();
    writeln!(out, "            free(c);").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_weak_drop_helper(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
    let wc = &w.c_name;
    let sc = &program.shares[w.shared_id.0].c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{wc}(noor_{wc} *v) {{"
    )
    .unwrap();
    writeln!(out, "    if (!v || !v->ctrl) return;").unwrap();
    writeln!(out, "    noor_{sc}_Ctrl *c = v->ctrl;").unwrap();
    writeln!(out, "    v->ctrl = 0;").unwrap();
    writeln!(
        out,
        "    if (__atomic_fetch_sub(&c->weak, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{"
    )
    .unwrap();
    writeln!(out, "        free(c);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_shared_clone_helper(out: &mut String, s: &MonoSharedDef) {
    let sc = &s.c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{sc} noor_clone_{sc}(noor_{sc} v) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (v.ctrl) __atomic_fetch_add(&v.ctrl->strong, 1LL, __ATOMIC_RELAXED);"
    )
    .unwrap();
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_weak_clone_helper(out: &mut String, w: &MonoWeakDef, _program: &IrProgram) {
    let wc = &w.c_name;
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{wc} noor_clone_{wc}(noor_{wc} v) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (v.ctrl) __atomic_fetch_add(&v.ctrl->weak, 1LL, __ATOMIC_RELAXED);"
    )
    .unwrap();
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_mutex_drop_helper(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
    let mc = &m.c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{mc}(noor_{mc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->inner) return;").unwrap();
    writeln!(out, "    noor_{mc}_Inner *in = v->inner;").unwrap();
    writeln!(out, "    v->inner = 0;").unwrap();
    writeln!(out, "    pthread_mutex_destroy(&in->mtx);").unwrap();
    if type_needs_drop(m.elem_ty, program) {
        let h = drop_fn_name(m.elem_ty, program);
        writeln!(out, "    {h}(&in->val);").unwrap();
    }
    writeln!(out, "    free(in);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_rwlock_drop_helper(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
    let rc = &r.c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{rc}(noor_{rc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->inner) return;").unwrap();
    writeln!(out, "    noor_{rc}_Inner *in = v->inner;").unwrap();
    writeln!(out, "    v->inner = 0;").unwrap();
    writeln!(out, "    pthread_rwlock_destroy(&in->rw);").unwrap();
    if type_needs_drop(r.elem_ty, program) {
        let h = drop_fn_name(r.elem_ty, program);
        writeln!(out, "    {h}(&in->val);").unwrap();
    }
    writeln!(out, "    free(in);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_thread_drop_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
    let tc = &t.c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{tc}(noor_{tc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->state) return;").unwrap();
    writeln!(out, "    noor_{tc}_State *st = v->state;").unwrap();
    writeln!(out, "    v->state = 0;").unwrap();
    writeln!(out, "    if (!st->joined) {{").unwrap();
    writeln!(out, "        st->joined = 1;").unwrap();
    writeln!(out, "        pthread_join(st->tid, 0);").unwrap();
    if t.ret_ty != Type::Void && type_needs_drop(t.ret_ty, program) {
        let h = drop_fn_name(t.ret_ty, program);
        writeln!(out, "        if (st->has_ret) {h}(&st->ret);").unwrap();
    }
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    free(st);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_channel_free_and_drop_helper(out: &mut String, c: &MonoChannelDef, program: &IrProgram) {
    let cc = &c.c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_chan_free_{cc}(noor_{cc}_State *st) {{").unwrap();
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        writeln!(out, "    if (st->cap_limit > 0LL) {{").unwrap();
        writeln!(out, "        long long d = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "        long long e = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "        for (long long pos = d; pos < e; pos++) {{").unwrap();
        writeln!(out, "            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);").unwrap();
        writeln!(out, "            if (__atomic_load_n(&st->cells[slot].seq, __ATOMIC_RELAXED) == pos + 1LL) {{").unwrap();
        writeln!(out, "                {h}(&st->cells[slot].val);").unwrap();
        writeln!(out, "            }}").unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }} else {{").unwrap();
        writeln!(out, "        for (long long i = 0LL; i < st->len; i++) {{").unwrap();
        writeln!(out, "            long long idx = (st->head + i) % st->cap;").unwrap();
        writeln!(out, "            {h}(&st->buf[idx]);").unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    writeln!(out, "    free(st->cells);").unwrap();
    writeln!(out, "    free(st->buf);").unwrap();
    writeln!(out, "    pthread_cond_destroy(&st->not_empty);").unwrap();
    writeln!(out, "    pthread_cond_destroy(&st->not_full);").unwrap();
    writeln!(out, "    pthread_mutex_destroy(&st->mtx);").unwrap();
    writeln!(out, "    free(st);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{cc}(noor_{cc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->state) return;").unwrap();
    writeln!(out, "    noor_{cc}_State *st = v->state;").unwrap();
    writeln!(out, "    v->state = 0;").unwrap();
    writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "    st->refs -= 1LL;").unwrap();
    writeln!(out, "    long long rem = st->refs;").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "    if (rem == 0LL) noor_chan_free_{cc}(st);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_sender_drop_helper(out: &mut String, s: &MonoSenderDef, program: &IrProgram) {
    let sc = &s.c_name;
    let cc = &program.channels[s.channel_id.0].c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{sc}(noor_{sc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->state) return;").unwrap();
    writeln!(out, "    noor_{cc}_State *st = v->state;").unwrap();
    writeln!(out, "    v->state = 0;").unwrap();
    writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "    st->sender_count -= 1LL;").unwrap();
    writeln!(out, "    if (st->sender_count <= 0LL) {{").unwrap();
    writeln!(out, "        st->closed = 1;").unwrap();
    writeln!(out, "        __atomic_store_n(&st->closed_flag, 1, __ATOMIC_RELEASE);").unwrap();
    writeln!(out, "        pthread_cond_broadcast(&st->not_empty);").unwrap();
    writeln!(out, "        pthread_cond_broadcast(&st->not_full);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    st->refs -= 1LL;").unwrap();
    writeln!(out, "    long long rem = st->refs;").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "    if (rem == 0LL) noor_chan_free_{cc}(st);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_receiver_drop_helper(out: &mut String, r: &MonoReceiverDef, program: &IrProgram) {
    let rc = &r.c_name;
    let cc = &program.channels[r.channel_id.0].c_name;
    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{rc}(noor_{rc} *v) {{").unwrap();
    writeln!(out, "    if (!v || !v->state) return;").unwrap();
    writeln!(out, "    noor_{cc}_State *st = v->state;").unwrap();
    writeln!(out, "    v->state = 0;").unwrap();
    writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "    st->refs -= 1LL;").unwrap();
    writeln!(out, "    long long rem = st->refs;").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "    if (rem == 0LL) noor_chan_free_{cc}(st);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_channel_clone_helper(out: &mut String, c: &MonoChannelDef) {
    let cc = &c.c_name;
    writeln!(out, "NOOR_UNUSED static inline noor_{cc} noor_clone_{cc}(noor_{cc} v) {{").unwrap();
    writeln!(out, "    if (v.state) {{").unwrap();
    writeln!(out, "        pthread_mutex_lock(&v.state->mtx);").unwrap();
    writeln!(out, "        v.state->refs += 1LL;").unwrap();
    writeln!(out, "        pthread_mutex_unlock(&v.state->mtx);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_sender_clone_helper(out: &mut String, s: &MonoSenderDef) {
    let sc = &s.c_name;
    writeln!(out, "NOOR_UNUSED static inline noor_{sc} noor_clone_{sc}(noor_{sc} v) {{").unwrap();
    writeln!(out, "    if (v.state) {{").unwrap();
    writeln!(out, "        pthread_mutex_lock(&v.state->mtx);").unwrap();
    writeln!(out, "        v.state->refs += 1LL;").unwrap();
    writeln!(out, "        v.state->sender_count += 1LL;").unwrap();
    writeln!(out, "        pthread_mutex_unlock(&v.state->mtx);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_receiver_clone_helper(out: &mut String, r: &MonoReceiverDef) {
    let rc = &r.c_name;
    writeln!(out, "NOOR_UNUSED static inline noor_{rc} noor_clone_{rc}(noor_{rc} v) {{").unwrap();
    writeln!(out, "    if (v.state) {{").unwrap();
    writeln!(out, "        pthread_mutex_lock(&v.state->mtx);").unwrap();
    writeln!(out, "        v.state->refs += 1LL;").unwrap();
    writeln!(out, "        pthread_mutex_unlock(&v.state->mtx);").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return v;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_list_runtime_helpers(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    let elem_c = c_type(l.elem_ty, program);
    let lc = &l.c_name;

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{lc} noor_list_new_{lc}(void) {{ return (noor_{lc}){{ 0, 0, 0 }}; }}"
    )
    .unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_list_push_{lc}(noor_{lc} *l, {elem_c} item) {{"
    )
    .unwrap();
    writeln!(out, "    if (l->len == l->cap) {{").unwrap();
    writeln!(
        out,
        "        long long new_cap = (l->cap == 0LL) ? 4LL : (l->cap * 2LL);"
    )
    .unwrap();
    writeln!(
        out,
        "        {elem_c} *np = ({elem_c} *)realloc(l->data, (noor_usize)new_cap * sizeof({elem_c}));"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!np)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "        l->data = np;").unwrap();
    writeln!(out, "        l->cap = new_cap;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    l->data[l->len++] = item;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline {elem_c} *noor_list_at_{lc}(const noor_{lc} *l, long long idx) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY((unsigned long long)idx >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");"
    )
    .unwrap();
    writeln!(out, "    return ({elem_c} *)&l->data[idx];").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_list_swap_{lc}(noor_{lc} *l, long long i, long long j) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY((unsigned long long)i >= (unsigned long long)l->len || (unsigned long long)j >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");"
    )
    .unwrap();
    writeln!(out, "    {elem_c} tmp = l->data[i];").unwrap();
    writeln!(out, "    l->data[i] = l->data[j];").unwrap();
    writeln!(out, "    l->data[j] = tmp;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_list_with_pair_mut_{lc}(noor_{lc} *l, long long i, long long j, void *__env, void (*__cb)(void *, {elem_c} *, {elem_c} *)) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY((unsigned long long)i >= (unsigned long long)l->len || (unsigned long long)j >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(i == j)) noor_panic(\"with_pair_mut indices must be distinct\");"
    )
    .unwrap();
    writeln!(out, "    __cb(__env, &l->data[i], &l->data[j]);").unwrap();
    writeln!(out, "}}").unwrap();

    // Emit pop helper if Option<Elem> was instantiated.
    let pop_opt: Option<EnumId> = find_list_pop_enum(l.id, program);
    if let Some(opt_eid) = pop_opt {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "l->data[l->len]", program);
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_{opt_c} noor_list_pop_{lc}(noor_{lc} *l) {{"
        )
        .unwrap();
        writeln!(out, "    if (l->len == 0LL) {{").unwrap();
        writeln!(out, "        return {none_c};").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    l->len--;").unwrap();
        writeln!(out, "    return {some_c};").unwrap();
        writeln!(out, "}}").unwrap();
    }

    writeln!(out).unwrap();
}

fn emit_map_runtime_helpers(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    let key_c = c_type(m.key_ty, program);
    let val_c = c_type(m.val_ty, program);
    let drop_k = type_needs_drop(m.key_ty, program);
    let drop_v = type_needs_drop(m.val_ty, program);
    let stores_hash = map_stores_hash(m.key_ty);

    writeln!(
        out,
        "NOOR_UNUSED static inline unsigned long long noor_map_hash_{mc}(const {key_c} *k) {{"
    )
    .unwrap();
    match m.key_ty {
        Type::Int => {
            writeln!(
                out,
                "    unsigned long long x = (unsigned long long)(*k) * 11400714819323198485ULL;"
            )
            .unwrap();
            writeln!(out, "    return x ^ (x >> 29);").unwrap();
        }
        Type::Bool => {
            writeln!(
                out,
                "    return (*k) ? 0x9e3779b97f4a7c15ULL : 0xbf58476d1ce4e5b9ULL;"
            )
            .unwrap();
        }
        Type::String => {
            writeln!(out, "    unsigned long long h = 14695981039346656037ULL;").unwrap();
            writeln!(out, "    const char *p = noor_str_ptr(k);").unwrap();
            writeln!(out, "    long long n = noor_str_len(k);").unwrap();
            writeln!(out, "    for (long long i = 0LL; i < n; i++) {{").unwrap();
            writeln!(out, "        h ^= (unsigned long long)(unsigned char)p[i];").unwrap();
            writeln!(out, "        h *= 1099511628211ULL;").unwrap();
            writeln!(out, "    }}").unwrap();
            writeln!(out, "    h ^= h >> 33; h *= 0xff51afd7ed558ccdULL; h ^= h >> 33;").unwrap();
            writeln!(out, "    return h;").unwrap();
        }
        Type::Span => {
            writeln!(
                out,
                "    unsigned long long x = ((((unsigned long long)k->start) << 32) | (unsigned long long)k->len) * 11400714819323198485ULL;"
            )
            .unwrap();
            writeln!(out, "    return x ^ (x >> 29);").unwrap();
        }
        Type::ArenaRef(_) => {
            writeln!(
                out,
                "    unsigned long long x = (k->gen ^ ((((unsigned long long)k->chunk) << 32) | (unsigned long long)k->off)) * 11400714819323198485ULL;"
            )
            .unwrap();
            writeln!(out, "    return x ^ (x >> 29);").unwrap();
        }
        Type::Handle(_) => {
            writeln!(
                out,
                "    unsigned long long x = ((((unsigned long long)k->idx) << 32) | (unsigned long long)k->gen) * 11400714819323198485ULL;"
            )
            .unwrap();
            writeln!(out, "    return x ^ (x >> 29);").unwrap();
        }
        _ => unreachable!("hashable key check rejects non-hashable types"),
    }
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_map_eq_{mc}(const {key_c} *a, const {key_c} *b) {{"
    )
    .unwrap();
    match m.key_ty {
        Type::Int | Type::Bool => writeln!(out, "    return *a == *b;").unwrap(),
        Type::String => writeln!(out, "    return noor_str_eq(*a, *b);").unwrap(),
        Type::Span => writeln!(out, "    return noor_span_eq(*a, *b);").unwrap(),
        Type::ArenaRef(_) => {
            writeln!(
                out,
                "    return a->gen == b->gen && a->chunk == b->chunk && a->off == b->off;"
            )
            .unwrap();
        }
        Type::Handle(_) => {
            writeln!(out, "    return a->idx == b->idx && a->gen == b->gen;").unwrap();
        }
        _ => unreachable!(),
    }
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{mc} noor_map_new_{mc}(void) {{ return (noor_{mc}){{ 0, 0, 0LL, 0LL }}; }}"
    )
    .unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_map_grow_{mc}(noor_{mc} *m) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    long long old_cap = m->cap; noor_{mc}_Slot *old = m->slots; unsigned char *old_d = m->dists;"
    )
    .unwrap();
    writeln!(
        out,
        "    long long new_cap = (old_cap == 0LL) ? 16LL : (old_cap * 2LL);"
    )
    .unwrap();
    writeln!(out, "    while (1) {{").unwrap();
    writeln!(
        out,
        "        noor_{mc}_Slot *ns = (noor_{mc}_Slot *)malloc((noor_usize)new_cap * sizeof(noor_{mc}_Slot));"
    )
    .unwrap();
    writeln!(
        out,
        "        unsigned char *nd = (unsigned char *)malloc((noor_usize)new_cap);"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!ns || !nd)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "        memset(nd, 0, (noor_usize)new_cap);").unwrap();
    writeln!(
        out,
        "        unsigned long long mask = (unsigned long long)(new_cap - 1LL);"
    )
    .unwrap();
    writeln!(out, "        _Bool overflow = 0;").unwrap();
    writeln!(out, "        for (long long i = 0LL; i < old_cap; i++) {{").unwrap();
    writeln!(out, "            if (old_d[i] == 0U) continue;").unwrap();
    if stores_hash {
        writeln!(
            out,
            "            unsigned long long h = old[i].hash; unsigned int d = 1U; {key_c} ck = old[i].key; {val_c} cv = old[i].val;"
        )
        .unwrap();
    } else {
        writeln!(
            out,
            "            unsigned long long h = noor_map_hash_{mc}(&old[i].key); unsigned int d = 1U; {key_c} ck = old[i].key; {val_c} cv = old[i].val;"
        )
        .unwrap();
    }
    writeln!(out, "            unsigned long long idx = h & mask;").unwrap();
    writeln!(out, "            while (1) {{").unwrap();
    writeln!(out, "                if (nd[idx] == 0U) {{").unwrap();
    if stores_hash {
        writeln!(out, "                    ns[idx].hash = h;").unwrap();
    }
    writeln!(
        out,
        "                    nd[idx] = (unsigned char)d; ns[idx].key = ck; ns[idx].val = cv; break;"
    )
    .unwrap();
    writeln!(out, "                }}").unwrap();
    writeln!(out, "                if (nd[idx] < d) {{").unwrap();
    if stores_hash {
        writeln!(out, "                    unsigned long long th = ns[idx].hash; ns[idx].hash = h; h = th;").unwrap();
    }
    writeln!(
        out,
        "                    unsigned int td = nd[idx]; {key_c} tk = ns[idx].key; {val_c} tv = ns[idx].val;"
    )
    .unwrap();
    writeln!(
        out,
        "                    nd[idx] = (unsigned char)d; ns[idx].key = ck; ns[idx].val = cv;"
    )
    .unwrap();
    writeln!(out, "                    d = td; ck = tk; cv = tv;").unwrap();
    writeln!(out, "                }}").unwrap();
    writeln!(out, "                idx = (idx + 1ULL) & mask; d++;").unwrap();
    writeln!(out, "                if (NOOR_UNLIKELY(d >= 254U)) {{ overflow = 1; break; }}").unwrap();
    writeln!(out, "            }}").unwrap();
    writeln!(out, "            if (overflow) break;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        if (!overflow) {{ free(old); free(old_d); m->slots = ns; m->dists = nd; m->cap = new_cap; return; }}").unwrap();
    writeln!(out, "        free(ns); free(nd); new_cap *= 2LL;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_map_find_{mc}(const noor_{mc} *m, const {key_c} *key) {{"
    )
    .unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(m->len == 0LL)) return -1LL;").unwrap();
    writeln!(
        out,
        "    unsigned long long h = noor_map_hash_{mc}(key); unsigned long long mask = (unsigned long long)(m->cap - 1LL);"
    )
    .unwrap();
    writeln!(
        out,
        "    unsigned long long idx = h & mask; unsigned int d = 1U;"
    )
    .unwrap();
    writeln!(out, "    const unsigned char *dists = m->dists;").unwrap();
    writeln!(out, "    const noor_{mc}_Slot *slots = m->slots;").unwrap();
    writeln!(out, "    while (1) {{").unwrap();
    writeln!(out, "        unsigned char sd = dists[idx];").unwrap();
    writeln!(out, "        if (sd == 0U || sd < d) return -1LL;").unwrap();
    let hash_cond = if stores_hash { "slots[idx].hash == h && " } else { "" };
    writeln!(
        out,
        "        if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, key)) return (long long)idx;"
    )
    .unwrap();
    writeln!(out, "        idx = (idx + 1ULL) & mask; d++;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_map_contains_{mc}(const noor_{mc} *m, {key_c} key) {{"
    )
    .unwrap();
    writeln!(out, "    return noor_map_find_{mc}(m, &key) >= 0LL;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_map_insert_{mc}(noor_{mc} *m, {key_c} key, {val_c} val) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(m->cap == 0LL || (m->len + 1LL) * 10LL > m->cap * 7LL)) noor_map_grow_{mc}(m);"
    )
    .unwrap();
    writeln!(out, "retry_insert:").unwrap();
    writeln!(
        out,
        "    ; unsigned long long h = noor_map_hash_{mc}(&key); unsigned long long mask = (unsigned long long)(m->cap - 1LL);"
    )
    .unwrap();
    writeln!(
        out,
        "    unsigned long long idx = h & mask; unsigned int d = 1U; {key_c} ck = key; {val_c} cv = val;"
    )
    .unwrap();
    writeln!(out, "    unsigned char *dists = m->dists; noor_{mc}_Slot *slots = m->slots;").unwrap();
    writeln!(out, "    while (1) {{").unwrap();
    writeln!(out, "        unsigned char sd = dists[idx];").unwrap();
    writeln!(out, "        if (sd == 0U) {{").unwrap();
    if stores_hash {
        writeln!(out, "            slots[idx].hash = h;").unwrap();
    }
    writeln!(
        out,
        "            dists[idx] = (unsigned char)d; slots[idx].key = ck; slots[idx].val = cv; m->len++; return;"
    )
    .unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(
        out,
        "        if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, &ck)) {{"
    )
    .unwrap();
    if drop_k {
        let hk = drop_fn_name(m.key_ty, program);
        writeln!(out, "            {hk}(&ck);").unwrap();
    }
    if drop_v {
        let hv = drop_fn_name(m.val_ty, program);
        writeln!(out, "            {hv}(&slots[idx].val);").unwrap();
    }
    writeln!(out, "            slots[idx].val = cv; return;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        if (sd < d) {{").unwrap();
    if stores_hash {
        writeln!(out, "            unsigned long long th = slots[idx].hash; slots[idx].hash = h; h = th;").unwrap();
    }
    writeln!(
        out,
        "            unsigned int td = sd; {key_c} tk = slots[idx].key; {val_c} tv = slots[idx].val;"
    )
    .unwrap();
    writeln!(
        out,
        "            dists[idx] = (unsigned char)d; slots[idx].key = ck; slots[idx].val = cv;"
    )
    .unwrap();
    writeln!(out, "            d = td; ck = tk; cv = tv;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        idx = (idx + 1ULL) & mask; d++;").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(d >= 254U)) {{ key = ck; val = cv; noor_map_grow_{mc}(m); goto retry_insert; }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_map_with_{mc}(const noor_{mc} *m, {key_c} key, void *__env, void (*__cb)(void *, {val_c})) {{"
    )
    .unwrap();
    writeln!(out, "    long long idx = noor_map_find_{mc}(m, &key);").unwrap();
    writeln!(
        out,
        "    if (idx >= 0LL) __cb(__env, m->slots[idx].val);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_map_with_mut_{mc}(noor_{mc} *m, {key_c} key, void *__env, void (*__cb)(void *, {val_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    long long idx = noor_map_find_{mc}(m, &key);").unwrap();
    writeln!(
        out,
        "    if (idx >= 0LL) __cb(__env, &m->slots[idx].val);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_map_upsert_{mc}(noor_{mc} *m, {key_c} key, {val_c} def_val, void *__env, void (*__cb)(void *, {val_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    if (NOOR_LIKELY(m->len > 0LL)) {{").unwrap();
    writeln!(out, "        unsigned long long h = noor_map_hash_{mc}(&key);").unwrap();
    writeln!(out, "        unsigned long long mask = (unsigned long long)(m->cap - 1LL);").unwrap();
    writeln!(out, "        unsigned long long idx = h & mask; unsigned int d = 1U;").unwrap();
    writeln!(out, "        const unsigned char *dists = m->dists; noor_{mc}_Slot *slots = m->slots;").unwrap();
    writeln!(out, "        while (1) {{").unwrap();
    writeln!(out, "            unsigned char sd = dists[idx];").unwrap();
    writeln!(out, "            if (sd == 0U || sd < d) break;").unwrap();
    writeln!(out, "            if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, &key)) {{").unwrap();
    if drop_k {
        let hk = drop_fn_name(m.key_ty, program);
        writeln!(out, "                {hk}(&key);").unwrap();
    }
    if drop_v {
        let hv = drop_fn_name(m.val_ty, program);
        writeln!(out, "                {hv}(&def_val);").unwrap();
    }
    writeln!(out, "                __cb(__env, &slots[idx].val); return;").unwrap();
    writeln!(out, "            }}").unwrap();
    writeln!(out, "            idx = (idx + 1ULL) & mask; d++;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    noor_map_insert_{mc}(m, key, def_val);").unwrap();
    writeln!(out, "}}").unwrap();

    if let Some(opt_eid) = find_map_remove_enum(m.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out_val", program);
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_{opt_c} noor_map_remove_{mc}(noor_{mc} *m, {key_c} key) {{"
        )
        .unwrap();
        writeln!(out, "    long long found = noor_map_find_{mc}(m, &key);").unwrap();
        writeln!(out, "    if (found < 0LL) return {none_c};").unwrap();
        writeln!(out, "    unsigned long long idx = (unsigned long long)found;").unwrap();
        writeln!(out, "    unsigned long long mask = (unsigned long long)(m->cap - 1LL);").unwrap();
        writeln!(out, "    {val_c} out_val = m->slots[idx].val;").unwrap();
        if drop_k {
            let hk = drop_fn_name(m.key_ty, program);
            writeln!(out, "    {hk}(&m->slots[idx].key);").unwrap();
        }
        writeln!(out, "    m->len--;").unwrap();
        writeln!(out, "    while (1) {{").unwrap();
        writeln!(out, "        unsigned long long next = (idx + 1ULL) & mask;").unwrap();
        writeln!(out, "        if (m->dists[next] <= 1U) {{ m->dists[idx] = 0U; break; }}").unwrap();
        writeln!(out, "        m->slots[idx] = m->slots[next]; m->dists[idx] = (unsigned char)(m->dists[next] - 1U); idx = next;").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    return {some_c};").unwrap();
        writeln!(out, "}}").unwrap();
    }

    writeln!(out).unwrap();
}

fn find_map_remove_enum(map_id: MapId, program: &IrProgram) -> Option<EnumId> {
    fn in_expr(expr: &IrExpr, map_id: MapId) -> Option<EnumId> {
        match &expr.kind {
            IrExprKind::MapRemove {
                map, option_enum, ..
            } => {
                if map.ty == Type::Map(map_id) {
                    return Some(*option_enum);
                }
                in_expr(map, map_id)
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base }
            | IrExprKind::MapLen { expr: base } => in_expr(base, map_id),
            IrExprKind::ListLit { items, .. } => items.iter().find_map(|i| in_expr(i, map_id)),
            IrExprKind::Index { base, index } => {
                in_expr(base, map_id).or_else(|| in_expr(index, map_id))
            }
            IrExprKind::StructLit { fields, .. } => {
                fields.iter().find_map(|f| in_expr(&f.value, map_id))
            }
            IrExprKind::EnumLit { fields, .. } => fields.iter().find_map(|f| in_expr(f, map_id)),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                in_expr(left, map_id).or_else(|| in_expr(right, map_id))
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                args.iter().find_map(|a| match a {
                    IrCallArg::Value { expr, .. } => in_expr(expr, map_id),
                    _ => None,
                })
            }
            IrExprKind::MapInsert { map, key, val } => in_expr(map, map_id)
                .or_else(|| in_expr(key, map_id))
                .or_else(|| in_expr(val, map_id)),
            IrExprKind::MapContains { map, key }
            | IrExprKind::MapWith { map, key, .. }
            | IrExprKind::MapWithMut { map, key, .. } => {
                in_expr(map, map_id).or_else(|| in_expr(key, map_id))
            }
            IrExprKind::MapUpsert {
                map,
                key,
                default_val,
                ..
            } => in_expr(map, map_id)
                .or_else(|| in_expr(key, map_id))
                .or_else(|| in_expr(default_val, map_id)),
            _ => None,
        }
    }
    fn in_stmts(stmts: &[IrStmt], map_id: MapId) -> Option<EnumId> {
        for s in stmts {
            let found = match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    in_expr(value, map_id)
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => in_expr(expr, map_id),
                IrStmt::Return { value, drops } => value
                    .as_ref()
                    .and_then(|(e, _)| in_expr(e, map_id))
                    .or_else(|| in_stmts(drops, map_id)),
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => in_expr(cond, map_id)
                    .or_else(|| in_stmts(then_body, map_id))
                    .or_else(|| else_body.as_deref().and_then(|b| in_stmts(b, map_id))),
                IrStmt::While { cond, body } => {
                    in_expr(cond, map_id).or_else(|| in_stmts(body, map_id))
                }
                IrStmt::For { iter, body, .. } => {
                    in_expr(iter, map_id).or_else(|| in_stmts(body, map_id))
                }
                IrStmt::Match { expr, arms, .. } => in_expr(expr, map_id)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, map_id))),
                IrStmt::Scope(body) => in_stmts(body, map_id),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    program
        .callbacks
        .iter()
        .find_map(|cb| in_stmts(&cb.body, map_id))
        .or_else(|| program.functions.iter().find_map(|f| in_stmts(&f.body, map_id)))
}

fn emit_pool_runtime_helpers(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    let hc = &program.handles[p.handle_id.0].c_name;
    let elem_c = c_type(p.elem_ty, program);

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{pc} noor_pool_new_{pc}(void) {{ return (noor_{pc}){{ 0, 0, 0, 0LL, 0LL, 0LL, 0LL, 0xFFFFFFFFU }}; }}"
    )
    .unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_pool_contains_{pc}(const noor_{pc} *p, noor_{hc} h) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    return (long long)h.idx < p->slot_len && h.gen != 0U && (p->slots[h.idx].gen & 1U) != 0U && p->slots[h.idx].gen == h.gen;"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline {elem_c} *noor_pool_ptr_{pc}(const noor_{pc} *p, noor_{hc} h) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!noor_pool_contains_{pc}(p, h))) noor_panic(\"stale or invalid Handle\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return ({elem_c} *)&p->values[p->slots[h.idx].dense_idx];"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{hc} noor_pool_insert_{pc}(noor_{pc} *p, {elem_c} item) {{"
    )
    .unwrap();
    writeln!(out, "    if (p->len == p->dense_cap) {{").unwrap();
    writeln!(
        out,
        "        long long nc = (p->dense_cap == 0LL) ? 4LL : (p->dense_cap * 2LL);"
    )
    .unwrap();
    writeln!(
        out,
        "        {elem_c} *nv = ({elem_c} *)realloc(p->values, (noor_usize)nc * sizeof({elem_c}));"
    )
    .unwrap();
    writeln!(
        out,
        "        unsigned int *nd = (unsigned int *)realloc(p->dense_to_slot, (noor_usize)nc * sizeof(unsigned int));"
    )
    .unwrap();
    writeln!(
        out,
        "        if (NOOR_UNLIKELY(!nv || !nd)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "        p->values = nv; p->dense_to_slot = nd; p->dense_cap = nc;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    unsigned int sidx = 0U; unsigned int gen = 1U;").unwrap();
    writeln!(out, "    if (p->free_head != 0xFFFFFFFFU) {{").unwrap();
    writeln!(out, "        sidx = p->free_head;").unwrap();
    writeln!(out, "        p->free_head = p->slots[sidx].dense_idx;").unwrap();
    writeln!(out, "        gen = p->slots[sidx].gen + 1U;").unwrap();
    writeln!(out, "        if (gen == 0U) gen = 1U;").unwrap();
    writeln!(out, "        p->slots[sidx].gen = gen;").unwrap();
    writeln!(
        out,
        "        p->slots[sidx].dense_idx = (unsigned int)p->len;"
    )
    .unwrap();
    writeln!(out, "    }} else {{").unwrap();
    writeln!(out, "        if (p->slot_len == p->slot_cap) {{").unwrap();
    writeln!(
        out,
        "            long long nsc = (p->slot_cap == 0LL) ? 4LL : (p->slot_cap * 2LL);"
    )
    .unwrap();
    writeln!(
        out,
        "            noor_{pc}_Slot *ns = (noor_{pc}_Slot *)realloc(p->slots, (noor_usize)nsc * sizeof(noor_{pc}_Slot));"
    )
    .unwrap();
    writeln!(
        out,
        "            if (NOOR_UNLIKELY(!ns)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "            p->slots = ns; p->slot_cap = nsc;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        sidx = (unsigned int)(p->slot_len++);").unwrap();
    writeln!(out, "        gen = 1U;").unwrap();
    writeln!(
        out,
        "        p->slots[sidx] = (noor_{pc}_Slot){{ 1U, (unsigned int)p->len }};"
    )
    .unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(
        out,
        "    p->values[p->len] = item; p->dense_to_slot[p->len] = sidx; p->len++;"
    )
    .unwrap();
    writeln!(out, "    return (noor_{hc}){{ sidx, gen }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_pool_with_{pc}(const noor_{pc} *p, noor_{hc} h, void *__env, void (*__cb)(void *, {elem_c})) {{"
    )
    .unwrap();
    writeln!(out, "    __cb(__env, *noor_pool_ptr_{pc}(p, h));").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_pool_with_mut_{pc}(noor_{pc} *p, noor_{hc} h, void *__env, void (*__cb)(void *, {elem_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    __cb(__env, noor_pool_ptr_{pc}(p, h));").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_pool_with_pair_mut_{pc}(noor_{pc} *p, noor_{hc} h1, noor_{hc} h2, void *__env, void (*__cb)(void *, {elem_c} *, {elem_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    {elem_c} *p1 = noor_pool_ptr_{pc}(p, h1);").unwrap();
    writeln!(out, "    {elem_c} *p2 = noor_pool_ptr_{pc}(p, h2);").unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(h1.idx == h2.idx)) noor_panic(\"with_pair_mut handles must be distinct\");"
    )
    .unwrap();
    writeln!(out, "    __cb(__env, p1, p2);").unwrap();
    writeln!(out, "}}").unwrap();

    if let Some(opt_eid) = find_pool_remove_enum(p.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out_val", program);
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_{opt_c} noor_pool_remove_{pc}(noor_{pc} *p, noor_{hc} h) {{"
        )
        .unwrap();
        writeln!(out, "    if (!noor_pool_contains_{pc}(p, h)) return {none_c};").unwrap();
        writeln!(out, "    unsigned int d = p->slots[h.idx].dense_idx;").unwrap();
        writeln!(out, "    {elem_c} out_val = p->values[d];").unwrap();
        writeln!(out, "    unsigned int last = (unsigned int)(--p->len);").unwrap();
        writeln!(out, "    if (d != last) {{").unwrap();
        writeln!(out, "        unsigned int moved = p->dense_to_slot[last];").unwrap();
        writeln!(out, "        p->values[d] = p->values[last];").unwrap();
        writeln!(out, "        p->dense_to_slot[d] = moved;").unwrap();
        writeln!(out, "        p->slots[moved].dense_idx = d;").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    p->slots[h.idx].gen += 1U;").unwrap();
        writeln!(
            out,
            "    p->slots[h.idx].dense_idx = p->free_head; p->free_head = h.idx;"
        )
        .unwrap();
        writeln!(out, "    return {some_c};").unwrap();
        writeln!(out, "}}").unwrap();
    }

    writeln!(out).unwrap();
}

fn find_pool_remove_enum(pool_id: PoolId, program: &IrProgram) -> Option<EnumId> {
    fn in_expr(expr: &IrExpr, pool_id: PoolId) -> Option<EnumId> {
        match &expr.kind {
            IrExprKind::PoolRemove {
                pool, option_enum, ..
            } => {
                if pool.ty == Type::Pool(pool_id) {
                    return Some(*option_enum);
                }
                in_expr(pool, pool_id)
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base }
            | IrExprKind::MapLen { expr: base }
            | IrExprKind::PoolLen { expr: base } => in_expr(base, pool_id),
            IrExprKind::ListLit { items, .. } => items.iter().find_map(|i| in_expr(i, pool_id)),
            IrExprKind::Index { base, index } => {
                in_expr(base, pool_id).or_else(|| in_expr(index, pool_id))
            }
            IrExprKind::StructLit { fields, .. } => {
                fields.iter().find_map(|f| in_expr(&f.value, pool_id))
            }
            IrExprKind::EnumLit { fields, .. } => fields.iter().find_map(|f| in_expr(f, pool_id)),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                in_expr(left, pool_id).or_else(|| in_expr(right, pool_id))
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                args.iter().find_map(|a| match a {
                    IrCallArg::Value { expr, .. } => in_expr(expr, pool_id),
                    _ => None,
                })
            }
            IrExprKind::PoolInsert { pool, val, .. } => {
                in_expr(pool, pool_id).or_else(|| in_expr(val, pool_id))
            }
            IrExprKind::PoolContains { pool, handle }
            | IrExprKind::PoolGet { pool, handle }
            | IrExprKind::PoolWith { pool, handle, .. }
            | IrExprKind::PoolWithMut { pool, handle, .. } => {
                in_expr(pool, pool_id).or_else(|| in_expr(handle, pool_id))
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => in_expr(pool, pool_id)
                .or_else(|| in_expr(h1, pool_id))
                .or_else(|| in_expr(h2, pool_id)),
            _ => None,
        }
    }
    fn in_stmts(stmts: &[IrStmt], pool_id: PoolId) -> Option<EnumId> {
        for s in stmts {
            let found = match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    in_expr(value, pool_id)
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => in_expr(expr, pool_id),
                IrStmt::Return { value, drops } => value
                    .as_ref()
                    .and_then(|(e, _)| in_expr(e, pool_id))
                    .or_else(|| in_stmts(drops, pool_id)),
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => in_expr(cond, pool_id)
                    .or_else(|| in_stmts(then_body, pool_id))
                    .or_else(|| else_body.as_deref().and_then(|b| in_stmts(b, pool_id))),
                IrStmt::While { cond, body } => {
                    in_expr(cond, pool_id).or_else(|| in_stmts(body, pool_id))
                }
                IrStmt::For { iter, body, .. } => {
                    in_expr(iter, pool_id).or_else(|| in_stmts(body, pool_id))
                }
                IrStmt::Match { expr, arms, .. } => in_expr(expr, pool_id)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, pool_id))),
                IrStmt::Scope(body) => in_stmts(body, pool_id),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    program
        .callbacks
        .iter()
        .find_map(|cb| in_stmts(&cb.body, pool_id))
        .or_else(|| program.functions.iter().find_map(|f| in_stmts(&f.body, pool_id)))
}

fn emit_shared_runtime_helpers(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
    let sc = &s.c_name;
    let wc = &program.weaks[s.weak_id.0].c_name;
    let elem_c = c_type(s.elem_ty, program);

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{sc} noor_shared_new_{sc}({elem_c} val) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    noor_{sc}_Ctrl *c = (noor_{sc}_Ctrl *)malloc(sizeof(noor_{sc}_Ctrl));"
    )
    .unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!c)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    __atomic_store_n(&c->strong, 1LL, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "    __atomic_store_n(&c->weak, 1LL, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "    c->val = val;").unwrap();
    writeln!(out, "    return (noor_{sc}){{ c }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_shared_with_{sc}(noor_{sc} s, void *__env, void (*__cb)(void *, {elem_c})) {{"
    )
    .unwrap();
    writeln!(out, "    __cb(__env, s.ctrl->val);").unwrap();
    writeln!(out, "}}").unwrap();

    if s.elem_ty.is_copy() {
        writeln!(
            out,
            "NOOR_UNUSED static inline {elem_c} noor_shared_get_{sc}(noor_{sc} s) {{"
        )
        .unwrap();
        writeln!(out, "    return s.ctrl->val;").unwrap();
        writeln!(out, "}}").unwrap();
    }

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{wc} noor_shared_downgrade_{sc}(noor_{sc} s) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    __atomic_fetch_add(&s.ctrl->weak, 1LL, __ATOMIC_RELAXED);"
    )
    .unwrap();
    writeln!(out, "    return (noor_{wc}){{ s.ctrl }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_shared_strong_count_{sc}(noor_{sc} s) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    return __atomic_load_n(&s.ctrl->strong, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_shared_weak_count_{sc}(noor_{sc} s) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    long long w = __atomic_load_n(&s.ctrl->weak, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(
        out,
        "    long long st = __atomic_load_n(&s.ctrl->strong, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(out, "    return (st > 0LL && w > 0LL) ? (w - 1LL) : w;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_weak_runtime_helpers(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
    let wc = &w.c_name;
    let sc = &program.shares[w.shared_id.0].c_name;

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_weak_strong_count_{wc}(noor_{wc} w) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    return __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline long long noor_weak_weak_count_{wc}(noor_{wc} w) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    long long wc = __atomic_load_n(&w.ctrl->weak, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(
        out,
        "    long long st = __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);"
    )
    .unwrap();
    writeln!(out, "    return (st > 0LL && wc > 0LL) ? (wc - 1LL) : wc;").unwrap();
    writeln!(out, "}}").unwrap();

    if let Some(opt_eid) = find_weak_upgrade_enum(w.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_{opt_c} noor_weak_upgrade_{wc}(noor_{wc} w) {{"
        )
        .unwrap();
        writeln!(
            out,
            "    long long cur = __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);"
        )
        .unwrap();
        writeln!(out, "    while (cur > 0LL) {{").unwrap();
        writeln!(
            out,
            "        if (__atomic_compare_exchange_n(&w.ctrl->strong, &cur, cur + 1LL, 0, __ATOMIC_ACQ_REL, __ATOMIC_RELAXED)) {{"
        )
        .unwrap();
        writeln!(
            out,
            "            return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = (noor_{sc}){{ w.ctrl }} }} }} }};"
        )
        .unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(
            out,
            "    return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }};"
        )
        .unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn emit_mutex_runtime_helpers(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
    let mc = &m.c_name;
    let elem_c = c_type(m.elem_ty, program);
    writeln!(out, "NOOR_UNUSED static inline noor_{mc} noor_mutex_new_{mc}({elem_c} val) {{").unwrap();
    writeln!(out, "    noor_{mc}_Inner *in = (noor_{mc}_Inner *)malloc(sizeof(noor_{mc}_Inner));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!in)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    pthread_mutex_init(&in->mtx, 0);").unwrap();
    writeln!(out, "    in->val = val;").unwrap();
    writeln!(out, "    return (noor_{mc}){{ in }};").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_mutex_lock_{mc}(noor_{mc} m, void *__env, void (*__cb)(void *, {elem_c} *)) {{").unwrap();
    writeln!(out, "    pthread_mutex_lock(&m.inner->mtx);").unwrap();
    writeln!(out, "    __cb(__env, &m.inner->val);").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&m.inner->mtx);").unwrap();
    writeln!(out, "}}").unwrap();
    if m.elem_ty.is_copy() {
        writeln!(out, "NOOR_UNUSED static inline {elem_c} noor_mutex_get_{mc}(noor_{mc} m) {{").unwrap();
        writeln!(out, "    pthread_mutex_lock(&m.inner->mtx);").unwrap();
        writeln!(out, "    {elem_c} out = m.inner->val;").unwrap();
        writeln!(out, "    pthread_mutex_unlock(&m.inner->mtx);").unwrap();
        writeln!(out, "    return out;").unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn emit_rwlock_runtime_helpers(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
    let rc = &r.c_name;
    let elem_c = c_type(r.elem_ty, program);
    writeln!(out, "NOOR_UNUSED static inline noor_{rc} noor_rwlock_new_{rc}({elem_c} val) {{").unwrap();
    writeln!(out, "    noor_{rc}_Inner *in = (noor_{rc}_Inner *)malloc(sizeof(noor_{rc}_Inner));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!in)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    pthread_rwlock_init(&in->rw, 0);").unwrap();
    writeln!(out, "    in->val = val;").unwrap();
    writeln!(out, "    return (noor_{rc}){{ in }};").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_rwlock_read_{rc}(noor_{rc} rw, void *__env, void (*__cb)(void *, {elem_c})) {{").unwrap();
    writeln!(out, "    pthread_rwlock_rdlock(&rw.inner->rw);").unwrap();
    writeln!(out, "    __cb(__env, rw.inner->val);").unwrap();
    writeln!(out, "    pthread_rwlock_unlock(&rw.inner->rw);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out, "NOOR_UNUSED static inline void noor_rwlock_write_{rc}(noor_{rc} rw, void *__env, void (*__cb)(void *, {elem_c} *)) {{").unwrap();
    writeln!(out, "    pthread_rwlock_wrlock(&rw.inner->rw);").unwrap();
    writeln!(out, "    __cb(__env, &rw.inner->val);").unwrap();
    writeln!(out, "    pthread_rwlock_unlock(&rw.inner->rw);").unwrap();
    writeln!(out, "}}").unwrap();
    if r.elem_ty.is_copy() {
        writeln!(out, "NOOR_UNUSED static inline {elem_c} noor_rwlock_get_{rc}(noor_{rc} rw) {{").unwrap();
        writeln!(out, "    pthread_rwlock_rdlock(&rw.inner->rw);").unwrap();
        writeln!(out, "    {elem_c} out = rw.inner->val;").unwrap();
        writeln!(out, "    pthread_rwlock_unlock(&rw.inner->rw);").unwrap();
        writeln!(out, "    return out;").unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn emit_thread_join_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
    let tc = &t.c_name;
    let ret_c = c_type(t.ret_ty, program);
    writeln!(out, "NOOR_UNUSED static inline {ret_c} noor_thread_join_{tc}(noor_{tc} t) {{").unwrap();
    writeln!(out, "    noor_{tc}_State *st = t.state;").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!st || st->joined)) noor_panic(\"thread already joined\");").unwrap();
    writeln!(out, "    st->joined = 1;").unwrap();
    writeln!(out, "    pthread_join(st->tid, 0);").unwrap();
    if t.ret_ty == Type::Void {
        writeln!(out, "    free(st);").unwrap();
    } else {
        writeln!(out, "    {ret_c} out = st->ret;").unwrap();
        writeln!(out, "    free(st);").unwrap();
        writeln!(out, "    return out;").unwrap();
    }
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_thread_spawn_helper(out: &mut String, th: &IrLiftedThread, program: &IrProgram) {
    let t = &program.threads[th.thread_id.0];
    let tc = &t.c_name;
    let params = if th.captures.is_empty() {
        "void".to_string()
    } else {
        th.captures
            .iter()
            .map(|(_, field_name, ty)| format!("{} {field_name}", c_type(*ty, program)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    writeln!(out, "NOOR_UNUSED static inline noor_{tc} noor_spawn_helper_{}({params}) {{", th.id).unwrap();
    writeln!(out, "    noor_{tc}_State *st = (noor_{tc}_State *)malloc(sizeof(noor_{tc}_State));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!st)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    st->joined = 0;").unwrap();
    if t.ret_ty != Type::Void {
        writeln!(out, "    st->has_ret = 0;").unwrap();
    }
    writeln!(out, "    {0} *env = ({0} *)malloc(sizeof({0}));", th.env_c_type).unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!env)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    env->state = st;").unwrap();
    for (_, field_name, _) in &th.captures {
        writeln!(out, "    env->{field_name} = {field_name};").unwrap();
    }
    writeln!(out, "    if (NOOR_UNLIKELY(pthread_create(&st->tid, 0, {}, env) != 0)) noor_panic(\"pthread_create failed\");", th.fn_c_name).unwrap();
    writeln!(out, "    return (noor_{tc}){{ st }};").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}

fn emit_channel_runtime_helpers(out: &mut String, c: &MonoChannelDef, program: &IrProgram) {
    let cc = &c.c_name;
    let sc = &program.senders[c.sender_id.0].c_name;
    let rc = &program.receivers[c.receiver_id.0].c_name;
    let elem_c = c_type(c.elem_ty, program);

    writeln!(out, "NOOR_UNUSED static inline noor_{cc} noor_chan_new_{cc}(long long cap_limit) {{").unwrap();
    writeln!(out, "    if (cap_limit < 0LL) noor_panic(\"channel capacity must be positive\");").unwrap();
    writeln!(out, "    noor_{cc}_State *st = (noor_{cc}_State *)malloc(sizeof(noor_{cc}_State));").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!st)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    pthread_mutex_init(&st->mtx, 0);").unwrap();
    writeln!(out, "    pthread_cond_init(&st->not_empty, 0);").unwrap();
    writeln!(out, "    pthread_cond_init(&st->not_full, 0);").unwrap();
    writeln!(out, "    st->enq_pos = 0LL; st->deq_pos = 0LL;").unwrap();
    writeln!(out, "    st->wait_recv = 0LL; st->wait_send = 0LL; st->closed_flag = 0;").unwrap();
    writeln!(out, "    st->refs = 1LL; st->sender_count = 0LL; st->closed = 0; st->cap_limit = cap_limit;").unwrap();
    writeln!(out, "    if (cap_limit > 0LL) {{").unwrap();
    writeln!(out, "        st->buf = 0; st->head = 0LL; st->len = 0LL; st->cap = cap_limit;").unwrap();
    writeln!(out, "        unsigned long long uc = (unsigned long long)cap_limit;").unwrap();
    writeln!(out, "        st->is_pow2 = ((uc & (uc - 1ULL)) == 0ULL);").unwrap();
    writeln!(out, "        st->mask = uc - 1ULL;").unwrap();
    writeln!(out, "        st->cells = (noor_{cc}_Cell *)malloc((noor_usize)cap_limit * sizeof(noor_{cc}_Cell));").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!st->cells)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        for (long long i = 0LL; i < cap_limit; i++) __atomic_store_n(&st->cells[i].seq, i, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "    }} else {{").unwrap();
    writeln!(out, "        st->cells = 0; st->is_pow2 = 0; st->mask = 0ULL;").unwrap();
    writeln!(out, "        long long init_cap = 16LL;").unwrap();
    writeln!(out, "        st->buf = ({elem_c} *)malloc((noor_usize)init_cap * sizeof({elem_c}));").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!st->buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        st->cap = init_cap; st->head = 0LL; st->len = 0LL;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    return (noor_{cc}){{ st }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(out, "NOOR_UNUSED static inline noor_{sc} noor_chan_sender_{cc}(noor_{cc} ch) {{").unwrap();
    writeln!(out, "    pthread_mutex_lock(&ch.state->mtx);").unwrap();
    writeln!(out, "    ch.state->refs += 1LL; ch.state->sender_count += 1LL;").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&ch.state->mtx);").unwrap();
    writeln!(out, "    return (noor_{sc}){{ ch.state }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(out, "NOOR_UNUSED static inline noor_{rc} noor_chan_receiver_{cc}(noor_{cc} ch) {{").unwrap();
    writeln!(out, "    pthread_mutex_lock(&ch.state->mtx);").unwrap();
    writeln!(out, "    ch.state->refs += 1LL;").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&ch.state->mtx);").unwrap();
    writeln!(out, "    return (noor_{rc}){{ ch.state }};").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(out, "NOOR_UNUSED static inline void noor_chan_close_{cc}(noor_{cc}_State *st) {{").unwrap();
    writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "    st->closed = 1;").unwrap();
    writeln!(out, "    __atomic_store_n(&st->closed_flag, 1, __ATOMIC_RELEASE);").unwrap();
    writeln!(out, "    pthread_cond_broadcast(&st->not_empty);").unwrap();
    writeln!(out, "    pthread_cond_broadcast(&st->not_full);").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(out, "NOOR_UNUSED static inline void noor_chan_send_{cc}(noor_{cc}_State *st, {elem_c} val) {{").unwrap();
    writeln!(out, "    if (st->cap_limit > 0LL) {{").unwrap();
    writeln!(out, "        long long spins = 0LL;").unwrap();
    writeln!(out, "        for (;;) {{").unwrap();
    writeln!(out, "            if (NOOR_UNLIKELY(__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) != 0)) {{").unwrap();
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        writeln!(out, "                {h}(&val);").unwrap();
    }
    writeln!(out, "                return;").unwrap();
    writeln!(out, "            }}").unwrap();
    writeln!(out, "            long long pos = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);").unwrap();
    writeln!(out, "            long long seq = __atomic_load_n(&st->cells[slot].seq, __ATOMIC_ACQUIRE);").unwrap();
    writeln!(out, "            long long diff = seq - pos;").unwrap();
    writeln!(out, "            if (diff == 0LL) {{").unwrap();
    writeln!(out, "                if (__atomic_compare_exchange_n(&st->enq_pos, &pos, pos + 1LL, 1, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {{").unwrap();
    writeln!(out, "                    st->cells[slot].val = val;").unwrap();
    writeln!(out, "                    __atomic_store_n(&st->cells[slot].seq, pos + 1LL, __ATOMIC_RELEASE);").unwrap();
    writeln!(out, "                    __atomic_thread_fence(__ATOMIC_SEQ_CST);").unwrap();
    writeln!(out, "                    if (NOOR_UNLIKELY(__atomic_load_n(&st->wait_recv, __ATOMIC_RELAXED) > 0LL)) {{").unwrap();
    writeln!(out, "                        pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "                        pthread_cond_signal(&st->not_empty);").unwrap();
    writeln!(out, "                        pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "                    }}").unwrap();
    writeln!(out, "                    return;").unwrap();
    writeln!(out, "                }}").unwrap();
    writeln!(out, "            }} else if (diff < 0LL) {{").unwrap();
    writeln!(out, "                if (spins < 64LL) {{ spins++; continue; }}").unwrap();
    writeln!(out, "                pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "                __atomic_fetch_add(&st->wait_send, 1LL, __ATOMIC_SEQ_CST);").unwrap();
    writeln!(out, "                while (__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) == 0) {{").unwrap();
    writeln!(out, "                    long long p2 = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "                    long long s2 = st->is_pow2 ? (p2 & (long long)st->mask) : (p2 % st->cap);").unwrap();
    writeln!(out, "                    if (__atomic_load_n(&st->cells[s2].seq, __ATOMIC_ACQUIRE) == p2) break;").unwrap();
    writeln!(out, "                    pthread_cond_wait(&st->not_full, &st->mtx);").unwrap();
    writeln!(out, "                }}").unwrap();
    writeln!(out, "                __atomic_fetch_sub(&st->wait_send, 1LL, __ATOMIC_RELAXED);").unwrap();
    writeln!(out, "                pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "                spins = 0LL;").unwrap();
    writeln!(out, "            }}").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
    writeln!(out, "    if (st->closed) {{").unwrap();
    writeln!(out, "        pthread_mutex_unlock(&st->mtx);").unwrap();
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        writeln!(out, "        {h}(&val);").unwrap();
    }
    writeln!(out, "        return;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    if (st->len == st->cap) {{").unwrap();
    writeln!(out, "        long long nc = (st->cap == 0LL) ? 16LL : (st->cap * 2LL);").unwrap();
    writeln!(out, "        {elem_c} *nb = ({elem_c} *)malloc((noor_usize)nc * sizeof({elem_c}));").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        for (long long i = 0LL; i < st->len; i++) {{").unwrap();
    writeln!(out, "            nb[i] = st->buf[(st->head + i) % st->cap];").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        free(st->buf); st->buf = nb; st->head = 0LL; st->cap = nc;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    long long tail = (st->head + st->len) % st->cap;").unwrap();
    writeln!(out, "    st->buf[tail] = val; st->len += 1LL;").unwrap();
    writeln!(out, "    if (st->wait_recv > 0LL) pthread_cond_signal(&st->not_empty);").unwrap();
    writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
    writeln!(out, "}}").unwrap();

    if let Some(opt_eid) = find_channel_recv_enum(c.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out", program);
        writeln!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_chan_recv_{cc}(noor_{cc}_State *st) {{").unwrap();
        writeln!(out, "    if (st->cap_limit > 0LL) {{").unwrap();
        writeln!(out, "        long long spins = 0LL;").unwrap();
        writeln!(out, "        for (;;) {{").unwrap();
        writeln!(out, "            long long pos = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);").unwrap();
        writeln!(out, "            long long seq = __atomic_load_n(&st->cells[slot].seq, __ATOMIC_ACQUIRE);").unwrap();
        writeln!(out, "            long long diff = seq - (pos + 1LL);").unwrap();
        writeln!(out, "            if (diff == 0LL) {{").unwrap();
        writeln!(out, "                if (__atomic_compare_exchange_n(&st->deq_pos, &pos, pos + 1LL, 1, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {{").unwrap();
        writeln!(out, "                    {elem_c} out = st->cells[slot].val;").unwrap();
        writeln!(out, "                    __atomic_store_n(&st->cells[slot].seq, pos + st->cap, __ATOMIC_RELEASE);").unwrap();
        writeln!(out, "                    __atomic_thread_fence(__ATOMIC_SEQ_CST);").unwrap();
        writeln!(out, "                    if (NOOR_UNLIKELY(__atomic_load_n(&st->wait_send, __ATOMIC_RELAXED) > 0LL)) {{").unwrap();
        writeln!(out, "                        pthread_mutex_lock(&st->mtx);").unwrap();
        writeln!(out, "                        pthread_cond_signal(&st->not_full);").unwrap();
        writeln!(out, "                        pthread_mutex_unlock(&st->mtx);").unwrap();
        writeln!(out, "                    }}").unwrap();
        writeln!(out, "                    return {some_c};").unwrap();
        writeln!(out, "                }}").unwrap();
        writeln!(out, "            }} else if (diff < 0LL) {{").unwrap();
        writeln!(out, "                if (spins < 64LL) {{ spins++; continue; }}").unwrap();
        writeln!(out, "                pthread_mutex_lock(&st->mtx);").unwrap();
        writeln!(out, "                __atomic_fetch_add(&st->wait_recv, 1LL, __ATOMIC_SEQ_CST);").unwrap();
        writeln!(out, "                for (;;) {{").unwrap();
        writeln!(out, "                    long long p2 = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "                    long long s2 = st->is_pow2 ? (p2 & (long long)st->mask) : (p2 % st->cap);").unwrap();
        writeln!(out, "                    if (__atomic_load_n(&st->cells[s2].seq, __ATOMIC_ACQUIRE) == p2 + 1LL) break;").unwrap();
        writeln!(out, "                    if (__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) != 0 && p2 == __atomic_load_n(&st->enq_pos, __ATOMIC_ACQUIRE)) {{").unwrap();
        writeln!(out, "                        __atomic_fetch_sub(&st->wait_recv, 1LL, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "                        pthread_mutex_unlock(&st->mtx);").unwrap();
        writeln!(out, "                        return {none_c};").unwrap();
        writeln!(out, "                    }}").unwrap();
        writeln!(out, "                    pthread_cond_wait(&st->not_empty, &st->mtx);").unwrap();
        writeln!(out, "                }}").unwrap();
        writeln!(out, "                __atomic_fetch_sub(&st->wait_recv, 1LL, __ATOMIC_RELAXED);").unwrap();
        writeln!(out, "                pthread_mutex_unlock(&st->mtx);").unwrap();
        writeln!(out, "                spins = 0LL;").unwrap();
        writeln!(out, "            }}").unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
        writeln!(out, "    st->wait_recv += 1LL;").unwrap();
        writeln!(out, "    while (st->len == 0LL && !st->closed) {{").unwrap();
        writeln!(out, "        pthread_cond_wait(&st->not_empty, &st->mtx);").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    st->wait_recv -= 1LL;").unwrap();
        writeln!(out, "    if (st->len == 0LL) {{").unwrap();
        writeln!(out, "        pthread_mutex_unlock(&st->mtx);").unwrap();
        writeln!(out, "        return {none_c};").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    {elem_c} out = st->buf[st->head];").unwrap();
        writeln!(out, "    st->head = (st->head + 1LL) % st->cap;").unwrap();
        writeln!(out, "    st->len -= 1LL;").unwrap();
        writeln!(out, "    pthread_mutex_unlock(&st->mtx);").unwrap();
        writeln!(out, "    return {some_c};").unwrap();
        writeln!(out, "}}").unwrap();
    }
    writeln!(out).unwrap();
}

fn find_channel_recv_enum(chan_id: ChannelId, program: &IrProgram) -> Option<EnumId> {
    fn in_expr(expr: &IrExpr, chan_id: ChannelId, program: &IrProgram) -> Option<EnumId> {
        match &expr.kind {
            IrExprKind::ChannelRecv {
                channel,
                option_enum,
            } if channel.ty == Type::Channel(chan_id) => Some(*option_enum),
            IrExprKind::ReceiverRecv {
                receiver,
                option_enum,
            } => {
                if let Type::Receiver(rid) = receiver.ty {
                    if program.receivers[rid.0].channel_id == chan_id {
                        return Some(*option_enum);
                    }
                }
                in_expr(receiver, chan_id, program)
            }
            IrExprKind::ChannelRecv { channel, .. } => in_expr(channel, chan_id, program),
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base } => in_expr(base, chan_id, program),
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                args.iter().find_map(|a| match a {
                    IrCallArg::Value { expr, .. } => in_expr(expr, chan_id, program),
                    _ => None,
                })
            }
            _ => None,
        }
    }
    fn in_stmts(stmts: &[IrStmt], chan_id: ChannelId, program: &IrProgram) -> Option<EnumId> {
        for s in stmts {
            let found = match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    in_expr(value, chan_id, program)
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => in_expr(expr, chan_id, program),
                IrStmt::Return { value, drops } => value
                    .as_ref()
                    .and_then(|(e, _)| in_expr(e, chan_id, program))
                    .or_else(|| in_stmts(drops, chan_id, program)),
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => in_expr(cond, chan_id, program)
                    .or_else(|| in_stmts(then_body, chan_id, program))
                    .or_else(|| else_body.as_deref().and_then(|b| in_stmts(b, chan_id, program))),
                IrStmt::While { cond, body } => {
                    in_expr(cond, chan_id, program).or_else(|| in_stmts(body, chan_id, program))
                }
                IrStmt::For { iter, body, .. } => {
                    in_expr(iter, chan_id, program).or_else(|| in_stmts(body, chan_id, program))
                }
                IrStmt::Match { expr, arms, .. } => in_expr(expr, chan_id, program)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, chan_id, program))),
                IrStmt::Scope(body) => in_stmts(body, chan_id, program),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    program
        .callbacks
        .iter()
        .find_map(|cb| in_stmts(&cb.body, chan_id, program))
        .or_else(|| {
            program
                .lifted_threads
                .iter()
                .find_map(|th| in_stmts(&th.body, chan_id, program))
        })
        .or_else(|| {
            program
                .functions
                .iter()
                .find_map(|f| in_stmts(&f.body, chan_id, program))
        })
}

fn find_weak_upgrade_enum(weak_id: WeakId, program: &IrProgram) -> Option<EnumId> {
    fn in_expr(expr: &IrExpr, weak_id: WeakId) -> Option<EnumId> {
        match &expr.kind {
            IrExprKind::WeakUpgrade {
                weak, option_enum, ..
            } => {
                if weak.ty == Type::Weak(weak_id) {
                    return Some(*option_enum);
                }
                in_expr(weak, weak_id)
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base }
            | IrExprKind::MapLen { expr: base }
            | IrExprKind::PoolLen { expr: base }
            | IrExprKind::SharedGet { expr: base }
            | IrExprKind::SharedDowngrade { expr: base, .. }
            | IrExprKind::SharedStrongCount { expr: base }
            | IrExprKind::SharedWeakCount { expr: base }
            | IrExprKind::WeakStrongCount { expr: base }
            | IrExprKind::WeakWeakCount { expr: base } => in_expr(base, weak_id),
            IrExprKind::SharedNew { val, .. } => in_expr(val, weak_id),
            IrExprKind::SharedWith { shared, .. } => in_expr(shared, weak_id),
            IrExprKind::ListLit { items, .. } => items.iter().find_map(|i| in_expr(i, weak_id)),
            IrExprKind::Index { base, index } => {
                in_expr(base, weak_id).or_else(|| in_expr(index, weak_id))
            }
            IrExprKind::StructLit { fields, .. } => {
                fields.iter().find_map(|f| in_expr(&f.value, weak_id))
            }
            IrExprKind::EnumLit { fields, .. } => fields.iter().find_map(|f| in_expr(f, weak_id)),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                in_expr(left, weak_id).or_else(|| in_expr(right, weak_id))
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                args.iter().find_map(|a| match a {
                    IrCallArg::Value { expr, .. } => in_expr(expr, weak_id),
                    _ => None,
                })
            }
            _ => None,
        }
    }
    fn in_stmts(stmts: &[IrStmt], weak_id: WeakId) -> Option<EnumId> {
        for s in stmts {
            let found = match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    in_expr(value, weak_id)
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => in_expr(expr, weak_id),
                IrStmt::Return { value, drops } => value
                    .as_ref()
                    .and_then(|(e, _)| in_expr(e, weak_id))
                    .or_else(|| in_stmts(drops, weak_id)),
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => in_expr(cond, weak_id)
                    .or_else(|| in_stmts(then_body, weak_id))
                    .or_else(|| else_body.as_deref().and_then(|b| in_stmts(b, weak_id))),
                IrStmt::While { cond, body } => {
                    in_expr(cond, weak_id).or_else(|| in_stmts(body, weak_id))
                }
                IrStmt::For { iter, body, .. } => {
                    in_expr(iter, weak_id).or_else(|| in_stmts(body, weak_id))
                }
                IrStmt::Match { expr, arms, .. } => in_expr(expr, weak_id)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, weak_id))),
                IrStmt::Scope(body) => in_stmts(body, weak_id),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    program
        .callbacks
        .iter()
        .find_map(|cb| in_stmts(&cb.body, weak_id))
        .or_else(|| {
            program
                .lifted_threads
                .iter()
                .find_map(|th| in_stmts(&th.body, weak_id))
        })
        .or_else(|| program.functions.iter().find_map(|f| in_stmts(&f.body, weak_id)))
}

fn find_list_pop_enum(list_id: crate::typecheck::ListId, program: &IrProgram) -> Option<EnumId> {
    fn in_expr(expr: &IrExpr, list_id: crate::typecheck::ListId) -> Option<EnumId> {
        match &expr.kind {
            IrExprKind::ListPop { list, option_enum } => {
                if list.ty == Type::List(list_id) {
                    return Some(*option_enum);
                }
                in_expr(list, list_id)
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base } => in_expr(base, list_id),
            IrExprKind::ListLit { items, .. } => items.iter().find_map(|i| in_expr(i, list_id)),
            IrExprKind::Index { base, index } => {
                in_expr(base, list_id).or_else(|| in_expr(index, list_id))
            }
            IrExprKind::StructLit { fields, .. } => {
                fields.iter().find_map(|f| in_expr(&f.value, list_id))
            }
            IrExprKind::EnumLit { fields, .. } => fields.iter().find_map(|f| in_expr(f, list_id)),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                in_expr(left, list_id).or_else(|| in_expr(right, list_id))
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => args.iter().find_map(|a| match a {
                IrCallArg::Value { expr, .. } => in_expr(expr, list_id),
                IrCallArg::CallbackLiteral { .. } | IrCallArg::CallbackParam { .. } => None,
            }),
            IrExprKind::ListPush { list, item } => {
                in_expr(list, list_id).or_else(|| in_expr(item, list_id))
            }
            IrExprKind::ListSwap { list, i, j } | IrExprKind::ListWithPairMut { list, i, j, .. } => {
                in_expr(list, list_id)
                    .or_else(|| in_expr(i, list_id))
                    .or_else(|| in_expr(j, list_id))
            }
            _ => None,
        }
    }
    fn in_stmts(stmts: &[IrStmt], list_id: crate::typecheck::ListId) -> Option<EnumId> {
        for s in stmts {
            let found = match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    in_expr(value, list_id)
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => in_expr(expr, list_id),
                IrStmt::Return { value, drops } => value
                    .as_ref()
                    .and_then(|(e, _)| in_expr(e, list_id))
                    .or_else(|| in_stmts(drops, list_id)),
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => in_expr(cond, list_id)
                    .or_else(|| in_stmts(then_body, list_id))
                    .or_else(|| else_body.as_deref().and_then(|b| in_stmts(b, list_id))),
                IrStmt::While { cond, body } => {
                    in_expr(cond, list_id).or_else(|| in_stmts(body, list_id))
                }
                IrStmt::For { iter, body, .. } => {
                    in_expr(iter, list_id).or_else(|| in_stmts(body, list_id))
                }
                IrStmt::Match { expr, arms, .. } => in_expr(expr, list_id)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, list_id))),
                IrStmt::Scope(body) => in_stmts(body, list_id),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    program
        .callbacks
        .iter()
        .find_map(|cb| in_stmts(&cb.body, list_id))
        .or_else(|| {
            program
                .lifted_threads
                .iter()
                .find_map(|th| in_stmts(&th.body, list_id))
        })
        .or_else(|| program.functions.iter().find_map(|f| in_stmts(&f.body, list_id)))
}

fn c_type(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Float => "double".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::String => "noor_String".to_string(),
        Type::Span => "noor_Span".to_string(),
        Type::Arena => "noor_Arena".to_string(),
        Type::Ptr => "void *".to_string(),
        Type::File => "noor_File".to_string(),
        Type::Void => "void".to_string(),
        Type::Struct(id) => format!("noor_{}", program.structs[id.0].c_name),
        Type::Enum(id) => format!("noor_{}", program.enums[id.0].c_name),
        Type::List(id) => format!("noor_{}", program.lists[id.0].c_name),
        Type::ArenaRef(id) => format!("noor_{}", program.arena_refs[id.0].c_name),
        Type::Map(id) => format!("noor_{}", program.maps[id.0].c_name),
        Type::Handle(id) => format!("noor_{}", program.handles[id.0].c_name),
        Type::Pool(id) => format!("noor_{}", program.pools[id.0].c_name),
        Type::Shared(id) => format!("noor_{}", program.shares[id.0].c_name),
        Type::Weak(id) => format!("noor_{}", program.weaks[id.0].c_name),
        Type::Mutex(id) => format!("noor_{}", program.mutexes[id.0].c_name),
        Type::RwLock(id) => format!("noor_{}", program.rwlocks[id.0].c_name),
        Type::Thread(id) => format!("noor_{}", program.threads[id.0].c_name),
        Type::Channel(id) => format!("noor_{}", program.channels[id.0].c_name),
        Type::Sender(id) => format!("noor_{}", program.senders[id.0].c_name),
        Type::Receiver(id) => format!("noor_{}", program.receivers[id.0].c_name),
    }
}

fn type_contains_shared(ty: Type, program: &IrProgram) -> bool {
    fn check(ty: Type, program: &IrProgram, visiting: &mut HashSet<Type>) -> bool {
        match ty {
            Type::Shared(_) => true,
            Type::Struct(sid) => {
                if !visiting.insert(ty) {
                    return false;
                }
                program.structs[sid.0]
                    .fields
                    .iter()
                    .any(|f| check(f.ty, program, visiting))
            }
            Type::Enum(eid) => {
                if !visiting.insert(ty) {
                    return false;
                }
                program.enums[eid.0]
                    .variants
                    .iter()
                    .any(|v| v.fields.iter().any(|&f| check(f, program, visiting)))
            }
            Type::List(lid) => check(program.lists[lid.0].elem_ty, program, visiting),
            Type::Map(mid) => {
                let m = &program.maps[mid.0];
                check(m.key_ty, program, visiting) || check(m.val_ty, program, visiting)
            }
            Type::Pool(pid) => check(program.pools[pid.0].elem_ty, program, visiting),
            Type::Mutex(mid) => check(program.mutexes[mid.0].elem_ty, program, visiting),
            Type::RwLock(rid) => check(program.rwlocks[rid.0].elem_ty, program, visiting),
            Type::Weak(wid) => check(program.weaks[wid.0].elem_ty, program, visiting),
            Type::Thread(tid) => check(program.threads[tid.0].ret_ty, program, visiting),
            Type::Channel(cid) => check(program.channels[cid.0].elem_ty, program, visiting),
            Type::Sender(sid) => check(program.senders[sid.0].elem_ty, program, visiting),
            Type::Receiver(rid) => check(program.receivers[rid.0].elem_ty, program, visiting),
            _ => false,
        }
    }
    let mut visiting = HashSet::new();
    check(ty, program, &mut visiting)
}

fn mut_ptr_qual(ty: Type, program: &IrProgram, opts: CodegenOptions) -> &'static str {
    if opts.emit_restrict && !type_contains_shared(ty, program) {
        "restrict "
    } else {
        ""
    }
}

fn emit_cb_fn_ptr_decl(
    var_name: &str,
    sig: &CallbackSig,
    program: &IrProgram,
    opts: CodegenOptions,
) -> String {
    let ret = c_type(sig.return_type, program);
    let mut param_types = vec!["void *".to_string()];
    for p in &sig.params {
        let base = c_type(p.ty, program);
        match p.mode {
            ParamMode::In | ParamMode::Move => param_types.push(base),
            ParamMode::Mut => {
                let qual = mut_ptr_qual(p.ty, program, opts);
                param_types.push(format!("{base} *{qual}").trim_end().to_string());
            }
        }
    }
    format!("{ret} (*{var_name})({})", param_types.join(", "))
}

fn emit_callback_signature(
    cb: &IrLiftedCallback,
    program: &IrProgram,
    opts: CodegenOptions,
) -> String {
    let ret = c_type(cb.return_type, program);
    let mut params = vec!["void *__raw_env".to_string()];
    for p in &cb.params {
        if let IrParam::Value { c_name, mode, ty, .. } = p {
            let base = c_type(*ty, program);
            match mode {
                ParamMode::In | ParamMode::Move => params.push(format!("{base} {c_name}")),
                ParamMode::Mut => {
                    let qual = mut_ptr_qual(*ty, program, opts);
                    params.push(format!("{base} *{qual}{c_name}"));
                }
            }
        }
    }
    format!(
        "NOOR_UNUSED static inline {ret} {}({})",
        cb.fn_c_name,
        params.join(", ")
    )
}

fn emit_callback_def(
    out: &mut String,
    cb: &IrLiftedCallback,
    program: &IrProgram,
    opts: CodegenOptions,
) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_callback_signature(cb, program, opts)).unwrap();
    if cb.captures.is_empty() {
        writeln!(out, "    (void)__raw_env;").unwrap();
    } else {
        writeln!(
            out,
            "    {0} *__env = ({0} *)__raw_env;",
            cb.env_c_type
        )
        .unwrap();
    }
    for (_, fname) in &cb.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block(out, &cb.body, 1, program, &mut temp_counter);
    writeln!(out, "}}").unwrap();
}

fn emit_lifted_thread_def(out: &mut String, th: &IrLiftedThread, program: &IrProgram) {
    let mut temp_counter = 0usize;
    let st_c = &program.threads[th.thread_id.0].c_name;
    writeln!(out, "static void *{}(void *__raw) {{", th.fn_c_name).unwrap();
    writeln!(out, "    {0} *__env = ({0} *)__raw;", th.env_c_type).unwrap();
    writeln!(out, "    noor_{st_c}_State *__st = __env->state;").unwrap();
    if th.return_type == Type::Void {
        writeln!(out, "    (void)__st;").unwrap();
    }
    for (local_c_name, field_name, ty) in &th.captures {
        let ct = c_type(*ty, program);
        writeln!(out, "    {ct} {local_c_name} = __env->{field_name};").unwrap();
    }
    writeln!(out, "    free(__env);").unwrap();
    for (_, fname) in &th.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block_with_thread_ret(
        out,
        &th.body,
        1,
        program,
        &mut temp_counter,
        Some(th.return_type),
    );
    writeln!(out, "    return 0;").unwrap();
    writeln!(out, "}}").unwrap();
}

fn emit_signature(func: &IrFunction, program: &IrProgram, opts: CodegenOptions) -> String {
    let ret = c_type(func.return_type, program);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| match p {
                IrParam::Value {
                    c_name, mode, ty, ..
                } => {
                    let base = c_type(*ty, program);
                    match mode {
                        ParamMode::In | ParamMode::Move => format!("{base} {c_name}"),
                        ParamMode::Mut => {
                            let qual = mut_ptr_qual(*ty, program, opts);
                            format!("{base} *{qual}{c_name}")
                        }
                    }
                }
                IrParam::Callback { c_name, sig, .. } => {
                    let fn_decl = emit_cb_fn_ptr_decl(&format!("{c_name}__fn"), sig, program, opts);
                    format!("void *{c_name}__env, {fn_decl}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("{ret} {}({params})", func.c_name)
}

fn emit_function(out: &mut String, func: &IrFunction, program: &IrProgram, opts: CodegenOptions) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_signature(func, program, opts)).unwrap();
    for p in &func.params {
        if let IrParam::Value { c_name, .. } = p {
            if c_name.starts_with("noor__") {
                writeln!(out, "    (void){c_name};").unwrap();
            }
        }
    }
    for (_, fname) in &func.param_drop_flags {
        writeln!(out, "    _Bool {fname} = 1;").unwrap();
    }
    emit_block(out, &func.body, 1, program, &mut temp_counter);
    writeln!(out, "}}").unwrap();
}

fn emit_drop_ptr(local_c_name: &str, path: &[String]) -> String {
    if path.is_empty() {
        format!("&{local_c_name}")
    } else {
        let fields = path
            .iter()
            .map(|f| format!("noor_{f}"))
            .collect::<Vec<_>>()
            .join(".");
        format!("&{local_c_name}.{fields}")
    }
}

fn emit_block(
    out: &mut String,
    stmts: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
) {
    emit_block_with_thread_ret(out, stmts, indent, program, temp_counter, None);
}

fn emit_block_with_thread_ret(
    out: &mut String,
    stmts: &[IrStmt],
    indent: usize,
    program: &IrProgram,
    temp_counter: &mut usize,
    thread_ret: Option<Type>,
) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            IrStmt::Let {
                c_name,
                ty,
                value,
                drop_flags,
                ..
            } => {
                let c_ty = c_type(*ty, program);
                let val_c = emit_expr(value, program);
                writeln!(out, "{pad}{c_ty} {c_name} = {val_c};").unwrap();
                if c_name.starts_with("noor__") {
                    writeln!(out, "{pad}(void){c_name};").unwrap();
                }
                for (_, fname) in drop_flags {
                    writeln!(out, "{pad}_Bool {fname} = 1;").unwrap();
                }
            }
            IrStmt::Assign {
                target,
                op,
                value,
                drop_old,
            } => {
                let op_c = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                    AssignOp::ModAssign => "%=",
                };
                if *drop_old {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let elem_c = c_type(target.ty, program);
                    let ptr_c = emit_place_addr(target, program);
                    let val_c = emit_expr(value, program);
                    let helper = drop_fn_name(target.ty, program);
                    writeln!(out, "{pad}{elem_c} *__noor_slot_{tmp_id} = {ptr_c};").unwrap();
                    writeln!(out, "{pad}{elem_c} __noor_new_{tmp_id} = {val_c};").unwrap();
                    writeln!(out, "{pad}{helper}(__noor_slot_{tmp_id});").unwrap();
                    writeln!(out, "{pad}*__noor_slot_{tmp_id} = __noor_new_{tmp_id};").unwrap();
                } else {
                    let target_c = emit_lvalue(target, program);
                    let val_c = emit_expr(value, program);
                    writeln!(out, "{pad}{target_c} {op_c} {val_c};").unwrap();
                }
            }
            IrStmt::SetDropFlag { flag_name, active } => {
                let val = if *active { 1 } else { 0 };
                writeln!(out, "{pad}{flag_name} = {val};").unwrap();
            }
            IrStmt::DropDirect {
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                writeln!(out, "{pad}{helper}({ptr});").unwrap();
            }
            IrStmt::DropIfFlag {
                flag_name,
                local_c_name,
                path,
                ty,
            } => {
                let helper = drop_fn_name(*ty, program);
                let ptr = emit_drop_ptr(local_c_name, path);
                writeln!(out, "{pad}if ({flag_name}) {{").unwrap();
                writeln!(out, "{pad}    {helper}({ptr});").unwrap();
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::DropTemp { expr } => {
                let tmp_id = *temp_counter;
                *temp_counter += 1;
                let c_ty = c_type(expr.ty, program);
                let val_c = emit_expr(expr, program);
                let helper = drop_fn_name(expr.ty, program);
                writeln!(out, "{pad}{c_ty} __noor_tmp_{tmp_id} = {val_c};").unwrap();
                writeln!(out, "{pad}{helper}(&__noor_tmp_{tmp_id});").unwrap();
            }
            IrStmt::Return { value: None, drops } => {
                emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret);
                if thread_ret.is_some() {
                    writeln!(out, "{pad}return 0;").unwrap();
                } else {
                    writeln!(out, "{pad}return;").unwrap();
                }
            }
            IrStmt::Return {
                value: Some((expr, ty)),
                drops,
            } => {
                let val_c = emit_expr(expr, program);
                if thread_ret.is_some() {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    writeln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};").unwrap();
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret);
                    writeln!(out, "{pad}__st->ret = __noor_ret_{tmp_id};").unwrap();
                    writeln!(out, "{pad}__st->has_ret = 1;").unwrap();
                    writeln!(out, "{pad}return 0;").unwrap();
                } else if drops.is_empty() {
                    writeln!(out, "{pad}return {val_c};").unwrap();
                } else {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    writeln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};").unwrap();
                    emit_block_with_thread_ret(out, drops, indent, program, temp_counter, thread_ret);
                    writeln!(out, "{pad}return __noor_ret_{tmp_id};").unwrap();
                }
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}if ({cond_c}) {{").unwrap();
                emit_block_with_thread_ret(out, then_body, indent + 1, program, temp_counter, thread_ret);
                if let Some(eb) = else_body {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    emit_block_with_thread_ret(out, eb, indent + 1, program, temp_counter, thread_ret);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::While { cond, body } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret);
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::For {
                var_c_name,
                mutable,
                elem_ty,
                iter,
                drop_temp_iter,
                body,
            } => {
                let loop_id = *temp_counter;
                *temp_counter += 1;
                let iter_c_ty = c_type(iter.ty, program);
                let elem_c_ty = c_type(*elem_ty, program);
                let iter_expr_c = emit_expr(iter, program);

                let iter_ref = if *drop_temp_iter {
                    let iter_tmp = format!("__noor_iter_{loop_id}");
                    writeln!(out, "{pad}{iter_c_ty} {iter_tmp} = {iter_expr_c};").unwrap();
                    iter_tmp
                } else {
                    iter_expr_c
                };

                // Counted loop lowering: cache local `len` and `data`/`values` pointers before loop.
                let data_field = if matches!(iter.ty, Type::Pool(_)) {
                    "values"
                } else {
                    "data"
                };
                writeln!(out, "{pad}long long __noor_len_{loop_id} = {iter_ref}.len;").unwrap();
                writeln!(
                    out,
                    "{pad}{elem_c_ty} *__noor_data_{loop_id} = {iter_ref}.{data_field};"
                )
                .unwrap();
                writeln!(
                    out,
                    "{pad}for (long long __noor_i_{loop_id} = 0LL; __noor_i_{loop_id} < __noor_len_{loop_id}; __noor_i_{loop_id}++) {{"
                )
                .unwrap();
                let inner_pad = "    ".repeat(indent + 1);
                if *mutable {
                    writeln!(
                        out,
                        "{inner_pad}{elem_c_ty} *{var_c_name} = &__noor_data_{loop_id}[__noor_i_{loop_id}];"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        out,
                        "{inner_pad}{elem_c_ty} {var_c_name} = __noor_data_{loop_id}[__noor_i_{loop_id}];"
                    )
                    .unwrap();
                }
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret);
                writeln!(out, "{pad}}}").unwrap();
                if *drop_temp_iter {
                    let helper = drop_fn_name(iter.ty, program);
                    writeln!(out, "{pad}{helper}(&{iter_ref});").unwrap();
                }
            }
            IrStmt::Match {
                expr,
                scrutinee_ty,
                move_scrutinee,
                arms,
            } => {
                let tmp_id = *temp_counter;
                *temp_counter += 1;
                let tmp_name = format!("__noor_match_{tmp_id}");
                let scrut_ty = c_type(expr.ty, program);
                let scrut_val = emit_expr(expr, program);
                writeln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_val};").unwrap();

                let last_idx = arms.len().saturating_sub(1);
                for (idx, arm) in arms.iter().enumerate() {
                    let mut conds = Vec::new();
                    let mut bindings = Vec::new();
                    collect_pattern_checks(
                        &arm.pattern,
                        &tmp_name,
                        program,
                        &mut conds,
                        &mut bindings,
                    );

                    if arms.len() == 1 {
                        writeln!(out, "{pad}{{").unwrap();
                    } else if idx == 0 {
                        let cond_str = if conds.is_empty() {
                            "1".to_string()
                        } else {
                            conds.join(" && ")
                        };
                        writeln!(out, "{pad}if ({cond_str}) {{").unwrap();
                    } else if idx == last_idx {
                        writeln!(out, "{pad}}} else {{").unwrap();
                    } else {
                        let cond_str = if conds.is_empty() {
                            "1".to_string()
                        } else {
                            conds.join(" && ")
                        };
                        writeln!(out, "{pad}}} else if ({cond_str}) {{").unwrap();
                    }

                    let inner_pad = "    ".repeat(indent + 1);
                    for (var_c_name, var_ty, access_expr) in bindings {
                        let b_ty = c_type(var_ty, program);
                        writeln!(out, "{inner_pad}{b_ty} {var_c_name} = {access_expr};").unwrap();
                    }
                    for (_, fname) in &arm.arm_drop_flags {
                        writeln!(out, "{inner_pad}_Bool {fname} = 1;").unwrap();
                    }
                    emit_block_with_thread_ret(out, &arm.body, indent + 1, program, temp_counter, thread_ret);
                }
                writeln!(out, "{pad}}}").unwrap();

                if *move_scrutinee && type_needs_drop(*scrutinee_ty, program) {
                    let helper = drop_fn_name(*scrutinee_ty, program);
                    writeln!(out, "{pad}{helper}(&{tmp_name});").unwrap();
                }
            }
            IrStmt::Break => {
                writeln!(out, "{pad}break;").unwrap();
            }
            IrStmt::Continue => {
                writeln!(out, "{pad}continue;").unwrap();
            }
            IrStmt::Scope(body) => {
                writeln!(out, "{pad}{{").unwrap();
                emit_block_with_thread_ret(out, body, indent + 1, program, temp_counter, thread_ret);
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::Expr(expr) => {
                let expr_c = emit_expr(expr, program);
                if expr.ty == Type::Void {
                    writeln!(out, "{pad}{expr_c};").unwrap();
                } else {
                    writeln!(out, "{pad}(void){expr_c};").unwrap();
                }
            }
        }
    }
}

fn strip_outer_parens(s: &str) -> &str {
    if !(s.starts_with('(') && s.ends_with(')')) {
        return s;
    }
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return if idx == s.len() - 1 {
                        &s[1..s.len() - 1]
                    } else {
                        s
                    };
                }
            }
            _ => {}
        }
    }
    s
}

fn collect_pattern_checks(
    pat: &IrPattern,
    access: &str,
    program: &IrProgram,
    conds: &mut Vec<String>,
    bindings: &mut Vec<(String, Type, String)>,
) {
    match pat {
        IrPattern::Wildcard => {}
        IrPattern::Binding { c_name, ty, .. } => {
            bindings.push((c_name.clone(), *ty, access.to_string()));
        }
        IrPattern::Int(n) => {
            conds.push(format!("{access} == {n}LL"));
        }
        IrPattern::Bool(b) => {
            let b_val = if *b { 1 } else { 0 };
            conds.push(format!("{access} == {b_val}"));
        }
        IrPattern::String(s) => {
            let escaped = emit_c_string_literal(s);
            let len = s.len();
            conds.push(format!("noor_str_eq_lit({access}, {escaped}, {len}ULL)"));
        }
        IrPattern::Variant {
            enum_id,
            variant_idx,
            bindings: sub,
        } => {
            let e = &program.enums[enum_id.0];
            let v = &e.variants[*variant_idx];
            if let Some(handle_ty) = is_handle_niche_option(e) {
                if v.name == "Some" {
                    conds.push(format!("{access}.gen != 0U"));
                    if let Some(sub_pat) = sub.first() {
                        let hc = c_type(handle_ty, program);
                        let sub_access = format!(
                            "((({hc}){{ .idx = ({access}).idx, .gen = ({access}).gen }}))"
                        );
                        collect_pattern_checks(sub_pat, &sub_access, program, conds, bindings);
                    }
                } else {
                    conds.push(format!("{access}.gen == 0U"));
                }
                return;
            }
            conds.push(format!("{access}.tag == noor_{}_Tag_{}", e.c_name, v.name));
            for (i, sub_pat) in sub.iter().enumerate() {
                let sub_access = format!("{access}.payload.v_{}.f{i}", v.name);
                collect_pattern_checks(sub_pat, &sub_access, program, conds, bindings);
            }
        }
    }
}

fn emit_lvalue(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } => c_name.clone(),
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => format!("(*{c_name})"),
        IrExprKind::FieldAccess { base, field } => {
            if let IrExprKind::Var {
                c_name,
                is_mut_param: true,
            } = &base.kind
            {
                format!("{c_name}->noor_{field}")
            } else if matches!(
                base.kind,
                IrExprKind::Var { .. } | IrExprKind::FieldAccess { .. } | IrExprKind::Index { .. }
            ) {
                format!("{}.noor_{field}", emit_lvalue(base, program))
            } else {
                format!("({}).noor_{field}", emit_expr(base, program))
            }
        }
        IrExprKind::Index { base, index } => {
            let Type::List(lid) = base.ty else {
                unreachable!("index base must be List");
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
            format!("(*noor_list_at_{lc}({ptr_c}, {idx_c}))")
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

fn emit_place_addr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => c_name.clone(),
        IrExprKind::Index { base, index } => {
            let Type::List(lid) = base.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
            format!("noor_list_at_{lc}({ptr_c}, {idx_c})")
        }
        _ => format!("&{}", emit_lvalue(expr, program)),
    }
}

fn emit_place_or_temp_addr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var { .. } | IrExprKind::FieldAccess { .. } | IrExprKind::Index { .. } => {
            emit_place_addr(expr, program)
        }
        _ => {
            let c_ty = c_type(expr.ty, program);
            let val_c = emit_expr(expr, program);
            format!("&({c_ty}){{ {val_c} }}")
        }
    }
}

fn emit_c_string_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(b as char),
            other => {
                write!(out, "\\x{other:02x}").unwrap();
            }
        }
    }
    out.push('"');
    out
}

fn emit_expr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Int(n) => format!("{n}LL"),
        IrExprKind::Float(f) => format!("{f:?}"),
        IrExprKind::Bool(true) => "1".to_string(),
        IrExprKind::Bool(false) => "0".to_string(),
        IrExprKind::StringLit(s) => {
            let escaped = emit_c_string_literal(s);
            let len = s.len();
            format!("noor_str_from_bytes({escaped}, {len}ULL)")
        }
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } => c_name.clone(),
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => format!("(*{c_name})"),
        IrExprKind::FieldAccess { .. } => emit_lvalue(expr, program),
        IrExprKind::Index { .. } => emit_lvalue(expr, program),
        IrExprKind::ListNew { list_id } => {
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_list_new_{lc}()")
        }
        IrExprKind::ListLit { list_id, items } => {
            let l = &program.lists[list_id.0];
            if items.is_empty() {
                return format!("noor_list_new_{}()", l.c_name);
            }
            let elem_c = c_type(l.elem_ty, program);
            let n = items.len();
            let elems_c = items
                .iter()
                .map(|it| emit_expr(it, program))
                .collect::<Vec<_>>()
                .join(", ");
            // GCC/Clang statement expression cleanly builds and initializes a heap-backed List<T>.
            format!(
                "(__extension__ ({{ noor_{lc} __l = {{ ({elem_c} *)malloc({n}ULL * sizeof({elem_c})), {n}LL, {n}LL }}; if (NOOR_UNLIKELY(!__l.data)) noor_panic(\"out of memory\"); {elem_c} __init[{n}] = {{ {elems_c} }}; memcpy(__l.data, __init, {n}ULL * sizeof({elem_c})); __l; }}))",
                lc = l.c_name
            )
        }
        IrExprKind::StringConcat { left, right } => {
            format!(
                "noor_str_concat({}, {})",
                emit_expr(left, program),
                emit_expr(right, program)
            )
        }
        IrExprKind::StringLen { expr: inner } => {
            let ptr = emit_place_or_temp_addr(inner, program);
            format!("noor_str_len({ptr})")
        }
        IrExprKind::ListLen { expr: inner } => {
            let inner_c = emit_expr(inner, program);
            format!("({inner_c}).len")
        }
        IrExprKind::ListPush { list, item } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let item_c = emit_expr(item, program);
            format!("noor_list_push_{lc}({ptr}, {item_c})")
        }
        IrExprKind::ListPop { list, .. } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            format!("noor_list_pop_{lc}({ptr})")
        }
        IrExprKind::ListSwap { list, i, j } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            format!("noor_list_swap_{lc}({ptr}, {i_c}, {j_c})")
        }
        IrExprKind::ListWithPairMut {
            list,
            i,
            j,
            callback,
            ..
        } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_list_with_pair_mut_{lc}({ptr}, {i_c}, {j_c}, {cb_c})")
        }
        IrExprKind::SpanNew { start, len } => {
            format!(
                "noor_span_new({}, {})",
                emit_expr(start, program),
                emit_expr(len, program)
            )
        }
        IrExprKind::SpanStart { expr } => {
            format!("((long long)({}).start)", emit_expr(expr, program))
        }
        IrExprKind::SpanLen { expr } => {
            format!("((long long)({}).len)", emit_expr(expr, program))
        }
        IrExprKind::StringSlice { s, span } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let sp_c = emit_expr(span, program);
            format!("noor_str_slice({ptr}, {sp_c})")
        }
        IrExprKind::ArenaNew => "noor_arena_new()".to_string(),
        IrExprKind::ArenaAllocStr { arena, s } => {
            let a_c = emit_expr(arena, program);
            let ptr = emit_place_or_temp_addr(s, program);
            format!("noor_arena_alloc_str({a_c}, {ptr})")
        }
        IrExprKind::ArenaSlice { arena, span } => {
            let a_c = emit_expr(arena, program);
            let sp_c = emit_expr(span, program);
            format!("noor_arena_slice({a_c}, {sp_c})")
        }
        IrExprKind::ArenaBytesUsed { arena } => {
            format!("noor_arena_bytes_used({})", emit_expr(arena, program))
        }
        IrExprKind::ArenaAlloc {
            arena,
            ref_id,
            val,
            ..
        } => {
            let rc = &program.arena_refs[ref_id.0].c_name;
            let a_c = emit_expr(arena, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_alloc_{rc}({a_c}, {val_c})")
        }
        IrExprKind::ArenaGet { arena, r, .. } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            format!("(*noor_arena_ptr_{rc}({a_c}, {r_c}))")
        }
        IrExprKind::ArenaSet { arena, r, val, .. } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_set_{rc}({a_c}, {r_c}, {val_c})")
        }
        IrExprKind::ArenaWithMut {
            arena, r, callback, ..
        } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_arena_with_mut_{rc}({a_c}, {r_c}, {cb_c})")
        }
        IrExprKind::MapNew { map_id } => {
            let mc = &program.maps[map_id.0].c_name;
            format!("noor_map_new_{mc}()")
        }
        IrExprKind::MapLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::MapContains { map, key } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_contains_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapInsert { map, key, val } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let val_c = emit_expr(val, program);
            format!("noor_map_insert_{mc}({ptr}, {key_c}, {val_c})")
        }
        IrExprKind::MapRemove { map, key, .. } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_remove_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapWith { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapWithMut { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_mut_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapUpsert {
            map,
            key,
            default_val,
            callback,
        } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let def_c = emit_expr(default_val, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_upsert_{mc}({ptr}, {key_c}, {def_c}, {cb_c})")
        }
        IrExprKind::PoolNew { pool_id } => {
            let pc = &program.pools[pool_id.0].c_name;
            format!("noor_pool_new_{pc}()")
        }
        IrExprKind::PoolLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::PoolInsert { pool, val, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let val_c = emit_expr(val, program);
            format!("noor_pool_insert_{pc}({ptr}, {val_c})")
        }
        IrExprKind::PoolContains { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_contains_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolRemove { pool, handle, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_remove_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("(*noor_pool_ptr_{pc}({ptr}, {h_c}))")
        }
        IrExprKind::PoolWith {
            pool,
            handle,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithMut {
            pool,
            handle,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_mut_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithPairMut {
            pool,
            h1,
            h2,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h1_c = emit_expr(h1, program);
            let h2_c = emit_expr(h2, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_pair_mut_{pc}({ptr}, {h1_c}, {h2_c}, {cb_c})")
        }
        IrExprKind::SharedNew { shared_id, val } => {
            let sc = &program.shares[shared_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_shared_new_{sc}({val_c})")
        }
        IrExprKind::SharedWith { shared, callback } => {
            let Type::Shared(sid) = shared.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(shared, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_shared_with_{sc}({s_c}, {cb_c})")
        }
        IrExprKind::SharedGet { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_get_{sc}({s_c})")
        }
        IrExprKind::SharedDowngrade { expr, .. } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_downgrade_{sc}({s_c})")
        }
        IrExprKind::SharedStrongCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_strong_count_{sc}({s_c})")
        }
        IrExprKind::SharedWeakCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_weak_count_{sc}({s_c})")
        }
        IrExprKind::WeakUpgrade { weak, .. } => {
            let Type::Weak(wid) = weak.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(weak, program);
            format!("noor_weak_upgrade_{wc}({w_c})")
        }
        IrExprKind::WeakStrongCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(expr, program);
            format!("noor_weak_strong_count_{wc}({w_c})")
        }
        IrExprKind::WeakWeakCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(expr, program);
            format!("noor_weak_weak_count_{wc}({w_c})")
        }
        IrExprKind::StructLit { struct_id, fields } => {
            let s = &program.structs[struct_id.0];
            if fields.is_empty() {
                format!("((noor_{}){{ 0 }})", s.c_name)
            } else {
                let inits = fields
                    .iter()
                    .map(|f| format!(".noor_{} = {}", f.name, emit_expr(&f.value, program)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("((noor_{}){{ {inits} }})", s.c_name)
            }
        }
        IrExprKind::EnumLit {
            enum_id,
            variant_idx,
            fields,
        } => {
            let e = &program.enums[enum_id.0];
            let v = &e.variants[*variant_idx];
            if is_handle_niche_option(e).is_some() {
                if v.name == "Some" {
                    let val_c = emit_expr(&fields[0], program);
                    emit_option_some_c(*enum_id, &val_c, program)
                } else {
                    emit_option_none_c(*enum_id, program)
                }
            } else if fields.is_empty() {
                format!("((noor_{}){{ .tag = noor_{}_Tag_{} }})", e.c_name, e.c_name, v.name)
            } else {
                let inits = fields
                    .iter()
                    .enumerate()
                    .map(|(i, val)| format!(".f{i} = {}", emit_expr(val, program)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "((noor_{}){{ .tag = noor_{}_Tag_{}, .payload = {{ .v_{} = {{ {inits} }} }} }})",
                    e.c_name, e.c_name, v.name, v.name
                )
            }
        }
        IrExprKind::Unary { op, expr: inner } => {
            let inner_c = emit_expr(inner, program);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner_c})")
        }
        IrExprKind::Binary { left, op, right } => {
            if left.ty == Type::String {
                let eq_call = format!(
                    "noor_str_eq({}, {})",
                    emit_expr(left, program),
                    emit_expr(right, program)
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if left.ty == Type::Span {
                let eq_call = format!(
                    "noor_span_eq({}, {})",
                    emit_expr(left, program),
                    emit_expr(right, program)
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::ArenaRef(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ra = {l_c}; __typeof__({r_c}) __rb = {r_c}; (__ra.gen == __rb.gen && __ra.chunk == __rb.chunk && __ra.off == __rb.off); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::Handle(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ha = {l_c}; __typeof__({r_c}) __hb = {r_c}; (__ha.idx == __hb.idx && __ha.gen == __hb.gen); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            let left_c = emit_expr(left, program);
            let right_c = emit_expr(right, program);
            let op_c = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Mod => "%",
                BinaryOp::Eq => "==",
                BinaryOp::Neq => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Lte => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Gte => ">=",
                BinaryOp::And => "&&",
                BinaryOp::Or => "||",
            };
            format!("({left_c} {op_c} {right_c})")
        }
        IrExprKind::Call { c_callee, args } => {
            let args_c = args
                .iter()
                .map(|arg| emit_call_arg_c(arg, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{c_callee}({args_c})")
        }
        IrExprKind::CallbackCall { callee_c, args } => {
            let mut all_args = Vec::with_capacity(1 + args.len());
            all_args.push(format!("{callee_c}__env"));
            for arg in args {
                all_args.push(emit_call_arg_c(arg, program));
            }
            format!("{callee_c}__fn({})", all_args.join(", "))
        }
        IrExprKind::Clone { expr: inner } => {
            let inner_c = emit_expr(inner, program);
            if type_needs_clone_helper(inner.ty) {
                format!("{}({inner_c})", clone_fn_name(inner.ty, program))
            } else {
                inner_c
            }
        }
        IrExprKind::MutexNew { mutex_id, val } => {
            let mc = &program.mutexes[mutex_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_mutex_new_{mc}({val_c})")
        }
        IrExprKind::MutexLock { mutex, callback } => {
            let Type::Mutex(mid) = mutex.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(mutex, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_mutex_lock_{mc}({m_c}, {cb_c})")
        }
        IrExprKind::MutexGet { expr } => {
            let Type::Mutex(mid) = expr.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(expr, program);
            format!("noor_mutex_get_{mc}({m_c})")
        }
        IrExprKind::RwLockNew { rwlock_id, val } => {
            let rc = &program.rwlocks[rwlock_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_rwlock_new_{rc}({val_c})")
        }
        IrExprKind::RwLockRead { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_read_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockWrite { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_write_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockGet { expr } => {
            let Type::RwLock(rid) = expr.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(expr, program);
            format!("noor_rwlock_get_{rc}({rw_c})")
        }
        IrExprKind::SpawnThread {
            lifted_id,
            captures,
            ..
        } => {
            let args_c = captures
                .iter()
                .map(|c| emit_expr(&c.value, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("noor_spawn_helper_{lifted_id}({args_c})")
        }
        IrExprKind::ThreadJoin { thread } => {
            let Type::Thread(tid) = thread.ty else {
                unreachable!();
            };
            let tc = &program.threads[tid.0].c_name;
            let t_c = emit_expr(thread, program);
            format!("noor_thread_join_{tc}({t_c})")
        }
        IrExprKind::ChannelNew { channel_id } => {
            let cc = &program.channels[channel_id.0].c_name;
            format!("noor_chan_new_{cc}(0LL)")
        }
        IrExprKind::ChannelBounded { channel_id, cap } => {
            let cc = &program.channels[channel_id.0].c_name;
            let cap_c = emit_expr(cap, program);
            format!("noor_chan_new_{cc}({cap_c})")
        }
        IrExprKind::ChannelSender { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_sender_{cc}({ch_c})")
        }
        IrExprKind::ChannelReceiver { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_receiver_{cc}({ch_c})")
        }
        IrExprKind::ChannelSend { channel, val } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({ch_c}).state, {val_c})")
        }
        IrExprKind::ChannelRecv { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_recv_{cc}(({ch_c}).state)")
        }
        IrExprKind::ChannelClose { channel } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_close_{cc}(({ch_c}).state)")
        }
        IrExprKind::SenderSend { sender, val } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({tx_c}).state, {val_c})")
        }
        IrExprKind::SenderClose { sender } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            format!("noor_chan_close_{cc}(({tx_c}).state)")
        }
        IrExprKind::ReceiverRecv { receiver, .. } => {
            let Type::Receiver(rid) = receiver.ty else {
                unreachable!();
            };
            let cid = program.receivers[rid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let rx_c = emit_expr(receiver, program);
            format!("noor_chan_recv_{cc}(({rx_c}).state)")
        }
        IrExprKind::Println { arg } => {
            let arg_c = emit_expr(arg, program);
            match arg.ty {
                Type::Int => format!("printf(\"%lld\\n\", {arg_c})"),
                Type::Float => format!("printf(\"%g\\n\", {arg_c})"),
                Type::Bool => format!("printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::String => {
                    let ptr = emit_place_or_temp_addr(arg, program);
                    format!(
                        "(__extension__ ({{ const noor_String *__ps = {ptr}; printf(\"%.*s\\n\", (int)noor_str_len(__ps), noor_str_ptr(__ps)); }}))"
                    )
                }
                Type::Void
                | Type::Span
                | Type::Arena
                | Type::Ptr
                | Type::File
                | Type::Struct(_)
                | Type::Enum(_)
                | Type::List(_)
                | Type::Map(_)
                | Type::Pool(_)
                | Type::Handle(_)
                | Type::Shared(_)
                | Type::Weak(_)
                | Type::Mutex(_)
                | Type::RwLock(_)
                | Type::Thread(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
                | Type::ArenaRef(_) => {
                    unreachable!("typecheck rejects unsupported types in println")
                }
            }
        }
        IrExprKind::StringByteAt { s, index } => {
            let s_ptr = emit_place_or_temp_addr(s, program);
            let idx_c = emit_expr(index, program);
            format!("noor_str_byte_at({s_ptr}, {idx_c})")
        }
        IrExprKind::StringWithCstr { s, callback } => {
            let s_c = emit_expr(s, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_str_with_cstr({s_c}, {cb_c})")
        }
        IrExprKind::PtrNull => "((void *)0)".to_string(),
        IrExprKind::PtrIsNull { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("(({p_c}) == (void *)0)")
        }
        IrExprKind::PtrOffset { ptr, bytes } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(bytes, program);
            format!("noor_ptr_offset({p_c}, {b_c})")
        }
        IrExprKind::PtrReadByte { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_byte({p_c})")
        }
        IrExprKind::PtrWriteByte { ptr, byte } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(byte, program);
            format!("noor_ptr_write_byte({p_c}, {b_c})")
        }
        IrExprKind::PtrReadInt { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_int({p_c})")
        }
        IrExprKind::PtrWriteInt { ptr, val } => {
            let p_c = emit_expr(ptr, program);
            let v_c = emit_expr(val, program);
            format!("noor_ptr_write_int({p_c}, {v_c})")
        }
        IrExprKind::PtrToString { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_to_string({p_c})")
        }
        IrExprKind::PtrToStringLen { ptr, len } => {
            let p_c = emit_expr(ptr, program);
            let len_c = emit_expr(len, program);
            format!("noor_ptr_to_string_len({p_c}, {len_c})")
        }
        IrExprKind::IntToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_int_to_string({e_c})")
        }
        IrExprKind::ExternCall {
            name,
            args,
            arg_abis,
            ret_abi,
        } => {
            let formatted_args: Vec<String> = args
                .iter()
                .zip(arg_abis.iter())
                .map(|(a, abi)| {
                    let ac = emit_expr(a, program);
                    match abi {
                        ExternAbiType::CInt => format!("(int)({ac})"),
                        ExternAbiType::CUsize => format!("(noor_usize)({ac})"),
                        ExternAbiType::CStr => format!("(const char *)({ac})"),
                        _ => ac,
                    }
                })
                .collect();
            let call = format!("{name}({})", formatted_args.join(", "));
            match ret_abi {
                ExternAbiType::CInt | ExternAbiType::CUsize => format!("((long long)({call}))"),
                ExternAbiType::CStr => format!("((void *)({call}))"),
                _ => call,
            }
        }
        IrExprKind::FileOpen {
            path,
            mode,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let m_c = emit_expr(mode, program);
            format!("noor_file_open_{ec}({p_c}, {m_c})")
        }
        IrExprKind::FileReadAll { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_read_all({f_c})")
        }
        IrExprKind::FileReadLine { file, option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            format!("noor_file_read_line_{ec}({f_ptr})")
        }
        IrExprKind::FileWriteStr {
            file,
            s,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            let s_c = emit_expr(s, program);
            format!("noor_file_write_str_{ec}({f_ptr}, {s_c})")
        }
        IrExprKind::FileFlush { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_flush({f_c})")
        }
        IrExprKind::FileClose { file } => {
            let f_ptr = emit_place_addr(file, program);
            format!("noor_drop_File({f_ptr})")
        }
        IrExprKind::ReadFile { path, result_enum } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            format!("noor_read_file_{ec}({p_c})")
        }
        IrExprKind::WriteFile {
            path,
            contents,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let c_c = emit_expr(contents, program);
            format!("noor_write_file_{ec}({p_c}, {c_c})")
        }
        IrExprKind::StdinReadLine { option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            format!("noor_stdin_read_line_{ec}()")
        }
        IrExprKind::ProgramArgs { list_id } => {
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_program_args_{lc}()")
        }
        IrExprKind::EnumVariantTagIs { expr, tag } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if is_handle_niche_option(e).is_some() {
                if *tag == 0 {
                    format!("(({expr_c}).gen != 0U)")
                } else {
                    format!("(({expr_c}).gen == 0U)")
                }
            } else {
                let vname = &e.variants[*tag].name;
                format!("(({expr_c}).tag == noor_{}_Tag_{vname})", e.c_name)
            }
        }
        IrExprKind::EnumVariantField {
            expr,
            variant_idx,
            field_idx,
        } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if let Some(handle_ty) = is_handle_niche_option(e) {
                let h_c_ty = c_type(handle_ty, program);
                let ec = &e.c_name;
                format!(
                    "(__extension__ ({{ noor_{ec} __nh = ({expr_c}); ({h_c_ty}){{ .idx = __nh.idx, .gen = __nh.gen }}; }}))"
                )
            } else {
                let vname = &e.variants[*variant_idx].name;
                format!("(({expr_c}).payload.v_{vname}.f{field_idx})")
            }
        }
    }
}

fn emit_call_arg_c(arg: &IrCallArg, program: &IrProgram) -> String {
    match arg {
        IrCallArg::Value { mode, expr } => {
            if *mode == ParamMode::Mut {
                emit_place_addr(expr, program)
            } else {
                emit_expr(expr, program)
            }
        }
        IrCallArg::CallbackLiteral { cb_id, captures } => {
            let fn_name = &program.callbacks[*cb_id].fn_c_name;
            if captures.is_empty() {
                format!("0, {fn_name}")
            } else {
                let env_ty = &program.callbacks[*cb_id].env_c_type;
                let mut inits = Vec::with_capacity(captures.len() * 2);
                for cap in captures {
                    match &cap.kind {
                        IrCaptureKind::Value { .. } => {
                            let ptr = if cap.outer_is_mut_param {
                                cap.outer_c_name.clone()
                            } else {
                                format!("&{}", cap.outer_c_name)
                            };
                            inits.push(format!(".{} = {ptr}", cap.field_name));
                        }
                        IrCaptureKind::Callback { .. } => {
                            inits.push(format!(
                                ".{0}__env = {1}__env",
                                cap.field_name, cap.outer_c_name
                            ));
                            inits.push(format!(
                                ".{0}__fn = {1}__fn",
                                cap.field_name, cap.outer_c_name
                            ));
                        }
                    }
                }
                format!("(&(({env_ty}){{ {} }})), {fn_name}", inits.join(", "))
            }
        }
        IrCallArg::CallbackParam { c_name } => {
            format!("{c_name}__env, {c_name}__fn")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ir::lower_and_check, lexer::tokenize, parser::parse, typecheck::check};

    fn emit_src(src: &str) -> String {
        let tokens = tokenize(src).unwrap();
        let program = parse(tokens).unwrap();
        let typed = check(&program).unwrap();
        let ir = lower_and_check(&typed).unwrap();
        emit_program(&ir)
    }

    #[test]
    fn emits_functions_mut_params_and_control_flow() {
        let c_code = emit_src(
            r#"
            fun sum(in x: Int, mut y: Int) Int {
                y += x;
                return y;
            }

            fun main() {
                mut total = 10;
                let res = sum(5, mut total);
                println(res);
            }
        "#,
        );

        assert!(c_code.contains("long long noor_sum(long long noor_x, long long *restrict noor_y)"));
        assert!(c_code.contains("(*noor_y) += noor_x;"));
        assert!(c_code.contains("noor_sum(5LL, &noor_total)"));
        assert!(c_code.contains("printf(\"%lld\\n\", noor_res);"));
    }

    #[test]
    fn emits_generics_enums_and_match() {
        let c_code = emit_src(
            r#"
            struct Box<T> { value: T, }

            impl<T> Box<T> {
                fun new(value: T) Box<T> {
                    return Box<T> { value: value };
                }
            }

            fun safe_div(a: Int, b: Int) Result<Int, Int> {
                if b == 0 {
                    return Err(-1);
                }
                return Ok(a / b);
            }

            fun main() {
                let b = Box<Int>.new(42);
                match safe_div(b.value, 2) {
                    case Ok(v) { println(v); }
                    case Err(code) { println(code); }
                }
            }
        "#,
        );

        assert!(c_code.contains("struct noor_Box__Int {"));
        assert!(c_code.contains("struct noor_Result__Int_Int {"));
        assert!(c_code.contains("noor_Result__Int_Int_Tag_Ok"));
        assert!(c_code.contains("__noor_match_0.tag =="));
    }

    #[test]
    fn emits_deterministic_drops_and_conditional_drop_flags() {
        let c_code = emit_src(
            r#"
            struct Tracker { id: Int, }
            impl Tracker {
                fun drop(mut self) {
                    println(self.id);
                }
            }

            fun consume(move t: Tracker) {
                println(t.id);
            }

            fun demo(flag: Bool) {
                let a = Tracker { id: 1 };
                let b = Tracker { id: 2 };
                if flag {
                    consume(move a);
                }
                println(b.id);
            }

            fun main() {
                demo(true);
            }
        "#,
        );

        assert!(c_code.contains("_Bool __noor_drop_1 = 1;"));
        assert!(c_code.contains("__noor_drop_1 = 0;"));
        assert!(c_code.contains("if (__noor_drop_1) {"));
        assert!(c_code.contains("noor_drop_Tracker(&noor_b);"));
    }

    #[test]
    fn emits_sso_string_and_counted_list_loop() {
        let c_code = emit_src(
            r#"
            fun main() {
                let s = "hello";
                println(s);
                mut nums = [1, 2, 3];
                for mut x in nums {
                    x *= 2;
                }
                println(nums[1]);
            }
        "#,
        );

        assert!(c_code.contains("sizeof(noor_String) == 24"));
        assert!(c_code.contains("long long *__noor_data_"));
        assert!(c_code.contains("noor_list_at_List__Int"));
    }

    #[test]
    fn emits_verified_restrict_and_option_handle_niche_layout() {
        let src = r#"
            struct Holder {
                s: Shared<Int>,
            }
            struct Node {
                val: Int,
                next: Option<Handle<Node>>,
            }
            fun bump_safe(mut x: Int) { x += 1; }
            fun touch_shared(mut h: Holder) {
                h.s.with(fun(v) { println(v); });
            }
            fun main() {
                mut pool = Pool<Node>.new();
                let a = pool.insert(Node { val: 1, next: None });
                mut n = 0;
                bump_safe(mut n);
                mut h = Holder { s: Shared.new(7) };
                touch_shared(mut h);
                let _ = a;
            }
        "#;

        let (c_restrict, _) = crate::compile_to_c_with_options(src, true).unwrap();
        assert!(c_restrict.contains("long long *restrict noor_x"));
        assert!(
            !c_restrict.contains("noor_Holder *restrict"),
            "parameter containing Shared<T> must not emit restrict"
        );
        assert!(c_restrict.contains("struct noor_Option__Handle__Node {\n    unsigned int idx;\n    unsigned int gen;\n};"));
        assert!(!c_restrict.contains("noor_Option__Handle__Node_Tag"));

        let (c_no_restrict, _) = crate::compile_to_c_with_options(src, false).unwrap();
        assert!(c_no_restrict.contains("long long *noor_x)"));
        assert!(!c_no_restrict.contains("restrict"));
    }
}
