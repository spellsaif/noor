use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::ir::{
    IrCallArg, IrCaptureKind, IrExpr, IrExprKind, IrFunction, IrLiftedCallback, IrParam,
    IrPattern, IrProgram, IrStmt,
};
use crate::typecheck::{
    CallbackSig, EnumId, MonoEnumDef, MonoListDef, MonoStructDef, Type, TypeDecl,
};

/// Generates minimal-header C code (forward declarations only) from lowered ownership IR.
pub fn emit_program(program: &IrProgram) -> String {
    let mut out = String::new();

    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    let uses_alloc = uses_string_or_list(program);
    if uses_alloc {
        writeln!(out, "typedef __SIZE_TYPE__ noor_usize;").unwrap();
        writeln!(out, "extern void *malloc(noor_usize size);").unwrap();
        writeln!(out, "extern void *realloc(void *ptr, noor_usize size);").unwrap();
        writeln!(out, "extern void free(void *ptr);").unwrap();
        writeln!(out, "extern void *memcpy(void *dst, const void *src, noor_usize n);").unwrap();
        writeln!(out, "extern int memcmp(const void *a, const void *b, noor_usize n);").unwrap();
        writeln!(out, "extern int fflush(void *stream);").unwrap();
        writeln!(out, "extern void abort(void);").unwrap();
        writeln!(out).unwrap();
        emit_panic_macro_and_fn(&mut out);
    } else if !program.decl_order.is_empty() || !program.callbacks.is_empty() {
        writeln!(out, "#if defined(__GNUC__) || defined(__clang__)").unwrap();
        writeln!(out, "#define NOOR_UNUSED __attribute__((unused))").unwrap();
        writeln!(out, "#else").unwrap();
        writeln!(out, "#define NOOR_UNUSED").unwrap();
        writeln!(out, "#endif").unwrap();
    }
    writeln!(out).unwrap();

    if uses_string(program) {
        emit_string_runtime(&mut out);
    }

    // Forward typedefs for all concrete structs, enums, and lists.
    for s in &program.structs {
        writeln!(out, "typedef struct noor_{0} noor_{0};", s.c_name).unwrap();
    }
    for e in &program.enums {
        writeln!(out, "typedef struct noor_{0} noor_{0};", e.c_name).unwrap();
    }
    for l in &program.lists {
        writeln!(out, "typedef struct noor_{0} noor_{0};", l.c_name).unwrap();
    }
    if !program.structs.is_empty() || !program.enums.is_empty() || !program.lists.is_empty() {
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
        }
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
                        let fn_decl =
                            emit_cb_fn_ptr_decl(&format!("{}__fn", cap.field_name), sig, program);
                        writeln!(out, "    {fn_decl};").unwrap();
                    }
                }
            }
            writeln!(out, "}} {};", cb.env_c_type).unwrap();
            writeln!(out).unwrap();
        }
    }

    // Forward declarations for all user functions and methods.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func, program)).unwrap();
    }
    for cb in &program.callbacks {
        writeln!(out, "{};", emit_callback_signature(cb, program)).unwrap();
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
        }
    }

    // Synthesized `clone` helpers only for types actually cloned (including transitive fields).
    let used_clones = collect_used_clones(program);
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
            _ => {}
        }
    }

    // List runtime helpers (`new`, `push`, `pop`, `swap`, `with_pair_mut`, `at`).
    for l in &program.lists {
        emit_list_runtime_helpers(&mut out, l, program);
    }

    // Lifted non-escaping scoped callback helpers.
    for cb in &program.callbacks {
        emit_callback_def(&mut out, cb, program);
        writeln!(out).unwrap();
    }

    // Function and method definitions.
    for func in &program.functions {
        emit_function(&mut out, func, program);
        writeln!(out).unwrap();
    }

    // C entry point calling `noor_main`.
    let main_ret = program
        .functions
        .iter()
        .find(|f| f.c_name == "noor_main")
        .map(|f| f.return_type)
        .unwrap_or(Type::Void);

    writeln!(out, "int main(void) {{").unwrap();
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
    writeln!(out, "#define NOOR_UNLIKELY(x) __builtin_expect(!!(x), 0)").unwrap();
    writeln!(out, "#define NOOR_UNUSED __attribute__((unused))").unwrap();
    writeln!(out, "__attribute__((cold, noreturn))").unwrap();
    writeln!(out, "#else").unwrap();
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
    writeln!(out).unwrap();
}

