use std::fmt::Write;

use super::*;

pub(super) fn emit_option_none_c(opt_eid: EnumId, program: &IrProgram) -> String {
    let e = &program.enums[opt_eid.0];
    let opt_c = &e.c_name;
    if is_handle_niche_option(e).is_some() {
        format!("((noor_{opt_c}){{ .idx = 0U, .gen = 0U }})")
    } else {
        format!("((noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }})")
    }
}

pub(super) fn emit_option_some_c(opt_eid: EnumId, val_c: &str, program: &IrProgram) -> String {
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

pub(super) fn emit_enum_def(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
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

pub(super) fn drop_fn_name(ty: Type, program: &IrProgram) -> String {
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
        Type::Future(fid) => format!("noor_drop_{}", program.futures[fid.0].c_name),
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
        | Type::File => true,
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

pub(super) fn emit_enum_drop_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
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

pub(super) fn emit_list_drop_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    if let Some(canon) = canonical_list_for(l.id, program) {
        writeln!(
            out,
            "#define noor_drop_{} noor_drop_{}",
            l.c_name, program.lists[canon.0].c_name
        )
        .unwrap();
        writeln!(out).unwrap();
        return;
    }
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

pub(super) fn emit_struct_clone_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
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

pub(super) fn emit_enum_clone_helper(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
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

pub(super) fn emit_list_clone_helper(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    if let Some(canon) = canonical_list_for(l.id, program) {
        writeln!(
            out,
            "#define noor_clone_{} noor_clone_{}",
            l.c_name, program.lists[canon.0].c_name
        )
        .unwrap();
        writeln!(out).unwrap();
        return;
    }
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

pub(super) fn map_stores_hash(key_ty: Type) -> bool {
    matches!(key_ty, Type::String)
}

pub(super) fn emit_map_drop_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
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

pub(super) fn emit_map_clone_helper(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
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

pub(super) fn emit_pool_drop_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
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

pub(super) fn emit_pool_clone_helper(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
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


pub(super) fn emit_list_runtime_helpers(out: &mut String, l: &MonoListDef, program: &IrProgram) {
    let elem_c = c_type(l.elem_ty, program);
    let lc = &l.c_name;

    if let Some(canon) = canonical_list_for(l.id, program) {
        let canon_lc = &program.lists[canon.0].c_name;
        writeln!(out, "#define noor_list_new_{lc} noor_list_new_{canon_lc}").unwrap();
        writeln!(out, "#define noor_list_push_{lc} noor_list_push_{canon_lc}").unwrap();
        writeln!(out, "#define noor_list_at_{lc} noor_list_at_{canon_lc}").unwrap();
        writeln!(out, "#define noor_list_swap_{lc} noor_list_swap_{canon_lc}").unwrap();
        writeln!(
            out,
            "#define noor_list_with_pair_mut_{lc} noor_list_with_pair_mut_{canon_lc}"
        )
        .unwrap();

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
        return;
    }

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

pub(super) fn emit_map_runtime_helpers(out: &mut String, m: &MonoMapDef, program: &IrProgram) {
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
        _ if m.key_ty.is_int() => {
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
        _ if m.key_ty.is_int() => writeln!(out, "    return *a == *b;").unwrap(),
        Type::Bool => writeln!(out, "    return *a == *b;").unwrap(),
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

pub(super) fn find_map_remove_enum(map_id: MapId, program: &IrProgram) -> Option<EnumId> {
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
            | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::Assert { cond: base, .. }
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
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => in_stmts(body, map_id),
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

pub(super) fn emit_pool_runtime_helpers(out: &mut String, p: &MonoPoolDef, program: &IrProgram) {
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

pub(super) fn find_pool_remove_enum(pool_id: PoolId, program: &IrProgram) -> Option<EnumId> {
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
            | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Println { arg: base }
            | IrExprKind::Assert { cond: base, .. }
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
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => in_stmts(body, pool_id),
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

