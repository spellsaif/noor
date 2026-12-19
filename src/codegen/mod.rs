use std::collections::HashSet;
use std::fmt::Write;

mod async_emit;
mod concurrency;
mod containers;
mod emit;
mod runtime;

use concurrency::*;
use containers::*;
use emit::*;
use runtime::*;

use crate::ast::*;
use crate::ir::*;
use crate::typecheck::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodegenOptions {
    pub emit_restrict: bool,
    pub debug_info: bool,
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self {
            emit_restrict: true,
            debug_info: false,
        }
    }
}

/// Generates minimal-header C code (forward declarations only) from lowered ownership IR.
pub fn emit_program(program: &IrProgram) -> String {
    emit_program_with_options(program, CodegenOptions::default())
}

pub fn emit_program_with_options(program: &IrProgram, opts: CodegenOptions) -> String {
    let mut out = String::new();

    writeln!(out, "#ifdef _WIN32").unwrap();
    writeln!(out, "#if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0600").unwrap();
    writeln!(out, "#undef _WIN32_WINNT").unwrap();
    writeln!(out, "#define _WIN32_WINNT 0x0600").unwrap();
    writeln!(out, "#endif").unwrap();
    writeln!(out, "#endif").unwrap();

    if uses_pthread(program) {
        writeln!(out, "#ifdef _WIN32").unwrap();
        writeln!(out, "#ifndef WIN32_LEAN_AND_MEAN").unwrap();
        writeln!(out, "#define WIN32_LEAN_AND_MEAN").unwrap();
        writeln!(out, "#endif").unwrap();
        writeln!(out, "#include <windows.h>").unwrap();
        writeln!(out, "#include <process.h>").unwrap();
        writeln!(out, "#include <stdlib.h>").unwrap();
        writeln!(out, "typedef CRITICAL_SECTION pthread_mutex_t;").unwrap();
        writeln!(out, "typedef struct {{ SRWLOCK lock; int writer; }} pthread_rwlock_t;").unwrap();
        writeln!(out, "typedef CONDITION_VARIABLE pthread_cond_t;").unwrap();
        writeln!(out, "typedef HANDLE pthread_t;").unwrap();
        writeln!(out, "static inline int pthread_mutex_init(pthread_mutex_t *m, const void *a) {{ (void)a; InitializeCriticalSection(m); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_mutex_destroy(pthread_mutex_t *m) {{ DeleteCriticalSection(m); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_mutex_lock(pthread_mutex_t *m) {{ EnterCriticalSection(m); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_mutex_unlock(pthread_mutex_t *m) {{ LeaveCriticalSection(m); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_rwlock_init(pthread_rwlock_t *rw, const void *a) {{ (void)a; InitializeSRWLock(&rw->lock); rw->writer = 0; return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_rwlock_destroy(pthread_rwlock_t *rw) {{ (void)rw; return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_rwlock_rdlock(pthread_rwlock_t *rw) {{ AcquireSRWLockShared(&rw->lock); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_rwlock_wrlock(pthread_rwlock_t *rw) {{ AcquireSRWLockExclusive(&rw->lock); rw->writer = 1; return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_rwlock_unlock(pthread_rwlock_t *rw) {{ if (rw->writer) {{ rw->writer = 0; ReleaseSRWLockExclusive(&rw->lock); }} else {{ ReleaseSRWLockShared(&rw->lock); }} return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_cond_init(pthread_cond_t *c, const void *a) {{ (void)a; InitializeConditionVariable(c); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_cond_destroy(pthread_cond_t *c) {{ (void)c; return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_cond_wait(pthread_cond_t *c, pthread_mutex_t *m) {{ SleepConditionVariableCS(c, m, INFINITE); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_cond_signal(pthread_cond_t *c) {{ WakeConditionVariable(c); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_cond_broadcast(pthread_cond_t *c) {{ WakeAllConditionVariable(c); return 0; }}").unwrap();
        writeln!(out, "typedef struct {{ void *(*fn)(void *); void *arg; }} __noor_win_th_arg;").unwrap();
        writeln!(out, "static unsigned __stdcall __noor_win_th_entry(void *p) {{ __noor_win_th_arg a = *(__noor_win_th_arg *)p; free(p); a.fn(a.arg); return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_create(pthread_t *t, const void *a, void *(*fn)(void *), void *arg) {{ (void)a; __noor_win_th_arg *p = (__noor_win_th_arg *)malloc(sizeof(__noor_win_th_arg)); if (!p) return -1; p->fn = fn; p->arg = arg; uintptr_t h = _beginthreadex(0, 0, __noor_win_th_entry, p, 0, 0); if (!h) {{ free(p); return -1; }} *t = (HANDLE)h; return 0; }}").unwrap();
        writeln!(out, "static inline int pthread_join(pthread_t t, void **ret) {{ (void)ret; WaitForSingleObject(t, INFINITE); CloseHandle(t); return 0; }}").unwrap();
        writeln!(out, "#else").unwrap();
        writeln!(out, "#include <pthread.h>").unwrap();
        writeln!(out, "#endif").unwrap();
    }
    let has_file = uses_file(program);
    let has_atomics = uses_atomics(program);
    let has_io = program.externs.iter().any(|e| e.name.starts_with("noor_io_"));
    if has_file || has_io {
        writeln!(out, "#include <stdio.h>").unwrap();
    }
    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    let has_ptr_ops = uses_ptr_ops(program);
    let has_args = uses_args(program);
    let has_with_cstr = uses_with_cstr(program);
    let uses_alloc = uses_string_or_list(program)
        || !program.futures.is_empty()
        || has_file
        || has_atomics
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
        writeln!(out, "extern void *memchr(const void *s, int c, noor_usize n);").unwrap();
        if !has_file && !has_io {
            writeln!(out, "extern int snprintf(char *str, noor_usize size, const char *fmt, ...);").unwrap();
        }
    } else if !program.externs.is_empty() {
        writeln!(out, "typedef __SIZE_TYPE__ noor_usize;").unwrap();
    }
    if !has_file && !has_io {
        writeln!(out, "extern int fflush(void *stream);").unwrap();
    }
    writeln!(out, "extern void abort(void);").unwrap();
    writeln!(out).unwrap();
    emit_panic_macro_and_fn(&mut out);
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
    if program.externs.iter().any(|e| e.name.starts_with("noor_net_")) {
        emit_net_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_time_")) {
        emit_time_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_fs_")) {
        emit_fs_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_env_")) {
        emit_env_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_proc_")) {
        emit_process_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_math_")) {
        emit_math_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_rand_")) {
        emit_rand_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_bytes_")) {
        emit_bytes_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_crypto_")) {
        emit_crypto_runtime(&mut out);
    }
    if has_io {
        emit_io_runtime(&mut out);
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
    if has_atomics {
        emit_atomics_runtime(&mut out);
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
        if let Some(canon) = canonical_list_for(l.id, program) {
            writeln!(
                out,
                "typedef noor_{} noor_{};",
                program.lists[canon.0].c_name, l.c_name
            )
            .unwrap();
        } else {
            writeln!(out, "typedef struct noor_{0} noor_{0};", l.c_name).unwrap();
        }
    }
    for m in &program.maps {
        writeln!(out, "typedef struct noor_{0}_Slot noor_{0}_Slot;", m.c_name).unwrap();
        writeln!(out, "typedef struct noor_{0} noor_{0};", m.c_name).unwrap();
    }
    if !program.arena_refs.is_empty() {
        writeln!(
            out,
            "typedef struct {{ unsigned long long gen; unsigned int chunk; unsigned int off; }} noor_ArenaRef_raw;"
        )
        .unwrap();
        for ar in &program.arena_refs {
            writeln!(out, "typedef noor_ArenaRef_raw noor_{};", ar.c_name).unwrap();
        }
    }
    if !program.handles.is_empty() {
        writeln!(
            out,
            "typedef struct {{ unsigned int idx; unsigned int gen; }} noor_Handle_raw;"
        )
        .unwrap();
        for h in &program.handles {
            writeln!(out, "typedef noor_Handle_raw noor_{};", h.c_name).unwrap();
        }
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
    for f in &program.futures {
        writeln!(out, "typedef struct noor_{0} noor_{0};", f.c_name).unwrap();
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
                if canonical_list_for(*lid, program).is_none() {
                    let l = &program.lists[lid.0];
                    let elem_c = c_type(l.elem_ty, program);
                    writeln!(out, "struct noor_{} {{", l.c_name).unwrap();
                    writeln!(out, "    {elem_c} *data;").unwrap();
                    writeln!(out, "    long long len;").unwrap();
                    writeln!(out, "    long long cap;").unwrap();
                    writeln!(out, "}};").unwrap();
                    writeln!(out).unwrap();
                }
            }
            TypeDecl::Map(mid) => {
                let m = &program.maps[mid.0];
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
            | TypeDecl::Receiver(_)
            | TypeDecl::Future(_) => {}
        }
    }

    // Complete Map_Slot, Shared<T>, Mutex<T>, RwLock<T>, Thread<T>, Channel<T> state structs after value types exist.
    for m in &program.maps {
        let key_c = c_type(m.key_ty, program);
        let val_c = c_type(m.val_ty, program);
        writeln!(out, "struct noor_{}_Slot {{", m.c_name).unwrap();
        if map_stores_hash(m.key_ty) {
            writeln!(out, "    unsigned long long hash;").unwrap();
        }
        writeln!(out, "    {key_c} key;").unwrap();
        writeln!(out, "    {val_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for s in &program.shares {
        let elem_c = c_type(s.elem_ty, program);
        writeln!(out, "struct noor_{}_Ctrl {{", s.c_name).unwrap();
        writeln!(out, "    long long strong;").unwrap();
        writeln!(out, "    long long weak;").unwrap();
        writeln!(out, "    {elem_c} val;").unwrap();
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }
    for f in &program.futures {
        writeln!(out, "typedef struct noor_{0} noor_{0};", f.c_name).unwrap();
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

    for sp in &program.lifted_scope_spawns {
        if sp.captures.is_empty() {
            continue;
        }
        writeln!(out, "typedef struct {{").unwrap();
        for (_, cap) in &sp.captures {
            if let IrCaptureKind::Value { ty, .. } = &cap.kind {
                let ct = c_type(*ty, program);
                writeln!(out, "    {ct} *{};", cap.field_name).unwrap();
            }
        }
        writeln!(out, "}} {};", sp.env_c_type).unwrap();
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
    for sp in &program.lifted_scope_spawns {
        writeln!(out, "static void *{}(void *__raw);", sp.fn_c_name).unwrap();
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
                if let Some(canon) = canonical_list_for(*lid, program) {
                    writeln!(
                        out,
                        "#define noor_drop_{0} noor_drop_{1}",
                        program.lists[lid.0].c_name,
                        program.lists[canon.0].c_name
                    )
                    .unwrap();
                } else {
                    writeln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.lists[lid.0].c_name).unwrap();
                }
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
            TypeDecl::Future(_) => {}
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
    for f in &program.futures {
        writeln!(out, "typedef struct noor_{0} noor_{0};", f.c_name).unwrap();
    }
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
    if !program.lifted_scope_spawns.is_empty() {
        emit_sync_scope_runtime_helpers(&mut out);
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
    emit_string_try_slice_helper(&mut out, program);

    if !program.futures.is_empty() {
        async_emit::emit_all_async_frames_and_decls(&mut out, program);
    }

    // Lifted non-escaping scoped callback helpers & lifted thread entrypoints.
    for cb in &program.callbacks {
        emit_callback_def(&mut out, cb, program, opts);
        writeln!(out).unwrap();
    }
    for th in &program.lifted_threads {
        emit_lifted_thread_def(&mut out, th, program, opts);
        writeln!(out).unwrap();
    }
    for sp in &program.lifted_scope_spawns {
        emit_lifted_scope_spawn_def(&mut out, sp, program, opts);
        writeln!(out).unwrap();
    }

    // Function and method definitions.
    for func in &program.functions {
        if func.is_async {
            async_emit::emit_async_function(&mut out, func, program, opts);
        } else {
            emit_function(&mut out, func, program, opts);
        }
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
        writeln!(out, "int main(int __noor_main_argc, char **__noor_main_argv) {{").unwrap();
        writeln!(out, "    __noor_argc = __noor_main_argc;").unwrap();
        writeln!(out, "    __noor_argv = __noor_main_argv;").unwrap();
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


pub(super) fn canonical_list_for(lid: ListId, program: &IrProgram) -> Option<ListId> {
    let key = match program.lists[lid.0].elem_ty {
        Type::Handle(_) => 1u8,
        Type::ArenaRef(_) => 2u8,
        Type::Ptr => 3u8,
        _ => return None,
    };
    for decl in &program.decl_order {
        if let TypeDecl::List(other_id) = *decl {
            let other_key = match program.lists[other_id.0].elem_ty {
                Type::Handle(_) => 1u8,
                Type::ArenaRef(_) => 2u8,
                Type::Ptr => 3u8,
                _ => continue,
            };
            if other_key == key {
                return if other_id == lid { None } else { Some(other_id) };
            }
        }
    }
    None
}

pub(super) fn c_type(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Int32 => "int".to_string(),
        Type::Int16 => "short".to_string(),
        Type::Int8 => "signed char".to_string(),
        Type::UInt64 => "unsigned long long".to_string(),
        Type::UInt32 => "unsigned int".to_string(),
        Type::UInt16 => "unsigned short".to_string(),
        Type::UInt8 => "unsigned char".to_string(),
        Type::Float => "double".to_string(),
        Type::Float32 => "float".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::String => "noor_String".to_string(),
        Type::Span => "noor_Span".to_string(),
        Type::Arena => "noor_Arena".to_string(),
        Type::Ptr => "void *".to_string(),
        Type::File => "noor_File".to_string(),
        Type::AtomicInt => "noor_AtomicInt".to_string(),
        Type::AtomicBool => "noor_AtomicBool".to_string(),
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
        Type::Future(id) => format!("noor_{}", program.futures[id.0].c_name),
    }
}

pub(super) fn type_contains_shared(ty: Type, program: &IrProgram) -> bool {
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

pub(super) fn mut_ptr_qual(ty: Type, program: &IrProgram, opts: CodegenOptions) -> &'static str {
    if opts.emit_restrict && !type_contains_shared(ty, program) {
        "restrict "
    } else {
        ""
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
        assert!(c_code.contains("*__noor_slot_0 = ((long long)((unsigned long long)(*__noor_slot_0) + (unsigned long long)(noor_x)));"));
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
