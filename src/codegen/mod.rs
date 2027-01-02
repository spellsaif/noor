use std::collections::HashSet;

/// Append formatted text to an infallible `String` buffer without `.unwrap()` noise.
macro_rules! emit {
    ($dst:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let _ = ($dst).write_fmt(::std::format_args!($($arg)*));
    }};
}

/// Append a formatted line to an infallible `String` buffer without `.unwrap()` noise.
macro_rules! emitln {
    ($dst:expr $(,)?) => {{
        ($dst).push('\n');
    }};
    ($dst:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let _ = ($dst).write_fmt(::std::format_args!($($arg)*));
        ($dst).push('\n');
    }};
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmitKind {
    #[default]
    Exe,
    StaticLib,
    Cdylib,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetKind {
    #[default]
    Host,
    Wasm32,
    AndroidArm64,
    IosArm64,
}

impl TargetKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "host" | "native" => Ok(Self::Host),
            "wasm32" | "wasm32-unknown-unknown" | "wasm" => Ok(Self::Wasm32),
            "android-arm64" | "aarch64-linux-android" => Ok(Self::AndroidArm64),
            "ios-arm64" | "aarch64-apple-ios" => Ok(Self::IosArm64),
            other => Err(format!(
                "unknown target '{other}' (expected 'host', 'wasm32', 'android-arm64', or 'ios-arm64')"
            )),
        }
    }

    pub fn is_wasm32(self) -> bool {
        self == Self::Wasm32
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Wasm32 => "wasm32",
            Self::AndroidArm64 => "android-arm64",
            Self::IosArm64 => "ios-arm64",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodegenOptions {
    pub emit_restrict: bool,
    pub debug_info: bool,
    pub emit_kind: EmitKind,
    pub target: TargetKind,
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self {
            emit_restrict: true,
            debug_info: false,
            emit_kind: EmitKind::Exe,
            target: TargetKind::Host,
        }
    }
}

/// Generates minimal-header C code (forward declarations only) from lowered ownership IR.
pub fn emit_program(program: &IrProgram) -> String {
    emit_program_with_options(program, CodegenOptions::default())
}

