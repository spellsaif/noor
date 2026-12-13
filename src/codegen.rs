use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::ir::{
    IrExpr, IrExprKind, IrFunction, IrPattern, IrProgram, IrStmt,
};
use crate::typecheck::{MonoEnumDef, MonoStructDef, Type, TypeDecl};

/// Generates minimal-header C code (forward declarations only) from lowered ownership IR.
pub fn emit_program(program: &IrProgram) -> String {
    let mut out = String::new();

    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    writeln!(out).unwrap();

    // Forward typedefs for all concrete structs and enums.
    for s in &program.structs {
        writeln!(out, "typedef struct noor_{0} noor_{0};", s.c_name).unwrap();
    }
    for e in &program.enums {
        writeln!(out, "typedef struct noor_{0} noor_{0};", e.c_name).unwrap();
    }
    if !program.structs.is_empty() || !program.enums.is_empty() {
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
        }
    }

    // Forward declarations for all user functions and methods.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func, program)).unwrap();
    }
    writeln!(out).unwrap();

    // Synthesized `drop` helpers (declared in topological order).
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
            _ => {}
        }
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

fn collect_used_clones(program: &IrProgram) -> HashSet<Type> {
    fn mark_type(ty: Type, program: &IrProgram, set: &mut HashSet<Type>) {
        if !matches!(ty, Type::Struct(_) | Type::Enum(_)) || !set.insert(ty) {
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
            | IrExprKind::Println { arg: base } => scan_expr(base, program, set),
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
            IrExprKind::Binary { left, right, .. } => {
                scan_expr(left, program, set);
                scan_expr(right, program, set);
            }
            IrExprKind::Call { args, .. } => {
                for a in args {
                    scan_expr(&a.expr, program, set);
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
        Type::Struct(sid) => format!("noor_drop_{}", program.structs[sid.0].c_name),
        Type::Enum(eid) => format!("noor_drop_{}", program.enums[eid.0].c_name),
        _ => unreachable!("only Struct/Enum have drop helpers"),
    }
}

fn type_needs_drop(ty: Type, program: &IrProgram) -> bool {
    match ty {
        Type::Struct(sid) => program.structs[sid.0].needs_drop,
        Type::Enum(eid) => program.enums[eid.0].needs_drop,
        _ => false,
    }
}

fn emit_struct_drop_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    writeln!(
        out,
        "static void noor_drop_{0}(noor_{0} *v) {{",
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
        "static void noor_drop_{0}(noor_{0} *v) {{",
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

fn emit_struct_clone_helper(out: &mut String, s: &MonoStructDef, program: &IrProgram) {
    writeln!(
        out,
        "static noor_{0} noor_clone_{0}(noor_{0} v) {{",
        s.c_name
    )
    .unwrap();
    for f in &s.fields {
        if matches!(f.ty, Type::Struct(_) | Type::Enum(_)) {
            let helper = match f.ty {
                Type::Struct(sid) => format!("noor_clone_{}", program.structs[sid.0].c_name),
                Type::Enum(eid) => format!("noor_clone_{}", program.enums[eid.0].c_name),
                _ => unreachable!(),
            };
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
        "static noor_{0} noor_clone_{0}(noor_{0} v) {{",
        e.c_name
    )
    .unwrap();
    let clone_variants: Vec<_> = e
        .variants
        .iter()
        .filter(|v| {
            v.fields
                .iter()
                .any(|&t| matches!(t, Type::Struct(_) | Type::Enum(_)))
        })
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
                if matches!(fty, Type::Struct(_) | Type::Enum(_)) {
                    let helper = match fty {
                        Type::Struct(sid) => {
                            format!("noor_clone_{}", program.structs[sid.0].c_name)
                        }
                        Type::Enum(eid) => format!("noor_clone_{}", program.enums[eid.0].c_name),
                        _ => unreachable!(),
                    };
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

fn c_type(ty: Type, program: &IrProgram) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Float => "double".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::Void => "void".to_string(),
        Type::Struct(id) => format!("noor_{}", program.structs[id.0].c_name),
        Type::Enum(id) => format!("noor_{}", program.enums[id.0].c_name),
    }
}

fn emit_signature(func: &IrFunction, program: &IrProgram) -> String {
    let ret = c_type(func.return_type, program);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| {
                let base = c_type(p.ty, program);
                match p.mode {
                    ParamMode::In | ParamMode::Move => format!("{base} {}", p.c_name),
                    ParamMode::Mut => format!("{base} *{}", p.c_name),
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
            IrStmt::Assign { target, op, value } => {
                let target_c = emit_lvalue(target, program);
                let op_c = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                    AssignOp::ModAssign => "%=",
                };
                let val_c = emit_expr(value, program);
                writeln!(out, "{pad}{target_c} {op_c} {val_c};").unwrap();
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
        IrPattern::Binding {
            c_name, ty, ..
        } => {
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
                IrExprKind::Var { .. } | IrExprKind::FieldAccess { .. }
            ) {
                format!("{}.noor_{field}", emit_lvalue(base, program))
            } else {
                format!("({}).noor_{field}", emit_expr(base, program))
            }
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

fn emit_place_addr(expr: &IrExpr, program: &IrProgram) -> String {
    if let IrExprKind::Var {
        c_name,
        is_mut_param: true,
    } = &expr.kind
    {
        c_name.clone()
    } else {
        format!("&{}", emit_lvalue(expr, program))
    }
}

fn emit_expr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Int(n) => format!("{n}LL"),
        IrExprKind::Float(f) => format!("{f:?}"),
        IrExprKind::Bool(true) => "1".to_string(),
        IrExprKind::Bool(false) => "0".to_string(),
        IrExprKind::Var {
            c_name,
            is_mut_param: false,
        } => c_name.clone(),
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => format!("(*{c_name})"),
        IrExprKind::FieldAccess { .. } => emit_lvalue(expr, program),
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
                .map(|arg| {
                    if arg.mode == ParamMode::Mut {
                        emit_place_addr(&arg.expr, program)
                    } else {
                        emit_expr(&arg.expr, program)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("{c_callee}({args_c})")
        }
        IrExprKind::Clone { expr: inner } => {
            let inner_c = emit_expr(inner, program);
            match inner.ty {
                Type::Struct(sid) => {
                    format!("noor_clone_{}({inner_c})", program.structs[sid.0].c_name)
                }
                Type::Enum(eid) => {
                    format!("noor_clone_{}({inner_c})", program.enums[eid.0].c_name)
                }
                _ => inner_c,
            }
        }
        IrExprKind::Println { arg } => {
            let arg_c = emit_expr(arg, program);
            match arg.ty {
                Type::Int => format!("printf(\"%lld\\n\", {arg_c})"),
                Type::Float => format!("printf(\"%g\\n\", {arg_c})"),
                Type::Bool => format!("printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::Void | Type::Struct(_) | Type::Enum(_) => {
                    unreachable!("typecheck rejects Void/Struct/Enum in println")
                }
            }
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
}
