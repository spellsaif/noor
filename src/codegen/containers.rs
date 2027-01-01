
use super::*;

pub(super) fn emit_option_none_c(opt_eid: EnumId, program: &IrProgram) -> String {
    let e = &program.enums[opt_eid.0];
    let opt_c = &e.c_name;
    match niche_option_kind(e) {
        Some(NicheOptionKind::Handle(_)) => {
            format!("((noor_{opt_c}){{ .idx = 0U, .gen = 0U }})")
        }
        Some(NicheOptionKind::ArenaRef(_)) => {
            format!("((noor_{opt_c}){{ .gen = 0ULL, .chunk = 0U, .off = 0U }})")
        }
        None => format!("((noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }})"),
    }
}

pub(super) fn emit_option_some_c(opt_eid: EnumId, val_c: &str, program: &IrProgram) -> String {
    let e = &program.enums[opt_eid.0];
    let opt_c = &e.c_name;
    match niche_option_kind(e) {
        Some(NicheOptionKind::Handle(handle_ty)) => {
            let h_c_ty = c_type(handle_ty, program);
            format!(
                "(__extension__ ({{ {h_c_ty} __nh = ({val_c}); ((noor_{opt_c}){{ .idx = __nh.idx, .gen = __nh.gen }}); }}))"
            )
        }
        Some(NicheOptionKind::ArenaRef(ref_ty)) => {
            let r_c_ty = c_type(ref_ty, program);
            format!(
                "(__extension__ ({{ {r_c_ty} __nr = ({val_c}); ((noor_{opt_c}){{ .gen = __nr.gen, .chunk = __nr.chunk, .off = __nr.off }}); }}))"
            )
        }
        None => format!(
            "((noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = {val_c} }} }} }})"
        ),
    }
}

pub(super) fn emit_enum_def(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    match niche_option_kind(e) {
        Some(NicheOptionKind::Handle(_)) => {
            // Niche optimization: generation 0 marks `None`, keeping `Option<Handle<T>>` 8 bytes.
            emitln!(out, "struct noor_{} {{", e.c_name);
            emit!(out, "    unsigned int idx;
    unsigned int gen;
}};

");
            return;
        }
        Some(NicheOptionKind::ArenaRef(_)) => {
            // Niche optimization: generation 0 marks `None`, keeping `Option<ArenaRef<T>>` 16 bytes.
            emitln!(out, "struct noor_{} {{", e.c_name);
            emit!(out, "    unsigned long long gen;
    unsigned int chunk;
    unsigned int off;
}};

");
            return;
        }
        None => {}
    }

    emitln!(out, "typedef enum {{");
    for (idx, v) in e.variants.iter().enumerate() {
        let comma = if idx + 1 < e.variants.len() { "," } else { "" };
        emitln!(out, "    noor_{}_Tag_{} = {idx}{comma}", e.c_name, v.name);
    }
    emitln!(out, "}} noor_{}_Tag;", e.c_name);
    emitln!(out);

    let has_payload = e.variants.iter().any(|v| !v.fields.is_empty());
    emitln!(out, "struct noor_{} {{", e.c_name);
    emitln!(out, "    noor_{}_Tag tag;", e.c_name);
    if has_payload {
        emitln!(out, "    union {{");
        for v in &e.variants {
            if v.fields.is_empty() {
                continue;
            }
            emitln!(out, "        struct {{");
            for (i, &fty) in v.fields.iter().enumerate() {
                let c_ty = c_type(fty, program);
                emitln!(out, "            {c_ty} f{i};");
            }
            emitln!(out, "        }} v_{};", v.name);
        }
        emitln!(out, "    }} payload;");
    }
    emitln!(out, "}};");
    emitln!(out);
}

pub(super) fn drop_fn_name(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::String => "noor_drop_String".to_string(),
        Type::Arena => "noor_drop_arena".to_string(),
        Type::File => "noor_drop_File".to_string(),
        Type::AtomicInt => "noor_drop_AtomicInt".to_string(),
        Type::AtomicBool => "noor_drop_AtomicBool".to_string(),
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
        Type::Future(fid) => format!("noor_drop_{}", program.futures[fid.0].c_name),
        Type::BoxDynTrait(did) => format!("noor_drop_{}", program.dyn_traits[did.0].c_name),
        Type::BoxClosure(cid) => format!("noor_drop_{}", program.box_closures[cid.0].c_name),
        _ => unreachable!("type does not have a drop helper"),
    }
}

pub(super) fn clone_fn_name(ty: Type, program: &IrProgram) -> String {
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

pub(super) fn type_needs_drop(ty: Type, program: &IrProgram) -> bool {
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
        | Type::Future(_)
        | Type::Arena
        | Type::File
        | Type::AtomicInt
        | Type::AtomicBool
        | Type::BoxDynTrait(_)
        | Type::BoxClosure(_) => true,
        Type::Struct(sid) => program.structs[sid.0].needs_drop,
        Type::Enum(eid) => program.enums[eid.0].needs_drop,
        _ => false,
    }
}

pub(super) fn type_needs_clone_helper(ty: Type) -> bool {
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

pub(super) fn emit_struct_drop_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        s.c_name
    );
    if let Some(custom) = &s.drop_fn {
        emitln!(out, "    {custom}(v);");
    } else if !s.fields.iter().any(|f| type_needs_drop(f.ty, program)) {
        emitln!(out, "    (void)v;");
    }
    for f in s.fields.iter().rev() {
        if type_needs_drop(f.ty, program) {
            let helper = drop_fn_name(f.ty, program);
            emitln!(out, "    {helper}(&v->noor_{});", f.name);
        }
    }
    emitln!(out, "}}");
    emitln!(out);
}