fn uses_string_or_list(program: &IrProgram) -> bool {
    !program.lists.is_empty() || uses_string(program)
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
}

fn collect_used_clones(program: &IrProgram) -> HashSet<Type> {
    fn mark_type(ty: Type, program: &IrProgram, set: &mut HashSet<Type>) {
        if !matches!(
            ty,
            Type::String | Type::Struct(_) | Type::Enum(_) | Type::List(_)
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
    for f in &program.functions {
        scan_stmts(&f.body, program, &mut set);
    }
    set
}

fn emit_enum_def(out: &mut String, e: &MonoEnumDef, program: &IrProgram) {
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
        Type::Struct(sid) => format!("noor_drop_{}", program.structs[sid.0].c_name),
        Type::Enum(eid) => format!("noor_drop_{}", program.enums[eid.0].c_name),
        Type::List(lid) => format!("noor_drop_{}", program.lists[lid.0].c_name),
        _ => unreachable!("only String/Struct/Enum/List have drop helpers"),
    }
}

fn clone_fn_name(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::String => "noor_clone_String".to_string(),
        Type::Struct(sid) => format!("noor_clone_{}", program.structs[sid.0].c_name),
        Type::Enum(eid) => format!("noor_clone_{}", program.enums[eid.0].c_name),
        Type::List(lid) => format!("noor_clone_{}", program.lists[lid.0].c_name),
        _ => unreachable!("only String/Struct/Enum/List have clone helpers"),
    }
}

fn type_needs_drop(ty: Type, program: &IrProgram) -> bool {
    match ty {
        Type::String | Type::List(_) => true,
        Type::Struct(sid) => program.structs[sid.0].needs_drop,
        Type::Enum(eid) => program.enums[eid.0].needs_drop,
        _ => false,
    }
}

fn type_needs_clone_helper(ty: Type) -> bool {
    matches!(
        ty,
        Type::String | Type::Struct(_) | Type::Enum(_) | Type::List(_)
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
        writeln!(
            out,
            "NOOR_UNUSED static inline noor_{opt_c} noor_list_pop_{lc}(noor_{lc} *l) {{"
        )
        .unwrap();
        writeln!(out, "    if (l->len == 0LL) {{").unwrap();
        writeln!(
            out,
            "        return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_None }};"
        )
        .unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "    l->len--;").unwrap();
        writeln!(
            out,
            "    return (noor_{opt_c}){{ .tag = noor_{opt_c}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = l->data[l->len] }} }} }};"
        )
        .unwrap();
        writeln!(out, "}}").unwrap();
    }

    writeln!(out).unwrap();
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
        .or_else(|| program.functions.iter().find_map(|f| in_stmts(&f.body, list_id)))
}

fn c_type(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Float => "double".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::String => "noor_String".to_string(),
        Type::Void => "void".to_string(),
        Type::Struct(id) => format!("noor_{}", program.structs[id.0].c_name),
        Type::Enum(id) => format!("noor_{}", program.enums[id.0].c_name),
        Type::List(id) => format!("noor_{}", program.lists[id.0].c_name),
    }
}

fn emit_cb_fn_ptr_decl(var_name: &str, sig: &CallbackSig, program: &IrProgram) -> String {
    let ret = c_type(sig.return_type, program);
    let mut param_types = vec!["void *".to_string()];
    for p in &sig.params {
        let base = c_type(p.ty, program);
        match p.mode {
            ParamMode::In | ParamMode::Move => param_types.push(base),
            ParamMode::Mut => param_types.push(format!("{base} *")),
        }
    }
    format!("{ret} (*{var_name})({})", param_types.join(", "))
}

