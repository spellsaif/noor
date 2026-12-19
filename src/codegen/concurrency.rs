use std::fmt::Write;

use super::*;

pub(super) fn emit_shared_drop_helper(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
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

pub(super) fn emit_weak_drop_helper(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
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

pub(super) fn emit_shared_clone_helper(out: &mut String, s: &MonoSharedDef) {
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

pub(super) fn emit_weak_clone_helper(out: &mut String, w: &MonoWeakDef, _program: &IrProgram) {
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

pub(super) fn emit_mutex_drop_helper(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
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

pub(super) fn emit_rwlock_drop_helper(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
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

pub(super) fn emit_thread_drop_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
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

pub(super) fn emit_channel_free_and_drop_helper(out: &mut String, c: &MonoChannelDef, program: &IrProgram) {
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

pub(super) fn emit_sender_drop_helper(out: &mut String, s: &MonoSenderDef, program: &IrProgram) {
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

pub(super) fn emit_receiver_drop_helper(out: &mut String, r: &MonoReceiverDef, program: &IrProgram) {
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

pub(super) fn emit_channel_clone_helper(out: &mut String, c: &MonoChannelDef) {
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

pub(super) fn emit_sender_clone_helper(out: &mut String, s: &MonoSenderDef) {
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

pub(super) fn emit_receiver_clone_helper(out: &mut String, r: &MonoReceiverDef) {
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


pub(super) fn emit_shared_runtime_helpers(out: &mut String, s: &MonoSharedDef, program: &IrProgram) {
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

pub(super) fn emit_weak_runtime_helpers(out: &mut String, w: &MonoWeakDef, program: &IrProgram) {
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

pub(super) fn emit_mutex_runtime_helpers(out: &mut String, m: &MonoMutexDef, program: &IrProgram) {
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

pub(super) fn emit_rwlock_runtime_helpers(out: &mut String, r: &MonoRwLockDef, program: &IrProgram) {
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

pub(super) fn emit_thread_join_helper(out: &mut String, t: &MonoThreadDef, program: &IrProgram) {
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

        writeln!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_chan_try_recv_{cc}(noor_{cc}_State *st) {{").unwrap();
        writeln!(out, "    if (st->cap_limit > 0LL) {{").unwrap();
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
        writeln!(out, "                return {none_c};").unwrap();
        writeln!(out, "            }}").unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    pthread_mutex_lock(&st->mtx);").unwrap();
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