pub(super) fn emit_enum_drop_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    if niche_option_kind(e).is_some() {
        return;
    }
    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        e.c_name
    );
    if let Some(custom) = &e.drop_fn {
        emitln!(out, "    {custom}(v);");
    }
    let droppable_variants: Vec<_> = e
        .variants
        .iter()
        .filter(|v| v.fields.iter().any(|&t| type_needs_drop(t, program)))
        .collect();
    if droppable_variants.is_empty() {
        if e.drop_fn.is_none() {
            emitln!(out, "    (void)v;");
        }
    } else {
        for (idx, v) in droppable_variants.iter().enumerate() {
            let head = if idx == 0 { "if" } else { "} else if" };
            emitln!(
                out,
                "    {head} (v->tag == noor_{}_Tag_{}) {{",
                e.c_name, v.name
            );
            for (fi, &fty) in v.fields.iter().enumerate().rev() {
                if type_needs_drop(fty, program) {
                    let helper = drop_fn_name(fty, program);
                    emitln!(out, "        {helper}(&v->payload.v_{}.f{fi});", v.name);
                }
            }
        }
        emitln!(out, "    }}");
    }
    emitln!(out, "}}");
    emitln!(out);
}

pub(super) fn emit_list_drop_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    if let Some(canon) = canonical_list_for(l.id, program) {
        emitln!(
            out,
            "#define noor_drop_{} noor_drop_{}",
            l.c_name, program.lists[canon.0].c_name
        );
        emitln!(out);
        return;
    }
    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{0}(noor_{0} *v) {{",
        l.c_name
    );
    if type_needs_drop(l.elem_ty, program) {
        let helper = drop_fn_name(l.elem_ty, program);
        emit!(out, "    for (long long i = v->len - 1LL; i >= 0LL; i--) {{
        {helper}(&v->data[i]);
    }}
");
    }
    emit!(out, "    free(v->data);
    v->data = 0;
    v->len = 0;
    v->cap = 0;
}}

");
}

pub(super) fn emit_struct_clone_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    emitln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        s.c_name
    );
    for f in &s.fields {
        if type_needs_clone_helper(f.ty) {
            let helper = clone_fn_name(f.ty, program);
            emitln!(out, "    v.noor_{0} = {helper}(v.noor_{0});", f.name);
        }
    }
    emit!(out, "    return v;
}}

");
}

pub(super) fn emit_enum_clone_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
    emitln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        e.c_name
    );
    if niche_option_kind(e).is_some() {
        emit!(out, "    return v;
}}

");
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
            emitln!(
                out,
                "    {head} (v.tag == noor_{}_Tag_{}) {{",
                e.c_name, v.name
            );
            for (fi, &fty) in v.fields.iter().enumerate() {
                if type_needs_clone_helper(fty) {
                    let helper = clone_fn_name(fty, program);
                    emitln!(
                        out,
                        "        v.payload.v_{0}.f{fi} = {helper}(v.payload.v_{0}.f{fi});",
                        v.name
                    );
                }
            }
        }
        emitln!(out, "    }}");
    }
    emit!(out, "    return v;
}}

");
}

pub(super) fn emit_list_clone_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    if let Some(canon) = canonical_list_for(l.id, program) {
        emitln!(
            out,
            "#define noor_clone_{} noor_clone_{}",
            l.c_name, program.lists[canon.0].c_name
        );
        emitln!(out);
        return;
    }
    let elem_c = c_type(l.elem_ty, program);
    emitln!(
        out,
        "static inline noor_{0} noor_clone_{0}(noor_{0} v) {{",
        l.c_name
    );
    emitln!(out, "    noor_{} out = {{ 0, v.len, v.len }};", l.c_name);
    emit!(out, "    if (v.len > 0LL) {{
        out.data = ({elem_c} *)malloc((noor_usize)v.len * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!out.data)) noor_panic(\"out of memory\");
");
    if type_needs_clone_helper(l.elem_ty) {
        let helper = clone_fn_name(l.elem_ty, program);
        emit!(out, "        for (long long i = 0LL; i < v.len; i++) {{
            out.data[i] = {helper}(v.data[i]);
        }}
");
    } else {
        emitln!(
            out,
            "        memcpy(out.data, v.data, (noor_usize)v.len * sizeof({elem_c}));"
        );
    }
    emit!(out, "    }}
    return out;
}}

");
}

pub(super) fn map_stores_hash(key_ty: Type) -> bool {
    matches!(key_ty, Type::String)
}

pub(super) fn emit_map_drop_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{mc}(noor_{mc} *v) {{"
    );
    emitln!(out, "    if (!v->slots) return;");
    let drop_k = type_needs_drop(m.key_ty, program);
    let drop_v = type_needs_drop(m.val_ty, program);
    if drop_k || drop_v {
        emitln!(out, "    for (long long i = 0LL; i < v->cap; i++) {{");
        emitln!(out, "        if (v->dists[i] != 0U) {{");
        if drop_k {
            let hk = drop_fn_name(m.key_ty, program);
            emitln!(out, "            {hk}(&v->slots[i].key);");
        }
        if drop_v {
            let hv = drop_fn_name(m.val_ty, program);
            emitln!(out, "            {hv}(&v->slots[i].val);");
        }
        emitln!(out, "        }}");
        emitln!(out, "    }}");
    }
    emit!(out, "    free(v->slots);
    free(v->dists);
    v->slots = 0; v->dists = 0; v->len = 0LL; v->cap = 0LL;
}}

");
}