pub fn emit_program_with_options(program: &IrProgram, opts: CodegenOptions) -> String {
    let mut out = String::new();

    if opts.target.is_wasm32() {
        emit!(out, "#ifndef NOOR_TARGET_WASM32\n#define NOOR_TARGET_WASM32 1\n#endif\n");
    }

    emit!(out, "#if defined(_WIN32)\n#define NOOR_EXPORT __declspec(dllexport)\n#elif defined(__GNUC__) || defined(__clang__)\n#define NOOR_EXPORT __attribute__((visibility(\"default\")))\n#else\n#define NOOR_EXPORT\n#endif\n");

    emit!(out, "#ifdef _WIN32
#if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0600
#undef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#endif
");

    if uses_pthread(program) && !opts.target.is_wasm32() {
        emit!(out, "#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <process.h>
#include <stdlib.h>
typedef CRITICAL_SECTION pthread_mutex_t;
typedef struct {{ SRWLOCK lock; int writer; }} pthread_rwlock_t;
typedef CONDITION_VARIABLE pthread_cond_t;
typedef HANDLE pthread_t;
static inline int pthread_mutex_init(pthread_mutex_t *m, const void *a) {{ (void)a; InitializeCriticalSection(m); return 0; }}
static inline int pthread_mutex_destroy(pthread_mutex_t *m) {{ DeleteCriticalSection(m); return 0; }}
static inline int pthread_mutex_lock(pthread_mutex_t *m) {{ EnterCriticalSection(m); return 0; }}
static inline int pthread_mutex_unlock(pthread_mutex_t *m) {{ LeaveCriticalSection(m); return 0; }}
static inline int pthread_rwlock_init(pthread_rwlock_t *rw, const void *a) {{ (void)a; InitializeSRWLock(&rw->lock); rw->writer = 0; return 0; }}
static inline int pthread_rwlock_destroy(pthread_rwlock_t *rw) {{ (void)rw; return 0; }}
static inline int pthread_rwlock_rdlock(pthread_rwlock_t *rw) {{ AcquireSRWLockShared(&rw->lock); return 0; }}
static inline int pthread_rwlock_wrlock(pthread_rwlock_t *rw) {{ AcquireSRWLockExclusive(&rw->lock); rw->writer = 1; return 0; }}
static inline int pthread_rwlock_unlock(pthread_rwlock_t *rw) {{ if (rw->writer) {{ rw->writer = 0; ReleaseSRWLockExclusive(&rw->lock); }} else {{ ReleaseSRWLockShared(&rw->lock); }} return 0; }}
static inline int pthread_cond_init(pthread_cond_t *c, const void *a) {{ (void)a; InitializeConditionVariable(c); return 0; }}
static inline int pthread_cond_destroy(pthread_cond_t *c) {{ (void)c; return 0; }}
static inline int pthread_cond_wait(pthread_cond_t *c, pthread_mutex_t *m) {{ SleepConditionVariableCS(c, m, INFINITE); return 0; }}
static inline int pthread_cond_signal(pthread_cond_t *c) {{ WakeConditionVariable(c); return 0; }}
static inline int pthread_cond_broadcast(pthread_cond_t *c) {{ WakeAllConditionVariable(c); return 0; }}
typedef struct {{ void *(*fn)(void *); void *arg; }} __noor_win_th_arg;
static unsigned __stdcall __noor_win_th_entry(void *p) {{ __noor_win_th_arg a = *(__noor_win_th_arg *)p; free(p); a.fn(a.arg); return 0; }}
static inline int pthread_create(pthread_t *t, const void *a, void *(*fn)(void *), void *arg) {{ (void)a; __noor_win_th_arg *p = (__noor_win_th_arg *)malloc(sizeof(__noor_win_th_arg)); if (!p) return -1; p->fn = fn; p->arg = arg; uintptr_t h = _beginthreadex(0, 0, __noor_win_th_entry, p, 0, 0); if (!h) {{ free(p); return -1; }} *t = (HANDLE)h; return 0; }}
static inline int pthread_join(pthread_t t, void **ret) {{ (void)ret; WaitForSingleObject(t, INFINITE); CloseHandle(t); return 0; }}
#define NOOR_THREAD_YIELD() SwitchToThread()
#else
#include <pthread.h>
#include <sched.h>
#define NOOR_THREAD_YIELD() sched_yield()
#endif
");
    }
    let has_file = uses_file(program);
    let has_atomics = uses_atomics(program);
    let has_io = program.externs.iter().any(|e| e.name.starts_with("noor_io_"));
    if has_file || has_io {
        emitln!(out, "#include <stdio.h>");
    }
    emitln!(out, "extern int printf(const char *fmt, ...);");
    let has_ptr_ops = uses_ptr_ops(program);
    let has_args = uses_args(program);
    let has_with_cstr = uses_with_cstr(program);
    let with_bytes_lid = with_bytes_list_id(program);
    let uses_alloc = uses_string_or_list(program)
        || !program.futures.is_empty()
        || has_file
        || has_atomics
        || has_ptr_ops
        || has_args
        || has_with_cstr
        || with_bytes_lid.is_some();
    if uses_alloc {
        emit!(out, "typedef __SIZE_TYPE__ noor_usize;
#ifdef NOOR_USE_MIMALLOC
extern void *mi_malloc(noor_usize size);
extern void *mi_realloc(void *ptr, noor_usize size);
extern void mi_free(void *ptr);
#define malloc mi_malloc
#define realloc mi_realloc
#define free mi_free
#else
extern void *malloc(noor_usize size);
extern void *realloc(void *ptr, noor_usize size);
extern void free(void *ptr);
#endif
extern void *memcpy(void *dst, const void *src, noor_usize n);
extern void *memset(void *dst, int c, noor_usize n);
extern int memcmp(const void *a, const void *b, noor_usize n);
extern void *memchr(const void *s, int c, noor_usize n);
");
        if !has_file && !has_io {
            emitln!(out, "extern int snprintf(char *str, noor_usize size, const char *fmt, ...);");
        }
    } else if !program.externs.is_empty() {
        emitln!(out, "typedef __SIZE_TYPE__ noor_usize;");
    }
    if !has_file && !has_io {
        emitln!(out, "extern int fflush(void *stream);");
    }
    emitln!(out, "extern void abort(void);");
    emitln!(out);
    emit_panic_macro_and_fn(&mut out);
    if has_args {
        emitln!(out, "static int __noor_argc = 0;");
        emitln!(out, "static char **__noor_argv = (char **)0;");
    }
    if !program.externs.is_empty() {
        emitln!(out);
        for ext in &program.externs {
            let uses_struct = matches!(ext.return_abi, ExternAbiType::Struct(_))
                || ext
                    .params
                    .iter()
                    .any(|(_, abi, _)| matches!(abi, ExternAbiType::Struct(_)));
            if uses_struct {
                continue;
            }
            let ret_c = abi_c_type(ext.return_abi, program);
            let params_c = if ext.params.is_empty() {
                "void".to_string()
            } else {
                ext.params
                    .iter()
                    .map(|(_, abi, _)| abi_c_type(*abi, program))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            emitln!(out, "extern {ret_c} {}({params_c});", ext.name);
        }
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_net_") || e.name.starts_with("noor_tls_")) {
        emit_net_runtime(&mut out);
    }
    if program.externs.iter().any(|e| e.name.starts_with("noor_tls_")) {
        emit_tls_runtime(&mut out);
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
    emitln!(out);

    if uses_string(program) || has_file || has_ptr_ops || has_args || has_with_cstr || with_bytes_lid.is_some() {
        emit_string_runtime(&mut out);
    }
    if has_file {
        emit!(out, "typedef struct noor_File {{ void *fp; }} noor_File;
NOOR_UNUSED static inline void noor_drop_File(noor_File *f) {{ if (f->fp) {{ fclose((FILE *)f->fp); f->fp = (void *)0; }} }}

");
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
        emitln!(out, "typedef struct noor_{0} noor_{0};", s.c_name);
    }
    for e in &program.enums {
        emitln!(out, "typedef struct noor_{0} noor_{0};", e.c_name);
    }
    for l in &program.lists {
        if let Some(canon) = canonical_list_for(l.id, program) {
            emitln!(
                out,
                "typedef noor_{} noor_{};",
                program.lists[canon.0].c_name, l.c_name
            );
        } else {
            emitln!(out, "typedef struct noor_{0} noor_{0};", l.c_name);
        }
    }
    for m in &program.maps {
        emitln!(out, "typedef struct noor_{0}_Slot noor_{0}_Slot;", m.c_name);
        emitln!(out, "typedef struct noor_{0} noor_{0};", m.c_name);
    }
    if !program.arena_refs.is_empty() {
        emitln!(
            out,
            "typedef struct {{ unsigned long long gen; unsigned int chunk; unsigned int off; }} noor_ArenaRef_raw;"
        );
        for ar in &program.arena_refs {
            emitln!(out, "typedef noor_ArenaRef_raw noor_{};", ar.c_name);
        }
    }
    if !program.handles.is_empty() {
        emitln!(
            out,
            "typedef struct {{ unsigned int idx; unsigned int gen; }} noor_Handle_raw;"
        );
        for h in &program.handles {
            emitln!(out, "typedef noor_Handle_raw noor_{};", h.c_name);
        }
    }
    for p in &program.pools {
        emitln!(out, "typedef struct noor_{0}_Slot noor_{0}_Slot;", p.c_name);
        emitln!(out, "typedef struct noor_{0} noor_{0};", p.c_name);
    }
    for s in &program.shares {
        let w = &program.weaks[s.weak_id.0];
        emitln!(out, "typedef struct noor_{0}_Ctrl noor_{0}_Ctrl;", s.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{0}_Ctrl *ctrl; }} noor_{0};", s.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{1}_Ctrl *ctrl; }} noor_{0};", w.c_name, s.c_name);
    }
    for f in &program.futures {
        emitln!(out, "typedef struct noor_{0} noor_{0};", f.c_name);
    }
    for m in &program.mutexes {
        emitln!(out, "typedef struct noor_{0}_Inner noor_{0}_Inner;", m.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{0}_Inner *inner; }} noor_{0};", m.c_name);
    }
    for r in &program.rwlocks {
        emitln!(out, "typedef struct noor_{0}_Inner noor_{0}_Inner;", r.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{0}_Inner *inner; }} noor_{0};", r.c_name);
    }
    for t in &program.threads {
        emitln!(out, "typedef struct noor_{0}_State noor_{0}_State;", t.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{0}_State *state; }} noor_{0};", t.c_name);
    }
    for c in &program.channels {
        let s = &program.senders[c.sender_id.0];
        let r = &program.receivers[c.receiver_id.0];
        emitln!(out, "typedef struct noor_{0}_Cell noor_{0}_Cell;", c.c_name);
        emitln!(out, "typedef struct noor_{0}_State noor_{0}_State;", c.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{0}_State *state; }} noor_{0};", c.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{1}_State *state; }} noor_{0};", s.c_name, c.c_name);
        emitln!(out, "typedef struct noor_{0} {{ noor_{1}_State *state; }} noor_{0};", r.c_name, c.c_name);
    }
    for dt in &program.dyn_traits {
        emitln!(out, "typedef struct {0}_vtable {0}_vtable;", dt.c_name);
        emitln!(out, "typedef struct {0} {{ void *data; const {0}_vtable *vtable; }} {0};", dt.c_name);
    }
    for bc in &program.box_closures {
        emitln!(out, "typedef struct {0} {0};", bc.c_name);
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
        emitln!(out);
    }

    // Type definitions in topological dependency order.
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) => {
                let s = &program.structs[sid.0];
                emitln!(out, "struct noor_{} {{", s.c_name);
                if s.fields.is_empty() {
                    emitln!(out, "    char _noor_empty;");
                } else {
                    for f in &s.fields {
                        let f_ty = c_type(f.ty, program);
                        emitln!(out, "    {f_ty} noor_{};", f.name);
                    }
                }
                emitln!(out, "}};");
                emitln!(out);
            }
            TypeDecl::Enum(eid) => {
                let e = &program.enums[eid.0];
                emit_enum_def(&mut out, e, program);
            }
            TypeDecl::List(lid) => {
                if canonical_list_for(*lid, program).is_none() {
                    let l = &program.lists[lid.0];
                    let elem_c = c_type(l.elem_ty, program);
                    emitln!(out, "struct noor_{} {{", l.c_name);
                    emit!(out, "    {elem_c} *data;
    long long len;
    long long cap;
}};

");
                }
            }
            TypeDecl::Map(mid) => {
                let m = &program.maps[mid.0];
                emitln!(out, "struct noor_{} {{", m.c_name);
                emitln!(out, "    noor_{}_Slot *slots;", m.c_name);
                emit!(out, "    unsigned char *dists;
    long long len;
    long long cap;
}};

