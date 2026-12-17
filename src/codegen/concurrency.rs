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
        r#"typedef struct {
    pthread_t *threads;
    size_t count;
    size_t cap;
    pthread_t inline_threads[8];
} NoorSyncScope;

NOOR_UNUSED static inline NoorSyncScope noor_sync_scope_init(void) {
    NoorSyncScope s;
    s.threads = s.inline_threads;
    s.count = 0;
    s.cap = 8;
    return s;
}

NOOR_UNUSED static inline void noor_sync_scope_spawn(NoorSyncScope *s, void *(*fn)(void *), void *env) {
    if (s->count == s->cap) {
        size_t new_cap = s->cap * 2;
        pthread_t *next = (pthread_t *)malloc(new_cap * sizeof(pthread_t));
        if (NOOR_UNLIKELY(!next)) noor_panic("out of memory");
        memcpy(next, s->threads, s->count * sizeof(pthread_t));
        if (s->threads != s->inline_threads) free(s->threads);
        s->threads = next;
        s->cap = new_cap;
    }
    if (NOOR_UNLIKELY(pthread_create(&s->threads[s->count], 0, fn, env) != 0)) noor_panic("pthread_create failed");
    s->count++;
}

NOOR_UNUSED static inline void noor_sync_scope_join(NoorSyncScope *s) {
    for (size_t i = 0; i < s->count; i++) {
        pthread_join(s->threads[i], 0);
    }
    if (s->threads != s->inline_threads) free(s->threads);
    s->threads = s->inline_threads;
    s->count = 0;
    s->cap = 8;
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
    }
    writeln!(out).unwrap();
}

pub(super) fn find_channel_recv_enum(chan_id: ChannelId, program: &IrProgram) -> Option<EnumId> {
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
            | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::Assert { cond: base, .. } => in_expr(base, chan_id, program),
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
                IrStmt::ForRange {
                    start, end, body, ..
                } => in_expr(start, chan_id, program)
                    .or_else(|| in_expr(end, chan_id, program))
                    .or_else(|| in_stmts(body, chan_id, program)),
                IrStmt::Match { expr, arms, .. } => in_expr(expr, chan_id, program)
                    .or_else(|| arms.iter().find_map(|a| in_stmts(&a.body, chan_id, program))),
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => in_stmts(body, chan_id, program),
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

pub(super) fn find_weak_upgrade_enum(weak_id: WeakId, program: &IrProgram) -> Option<EnumId> {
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
            | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::Assert { cond: base, .. }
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
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => in_stmts(body, weak_id),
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

pub(super) fn find_list_pop_enum(list_id: crate::typecheck::ListId, program: &IrProgram) -> Option<EnumId> {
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
            | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::Assert { cond: base, .. }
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
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => in_stmts(body, list_id),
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