pub(super) fn emit_map_clone_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    let stores_hash = map_stores_hash(m.key_ty);
    emit!(out, "NOOR_UNUSED static inline noor_{mc} noor_clone_{mc}(noor_{mc} v) {{
    noor_{mc} out = {{ 0, 0, v.len, v.cap }};
    if (v.cap > 0LL) {{
        out.slots = (noor_{mc}_Slot *)malloc((noor_usize)v.cap * sizeof(noor_{mc}_Slot));
        out.dists = (unsigned char *)malloc((noor_usize)v.cap);
        if (NOOR_UNLIKELY(!out.slots || !out.dists)) noor_panic(\"out of memory\");
        memcpy(out.dists, v.dists, (noor_usize)v.cap);
");
    if !type_needs_clone_helper(m.key_ty) && !type_needs_clone_helper(m.val_ty) {
        emitln!(
            out,
            "        memcpy(out.slots, v.slots, (noor_usize)v.cap * sizeof(noor_{mc}_Slot));"
        );
    } else {
        emitln!(out, "        for (long long i = 0LL; i < v.cap; i++) {{");
        emitln!(out, "            if (v.dists[i] != 0U) {{");
        if stores_hash {
            emitln!(out, "                out.slots[i].hash = v.slots[i].hash;");
        }
        if type_needs_clone_helper(m.key_ty) {
            let ck = clone_fn_name(m.key_ty, program);
            emitln!(out, "                out.slots[i].key = {ck}(v.slots[i].key);");
        } else {
            emitln!(out, "                out.slots[i].key = v.slots[i].key;");
        }
        if type_needs_clone_helper(m.val_ty) {
            let cv = clone_fn_name(m.val_ty, program);
            emitln!(out, "                out.slots[i].val = {cv}(v.slots[i].val);");
        } else {
            emitln!(out, "                out.slots[i].val = v.slots[i].val;");
        }
        emitln!(out, "            }}");
        emitln!(out, "        }}");
    }
    emit!(out, "    }}
    return out;
}}

");
}

pub(super) fn emit_pool_drop_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{pc}(noor_{pc} *p) {{"
    );
    if type_needs_drop(p.elem_ty, program) {
        let h = drop_fn_name(p.elem_ty, program);
        emit!(out, "    for (long long i = 0LL; i < p->len; i++) {{
        {h}(&p->values[i]);
    }}
");
    }
    emit!(out, "    free(p->slots);
    free(p->values);
    free(p->dense_to_slot);
    p->slots = 0; p->values = 0; p->dense_to_slot = 0; p->len = 0LL; p->dense_cap = 0LL; p->slot_len = 0LL; p->slot_cap = 0LL; p->free_head = 0xFFFFFFFFU;
}}

");
}