");
            }
            TypeDecl::Pool(pid) => {
                let p = &program.pools[pid.0];
                let elem_c = c_type(p.elem_ty, program);
                emitln!(out, "struct noor_{}_Slot {{", p.c_name);
                emit!(out, "    unsigned int gen;
    unsigned int dense_idx;
}};
");
                emitln!(out, "struct noor_{} {{", p.c_name);
                emitln!(out, "    noor_{}_Slot *slots;", p.c_name);
                emit!(out, "    {elem_c} *values;
    unsigned int *dense_to_slot;
    long long len;
    long long dense_cap;
    long long slot_len;
    long long slot_cap;
    unsigned int free_head;
}};

");
            }
            TypeDecl::Shared(_)
            | TypeDecl::Weak(_)
            | TypeDecl::Mutex(_)
            | TypeDecl::RwLock(_)
            | TypeDecl::Thread(_)
            | TypeDecl::Channel(_)
            | TypeDecl::Sender(_)
            | TypeDecl::Receiver(_)
            | TypeDecl::Future(_)
            | TypeDecl::DynTrait(_) => {}
            TypeDecl::BoxClosure(cid) => {
                let bc = &program.box_closures[cid.0];
                let ret_c = c_type(bc.sig.return_type, program);
                let mut params_c = vec!["void *".to_string()];
                for p in &bc.sig.params {
                    let pt = c_type(p.ty, program);
                    if p.mode == ParamMode::Mut {
                        params_c.push(format!("{pt} *"));
                    } else {
                        params_c.push(pt);
                    }
                }
                emitln!(out, "struct {} {{", bc.c_name);
                emitln!(out, "    void *env;");
                emitln!(out, "    void (*drop_fn)(void *);");
                emitln!(out, "    {ret_c} (*call_fn)({});", params_c.join(", "));
                emitln!(out, "}};");
                emitln!(out);
            }
        }
    }

    // Complete dyn Trait vtable structs after all value types exist.
    for dt in &program.dyn_traits {
        emitln!(out, "struct {}_vtable {{", dt.c_name);
        emitln!(out, "    void (*drop_fn)(void *);");
        for m in &dt.methods {
            let ret_c = c_type(m.return_type, program);
            let mut params_c = vec!["void *".to_string()];
            for (pmode, pty) in &m.params {
                let pt = c_type(*pty, program);
                if *pmode == ParamMode::Mut {
                    params_c.push(format!("{pt} *"));
                } else {
                    params_c.push(pt);
                }
            }
            emitln!(out, "    {ret_c} (*m_{})({});", m.name, params_c.join(", "));
        }
        emitln!(out, "}};");
        emitln!(out);
    }

    // Complete Map_Slot, Shared<T>, Mutex<T>, RwLock<T>, Thread<T>, Channel<T> state structs after value types exist.
    for m in &program.maps {
        let key_c = c_type(m.key_ty, program);
        let val_c = c_type(m.val_ty, program);
        emitln!(out, "struct noor_{}_Slot {{", m.c_name);
        if map_stores_hash(m.key_ty) {
            emitln!(out, "    unsigned long long hash;");
        }
        emit!(out, "    {key_c} key;
    {val_c} val;
}};

