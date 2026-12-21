
use super::*;

pub(super) fn emit_shared_drop_helper(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
    let sc = &s.c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{sc}(noor_{sc} *v) {{
    if (!v || !v->ctrl) return;
    noor_{sc}_Ctrl *c = v->ctrl;
    v->ctrl = 0;
    if (__atomic_fetch_sub(&c->strong, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{
");
    if type_needs_drop(s.elem_ty, program) {
        let h = drop_fn_name(s.elem_ty, program);
        emitln!(out, "        {h}(&c->val);");
    }
    emit!(out, "        if (__atomic_fetch_sub(&c->weak, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{
            free(c);
        }}
    }}
}}

");
}

pub(super) fn emit_weak_drop_helper(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
    let wc = &w.c_name;
    let sc = &program.shares[w.shared_id.0].c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{wc}(noor_{wc} *v) {{
    if (!v || !v->ctrl) return;
    noor_{sc}_Ctrl *c = v->ctrl;
    v->ctrl = 0;
    if (__atomic_fetch_sub(&c->weak, 1LL, __ATOMIC_ACQ_REL) == 1LL) {{
        free(c);
    }}
}}

");
}

pub(super) fn emit_shared_clone_helper(out: &mut String, s: &MonoSharedDef) {
    let sc = &s.c_name;
    emit!(out, "NOOR_UNUSED static inline noor_{sc} noor_clone_{sc}(noor_{sc} v) {{
    if (v.ctrl) __atomic_fetch_add(&v.ctrl->strong, 1LL, __ATOMIC_RELAXED);
    return v;
}}

");
}

pub(super) fn emit_weak_clone_helper(out: &mut String, w: &MonoWeakDef, _program: &IrProgram) {
    let wc = &w.c_name;
    emit!(out, "NOOR_UNUSED static inline noor_{wc} noor_clone_{wc}(noor_{wc} v) {{
    if (v.ctrl) __atomic_fetch_add(&v.ctrl->weak, 1LL, __ATOMIC_RELAXED);
    return v;
}}

");
}

pub(super) fn emit_mutex_drop_helper(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
    let mc = &m.c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{mc}(noor_{mc} *v) {{
    if (!v || !v->inner) return;
    noor_{mc}_Inner *in = v->inner;
    v->inner = 0;
    pthread_mutex_destroy(&in->mtx);
");
    if type_needs_drop(m.elem_ty, program) {
        let h = drop_fn_name(m.elem_ty, program);
        emitln!(out, "    {h}(&in->val);");
    }
    emit!(out, "    free(in);
}}

");
}

pub(super) fn emit_rwlock_drop_helper(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
    let rc = &r.c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{rc}(noor_{rc} *v) {{
    if (!v || !v->inner) return;
    noor_{rc}_Inner *in = v->inner;
    v->inner = 0;
    pthread_rwlock_destroy(&in->rw);
");
    if type_needs_drop(r.elem_ty, program) {
        let h = drop_fn_name(r.elem_ty, program);
        emitln!(out, "    {h}(&in->val);");
    }
    emit!(out, "    free(in);
}}

");
}

pub(super) fn emit_thread_drop_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
    let tc = &t.c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{tc}(noor_{tc} *v) {{
    if (!v || !v->state) return;
    noor_{tc}_State *st = v->state;
    v->state = 0;
    if (!st->joined) {{
        st->joined = 1;
        pthread_join(st->tid, 0);
");
    if t.ret_ty != Type::Void && type_needs_drop(t.ret_ty, program) {
        let h = drop_fn_name(t.ret_ty, program);
        emitln!(out, "        if (st->has_ret) {h}(&st->ret);");
    }
    emit!(out, "    }}
    free(st);
}}

");
}

pub(super) fn emit_channel_free_and_drop_helper(out: &mut String, c: &MonoChannelDef, program: &IrProgram) {
    let cc = &c.c_name;
    emitln!(out, "NOOR_UNUSED static inline void noor_chan_free_{cc}(noor_{cc}_State *st) {{");
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        emit!(out, "    if (st->cap_limit > 0LL) {{
        long long d = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);
        long long e = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);
        for (long long pos = d; pos < e; pos++) {{
            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);
            if (__atomic_load_n(&st->cells[slot].seq, __ATOMIC_RELAXED) == pos + 1LL) {{
                {h}(&st->cells[slot].val);
            }}
        }}
    }} else {{
        for (long long i = 0LL; i < st->len; i++) {{
            long long idx = (st->head + i) % st->cap;
            {h}(&st->buf[idx]);
        }}
    }}
");
    }
    emit!(out, "    free(st->cells);
    free(st->buf);
    pthread_cond_destroy(&st->not_empty);
    pthread_cond_destroy(&st->not_full);
    pthread_mutex_destroy(&st->mtx);
    free(st);
}}
NOOR_UNUSED static inline void noor_drop_{cc}(noor_{cc} *v) {{
    if (!v || !v->state) return;
    noor_{cc}_State *st = v->state;
    v->state = 0;
    pthread_mutex_lock(&st->mtx);
    st->refs -= 1LL;
    long long rem = st->refs;
    pthread_mutex_unlock(&st->mtx);
    if (rem == 0LL) noor_chan_free_{cc}(st);
}}