fn emit_callback_signature(cb: &IrLiftedCallback, program: &IrProgram) -> String {
    let ret = c_type(cb.return_type, program);
    let mut params = vec!["void *__raw_env".to_string()];
    for p in &cb.params {
        if let IrParam::Value { c_name, mode, ty, .. } = p {
            let base = c_type(*ty, program);
            match mode {
                ParamMode::In | ParamMode::Move => params.push(format!("{base} {c_name}")),
                ParamMode::Mut => params.push(format!("{base} *{c_name}")),
            }
        }
    }
    format!(
        "NOOR_UNUSED static inline {ret} {}({})",
        cb.fn_c_name,
        params.join(", ")
    )
}

fn emit_callback_def(out: &mut String, cb: &IrLiftedCallback, program: &IrProgram) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_callback_signature(cb, program)).unwrap();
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

fn emit_signature(func: &IrFunction, program: &IrProgram) -> String {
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
                        ParamMode::Mut => format!("{base} *{c_name}"),
                    }
                }
                IrParam::Callback { c_name, sig, .. } => {
                    let fn_decl = emit_cb_fn_ptr_decl(&format!("{c_name}__fn"), sig, program);
                    format!("void *{c_name}__env, {fn_decl}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("{ret} {}({params})", func.c_name)
}

fn emit_function(out: &mut String, func: &IrFunction, program: &IrProgram) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_signature(func, program)).unwrap();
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
                emit_block(out, drops, indent, program, temp_counter);
                writeln!(out, "{pad}return;").unwrap();
            }
            IrStmt::Return {
                value: Some((expr, ty)),
                drops,
            } => {
                let val_c = emit_expr(expr, program);
                if drops.is_empty() {
                    writeln!(out, "{pad}return {val_c};").unwrap();
                } else {
                    let tmp_id = *temp_counter;
                    *temp_counter += 1;
                    let c_ty = c_type(*ty, program);
                    writeln!(out, "{pad}{c_ty} __noor_ret_{tmp_id} = {val_c};").unwrap();
                    emit_block(out, drops, indent, program, temp_counter);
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
                emit_block(out, then_body, indent + 1, program, temp_counter);
                if let Some(eb) = else_body {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    emit_block(out, eb, indent + 1, program, temp_counter);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            IrStmt::While { cond, body } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block(out, body, indent + 1, program, temp_counter);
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

                // Counted loop lowering: cache local `len` and `data` pointers before loop.
                writeln!(out, "{pad}long long __noor_len_{loop_id} = {iter_ref}.len;").unwrap();
                writeln!(out, "{pad}{elem_c_ty} *__noor_data_{loop_id} = {iter_ref}.data;").unwrap();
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
                emit_block(out, body, indent + 1, program, temp_counter);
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
                        &program.enums,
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
                    emit_block(out, &arm.body, indent + 1, program, temp_counter);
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
    enums: &[MonoEnumDef],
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
        IrPattern::Variant {
            enum_id,
            variant_idx,
            bindings: sub,
        } => {
            let e = &enums[enum_id.0];
            let v = &e.variants[*variant_idx];
            conds.push(format!("{access}.tag == noor_{}_Tag_{}", e.c_name, v.name));
            for (i, sub_pat) in sub.iter().enumerate() {
                let sub_access = format!("{access}.payload.v_{}.f{i}", v.name);
                collect_pattern_checks(sub_pat, &sub_access, enums, conds, bindings);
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
            if fields.is_empty() {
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
                Type::Void | Type::Struct(_) | Type::Enum(_) | Type::List(_) => {
                    unreachable!("typecheck rejects unsupported types in println")
                }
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
                let mut total = 10;
                let res = sum(5, mut total);
                println(res);
            }
        "#,
        );

        assert!(c_code.contains("long long noor_sum(long long noor_x, long long *noor_y)"));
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
                    Ok(v) => println(v),
                    Err(code) => println(code),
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
                let mut nums = [1, 2, 3];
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
}