");
    }
    for s in &program.shares {
        let elem_c = c_type(s.elem_ty, program);
        emitln!(out, "struct noor_{}_Ctrl {{", s.c_name);
        emit!(out, "    long long strong;
    long long weak;
    {elem_c} val;
}};

");
    }
    for f in &program.futures {
        emitln!(out, "typedef struct noor_{0} noor_{0};", f.c_name);
    }
    for m in &program.mutexes {
        let elem_c = c_type(m.elem_ty, program);
        emitln!(out, "struct noor_{}_Inner {{", m.c_name);
        emit!(out, "    pthread_mutex_t mtx;
    {elem_c} val;
}};

");
    }
    for r in &program.rwlocks {
        let elem_c = c_type(r.elem_ty, program);
        emitln!(out, "struct noor_{}_Inner {{", r.c_name);
        emit!(out, "    pthread_rwlock_t rw;
    {elem_c} val;
}};

");
    }
    for t in &program.threads {
        emitln!(out, "struct noor_{}_State {{", t.c_name);
        emitln!(out, "    pthread_t tid;");
        emitln!(out, "    _Bool joined;");
        if t.ret_ty != Type::Void {
            let ret_c = c_type(t.ret_ty, program);
            emitln!(out, "    _Bool has_ret;");
            emitln!(out, "    {ret_c} ret;");
        }
        emitln!(out, "}};");
        emitln!(out);
    }
    for c in &program.channels {
        let elem_c = c_type(c.elem_ty, program);
        emitln!(out, "struct noor_{}_Cell {{", c.c_name);
        emit!(out, "    long long seq;
    {elem_c} val;
}};
");
        emitln!(out, "struct noor_{}_State {{", c.c_name);
        emit!(out, "    long long enq_pos;
    char _pad1[56];
    long long deq_pos;
    char _pad2[56];
");
        emitln!(out, "    noor_{}_Cell *cells;", c.c_name);
        emit!(out, "    unsigned long long mask;
    _Bool is_pow2;
    long long wait_recv;
    long long wait_send;
    int closed_flag;
    pthread_mutex_t mtx;
    pthread_cond_t not_empty;
    pthread_cond_t not_full;
    {elem_c} *buf;
    long long cap;
    long long head;
    long long len;
    long long cap_limit;
    long long refs;
    long long sender_count;
    _Bool closed;
}};