");
}

pub(super) fn emit_sender_drop_helper(out: &mut String, s: &MonoSenderDef, program: &IrProgram) {
    let sc = &s.c_name;
    let cc = &program.channels[s.channel_id.0].c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{sc}(noor_{sc} *v) {{
    if (!v || !v->state) return;
    noor_{cc}_State *st = v->state;
    v->state = 0;
    pthread_mutex_lock(&st->mtx);
    st->sender_count -= 1LL;
    if (st->sender_count <= 0LL) {{
        st->closed = 1;
        __atomic_store_n(&st->closed_flag, 1, __ATOMIC_RELEASE);
        pthread_cond_broadcast(&st->not_empty);
        pthread_cond_broadcast(&st->not_full);
    }}
    st->refs -= 1LL;
    long long rem = st->refs;
    pthread_mutex_unlock(&st->mtx);
    if (rem == 0LL) noor_chan_free_{cc}(st);
}}

");
}

pub(super) fn emit_receiver_drop_helper(out: &mut String, r: &MonoReceiverDef, program: &IrProgram) {
    let rc = &r.c_name;
    let cc = &program.channels[r.channel_id.0].c_name;
    emit!(out, "NOOR_UNUSED static inline void noor_drop_{rc}(noor_{rc} *v) {{
    if (!v || !v->state) return;
    noor_{cc}_State *st = v->state;
    v->state = 0;
    pthread_mutex_lock(&st->mtx);
    st->refs -= 1LL;
    long long rem = st->refs;
    pthread_mutex_unlock(&st->mtx);
    if (rem == 0LL) noor_chan_free_{cc}(st);
}}

");
}

pub(super) fn emit_channel_clone_helper(out: &mut String, c: &MonoChannelDef) {
    let cc = &c.c_name;
    emit!(out, "NOOR_UNUSED static inline noor_{cc} noor_clone_{cc}(noor_{cc} v) {{
    if (v.state) {{
        pthread_mutex_lock(&v.state->mtx);
        v.state->refs += 1LL;
        pthread_mutex_unlock(&v.state->mtx);
    }}
    return v;
}}

");
}

pub(super) fn emit_sender_clone_helper(out: &mut String, s: &MonoSenderDef) {
    let sc = &s.c_name;
    emit!(out, "NOOR_UNUSED static inline noor_{sc} noor_clone_{sc}(noor_{sc} v) {{
    if (v.state) {{
        pthread_mutex_lock(&v.state->mtx);
        v.state->refs += 1LL;
        v.state->sender_count += 1LL;
        pthread_mutex_unlock(&v.state->mtx);
    }}
    return v;
}}

");
}

pub(super) fn emit_receiver_clone_helper(out: &mut String, r: &MonoReceiverDef) {
    let rc = &r.c_name;
    emit!(out, "NOOR_UNUSED static inline noor_{rc} noor_clone_{rc}(noor_{rc} v) {{
    if (v.state) {{
        pthread_mutex_lock(&v.state->mtx);
        v.state->refs += 1LL;
        pthread_mutex_unlock(&v.state->mtx);
    }}
    return v;
}}

");
}