pub(super) fn emit_pool_clone_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    let elem_c = c_type(p.elem_ty, program);
    emit!(out, "NOOR_UNUSED static inline noor_{pc} noor_clone_{pc}(noor_{pc} v) {{
    noor_{pc} out = {{ 0, 0, 0, v.len, v.len, v.slot_len, v.slot_len, v.free_head }};
    if (v.slot_len > 0LL) {{
        out.slots = (noor_{pc}_Slot *)malloc((noor_usize)v.slot_len * sizeof(noor_{pc}_Slot));
        if (NOOR_UNLIKELY(!out.slots)) noor_panic(\"out of memory\");
        memcpy(out.slots, v.slots, (noor_usize)v.slot_len * sizeof(noor_{pc}_Slot));
    }}
    if (v.len > 0LL) {{
        out.values = ({elem_c} *)malloc((noor_usize)v.len * sizeof({elem_c}));
        out.dense_to_slot = (unsigned int *)malloc((noor_usize)v.len * sizeof(unsigned int));
        if (NOOR_UNLIKELY(!out.values || !out.dense_to_slot)) noor_panic(\"out of memory\");
        memcpy(out.dense_to_slot, v.dense_to_slot, (noor_usize)v.len * sizeof(unsigned int));
");
    if type_needs_clone_helper(p.elem_ty) {
        let ch = clone_fn_name(p.elem_ty, program);
        emit!(out, "        for (long long i = 0LL; i < v.len; i++) {{
            out.values[i] = {ch}(v.values[i]);
        }}
");
    } else {
        emitln!(
            out,
            "        memcpy(out.values, v.values, (noor_usize)v.len * sizeof({elem_c}));"
        );
    }
    emit!(out, "    }}
    return out;
}}

");
}


pub(super) fn emit_list_runtime_helpers(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    let elem_c = c_type(l.elem_ty, program);
    let lc = &l.c_name;

    if let Some(canon) = canonical_list_for(l.id, program) {
        let canon_lc = &program.lists[canon.0].c_name;
        emit!(out, "#define noor_list_new_{lc} noor_list_new_{canon_lc}
#define noor_list_with_capacity_{lc} noor_list_with_capacity_{canon_lc}
#define noor_list_push_{lc} noor_list_push_{canon_lc}
#define noor_list_reserve_{lc} noor_list_reserve_{canon_lc}
#define noor_list_clear_{lc} noor_list_clear_{canon_lc}
#define noor_list_truncate_{lc} noor_list_truncate_{canon_lc}
#define noor_list_at_{lc} noor_list_at_{canon_lc}
#define noor_slice_at_{lc} noor_slice_at_{canon_lc}
#define noor_list_swap_{lc} noor_list_swap_{canon_lc}
#define noor_slice_swap_{lc} noor_slice_swap_{canon_lc}
#define noor_list_with_pair_mut_{lc} noor_list_with_pair_mut_{canon_lc}
#define noor_list_with_split_mut_{lc} noor_list_with_split_mut_{canon_lc}
#define noor_list_with_split_mut_view_{lc} noor_list_with_split_mut_view_{canon_lc}
");

        let pop_opt: Option<EnumId> = find_list_pop_enum(l.id, program);
        if let Some(opt_eid) = pop_opt {
            let opt_c = &program.enums[opt_eid.0].c_name;
            let none_c = emit_option_none_c(opt_eid, program);
            let some_c = emit_option_some_c(opt_eid, "l->data[l->len]", program);
            emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_list_pop_{lc}(noor_{lc} *l) {{
    if (l->len == 0LL) {{
        return {none_c};
    }}
    l->len--;
    return {some_c};
}}
");
        }
        emitln!(out);
        return;
    }

    emitln!(
        out,
        "NOOR_UNUSED static inline noor_{lc} noor_list_new_{lc}(void) {{ return (noor_{lc}){{ 0, 0, 0 }}; }}"
    );

    emit!(out, "NOOR_UNUSED static inline noor_{lc} noor_list_with_capacity_{lc}(long long cap) {{
    if (NOOR_UNLIKELY(cap < 0LL)) noor_panic(\"List.with_capacity expects a non-negative capacity\");
    if (cap == 0LL) return (noor_{lc}){{ 0, 0, 0 }};
    if (NOOR_UNLIKELY((noor_usize)cap > ((noor_usize)-1) / sizeof({elem_c}))) noor_panic(\"out of memory\");
    {elem_c} *data = ({elem_c} *)malloc((noor_usize)cap * sizeof({elem_c}));
    if (NOOR_UNLIKELY(!data)) noor_panic(\"out of memory\");
    return (noor_{lc}){{ data, 0LL, cap }};
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_push_{lc}(noor_{lc} *l, {elem_c} item) {{
    if (l->len == l->cap) {{
        long long new_cap = (l->cap == 0LL) ? 4LL : (l->cap * 2LL);
        {elem_c} *np = ({elem_c} *)realloc(l->data, (noor_usize)new_cap * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!np)) noor_panic(\"out of memory\");
        l->data = np;
        l->cap = new_cap;
    }}
    l->data[l->len++] = item;
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_reserve_{lc}(noor_{lc} *l, long long additional) {{
    if (NOOR_UNLIKELY(additional < 0LL)) noor_panic(\"List.reserve expects a non-negative count\");
    if (additional == 0LL) return;
    if (NOOR_UNLIKELY(l->len > (9223372036854775807LL - additional))) noor_panic(\"out of memory\");
    long long needed = l->len + additional;
    if (needed <= l->cap) return;
    long long new_cap = (l->cap == 0LL) ? 4LL : l->cap;
    while (new_cap < needed) {{
        if (new_cap > (9223372036854775807LL / 2LL)) {{ new_cap = needed; break; }}
        new_cap *= 2LL;
    }}
    if (NOOR_UNLIKELY((noor_usize)new_cap > ((noor_usize)-1) / sizeof({elem_c}))) noor_panic(\"out of memory\");
    {elem_c} *np = ({elem_c} *)realloc(l->data, (noor_usize)new_cap * sizeof({elem_c}));
    if (NOOR_UNLIKELY(!np)) noor_panic(\"out of memory\");
    l->data = np;
    l->cap = new_cap;
}}
");

    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_list_clear_{lc}(noor_{lc} *l) {{"
    );
    if type_needs_drop(l.elem_ty, program) {
        let helper = drop_fn_name(l.elem_ty, program);
        emit!(out, "    for (long long i = l->len - 1LL; i >= 0LL; i--) {{
        {helper}(&l->data[i]);
    }}
");
    }
    emitln!(out, "    l->len = 0LL;");
    emitln!(out, "}}");

    emitln!(
        out,
        "NOOR_UNUSED static inline void noor_list_truncate_{lc}(noor_{lc} *l, long long new_len) {{"
    );
    emitln!(
        out,
        "    if (NOOR_UNLIKELY(new_len < 0LL)) noor_panic(\"List.truncate expects a non-negative length\");"
    );
    emitln!(out, "    if (new_len >= l->len) return;");
    if type_needs_drop(l.elem_ty, program) {
        let helper = drop_fn_name(l.elem_ty, program);
        emit!(out, "    for (long long i = l->len - 1LL; i >= new_len; i--) {{
        {helper}(&l->data[i]);
    }}
");
    }
    emitln!(out, "    l->len = new_len;");
    emitln!(out, "}}");

    emit!(out, "NOOR_UNUSED static inline {elem_c} *noor_list_at_{lc}(const noor_{lc} *l, long long idx) {{
    if (NOOR_UNLIKELY((unsigned long long)idx >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");
    return ({elem_c} *)&l->data[idx];
}}
NOOR_UNUSED static inline {elem_c} *noor_slice_at_{lc}({elem_c} *data, long long len, long long idx) {{
    if (NOOR_UNLIKELY((unsigned long long)idx >= (unsigned long long)len)) noor_panic(\"list index out of bounds\");
    return &data[idx];
}}
NOOR_UNUSED static inline void noor_slice_swap_{lc}({elem_c} *data, long long len, long long i, long long j) {{
    if (NOOR_UNLIKELY((unsigned long long)i >= (unsigned long long)len || (unsigned long long)j >= (unsigned long long)len)) noor_panic(\"list index out of bounds\");
    {elem_c} tmp = data[i];
    data[i] = data[j];
    data[j] = tmp;
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_swap_{lc}(noor_{lc} *l, long long i, long long j) {{
    if (NOOR_UNLIKELY((unsigned long long)i >= (unsigned long long)l->len || (unsigned long long)j >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");
    {elem_c} tmp = l->data[i];
    l->data[i] = l->data[j];
    l->data[j] = tmp;
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_with_pair_mut_{lc}(noor_{lc} *l, long long i, long long j, void *__env, void (*__cb)(void *, {elem_c} *, {elem_c} *)) {{
    if (NOOR_UNLIKELY((unsigned long long)i >= (unsigned long long)l->len || (unsigned long long)j >= (unsigned long long)l->len)) noor_panic(\"list index out of bounds\");
    if (NOOR_UNLIKELY(i == j)) noor_panic(\"with_pair_mut indices must be distinct\");
    __cb(__env, &l->data[i], &l->data[j]);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_with_split_mut_view_{lc}(noor_{lc} *l, long long mid, void *__env, void (*__cb)(void *, noor_{lc} *, noor_{lc} *)) {{
    if (NOOR_UNLIKELY(mid < 0LL || mid > l->len)) noor_panic(\"with_split_mut index out of bounds\");
    long long n_left = mid;
    long long n_right = l->len - mid;
    noor_{lc} left = {{ n_left > 0LL ? l->data : 0, n_left, n_left }};
    noor_{lc} right = {{ n_right > 0LL ? l->data + mid : 0, n_right, n_right }};
    __cb(__env, &left, &right);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_list_with_split_mut_{lc}(noor_{lc} *l, long long mid, void *__env, void (*__cb)(void *, noor_{lc} *, noor_{lc} *)) {{
    if (NOOR_UNLIKELY(mid < 0LL || mid > l->len)) noor_panic(\"with_split_mut index out of bounds\");
    long long n_left = mid;
    long long n_right = l->len - mid;
    noor_{lc} left = noor_list_new_{lc}();
    noor_{lc} right = noor_list_new_{lc}();
    if (n_left > 0LL) {{
        left.cap = n_left < 8LL ? 8LL : n_left;
        left.data = ({elem_c} *)malloc((noor_usize)left.cap * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!left.data)) noor_panic(\"out of memory\");
        memcpy(left.data, l->data, (noor_usize)n_left * sizeof({elem_c}));
        left.len = n_left;
    }}
    if (n_right > 0LL) {{
        right.cap = n_right < 8LL ? 8LL : n_right;
        right.data = ({elem_c} *)malloc((noor_usize)right.cap * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!right.data)) noor_panic(\"out of memory\");
        memcpy(right.data, l->data + mid, (noor_usize)n_right * sizeof({elem_c}));
        right.len = n_right;
    }}
    l->len = 0LL;
    __cb(__env, &left, &right);
    long long total = left.len + right.len;
    if (total > l->cap) {{
        long long new_cap = l->cap > 0LL ? l->cap : 8LL;
        while (new_cap < total) new_cap *= 2LL;
        {elem_c} *new_data = ({elem_c} *)realloc(l->data, (noor_usize)new_cap * sizeof({elem_c}));
        if (NOOR_UNLIKELY(!new_data)) noor_panic(\"out of memory\");
        l->data = new_data;
        l->cap = new_cap;
    }}
    if (left.len > 0LL) memcpy(l->data, left.data, (noor_usize)left.len * sizeof({elem_c}));
    if (right.len > 0LL) memcpy(l->data + left.len, right.data, (noor_usize)right.len * sizeof({elem_c}));
    l->len = total;
    if (left.data) free(left.data);
    if (right.data) free(right.data);
}}
");

    // Emit pop helper if Option<Elem> was instantiated.
    if let Some(opt_eid) = find_list_try_get_enum(l.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "l->data[idx]", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_list_try_get_{lc}(const noor_{lc} *l, long long idx) {{
    if (idx < 0LL || idx >= l->len) return {none_c};
    return {some_c};
}}
");
    }

    let pop_opt: Option<EnumId> = find_list_pop_enum(l.id, program);
    if let Some(opt_eid) = pop_opt {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "l->data[l->len]", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_list_pop_{lc}(noor_{lc} *l) {{
    if (l->len == 0LL) {{
        return {none_c};
    }}
    l->len--;
    return {some_c};
}}
");
    }

    if l.elem_ty == Type::String {
        emit!(out, "NOOR_UNUSED static inline noor_{lc} noor_str_split_{lc}(const noor_String *s, const noor_String *sep) {{
    noor_{lc} out = noor_list_new_{lc}();
    long long slen = noor_str_len(s);
    long long seplen = noor_str_len(sep);
    const char *sp = noor_str_ptr(s);
    if (seplen == 0LL) {{
        noor_list_push_{lc}(&out, noor_str_from_bytes(sp, (unsigned long long)slen));
        return out;
    }}
    const char *sepp = noor_str_ptr(sep);
    long long start = 0LL;
    long long pos = 0LL;
    while (pos + seplen <= slen) {{
        if (memcmp(sp + pos, sepp, (noor_usize)seplen) == 0) {{
            noor_list_push_{lc}(&out, noor_str_from_bytes(sp + start, (unsigned long long)(pos - start)));
            pos += seplen;
            start = pos;
        }} else {{
            pos++;
        }}
    }}
    noor_list_push_{lc}(&out, noor_str_from_bytes(sp + start, (unsigned long long)(slen - start)));
    return out;
}}
");
    }

    emitln!(out);
}

pub(super) fn emit_map_runtime_helpers(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
    let mc = &m.c_name;
    if let Some(key_list) = program.lists.iter().find(|l| l.elem_ty == m.key_ty) {
        let lc = &key_list.c_name;
        emit!(out, "NOOR_UNUSED static inline noor_{lc} noor_{mc}_keys(const noor_{mc} *m) {{
    noor_{lc} out = noor_list_new_{lc}();
    for (long long i = 0LL; i < m->cap; i++) {{
        if (m->dists[i] != 0U) {{
");
        if type_needs_clone_helper(m.key_ty) {
            let ck = clone_fn_name(m.key_ty, program);
            emitln!(out, "            noor_list_push_{lc}(&out, {ck}(m->slots[i].key));");
        } else {
            emitln!(out, "            noor_list_push_{lc}(&out, m->slots[i].key);");
        }
        emit!(out, "        }}
    }}
    return out;
}}\n
");
    }
    let key_c = c_type(m.key_ty, program);
    let val_c = c_type(m.val_ty, program);
    let drop_k = type_needs_drop(m.key_ty, program);
    let drop_v = type_needs_drop(m.val_ty, program);
    let stores_hash = map_stores_hash(m.key_ty);

    emitln!(
        out,
        "NOOR_UNUSED static inline unsigned long long noor_map_hash_{mc}(const {key_c} *k) {{"
    );
    match m.key_ty {
        _ if m.key_ty.is_int() => {
            emitln!(
                out,
                "    unsigned long long x = (unsigned long long)(*k) * 11400714819323198485ULL;"
            );
            emitln!(out, "    return x ^ (x >> 29);");
        }
        Type::Bool => {
            emitln!(
                out,
                "    return (*k) ? 0x9e3779b97f4a7c15ULL : 0xbf58476d1ce4e5b9ULL;"
            );
        }
        Type::String => {
            emit!(out, "    unsigned long long h = 14695981039346656037ULL;
    const char *p = noor_str_ptr(k);
    long long n = noor_str_len(k);
    for (long long i = 0LL; i < n; i++) {{
        h ^= (unsigned long long)(unsigned char)p[i];
        h *= 1099511628211ULL;
    }}
    h ^= h >> 33; h *= 0xff51afd7ed558ccdULL; h ^= h >> 33;
    return h;
");
        }
        Type::Span => {
            emitln!(
                out,
                "    unsigned long long x = ((((unsigned long long)k->start) << 32) | (unsigned long long)k->len) * 11400714819323198485ULL;"
            );
            emitln!(out, "    return x ^ (x >> 29);");
        }
        Type::ArenaRef(_) => {
            emitln!(
                out,
                "    unsigned long long x = (k->gen ^ ((((unsigned long long)k->chunk) << 32) | (unsigned long long)k->off)) * 11400714819323198485ULL;"
            );
            emitln!(out, "    return x ^ (x >> 29);");
        }
        Type::Handle(_) => {
            emitln!(
                out,
                "    unsigned long long x = ((((unsigned long long)k->idx) << 32) | (unsigned long long)k->gen) * 11400714819323198485ULL;"
            );
            emitln!(out, "    return x ^ (x >> 29);");
        }
        _ => unreachable!("hashable key check rejects non-hashable types"),
    }
    emitln!(out, "}}");

    emitln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_map_eq_{mc}(const {key_c} *a, const {key_c} *b) {{"
    );
    match m.key_ty {
        _ if m.key_ty.is_int() => emitln!(out, "    return *a == *b;"),
        Type::Bool => emitln!(out, "    return *a == *b;"),
        Type::String => emitln!(out, "    return noor_str_eq(*a, *b);"),
        Type::Span => emitln!(out, "    return noor_span_eq(*a, *b);"),
        Type::ArenaRef(_) => {
            emitln!(
                out,
                "    return a->gen == b->gen && a->chunk == b->chunk && a->off == b->off;"
            );
        }
        Type::Handle(_) => {
            emitln!(out, "    return a->idx == b->idx && a->gen == b->gen;");
        }
        _ => unreachable!(),
    }
    emitln!(out, "}}");

    emitln!(
        out,
        "NOOR_UNUSED static inline noor_{mc} noor_map_new_{mc}(void) {{ return (noor_{mc}){{ 0, 0, 0LL, 0LL }}; }}"
    );

    emit!(out, "NOOR_UNUSED static inline void noor_map_grow_{mc}(noor_{mc} *m) {{
    long long old_cap = m->cap; noor_{mc}_Slot *old = m->slots; unsigned char *old_d = m->dists;
    long long new_cap = (old_cap == 0LL) ? 16LL : (old_cap * 2LL);
    if (NOOR_UNLIKELY(new_cap <= 0LL)) noor_panic(\"out of memory\");
    while (1) {{
        noor_{mc}_Slot *ns = (noor_{mc}_Slot *)malloc((noor_usize)new_cap * sizeof(noor_{mc}_Slot));
        unsigned char *nd = (unsigned char *)malloc((noor_usize)new_cap);
        if (NOOR_UNLIKELY(!ns || !nd)) noor_panic(\"out of memory\");
        memset(nd, 0, (noor_usize)new_cap);
        unsigned long long mask = (unsigned long long)(new_cap - 1LL);
        _Bool overflow = 0;
        for (long long i = 0LL; i < old_cap; i++) {{
            if (old_d[i] == 0U) continue;
");
    if stores_hash {
        emitln!(
            out,
            "            unsigned long long h = old[i].hash; unsigned int d = 1U; {key_c} ck = old[i].key; {val_c} cv = old[i].val;"
        );
    } else {
        emitln!(
            out,
            "            unsigned long long h = noor_map_hash_{mc}(&old[i].key); unsigned int d = 1U; {key_c} ck = old[i].key; {val_c} cv = old[i].val;"
        );
    }
    emit!(out, "            unsigned long long idx = h & mask;
            while (1) {{
                if (nd[idx] == 0U) {{
");
    if stores_hash {
        emitln!(out, "                    ns[idx].hash = h;");
    }
    emit!(out, "                    nd[idx] = (unsigned char)d; ns[idx].key = ck; ns[idx].val = cv; break;
                }}
                if (nd[idx] < d) {{
");
    if stores_hash {
        emitln!(out, "                    unsigned long long th = ns[idx].hash; ns[idx].hash = h; h = th;");
    }
    emit!(out, "                    unsigned int td = nd[idx]; {key_c} tk = ns[idx].key; {val_c} tv = ns[idx].val;
                    nd[idx] = (unsigned char)d; ns[idx].key = ck; ns[idx].val = cv;
                    d = td; ck = tk; cv = tv;
                }}
                idx = (idx + 1ULL) & mask; d++;
                if (NOOR_UNLIKELY(d >= 254U)) {{ overflow = 1; break; }}
            }}
            if (overflow) break;
        }}
        if (!overflow) {{ free(old); free(old_d); m->slots = ns; m->dists = nd; m->cap = new_cap; return; }}
        free(ns); free(nd); new_cap *= 2LL;
    }}
}}
");

    emit!(out, "NOOR_UNUSED static inline long long noor_map_find_{mc}(const noor_{mc} *m, const {key_c} *key) {{
    if (NOOR_UNLIKELY(m->len == 0LL)) return -1LL;
    unsigned long long h = noor_map_hash_{mc}(key); unsigned long long mask = (unsigned long long)(m->cap - 1LL);
    unsigned long long idx = h & mask; unsigned int d = 1U;
    const unsigned char *dists = m->dists;
    const noor_{mc}_Slot *slots = m->slots;
    while (1) {{
        unsigned char sd = dists[idx];
        if (sd == 0U || sd < d) return -1LL;
");
    let hash_cond = if stores_hash { "slots[idx].hash == h && " } else { "" };
    emit!(out, "        if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, key)) return (long long)idx;
        idx = (idx + 1ULL) & mask; d++;
    }}
}}
");

    emit!(out, "NOOR_UNUSED static inline _Bool noor_map_contains_{mc}(const noor_{mc} *m, {key_c} key) {{
    return noor_map_find_{mc}(m, &key) >= 0LL;
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_map_insert_{mc}(noor_{mc} *m, {key_c} key, {val_c} val) {{
    if (NOOR_UNLIKELY(m->cap == 0LL || (m->len + 1LL) * 10LL > m->cap * 7LL)) noor_map_grow_{mc}(m);
retry_insert:
    ; unsigned long long h = noor_map_hash_{mc}(&key); unsigned long long mask = (unsigned long long)(m->cap - 1LL);
    unsigned long long idx = h & mask; unsigned int d = 1U; {key_c} ck = key; {val_c} cv = val;
    unsigned char *dists = m->dists; noor_{mc}_Slot *slots = m->slots;
    while (1) {{
        unsigned char sd = dists[idx];
        if (sd == 0U) {{
");
    if stores_hash {
        emitln!(out, "            slots[idx].hash = h;");
    }
    emit!(out, "            dists[idx] = (unsigned char)d; slots[idx].key = ck; slots[idx].val = cv; m->len++; return;
        }}
        if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, &ck)) {{
");
    if drop_k {
        let hk = drop_fn_name(m.key_ty, program);
        emitln!(out, "            {hk}(&ck);");
    }
    if drop_v {
        let hv = drop_fn_name(m.val_ty, program);
        emitln!(out, "            {hv}(&slots[idx].val);");
    }
    emit!(out, "            slots[idx].val = cv; return;
        }}
        if (sd < d) {{
");
    if stores_hash {
        emitln!(out, "            unsigned long long th = slots[idx].hash; slots[idx].hash = h; h = th;");
    }
    emit!(out, "            unsigned int td = sd; {key_c} tk = slots[idx].key; {val_c} tv = slots[idx].val;
            dists[idx] = (unsigned char)d; slots[idx].key = ck; slots[idx].val = cv;
            d = td; ck = tk; cv = tv;
        }}
        idx = (idx + 1ULL) & mask; d++;
        if (NOOR_UNLIKELY(d >= 254U)) {{ key = ck; val = cv; noor_map_grow_{mc}(m); goto retry_insert; }}
    }}
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_map_with_{mc}(const noor_{mc} *m, {key_c} key, void *__env, void (*__cb)(void *, {val_c})) {{
    long long idx = noor_map_find_{mc}(m, &key);
    if (idx >= 0LL) __cb(__env, m->slots[idx].val);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_map_with_mut_{mc}(noor_{mc} *m, {key_c} key, void *__env, void (*__cb)(void *, {val_c} *)) {{
    long long idx = noor_map_find_{mc}(m, &key);
    if (idx >= 0LL) __cb(__env, &m->slots[idx].val);
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_map_upsert_{mc}(noor_{mc} *m, {key_c} key, {val_c} def_val, void *__env, void (*__cb)(void *, {val_c} *)) {{
    if (NOOR_LIKELY(m->len > 0LL)) {{
        unsigned long long h = noor_map_hash_{mc}(&key);
        unsigned long long mask = (unsigned long long)(m->cap - 1LL);
        unsigned long long idx = h & mask; unsigned int d = 1U;
        const unsigned char *dists = m->dists; noor_{mc}_Slot *slots = m->slots;
        while (1) {{
            unsigned char sd = dists[idx];
            if (sd == 0U || sd < d) break;
            if ({hash_cond}noor_map_eq_{mc}(&slots[idx].key, &key)) {{
");
    if drop_k {
        let hk = drop_fn_name(m.key_ty, program);
        emitln!(out, "                {hk}(&key);");
    }
    if drop_v {
        let hv = drop_fn_name(m.val_ty, program);
        emitln!(out, "                {hv}(&def_val);");
    }
    emit!(out, "                __cb(__env, &slots[idx].val); return;
            }}
            idx = (idx + 1ULL) & mask; d++;
        }}
    }}
    noor_map_insert_{mc}(m, key, def_val);
}}
");

    if let Some(opt_eid) = find_map_try_get_enum(m.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let val_expr = if type_needs_clone_helper(m.val_ty) {
            let cv = clone_fn_name(m.val_ty, program);
            format!("{cv}(m->slots[found].val)")
        } else {
            "m->slots[found].val".to_string()
        };
        let some_c = emit_option_some_c(opt_eid, &val_expr, program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_map_try_get_{mc}(const noor_{mc} *m, {key_c} key) {{
    long long found = noor_map_find_{mc}(m, &key);
    if (found < 0LL) return {none_c};
    return {some_c};
}}
");
    }

    if let Some(opt_eid) = find_map_remove_enum(m.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out_val", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_map_remove_{mc}(noor_{mc} *m, {key_c} key) {{
    long long found = noor_map_find_{mc}(m, &key);
    if (found < 0LL) return {none_c};
    unsigned long long idx = (unsigned long long)found;
    unsigned long long mask = (unsigned long long)(m->cap - 1LL);
    {val_c} out_val = m->slots[idx].val;
");
        if drop_k {
            let hk = drop_fn_name(m.key_ty, program);
            emitln!(out, "    {hk}(&m->slots[idx].key);");
        }
        emit!(out, "    m->len--;
    while (1) {{
        unsigned long long next = (idx + 1ULL) & mask;
        if (m->dists[next] <= 1U) {{ m->dists[idx] = 0U; break; }}
        m->slots[idx] = m->slots[next]; m->dists[idx] = (unsigned char)(m->dists[next] - 1U); idx = next;
    }}
    return {some_c};
}}
");
    }

    emitln!(out);
}

pub(super) fn find_map_remove_enum(map_id: MapId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::MapRemove {
                map, option_enum, ..
            } if map.ty == Type::Map(map_id) => Some(*option_enum),
            _ => None,
        },
    )
}

pub(super) fn emit_pool_runtime_helpers(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
    let pc = &p.c_name;
    let hc = &program.handles[p.handle_id.0].c_name;
    let elem_c = c_type(p.elem_ty, program);

    emitln!(
        out,
        "NOOR_UNUSED static inline noor_{pc} noor_pool_new_{pc}(void) {{ return (noor_{pc}){{ 0, 0, 0, 0LL, 0LL, 0LL, 0LL, 0xFFFFFFFFU }}; }}"
    );

    emit!(out, "NOOR_UNUSED static inline _Bool noor_pool_contains_{pc}(const noor_{pc} *p, noor_{hc} h) {{
    return (long long)h.idx < p->slot_len && h.gen != 0U && (p->slots[h.idx].gen & 1U) != 0U && p->slots[h.idx].gen == h.gen;
}}
");

    emit!(out, "NOOR_UNUSED static inline {elem_c} *noor_pool_ptr_{pc}(const noor_{pc} *p, noor_{hc} h) {{
    if (NOOR_UNLIKELY(!noor_pool_contains_{pc}(p, h))) noor_panic(\"stale or invalid Handle\");
    return ({elem_c} *)&p->values[p->slots[h.idx].dense_idx];
}}
");

    emit!(out, "NOOR_UNUSED static inline noor_{hc} noor_pool_insert_{pc}(noor_{pc} *p, {elem_c} item) {{
    if (p->len == p->dense_cap) {{
        long long nc = (p->dense_cap == 0LL) ? 4LL : (p->dense_cap * 2LL);
        {elem_c} *nv = ({elem_c} *)realloc(p->values, (noor_usize)nc * sizeof({elem_c}));
        unsigned int *nd = (unsigned int *)realloc(p->dense_to_slot, (noor_usize)nc * sizeof(unsigned int));
        if (NOOR_UNLIKELY(!nv || !nd)) noor_panic(\"out of memory\");
        p->values = nv; p->dense_to_slot = nd; p->dense_cap = nc;
    }}
    unsigned int sidx = 0U; unsigned int gen = 1U;
    if (p->free_head != 0xFFFFFFFFU) {{
        sidx = p->free_head;
        p->free_head = p->slots[sidx].dense_idx;
        gen = p->slots[sidx].gen + 1U;
        if (gen == 0U) gen = 1U;
        p->slots[sidx].gen = gen;
        p->slots[sidx].dense_idx = (unsigned int)p->len;
    }} else {{
        if (p->slot_len == p->slot_cap) {{
            long long nsc = (p->slot_cap == 0LL) ? 4LL : (p->slot_cap * 2LL);
            noor_{pc}_Slot *ns = (noor_{pc}_Slot *)realloc(p->slots, (noor_usize)nsc * sizeof(noor_{pc}_Slot));
            if (NOOR_UNLIKELY(!ns)) noor_panic(\"out of memory\");
            p->slots = ns; p->slot_cap = nsc;
        }}
        sidx = (unsigned int)(p->slot_len++);
        gen = 1U;
        p->slots[sidx] = (noor_{pc}_Slot){{ 1U, (unsigned int)p->len }};
    }}
    p->values[p->len] = item; p->dense_to_slot[p->len] = sidx; p->len++;
    return (noor_{hc}){{ sidx, gen }};
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_pool_with_{pc}(const noor_{pc} *p, noor_{hc} h, void *__env, void (*__cb)(void *, {elem_c})) {{
    __cb(__env, *noor_pool_ptr_{pc}(p, h));
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_pool_with_mut_{pc}(noor_{pc} *p, noor_{hc} h, void *__env, void (*__cb)(void *, {elem_c} *)) {{
    __cb(__env, noor_pool_ptr_{pc}(p, h));
}}
");

    emit!(out, "NOOR_UNUSED static inline void noor_pool_with_pair_mut_{pc}(noor_{pc} *p, noor_{hc} h1, noor_{hc} h2, void *__env, void (*__cb)(void *, {elem_c} *, {elem_c} *)) {{
    {elem_c} *p1 = noor_pool_ptr_{pc}(p, h1);
    {elem_c} *p2 = noor_pool_ptr_{pc}(p, h2);
    if (NOOR_UNLIKELY(h1.idx == h2.idx)) noor_panic(\"with_pair_mut handles must be distinct\");
    __cb(__env, p1, p2);
}}
");

    if let Some(opt_eid) = find_pool_try_get_enum(p.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "p->values[p->slots[h.idx].dense_idx]", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_pool_try_get_{pc}(const noor_{pc} *p, noor_{hc} h) {{
    if (h.gen == 0U || (long long)h.idx >= p->slot_len || p->slots[h.idx].gen != h.gen) return {none_c};
    return {some_c};
}}
");
    }

    if let Some(opt_eid) = find_pool_remove_enum(p.id, program) {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "out_val", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_pool_remove_{pc}(noor_{pc} *p, noor_{hc} h) {{
    if (!noor_pool_contains_{pc}(p, h)) return {none_c};
    unsigned int d = p->slots[h.idx].dense_idx;
    {elem_c} out_val = p->values[d];
    unsigned int last = (unsigned int)(--p->len);
    if (d != last) {{
        unsigned int moved = p->dense_to_slot[last];
        p->values[d] = p->values[last];
        p->dense_to_slot[d] = moved;
        p->slots[moved].dense_idx = d;
    }}
    p->slots[h.idx].gen += 1U;
    p->slots[h.idx].dense_idx = p->free_head; p->free_head = h.idx;
    return {some_c};
}}
");
    }

    emitln!(out);
}

pub(super) fn find_list_try_get_enum(list_id: crate::typecheck::ListId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::ListTryGet {
                list, option_enum, ..
            } if list.ty == Type::List(list_id) => Some(*option_enum),
            _ => None,
        },
    )
}

pub(super) fn find_map_try_get_enum(map_id: MapId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::MapTryGet {
                map, option_enum, ..
            } if map.ty == Type::Map(map_id) => Some(*option_enum),
            _ => None,
        },
    )
}

pub(super) fn find_pool_try_get_enum(pool_id: PoolId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::PoolTryGet {
                pool, option_enum, ..
            } if pool.ty == Type::Pool(pool_id) => Some(*option_enum),
            _ => None,
        },
    )
}

pub(super) fn emit_string_try_slice_helper(out: &mut String, program: &IrProgram) {
    let opt_eid = crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match (&expr.kind, expr.ty) {
            (IrExprKind::BuiltinCall { op: BuiltinOp::StringTrySlice, .. }, Type::Enum(eid)) => Some(eid),
            _ => None,
        },
    );
    if let Some(opt_eid) = opt_eid {
        let opt_c = &program.enums[opt_eid.0].c_name;
        let none_c = emit_option_none_c(opt_eid, program);
        let some_c = emit_option_some_c(opt_eid, "noor_str_slice(s, sp)", program);
        emit!(out, "NOOR_UNUSED static inline noor_{opt_c} noor_str_try_slice(const noor_String *s, noor_Span sp) {{
    unsigned long long slen = (unsigned long long)noor_str_len(s);
    unsigned long long start = (unsigned long long)sp.start;
    unsigned long long len = (unsigned long long)sp.len;
    if (start > slen || len > slen - start) return {none_c};
    return {some_c};
}}

");
    }
}

pub(super) fn find_pool_remove_enum(pool_id: PoolId, program: &IrProgram) -> Option<EnumId> {
    crate::ir::visit::find_in_program(
        program,
        &mut |_| None,
        &mut |expr| match &expr.kind {
            IrExprKind::PoolRemove {
                pool, option_enum, ..
            } if pool.ty == Type::Pool(pool_id) => Some(*option_enum),
            _ => None,
        },
    )
}