");
    }
    for th in &program.lifted_threads {
        let st_c = &program.threads[th.thread_id.0].c_name;
        emitln!(out, "typedef struct {{");
        emitln!(out, "    noor_{st_c}_State *state;");
        for (_, field_name, ty) in &th.captures {
            let ct = c_type(*ty, program);
            emitln!(out, "    {ct} {field_name};");
        }
        emitln!(out, "}} {};", th.env_c_type);
        emitln!(out);
    }

    for sp in &program.lifted_scope_spawns {
        if sp.captures.is_empty() {
            continue;
        }
        emitln!(out, "typedef struct {{");
        for (_, cap) in &sp.captures {
            if let IrCaptureKind::Value { ty, .. } = &cap.kind {
                let ct = c_type(*ty, program);
                emitln!(out, "    {ct} *{};", cap.field_name);
            }
        }
        emitln!(out, "}} {};", sp.env_c_type);
        emitln!(out);
    }

    // Callback capture environment structs.
    for cb in &program.callbacks {
        if !cb.captures.is_empty() {
            emitln!(out, "typedef struct {{");
            for cap in &cb.captures {
                match &cap.kind {
                    IrCaptureKind::Value { ty, .. } => {
                        let ct = c_type(*ty, program);
                        emitln!(out, "    {ct} *{};", cap.field_name);
                    }
                    IrCaptureKind::Callback { sig } => {
                        emitln!(out, "    void *{}__env;", cap.field_name);
                        let fn_decl = emit_cb_fn_ptr_decl(
                            &format!("{}__fn", cap.field_name),
                            sig,
                            program,
                            opts,
                        );
                        emitln!(out, "    {fn_decl};");
                    }
                }
            }
            emitln!(out, "}} {};", cb.env_c_type);
            emitln!(out);
        }
    }

    let non_resizing_lists = compute_non_resizing_list_params(program);
    let slice_abi = compute_slice_abi_params(program, &non_resizing_lists);
    let _slice_abi_guard = enter_slice_abi(slice_abi);
    let split_view_cbs = compute_non_resizing_split_callbacks(program, &non_resizing_lists);
    let _split_view_guard = enter_split_view_cbs(split_view_cbs);

    for ext in &program.externs {
        let uses_struct = matches!(ext.return_abi, ExternAbiType::Struct(_))
            || ext
                .params
                .iter()
                .any(|(_, abi, _)| matches!(abi, ExternAbiType::Struct(_)));
        if !uses_struct {
            continue;
        }
        let ret_c = abi_c_type(ext.return_abi, program);
        let params_c = if ext.params.is_empty() {
            "void".to_string()
        } else {
            ext.params
                .iter()
                .map(|(_, abi, _)| abi_c_type(*abi, program))
                .collect::<Vec<_>>()
                .join(", ")
        };
        emitln!(out, "extern {ret_c} {}({params_c});", ext.name);
    }

    let reachable_fns: Option<HashSet<String>> = if opts.emit_kind == EmitKind::Exe {
        Some(compute_reachable_functions(program))
    } else {
        None
    };

    // Forward declarations for all user functions, callbacks, and thread entrypoints.
    for func in &program.functions {
        if let Some(ref rf) = reachable_fns
            && !rf.contains(&func.c_name)
        {
            continue;
        }
        emitln!(out, "{};", emit_signature(func, program, opts));
    }
    for cb in &program.callbacks {
        emitln!(out, "{};", emit_callback_signature(cb, program, opts));
    }
    for th in &program.lifted_threads {
        emitln!(out, "static void *{}(void *__raw);", th.fn_c_name);
    }
    for sp in &program.lifted_scope_spawns {
        emitln!(out, "static void *{}(void *__raw);", sp.fn_c_name);
    }
    emitln!(out);

    // Forward declarations for drop helpers (needed if List<Struct> and Struct drop reference each other).
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) if program.structs[sid.0].needs_drop => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.structs[sid.0].c_name);
            }
            TypeDecl::Enum(eid) if program.enums[eid.0].needs_drop => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.enums[eid.0].c_name);
            }
            TypeDecl::List(lid) => {
                if let Some(canon) = canonical_list_for(*lid, program) {
                    emitln!(
                        out,
                        "#define noor_drop_{0} noor_drop_{1}",
                        program.lists[lid.0].c_name,
                        program.lists[canon.0].c_name
                    );
                } else {
                    emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.lists[lid.0].c_name);
                }
            }
            TypeDecl::Map(mid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.maps[mid.0].c_name);
            }
            TypeDecl::Pool(pid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.pools[pid.0].c_name);
            }
            TypeDecl::Shared(sid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.shares[sid.0].c_name);
            }
            TypeDecl::Weak(wid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.weaks[wid.0].c_name);
            }
            TypeDecl::Mutex(mid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.mutexes[mid.0].c_name);
            }
            TypeDecl::RwLock(rid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.rwlocks[rid.0].c_name);
            }
            TypeDecl::Thread(tid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.threads[tid.0].c_name);
            }
            TypeDecl::Channel(cid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.channels[cid.0].c_name);
            }
            TypeDecl::Sender(sid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.senders[sid.0].c_name);
            }
            TypeDecl::Receiver(rid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v);", program.receivers[rid.0].c_name);
            }
            TypeDecl::DynTrait(did) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}({0} *v);", program.dyn_traits[did.0].c_name);
            }
            TypeDecl::BoxClosure(cid) => {
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{0}({0} *v);", program.box_closures[cid.0].c_name);
            }
            _ => {}
        }
    }
    if !program.decl_order.is_empty() {
        emitln!(out);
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
            TypeDecl::DynTrait(did) => {
                let c = &program.dyn_traits[did.0].c_name;
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{c}({c} *b) {{");
                emitln!(out, "    if (b->data) {{");
                emitln!(out, "        if (b->vtable && b->vtable->drop_fn) b->vtable->drop_fn(b->data);");
                emitln!(out, "        free(b->data);");
                emitln!(out, "        b->data = 0;");
                emitln!(out, "    }}");
                emitln!(out, "}}");
            }
            TypeDecl::BoxClosure(cid) => {
                let c = &program.box_closures[cid.0].c_name;
                emitln!(out, "NOOR_UNUSED static inline void noor_drop_{c}({c} *cl) {{");
                emitln!(out, "    if (cl->env) {{");
                emitln!(out, "        if (cl->drop_fn) cl->drop_fn(cl->env);");
                emitln!(out, "        free(cl->env);");
                emitln!(out, "        cl->env = 0;");
                emitln!(out, "    }}");
                emitln!(out, "}}");
            }
        }
    }

    // Synthesized `clone` helpers only for types actually cloned (including transitive fields).
    let used_clones = collect_used_clones(program);
    for decl in &program.decl_order {
        match decl {
            TypeDecl::Struct(sid) if used_clones.contains(&Type::Struct(*sid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.structs[sid.0].c_name);
            }
            TypeDecl::Enum(eid) if used_clones.contains(&Type::Enum(*eid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.enums[eid.0].c_name);
            }
            TypeDecl::List(lid) if used_clones.contains(&Type::List(*lid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.lists[lid.0].c_name);
            }
            TypeDecl::Map(mid) if used_clones.contains(&Type::Map(*mid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.maps[mid.0].c_name);
            }
            TypeDecl::Pool(pid) if used_clones.contains(&Type::Pool(*pid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.pools[pid.0].c_name);
            }
            TypeDecl::Shared(sid) if used_clones.contains(&Type::Shared(*sid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.shares[sid.0].c_name);
            }
            TypeDecl::Weak(wid) if used_clones.contains(&Type::Weak(*wid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.weaks[wid.0].c_name);
            }
            TypeDecl::Channel(cid) if used_clones.contains(&Type::Channel(*cid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.channels[cid.0].c_name);
            }
            TypeDecl::Sender(sid) if used_clones.contains(&Type::Sender(*sid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.senders[sid.0].c_name);
            }
            TypeDecl::Receiver(rid) if used_clones.contains(&Type::Receiver(*rid)) => {
                emitln!(out, "NOOR_UNUSED static inline noor_{0} noor_clone_{0}(noor_{0} v);", program.receivers[rid.0].c_name);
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
    if let Some(lid) = with_bytes_lid {
        let list_c = format!("noor_{}", program.lists[lid.0].c_name);
        emit!(
            out,
            "NOOR_UNUSED static inline void noor_str_with_bytes(const noor_String *s, void *__env, void (*__cb)(void *, {list_c})) {{\n    {list_c} __v = {{ .data = (unsigned char *)noor_str_ptr(s), .len = noor_str_len(s), .cap = 0LL }};\n    __cb(__env, __v);\n}}\n\n"
        );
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
        emitln!(out, "typedef struct noor_{0} noor_{0};", f.c_name);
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

    // Vtable thunks, static vtables, and Box<dyn Trait>.new helpers.
    for vt in &program.vtables {
        let dt = &program.dyn_traits[vt.dyn_id.0];
        let concrete_c = c_type(vt.concrete_ty, program);
        emitln!(out, "static void {}_drop(void *__p) {{", vt.c_name);
        if type_needs_drop(vt.concrete_ty, program) {
            let dfn = drop_fn_name(vt.concrete_ty, program);
            emitln!(out, "    {dfn}(({concrete_c} *)__p);");
        } else {
            emitln!(out, "    (void)__p;");
        }
        emitln!(out, "}}");
        for (mi, m) in dt.methods.iter().enumerate() {
            let ret_c = c_type(m.return_type, program);
            let mut sig_params = vec!["void *__p".to_string()];
            let mut call_args = Vec::new();
            if m.self_mode == ParamMode::Mut {
                call_args.push(format!("({concrete_c} *)__p"));
            } else {
                call_args.push(format!("*(({concrete_c} *)__p)"));
            }
            for (pi, (pmode, pty)) in m.params.iter().enumerate() {
                let pt = c_type(*pty, program);
                if *pmode == ParamMode::Mut {
                    sig_params.push(format!("{pt} *__a{pi}"));
                } else {
                    sig_params.push(format!("{pt} __a{pi}"));
                }
                call_args.push(format!("__a{pi}"));
            }
            emitln!(
                out,
                "static {ret_c} {}_m_{mi}({}) {{",
                vt.c_name,
                sig_params.join(", ")
            );
            let callee = &vt.method_c_names[mi];
            if m.return_type == Type::Void {
                emitln!(out, "    {callee}({});", call_args.join(", "));
            } else {
                emitln!(out, "    return {callee}({});", call_args.join(", "));
            }
            emitln!(out, "}}");
        }
        emitln!(out, "static const {}_vtable {} = {{", dt.c_name, vt.c_name);
        emitln!(out, "    .drop_fn = {}_drop,", vt.c_name);
        for (mi, m) in dt.methods.iter().enumerate() {
            emitln!(out, "    .m_{} = {}_m_{mi},", m.name, vt.c_name);
        }
        emitln!(out, "}};");
        emitln!(
            out,
            "NOOR_UNUSED static inline {} noor_box_new_{}({concrete_c} __val) {{",
            dt.c_name,
            vt.c_name
        );
        emitln!(
            out,
            "    {concrete_c} *__p = ({concrete_c} *)malloc(sizeof({concrete_c}));"
        );
        emitln!(out, "    if (!__p) noor_panic(\"out of memory in Box.new\");");
        emitln!(out, "    *__p = __val;");
        emitln!(
            out,
            "    return ({}){{ .data = (void *)__p, .vtable = &{} }};",
            dt.c_name,
            vt.c_name
        );
        emitln!(out, "}}");
        emitln!(out);
    }

    // Lifted escaping closure env structs, drop helpers, forward decls, and constructors.
    for cl in &program.lifted_closures {
        let bc = &program.box_closures[cl.closure_id.0];
        let ret_c = c_type(cl.return_type, program);
        let mut fn_params = vec!["void *__raw".to_string()];
        for p in &cl.params {
            if let IrParam::Value { mode, c_name, ty, .. } = p {
                let pt = c_type(*ty, program);
                if *mode == ParamMode::Mut {
                    fn_params.push(format!("{pt} *{c_name}"));
                } else {
                    fn_params.push(format!("{pt} {c_name}"));
                }
            }
        }
        emitln!(
            out,
            "static {ret_c} {}({});",
            cl.fn_c_name,
            fn_params.join(", ")
        );
        if !cl.captures.is_empty() {
            emitln!(out, "typedef struct {} {{", cl.env_c_type);
            for (_, field_name, ty) in &cl.captures {
                let ct = c_type(*ty, program);
                emitln!(out, "    {ct} {field_name};");
            }
            emitln!(out, "}} {};", cl.env_c_type);
            emitln!(out, "static void {}(void *__raw) {{", cl.drop_c_name);
            emitln!(out, "    {0} *__env = ({0} *)__raw;", cl.env_c_type);
            let mut any_drop = false;
            for (_, field_name, ty) in &cl.captures {
                if type_needs_drop(*ty, program) {
                    let dfn = drop_fn_name(*ty, program);
                    emitln!(out, "    {dfn}(&__env->{field_name});");
                    any_drop = true;
                }
            }
            if !any_drop {
                emitln!(out, "    (void)__env;");
            }
            emitln!(out, "}}");
        }
        let ctor_params: Vec<String> = cl
            .captures
            .iter()
            .enumerate()
            .map(|(i, (_, _, ty))| format!("{} __c{i}", c_type(*ty, program)))
            .collect();
        let ctor_sig = if ctor_params.is_empty() {
            "void".to_string()
        } else {
            ctor_params.join(", ")
        };
        emitln!(
            out,
            "NOOR_UNUSED static inline {} noor_clos_new_{}({ctor_sig}) {{",
            bc.c_name,
            cl.id
        );
        if cl.captures.is_empty() {
            emitln!(
                out,
                "    return ({}){{ .env = 0, .drop_fn = 0, .call_fn = {} }};",
                bc.c_name,
                cl.fn_c_name
            );
        } else {
            emitln!(
                out,
                "    {0} *__env = ({0} *)malloc(sizeof({0}));",
                cl.env_c_type
            );
            emitln!(out, "    if (!__env) noor_panic(\"out of memory in closure\");");
            for (i, (_, field_name, _)) in cl.captures.iter().enumerate() {
                emitln!(out, "    __env->{field_name} = __c{i};");
            }
            emitln!(
                out,
                "    return ({}){{ .env = (void *)__env, .drop_fn = {}, .call_fn = {} }};",
                bc.c_name,
                cl.drop_c_name,
                cl.fn_c_name
            );
        }
        emitln!(out, "}}");
        emitln!(out);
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
        async_emit::emit_all_async_frames_and_decls(&mut out, program, reachable_fns.as_ref());
    }

    // Lifted non-escaping scoped callback helpers & lifted thread entrypoints.
    for cb in &program.callbacks {
        emit_callback_def(&mut out, cb, program, opts);
        emitln!(out);
    }
    for th in &program.lifted_threads {
        emit_lifted_thread_def(&mut out, th, program, opts);
        emitln!(out);
    }
    for sp in &program.lifted_scope_spawns {
        emit_lifted_scope_spawn_def(&mut out, sp, program, opts);
        emitln!(out);
    }
    for cl in &program.lifted_closures {
        emit_lifted_closure_def(&mut out, cl, program, opts);
        emitln!(out);
    }

    // Function and method definitions.
    for func in &program.functions {
        if let Some(ref rf) = reachable_fns
            && !rf.contains(&func.c_name)
        {
            continue;
        }
        if func.is_async {
            async_emit::emit_async_function(&mut out, func, program, opts);
        } else {
            emit_function(
                &mut out,
                func,
                program,
                opts,
                non_resizing_lists.get(&func.c_name),
            );
        }
        emitln!(out);
    }

    if opts.emit_kind == EmitKind::Exe {
        // C entry point calling `noor_main`.
        let main_ret = program
            .functions
            .iter()
            .find(|f| f.c_name == "noor_main")
            .map(|f| f.return_type)
            .unwrap_or(Type::Void);

        if has_args {
            emit!(out, "int main(int __noor_main_argc, char **__noor_main_argv) {{
    __noor_argc = __noor_main_argc;
    __noor_argv = __noor_main_argv;
");
        } else {
            emitln!(out, "int main(void) {{");
        }
        if main_ret == Type::Int {
            emitln!(out, "    return (int)noor_main();");
        } else {
            emitln!(out, "    noor_main();");
            emitln!(out, "    return 0;");
        }
        emitln!(out, "}}");
    } else {
        // Library output: emit C-ABI `NOOR_EXPORT` wrappers for top-level C-ABI compatible functions.
        emit_c_abi_exports(&mut out, program);
    }

    out
}

fn is_c_abi_primitive(ty: Type) -> bool {
    matches!(
        ty,
        Type::Int
            | Type::Float
            | Type::Bool
            | Type::Void
            | Type::Int8
            | Type::Int16
            | Type::Int32
            | Type::UInt8
            | Type::UInt16
            | Type::UInt32
            | Type::UInt64
            | Type::Float32
            | Type::Ptr
    )
}

fn is_reserved_c_symbol(name: &str) -> bool {
    matches!(
        name,
        "main" | "malloc" | "realloc" | "free" | "memcpy" | "memset" | "memcmp" | "memchr"
            | "printf" | "snprintf" | "fflush" | "abort" | "exit" | "abs" | "labs"
            | "sin" | "cos" | "tan" | "sqrt" | "pow" | "log" | "exp" | "floor" | "ceil"
    )
}

fn emit_c_abi_exports(out: &mut String, program: &IrProgram) {
    emitln!(out, "/* C-ABI library exports */");
    for func in &program.functions {
        if func.is_async
            || func.name == "main"
            || func.name.starts_with("__noor_")
            || func.name.starts_with("noor_")
            || func.name.contains("::")
            || func.name.contains('.')
            || func.name.contains('$')
        {
            continue;
        }
        if !is_c_abi_primitive(func.return_type) {
            continue;
        }
        let all_in_c_abi = func.params.iter().all(|p| {
            matches!(
                p,
                IrParam::Value {
                    mode: ParamMode::In,
                    ty,
                    ..
                } if is_c_abi_primitive(*ty)
            )
        });
        if !all_in_c_abi {
            continue;
        }
        let export_name = if is_reserved_c_symbol(&func.name) {
            format!("noor_export_{}", func.name)
        } else {
            func.name.clone()
        };
        let ret = c_type(func.return_type, program);
        let param_decls = if func.params.is_empty() {
            "void".to_string()
        } else {
            func.params
                .iter()
                .map(|p| match p {
                    IrParam::Value { c_name, ty, .. } => format!("{} {c_name}", c_type(*ty, program)),
                    IrParam::Callback { .. } => unreachable!(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let call_args = func
            .params
            .iter()
            .map(|p| match p {
                IrParam::Value { c_name, .. } => c_name.clone(),
                IrParam::Callback { .. } => unreachable!(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        emitln!(out, "NOOR_EXPORT {ret} {export_name}({param_decls}) {{");
        if func.return_type == Type::Void {
            emitln!(out, "    {}({call_args});", func.c_name);
        } else {
            emitln!(out, "    return {}({call_args});", func.c_name);
        }
        emitln!(out, "}}");
    }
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
        Type::DynTrait(id) | Type::BoxDynTrait(id) => program.dyn_traits[id.0].c_name.clone(),
        Type::BoxClosure(id) => program.box_closures[id.0].c_name.clone(),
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

fn collect_callees_in_stmts(stmts: &[IrStmt], out: &mut HashSet<String>) {
    let _ = crate::ir::visit::find_in_stmts(
        stmts,
        &mut |s| {
            if let IrStmt::AsyncScopeSpawn { fn_c_name, .. } = s {
                out.insert(fn_c_name.clone());
            }
            None::<()>
        },
        &mut |_| None::<()>,
    );
    let _ = crate::ir::visit::find_in_stmts(stmts, &mut |_| None::<()>, &mut |e| {
        if let IrExprKind::Call { c_callee, .. } = &e.kind {
            out.insert(c_callee.clone());
        }
        None::<()>
    });
}

fn compute_reachable_functions(program: &IrProgram) -> HashSet<String> {
    let mut reachable = HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let enqueue = |name: String, r: &mut HashSet<String>, q: &mut std::collections::VecDeque<String>| {
        if r.insert(name.clone()) {
            q.push_back(name);
        }
    };

    if program.functions.iter().any(|f| f.c_name == "noor_main") {
        enqueue("noor_main".to_string(), &mut reachable, &mut queue);
    } else {
        // No main entrypoint (e.g. library or test harness without noor_main): keep all.
        return program.functions.iter().map(|f| f.c_name.clone()).collect();
    }

    for st in &program.structs {
        if let Some(df) = &st.drop_fn {
            enqueue(df.clone(), &mut reachable, &mut queue);
        }
    }
    for vt in &program.vtables {
        for m in &vt.method_c_names {
            enqueue(m.clone(), &mut reachable, &mut queue);
        }
    }
    let mut seed_calls = HashSet::new();
    for cb in &program.callbacks {
        collect_callees_in_stmts(&cb.body, &mut seed_calls);
    }
    for th in &program.lifted_threads {
        collect_callees_in_stmts(&th.body, &mut seed_calls);
    }
    for sp in &program.lifted_scope_spawns {
        collect_callees_in_stmts(&sp.body, &mut seed_calls);
    }
    for cl in &program.lifted_closures {
        collect_callees_in_stmts(&cl.body, &mut seed_calls);
    }
    for c in seed_calls {
        enqueue(c, &mut reachable, &mut queue);
    }

    let fn_map: std::collections::HashMap<&str, &IrFunction> = program
        .functions
        .iter()
        .map(|f| (f.c_name.as_str(), f))
        .collect();

    while let Some(cur) = queue.pop_front() {
        if let Some(func) = fn_map.get(cur.as_str()) {
            let mut found = HashSet::new();
            collect_callees_in_stmts(&func.body, &mut found);
            for callee in found {
                enqueue(callee, &mut reachable, &mut queue);
            }
        }
    }
    reachable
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