pub(super) fn emit_shared_runtime_helpers(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
    let sc = &s.c_name;
    let wc = &program.weaks[s.weak_id.0].c_name;
    let elem_c = c_type(s.elem_ty, program);

    emit!(out, "NOOR_UNUSED static inline noor_{sc} noor_shared_new_{sc}({elem_c} val) {{
    noor_{sc}_Ctrl *c = (noor_{sc}_Ctrl *)malloc(sizeof(noor_{sc}_Ctrl));
    if (NOOR_UNLIKELY(!c)) noor_panic(\"out of memory\");
    __atomic_store_n(&c->strong, 1LL, __ATOMIC_RELAXED);
    __atomic_store_n(&c->weak, 1LL, __ATOMIC_RELAXED);
    c->val = val;
    return (noor_{sc}){{ c }};
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_shared_with_{sc}(noor_{sc} s, void *__env, void (*__cb)(void *, {elem_c})) {{
    __cb(__env, s.ctrl->val);
}}
");

    if s.elem_ty.is_copy() {
        emit!(out, "NOOR_UNUSED static inline {elem_c} noor_shared_get_{sc}(noor_{sc} s) {{
    return s.ctrl->val;
}}
");
    }

    emit!(out, "NOOR_UNUSED static inline noor_{wc} noor_shared_downgrade_{sc}(noor_{sc} s) {{
    __atomic_fetch_add(&s.ctrl->weak, 1LL, __ATOMIC_RELAXED);
    return (noor_{wc}){{ s.ctrl }};
}}
");

    emit!(out, "NOOR_UNUSED static inline long long noor_shared_strong_count_{sc}(noor_{sc} s) {{
    return __atomic_load_n(&s.ctrl->strong, __ATOMIC_ACQUIRE);
}}
");

    emit!(out, "NOOR_UNUSED static inline long long noor_shared_weak_count_{sc}(noor_{sc} s) {{
    long long w = __atomic_load_n(&s.ctrl->weak, __ATOMIC_ACQUIRE);
    long long st = __atomic_load_n(&s.ctrl->strong, __ATOMIC_ACQUIRE);
    return (st > 0LL && w > 0LL) ? (w - 1LL) : w;
}}

");
}

pub(super) fn emit_weak_runtime_helpers(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
    let wc = &w.c_name;
    let sc = &program.shares[w.shared_id.0].c_name;

    emit!(out, "NOOR_UNUSED static inline long long noor_weak_strong_count_{wc}(noor_{wc} w) {{
    return __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);
}}
");

    emit!(out, "NOOR_UNUSED static inline long long noor_weak_weak_count_{wc}(noor_{wc} w) {{
    long long wc = __atomic_load_n(&w.ctrl->weak, __ATOMIC_ACQUIRE);
    long long st = __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);
    return (st > 0LL && wc > 0LL) ? (wc - 1LL) : wc;
}}
");

    if let Some(opt_eid) = find_weak_upgrade_enum(w.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_weak_upgrade_{wc}(noor_{wc} w) {{
    long long cur = __atomic_load_n(&w.ctrl->strong, __ATOMIC_ACQUIRE);
    while (cur > 0LL) {{
        if (__atomic_compare_exchange_n(&w.ctrl->strong, &cur, cur + 1LL, 0, __ATOMIC_ACQ_REL, __ATOMIC_RELAXED)) {{
            return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = (noor_{sc}){{ w.ctrl }} }} }} }};
        }}
    }}
    return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }};
}}
");
    }
    emitln!(out);
}

pub(super) fn emit_mutex_runtime_helpers(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
    let mc = &m.c_name;
    let elem_c = c_type(m.elem_ty, program);
    emit!(out, "NOOR_UNUSED static inline noor_{mc} noor_mutex_new_{mc}({elem_c} val) {{
    noor_{mc}_Inner *in = (noor_{mc}_Inner *)malloc(sizeof(noor_{mc}_Inner));
    if (NOOR_UNLIKELY(!in)) noor_panic(\"out of memory\");
    pthread_mutex_init(&in->mtx, 0);
    in->val = val;
    return (noor_{mc}){{ in }};
}}
NOOR_UNUSED static inline void noor_mutex_lock_{mc}(noor_{mc} m, void *__env, void (*__cb)(void *, {elem_c} *)) {{
    pthread_mutex_lock(&m.inner->mtx);
    __cb(__env, &m.inner->val);
    pthread_mutex_unlock(&m.inner->mtx);
}}
");
    if m.elem_ty.is_copy() {
        emit!(out, "NOOR_UNUSED static inline {elem_c} noor_mutex_get_{mc}(noor_{mc} m) {{
    pthread_mutex_lock(&m.inner->mtx);
    {elem_c} out = m.inner->val;
    pthread_mutex_unlock(&m.inner->mtx);
    return out;
}}
");
    }
    emitln!(out);
}

