use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::typecheck::{
    MonoEnumDef, Type, TypeDecl, TypedExpr, TypedExprKind, TypedFunction, TypedPattern,
    TypedProgram, TypedStmt,
};

/// Generates minimal-header C code (forward declarations only) from a monomorphized program.
pub fn emit_program(program: &TypedProgram) -> String {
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

    // Forward declarations for all functions and methods.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func, program)).unwrap();
    }
    writeln!(out).unwrap();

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

fn emit_enum_def(out: &mut String, e: &MonoEnumDef, program: &TypedProgram) {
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

fn c_type(ty: Type, program: &TypedProgram) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Float => "double".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::Void => "void".to_string(),
        Type::Struct(id) => format!("noor_{}", program.structs[id.0].c_name),
        Type::Enum(id) => format!("noor_{}", program.enums[id.0].c_name),
    }
}

fn emit_signature(func: &TypedFunction, program: &TypedProgram) -> String {
    let ret = c_type(func.return_type, program);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| {
                let base = c_type(p.ty, program);
                match p.mode {
                    ParamMode::In => format!("{base} noor_{}", p.name),
                    ParamMode::Mut => format!("{base} *noor_{}", p.name),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("{ret} {}({params})", func.c_name)
}

fn emit_function(out: &mut String, func: &TypedFunction, program: &TypedProgram) {
    let mut temp_counter = 0usize;
    writeln!(out, "{} {{", emit_signature(func, program)).unwrap();
    emit_block(out, &func.body, 1, program, &mut temp_counter);
    writeln!(out, "}}").unwrap();
}

fn emit_block(
    out: &mut String,
    stmts: &[TypedStmt],
    indent: usize,
    program: &TypedProgram,
    temp_counter: &mut usize,
) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            TypedStmt::Let { name, ty, value } => {
                let c_ty = c_type(*ty, program);
                let val_c = emit_expr(value, program);
                writeln!(out, "{pad}{c_ty} noor_{name} = {val_c};").unwrap();
            }
            TypedStmt::Assign { target, op, value } => {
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
            TypedStmt::Return { value: Some(expr) } => {
                let val_c = emit_expr(expr, program);
                writeln!(out, "{pad}return {val_c};").unwrap();
            }
            TypedStmt::Return { value: None } => {
                writeln!(out, "{pad}return;").unwrap();
            }
            TypedStmt::If {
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
            TypedStmt::While { cond, body } => {
                let cond_c = strip_outer_parens(&emit_expr(cond, program)).to_string();
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block(out, body, indent + 1, program, temp_counter);
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::Match { expr, arms } => {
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
                        // Typechecker guarantees `match` is exhaustive, so the final arm is `else`.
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
                    for (var_name, var_ty, access_expr) in bindings {
                        let b_ty = c_type(var_ty, program);
                        writeln!(out, "{inner_pad}{b_ty} noor_{var_name} = {access_expr};")
                            .unwrap();
                    }
                    emit_block(out, &arm.body, indent + 1, program, temp_counter);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::Break => {
                writeln!(out, "{pad}break;").unwrap();
            }
            TypedStmt::Continue => {
                writeln!(out, "{pad}continue;").unwrap();
            }
            TypedStmt::Expr(expr) => {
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
    pat: &TypedPattern,
    access: &str,
    enums: &[MonoEnumDef],
    conds: &mut Vec<String>,
    bindings: &mut Vec<(String, Type, String)>,
) {
    match pat {
        TypedPattern::Wildcard => {}
        TypedPattern::Binding { name, ty } => {
            bindings.push((name.clone(), *ty, access.to_string()));
        }
        TypedPattern::Int(n) => {
            conds.push(format!("{access} == {n}LL"));
        }
        TypedPattern::Bool(b) => {
            let b_val = if *b { 1 } else { 0 };
            conds.push(format!("{access} == {b_val}"));
        }
        TypedPattern::Variant {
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

fn emit_lvalue(expr: &TypedExpr, program: &TypedProgram) -> String {
    match &expr.kind {
        TypedExprKind::Var {
            name,
            is_mut_param: false,
        } => format!("noor_{name}"),
        TypedExprKind::Var {
            name,
            is_mut_param: true,
        } => format!("(*noor_{name})"),
        TypedExprKind::FieldAccess { base, field } => {
            if let TypedExprKind::Var {
                name,
                is_mut_param: true,
            } = &base.kind
            {
                format!("noor_{name}->noor_{field}")
            } else if matches!(
                base.kind,
                TypedExprKind::Var { .. } | TypedExprKind::FieldAccess { .. }
            ) {
                format!("{}.noor_{field}", emit_lvalue(base, program))
            } else {
                format!("({}).noor_{field}", emit_expr(base, program))
            }
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

fn emit_place_addr(expr: &TypedExpr, program: &TypedProgram) -> String {
    if let TypedExprKind::Var {
        name,
        is_mut_param: true,
    } = &expr.kind
    {
        format!("noor_{name}")
    } else {
        format!("&{}", emit_lvalue(expr, program))
    }
}

fn emit_expr(expr: &TypedExpr, program: &TypedProgram) -> String {
    match &expr.kind {
        TypedExprKind::Int(n) => format!("{n}LL"),
        TypedExprKind::Float(f) => format!("{f:?}"),
        TypedExprKind::Bool(true) => "1".to_string(),
        TypedExprKind::Bool(false) => "0".to_string(),
        TypedExprKind::Var {
            name,
            is_mut_param: false,
        } => format!("noor_{name}"),
        TypedExprKind::Var {
            name,
            is_mut_param: true,
        } => format!("(*noor_{name})"),
        TypedExprKind::FieldAccess { .. } => emit_lvalue(expr, program),
        TypedExprKind::StructLit { struct_id, fields } => {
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
        TypedExprKind::EnumLit {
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
        TypedExprKind::Unary { op, expr: inner } => {
            let inner_c = emit_expr(inner, program);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner_c})")
        }
        TypedExprKind::Binary { left, op, right } => {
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
        TypedExprKind::Call { c_callee, args } => {
            let args_c = args
                .iter()
                .map(|arg| {
                    if arg.is_mut {
                        emit_place_addr(&arg.expr, program)
                    } else {
                        emit_expr(&arg.expr, program)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("{c_callee}({args_c})")
        }
        TypedExprKind::Println { arg } => {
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
    use crate::{lexer::tokenize, parser::parse, typecheck::check};

    #[test]
    fn emits_functions_mut_params_and_control_flow() {
        let src = r#"
            fun sum(in x: Int, mut y: Int) Int {
                y += x;
                return y;
            }

            fun main() {
                let mut total = 10;
                let res = sum(5, mut total);
                println(res);
            }
        "#;
        let tokens = tokenize(src).unwrap();
        let program = parse(tokens).unwrap();
        let typed = check(&program).unwrap();
        let c_code = emit_program(&typed);

        assert!(c_code.contains("long long noor_sum(long long noor_x, long long *noor_y)"));
        assert!(c_code.contains("(*noor_y) += noor_x;"));
        assert!(c_code.contains("noor_sum(5LL, &noor_total)"));
        assert!(c_code.contains("printf(\"%lld\\n\", noor_res);"));
    }

    #[test]
    fn emits_generics_enums_and_match() {
        let src = r#"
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
        "#;
        let tokens = tokenize(src).unwrap();
        let program = parse(tokens).unwrap();
        let typed = check(&program).unwrap();
        let c_code = emit_program(&typed);

        assert!(c_code.contains("struct noor_Box__Int {"));
        assert!(c_code.contains("struct noor_Result__Int_Int {"));
        assert!(c_code.contains("noor_Result__Int_Int_Tag_Ok"));
        assert!(c_code.contains("__noor_match_0.tag =="));
    }
}