pub(super) fn emit_rwlock_runtime_helpers(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
    let rc = &r.c_name;
    let elem_c = c_type(r.elem_ty, program);
    emit!(out, "NOOR_UNUSED static inline noor_{rc} noor_rwlock_new_{rc}({elem_c} val) {{
    noor_{rc}_Inner *in = (noor_{rc}_Inner *)malloc(sizeof(noor_{rc}_Inner));
    if (NOOR_UNLIKELY(!in)) noor_panic(\"out of memory\");
    pthread_rwlock_init(&in->rw, 0);
    in->val = val;
    return (noor_{rc}){{ in }};
}}
NOOR_UNUSED static inline void noor_rwlock_read_{rc}(noor_{rc} rw, void *__env, void (*__cb)(void *, {elem_c})) {{
    pthread_rwlock_rdlock(&rw.inner->rw);
    __cb(__env, rw.inner->val);
    pthread_rwlock_unlock(&rw.inner->rw);
}}
NOOR_UNUSED static inline void noor_rwlock_write_{rc}(noor_{rc} rw, void *__env, void (*__cb)(void *, {elem_c} *)) {{
    pthread_rwlock_wrlock(&rw.inner->rw);
    __cb(__env, &rw.inner->val);
    pthread_rwlock_unlock(&rw.inner->rw);
}}
");
    if r.elem_ty.is_copy() {
        emit!(out, "NOOR_UNUSED static inline {elem_c} noor_rwlock_get_{rc}(noor_{rc} rw) {{
    pthread_rwlock_rdlock(&rw.inner->rw);
    {elem_c} out = rw.inner->val;
    pthread_rwlock_unlock(&rw.inner->rw);
    return out;
}}
");
    }
    emitln!(out);
}

pub(super) fn emit_thread_join_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
    let tc = &t.c_name;
    let ret_c = c_type(t.ret_ty, program);
    emit!(out, "NOOR_UNUSED static inline {ret_c} noor_thread_join_{tc}(noor_{tc} t) {{
    noor_{tc}_State *st = t.state;
    if (NOOR_UNLIKELY(!st || st->joined)) noor_panic(\"thread already joined\");
    st->joined = 1;
    pthread_join(st->tid, 0);
");
    if t.ret_ty == Type::Void {
        emitln!(out, "    free(st);");
    } else {
        emit!(out, "    {ret_c} out = st->ret;
    free(st);
    return out;
");
    }
    emitln!(out, "}}");
    emitln!(out);
}

pub(super) fn emit_thread_spawn_helper(out: &mut String, th: &IrLiftedThread, program: &IrProgram) {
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
    emitln!(out, "NOOR_UNUSED static inline noor_{tc} noor_spawn_helper_{}({params}) {{", th.id);
    emit!(out, "    noor_{tc}_State *st = (noor_{tc}_State *)malloc(sizeof(noor_{tc}_State));
    if (NOOR_UNLIKELY(!st)) noor_panic(\"out of memory\");
    st->joined = 0;
");
    if t.ret_ty != Type::Void {
        emitln!(out, "    st->has_ret = 0;");
    }
    emitln!(out, "    {0} *env = ({0} *)malloc(sizeof({0}));", th.env_c_type);
    emitln!(out, "    if (NOOR_UNLIKELY(!env)) noor_panic(\"out of memory\");");
    emitln!(out, "    env->state = st;");
    for (_, field_name, _) in &th.captures {
        emitln!(out, "    env->{field_name} = {field_name};");
    }
    emitln!(out, "    if (NOOR_UNLIKELY(pthread_create(&st->tid, 0, {}, env) != 0)) noor_panic(\"pthread_create failed\");", th.fn_c_name);
    emit!(out, "    return (noor_{tc}){{ st }};
}}

");
}

pub(super) fn emit_sync_scope_runtime_helpers(out: &mut String) {
    out.push_str(
        r#"#ifndef _WIN32
#include <unistd.h>
#endif

typedef struct NoorSyncScope {
    pthread_mutex_t mtx;
    pthread_cond_t done_cv;
    size_t pending;
} NoorSyncScope;

typedef struct {
    void *(*fn)(void *);
    void *env;
    NoorSyncScope *scope;
} NoorScopeTask;

typedef struct {
    pthread_mutex_t mtx;
    pthread_cond_t cv;
    NoorScopeTask *items;
    size_t head;
    size_t count;
    size_t cap;
} NoorScopePool;

static NoorScopePool __noor_scope_pool;
#ifdef _WIN32
static INIT_ONCE __noor_scope_pool_once = INIT_ONCE_STATIC_INIT;
#else
static pthread_once_t __noor_scope_pool_once = PTHREAD_ONCE_INIT;
#endif

NOOR_UNUSED static inline void __noor_scope_run_task(NoorScopeTask task) {
    task.fn(task.env);
    pthread_mutex_lock(&task.scope->mtx);
    task.scope->pending--;
    if (task.scope->pending == 0) {
        pthread_cond_broadcast(&task.scope->done_cv);
    }
    pthread_mutex_unlock(&task.scope->mtx);
}

NOOR_UNUSED static void *__noor_scope_worker_main(void *arg) {
    (void)arg;
    while (1) {
        pthread_mutex_lock(&__noor_scope_pool.mtx);
        while (__noor_scope_pool.count == 0) {
            pthread_cond_wait(&__noor_scope_pool.cv, &__noor_scope_pool.mtx);
        }
        NoorScopeTask task = __noor_scope_pool.items[__noor_scope_pool.head];
        __noor_scope_pool.head = (__noor_scope_pool.head + 1) % __noor_scope_pool.cap;
        __noor_scope_pool.count--;
        pthread_mutex_unlock(&__noor_scope_pool.mtx);
        __noor_scope_run_task(task);
    }
    return 0;
}

NOOR_UNUSED static void __noor_scope_pool_init_impl(void) {
    pthread_mutex_init(&__noor_scope_pool.mtx, 0);
    pthread_cond_init(&__noor_scope_pool.cv, 0);
    __noor_scope_pool.cap = 64;
    __noor_scope_pool.head = 0;
    __noor_scope_pool.count = 0;
    __noor_scope_pool.items = (NoorScopeTask *)malloc(__noor_scope_pool.cap * sizeof(NoorScopeTask));
    if (NOOR_UNLIKELY(!__noor_scope_pool.items)) noor_panic("out of memory");

    size_t nworkers = 4;
#ifdef _WIN32
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    if (si.dwNumberOfProcessors > 0) nworkers = (size_t)si.dwNumberOfProcessors;
#else
    long ncpu = sysconf(_SC_NPROCESSORS_ONLN);
    if (ncpu > 0) nworkers = (size_t)ncpu;
#endif
    if (nworkers < 2) nworkers = 2;
    if (nworkers > 16) nworkers = 16;

    for (size_t i = 0; i < nworkers; i++) {
        pthread_t th;
        if (NOOR_UNLIKELY(pthread_create(&th, 0, __noor_scope_worker_main, 0) != 0)) {
            noor_panic("pthread_create failed");
        }
#ifdef _WIN32
        CloseHandle(th);
#else
        pthread_detach(th);
#endif
    }
}

#ifdef _WIN32
static BOOL CALLBACK __noor_scope_pool_once_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once; (void)param; (void)ctx;
    __noor_scope_pool_init_impl();
    return TRUE;
}
#endif

NOOR_UNUSED static inline void __noor_ensure_scope_pool(void) {
#ifdef _WIN32
    InitOnceExecuteOnce(&__noor_scope_pool_once, __noor_scope_pool_once_cb, 0, 0);
#else
    pthread_once(&__noor_scope_pool_once, __noor_scope_pool_init_impl);
#endif
}

NOOR_UNUSED static inline void noor_sync_scope_init(NoorSyncScope *s) {
    __noor_ensure_scope_pool();
    pthread_mutex_init(&s->mtx, 0);
    pthread_cond_init(&s->done_cv, 0);
    s->pending = 0;
}

NOOR_UNUSED static inline void noor_sync_scope_spawn(NoorSyncScope *s, void *(*fn)(void *), void *env) {
    pthread_mutex_lock(&s->mtx);
    s->pending++;
    pthread_mutex_unlock(&s->mtx);

    pthread_mutex_lock(&__noor_scope_pool.mtx);
    if (__noor_scope_pool.count == __noor_scope_pool.cap) {
        size_t new_cap = __noor_scope_pool.cap * 2;
        NoorScopeTask *next = (NoorScopeTask *)malloc(new_cap * sizeof(NoorScopeTask));
        if (NOOR_UNLIKELY(!next)) noor_panic("out of memory");
        for (size_t i = 0; i < __noor_scope_pool.count; i++) {
            next[i] = __noor_scope_pool.items[(__noor_scope_pool.head + i) % __noor_scope_pool.cap];
        }
        free(__noor_scope_pool.items);
        __noor_scope_pool.items = next;
        __noor_scope_pool.head = 0;
        __noor_scope_pool.cap = new_cap;
    }
    size_t tail = (__noor_scope_pool.head + __noor_scope_pool.count) % __noor_scope_pool.cap;
    __noor_scope_pool.items[tail].fn = fn;
    __noor_scope_pool.items[tail].env = env;
    __noor_scope_pool.items[tail].scope = s;
    __noor_scope_pool.count++;
    pthread_cond_signal(&__noor_scope_pool.cv);
    pthread_mutex_unlock(&__noor_scope_pool.mtx);
}

NOOR_UNUSED static inline void noor_sync_scope_join(NoorSyncScope *s) {
    while (1) {
        pthread_mutex_lock(&s->mtx);
        if (s->pending == 0) {
            pthread_mutex_unlock(&s->mtx);
            break;
        }
        pthread_mutex_unlock(&s->mtx);

        NoorScopeTask task;
        int got = 0;
        pthread_mutex_lock(&__noor_scope_pool.mtx);
        if (__noor_scope_pool.count > 0) {
            task = __noor_scope_pool.items[__noor_scope_pool.head];
            __noor_scope_pool.head = (__noor_scope_pool.head + 1) % __noor_scope_pool.cap;
            __noor_scope_pool.count--;
            got = 1;
        }
        pthread_mutex_unlock(&__noor_scope_pool.mtx);
        if (got) {
            __noor_scope_run_task(task);
            continue;
        }
        pthread_mutex_lock(&s->mtx);
        if (s->pending == 0) {
            pthread_mutex_unlock(&s->mtx);
            break;
        }
        pthread_cond_wait(&s->done_cv, &s->mtx);
        pthread_mutex_unlock(&s->mtx);
    }
    pthread_cond_destroy(&s->done_cv);
    pthread_mutex_destroy(&s->mtx);
}

"#,
    );
}

pub(super) fn emit_channel_runtime_helpers(out: &mut String, c: &MonoChannelDef, program: &IrProgram) {
    let cc = &c.c_name;
    let sc = &program.senders[c.sender_id.0].c_name;
    let rc = &program.receivers[c.receiver_id.0].c_name;
    let elem_c = c_type(c.elem_ty, program);

    emit!(out, "NOOR_UNUSED static inline noor_{cc} noor_chan_new_{cc}(long long cap_limit) {{
    if (cap_limit < 0LL) noor_panic(\"channel capacity must be positive\");
    noor_{cc}_State *st = (noor_{cc}_State *)malloc(sizeof(noor_{cc}_State));
    if (NOOR_UNLIKELY(!st)) noor_panic(\"out of memory\");
    pthread_mutex_init(&st->mtx, 0);
    pthread_cond_init(&st->not_empty, 0);
    pthread_cond_init(&st->not_full, 0);
    st->enq_pos = 0LL; st->deq_pos = 0LL;
    st->wait_recv = 0LL; st->wait_send = 0LL; st->closed_flag = 0;
    st->refs = 1LL; st->sender_count = 0LL; st->closed = 0; st->cap_limit = cap_limit;
    if (cap_limit > 0LL) {{
        st->buf = 0; st->head = 0LL; st->len = 0LL; st->cap = cap_limit;
        unsigned long long uc = (unsigned long long)cap_limit;
        st->is_pow2 = ((uc & (uc - 1ULL)) == 0ULL);
        st->mask = uc - 1ULL;
        st->cells = (noor_{cc}_Cell *)malloc((noor_usize)cap_limit * sizeof(noor_{cc}_Cell));
        if (NOOR_UNLIKELY(!st->cells)) noor_panic(\"out of memory\");
        for (long long i = 0LL; i < cap_limit; i++) __atomic_store_n(&st->cells[i].seq, i, __ATOMIC_RELAXED);
    }} else {{
        st->cells = 0; st->is_pow2 = 0; st->mask = 0ULL;
        long long init_cap = 16LL;
        st->buf = ({elem_c} *)malloc((noor_usize)init_cap * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!st->buf)) noor_panic(\"out of memory\");
        st->cap = init_cap; st->head = 0LL; st->len = 0LL;
    }}
    return (noor_{cc}){{ st }};
}}
");

    emit!(out, "NOOR_UNUSED static inline noor_{sc} noor_chan_sender_{cc}(noor_{cc} ch) {{
    pthread_mutex_lock(&ch.state->mtx);
    ch.state->refs += 1LL; ch.state->sender_count += 1LL;
    pthread_mutex_unlock(&ch.state->mtx);
    return (noor_{sc}){{ ch.state }};
}}
");

    emit!(out, "NOOR_UNUSED static inline noor_{rc} noor_chan_receiver_{cc}(noor_{cc} ch) {{
    pthread_mutex_lock(&ch.state->mtx);
    ch.state->refs += 1LL;
    pthread_mutex_unlock(&ch.state->mtx);
    return (noor_{rc}){{ ch.state }};
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_chan_close_{cc}(noor_{cc}_State *st) {{
    pthread_mutex_lock(&st->mtx);
    st->closed = 1;
    __atomic_store_n(&st->closed_flag, 1, __ATOMIC_RELEASE);
    pthread_cond_broadcast(&st->not_empty);
    pthread_cond_broadcast(&st->not_full);
    pthread_mutex_unlock(&st->mtx);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_chan_send_{cc}(noor_{cc}_State *st, {elem_c} val) {{
    if (st->cap_limit > 0LL) {{
        long long spins = 0LL;
        for (;;) {{
            if (NOOR_UNLIKELY(__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) != 0)) {{
");
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        emitln!(out, "                {h}(&val);");
    }
    emit!(out, "                return;
            }}
            long long pos = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);
            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);
            long long seq = __atomic_load_n(&st->cells[slot].seq, __ATOMIC_ACQUIRE);
            long long diff = seq - pos;
            if (diff == 0LL) {{
                if (__atomic_compare_exchange_n(&st->enq_pos, &pos, pos + 1LL, 1, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {{
                    st->cells[slot].val = val;
                    NOOR_STORE_SEQ_FENCE(&st->cells[slot].seq, pos + 1LL);
                    if (NOOR_UNLIKELY(__atomic_load_n(&st->wait_recv, __ATOMIC_RELAXED) > 0LL)) {{
                        pthread_mutex_lock(&st->mtx);
                        pthread_cond_signal(&st->not_empty);
                        pthread_mutex_unlock(&st->mtx);
                    }}
                    return;
                }}
            }} else if (diff < 0LL) {{
                if (spins < 4LL) {{ spins++; NOOR_CPU_PAUSE(); continue; }}
                if (spins < 8LL) {{ spins++; NOOR_THREAD_YIELD(); continue; }}
                pthread_mutex_lock(&st->mtx);
                __atomic_fetch_add(&st->wait_send, 1LL, __ATOMIC_SEQ_CST);
                while (__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) == 0) {{
                    long long p2 = __atomic_load_n(&st->enq_pos, __ATOMIC_RELAXED);
                    long long s2 = st->is_pow2 ? (p2 & (long long)st->mask) : (p2 % st->cap);
                    if (__atomic_load_n(&st->cells[s2].seq, __ATOMIC_ACQUIRE) == p2) break;
                    pthread_cond_wait(&st->not_full, &st->mtx);
                }}
                __atomic_fetch_sub(&st->wait_send, 1LL, __ATOMIC_RELAXED);
                pthread_mutex_unlock(&st->mtx);
                spins = 0LL;
            }}
        }}
    }}
    pthread_mutex_lock(&st->mtx);
    if (st->closed) {{
        pthread_mutex_unlock(&st->mtx);
");
    if type_needs_drop(c.elem_ty, program) {
        let h = drop_fn_name(c.elem_ty, program);
        emitln!(out, "        {h}(&val);");
    }
    emit!(out, "        return;
    }}
    if (st->len == st->cap) {{
        long long nc = (st->cap == 0LL) ? 16LL : (st->cap * 2LL);
        {elem_c} *nb = ({elem_c} *)malloc((noor_usize)nc * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");
        for (long long i = 0LL; i < st->len; i++) {{
            nb[i] = st->buf[(st->head + i) % st->cap];
        }}
        free(st->buf); st->buf = nb; st->head = 0LL; st->cap = nc;
    }}
    long long tail = (st->head + st->len) % st->cap;
    st->buf[tail] = val; st->len += 1LL;
    if (st->wait_recv > 0LL) pthread_cond_signal(&st->not_empty);
    pthread_mutex_unlock(&st->mtx);
}}
");

    if let Some(opt_eid) = find_channel_recv_enum(c.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_chan_recv_{cc}(noor_{cc}_State *st) {{
    if (st->cap_limit > 0LL) {{
        long long spins = 0LL;
        for (;;) {{
            long long pos = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);
            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);
            long long seq = __atomic_load_n(&st->cells[slot].seq, __ATOMIC_ACQUIRE);
            long long diff = seq - (pos + 1LL);
            if (diff == 0LL) {{
                if (__atomic_compare_exchange_n(&st->deq_pos, &pos, pos + 1LL, 1, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {{
                    {elem_c} out = st->cells[slot].val;
                    NOOR_STORE_SEQ_FENCE(&st->cells[slot].seq, pos + st->cap);
                    if (NOOR_UNLIKELY(__atomic_load_n(&st->wait_send, __ATOMIC_RELAXED) > 0LL)) {{
                        pthread_mutex_lock(&st->mtx);
                        pthread_cond_signal(&st->not_full);
                        pthread_mutex_unlock(&st->mtx);
                    }}
                    return {some_c};
                }}
            }} else if (diff < 0LL) {{
                if (spins < 4LL) {{ spins++; NOOR_CPU_PAUSE(); continue; }}
                if (spins < 8LL) {{ spins++; NOOR_THREAD_YIELD(); continue; }}
                pthread_mutex_lock(&st->mtx);
                __atomic_fetch_add(&st->wait_recv, 1LL, __ATOMIC_SEQ_CST);
                for (;;) {{
                    long long p2 = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);
                    long long s2 = st->is_pow2 ? (p2 & (long long)st->mask) : (p2 % st->cap);
                    if (__atomic_load_n(&st->cells[s2].seq, __ATOMIC_ACQUIRE) == p2 + 1LL) break;
                    if (__atomic_load_n(&st->closed_flag, __ATOMIC_ACQUIRE) != 0 && p2 == __atomic_load_n(&st->enq_pos, __ATOMIC_ACQUIRE)) {{
                        __atomic_fetch_sub(&st->wait_recv, 1LL, __ATOMIC_RELAXED);
                        pthread_mutex_unlock(&st->mtx);
                        return {none_c};
                    }}
                    pthread_cond_wait(&st->not_empty, &st->mtx);
                }}
                __atomic_fetch_sub(&st->wait_recv, 1LL, __ATOMIC_RELAXED);
                pthread_mutex_unlock(&st->mtx);
                spins = 0LL;
            }}
        }}
    }}
    pthread_mutex_lock(&st->mtx);
    st->wait_recv += 1LL;
    while (st->len == 0LL && !st->closed) {{
        pthread_cond_wait(&st->not_empty, &st->mtx);
    }}
    st->wait_recv -= 1LL;
    if (st->len == 0LL) {{
        pthread_mutex_unlock(&st->mtx);
        return {none_c};
    }}
    {elem_c} out = st->buf[st->head];
    st->head = (st->head + 1LL) % st->cap;
    st->len -= 1LL;
    pthread_mutex_unlock(&st->mtx);
    return {some_c};
}}
");

        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_chan_try_recv_{cc}(noor_{cc}_State *st) {{
    if (st->cap_limit > 0LL) {{
        for (;;) {{
            long long pos = __atomic_load_n(&st->deq_pos, __ATOMIC_RELAXED);
            long long slot = st->is_pow2 ? (pos & (long long)st->mask) : (pos % st->cap);
            long long seq = __atomic_load_n(&st->cells[slot].seq, __ATOMIC_ACQUIRE);
            long long diff = seq - (pos + 1LL);
            if (diff == 0LL) {{
                if (__atomic_compare_exchange_n(&st->deq_pos, &pos, pos + 1LL, 1, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) {{
                    {elem_c} out = st->cells[slot].val;
                    NOOR_STORE_SEQ_FENCE(&st->cells[slot].seq, pos + st->cap);
                    if (NOOR_UNLIKELY(__atomic_load_n(&st->wait_send, __ATOMIC_RELAXED) > 0LL)) {{
                        pthread_mutex_lock(&st->mtx);
                        pthread_cond_signal(&st->not_full);
                        pthread_mutex_unlock(&st->mtx);
                    }}
                    return {some_c};
                }}
            }} else if (diff < 0LL) {{
                return {none_c};
            }}
        }}
    }}
    pthread_mutex_lock(&st->mtx);
    if (st->len == 0LL) {{
        pthread_mutex_unlock(&st->mtx);
        return {none_c};
    }}
    {elem_c} out = st->buf[st->head];
    st->head = (st->head + 1LL) % st->cap;
    st->len -= 1LL;
    pthread_mutex_unlock(&st->mtx);
    return {some_c};
}}
");
    }
    emitln!(out);
}

pub(super) fn find_channel_recv_enum(chan_id: ChannelId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::ChannelRecv {
                channel,
                option_enum,
                ..
            } if channel.ty == Type::Channel(chan_id) => Some(*option_enum),
            IrExprKind::ReceiverRecv {
                receiver,
                option_enum,
                ..
            } => {
                if let Type::Receiver(rid) = receiver.ty
                    && program.receivers[rid.0].channel_id == chan_id {
                        return Some(*option_enum);
                    }
                None
            }
            _ => None,
        },
    )
}

pub(super) fn find_weak_upgrade_enum(weak_id: WeakId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::WeakUpgrade {
                weak, option_enum, ..
            } if weak.ty == Type::Weak(weak_id) => Some(*option_enum),
            _ => None,
        },
    )
}

pub(super) fn find_list_pop_enum(list_id: crate::typecheck::ListId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::ListPop { list, option_enum } if list.ty == Type::List(list_id) => {
                Some(*option_enum)
            }
            _ => None,
        },
    )
}
