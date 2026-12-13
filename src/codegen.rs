use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::typecheck::{
    Type, TypedExpr, TypedExprKind, TypedFunction, TypedProgram, TypedStmt, TypedStructDef,
};

/// Generates minimal-header C code (forward declarations only) from a type-checked Noor program.
pub fn emit_program(program: &TypedProgram) -> String {
    let mut out = String::new();

    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    writeln!(out).unwrap();

    // Struct forward typedefs.
    for s in &program.structs {
        writeln!(out, "typedef struct noor_{0} noor_{0};", s.name).unwrap();
    }
    if !program.structs.is_empty() {
        writeln!(out).unwrap();
    }

    // Struct definitions in topological dependency order.
    for sid in &program.struct_order {
        let s = &program.structs[sid.0];
        writeln!(out, "struct noor_{} {{", s.name).unwrap();
        if s.fields.is_empty() {
            writeln!(out, "    char _noor_empty;").unwrap();
        } else {
            for f in &s.fields {
                let f_ty = c_type(f.ty, &program.structs);
                writeln!(out, "    {f_ty} noor_{};", f.name).unwrap();
            }
        }
        writeln!(out, "}};").unwrap();
        writeln!(out).unwrap();
    }

    // Forward declarations for all functions and methods.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func, &program.structs)).unwrap();
    }
    writeln!(out).unwrap();

    // Function and method definitions.
    for func in &program.functions {
        emit_function(&mut out, func, &program.structs);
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

fn c_type(ty: Type, structs: &[TypedStructDef]) -> String {
    match ty {
        Type::Int => "long long".to_string(),
        Type::Float => "double".to_string(),
        Type::Bool => "_Bool".to_string(),
        Type::Void => "void".to_string(),
        Type::Struct(id) => format!("noor_{}", structs[id.0].name),
    }
}

fn emit_signature(func: &TypedFunction, structs: &[TypedStructDef]) -> String {
    let ret = c_type(func.return_type, structs);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| {
                let base = c_type(p.ty, structs);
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

fn emit_function(out: &mut String, func: &TypedFunction, structs: &[TypedStructDef]) {
    writeln!(out, "{} {{", emit_signature(func, structs)).unwrap();
    emit_block(out, &func.body, 1, structs);
    writeln!(out, "}}").unwrap();
}

fn emit_block(out: &mut String, stmts: &[TypedStmt], indent: usize, structs: &[TypedStructDef]) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            TypedStmt::Let { name, ty, value } => {
                let c_ty = c_type(*ty, structs);
                let val_c = emit_expr(value, structs);
                writeln!(out, "{pad}{c_ty} noor_{name} = {val_c};").unwrap();
            }
            TypedStmt::Assign { target, op, value } => {
                let target_c = emit_lvalue(target, structs);
                let op_c = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                    AssignOp::ModAssign => "%=",
                };
                let val_c = emit_expr(value, structs);
                writeln!(out, "{pad}{target_c} {op_c} {val_c};").unwrap();
            }
            TypedStmt::Return { value: Some(expr) } => {
                let val_c = emit_expr(expr, structs);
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
                let cond_c = emit_expr(cond, structs);
                writeln!(out, "{pad}if ({cond_c}) {{").unwrap();
                emit_block(out, then_body, indent + 1, structs);
                if let Some(eb) = else_body {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    emit_block(out, eb, indent + 1, structs);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::While { cond, body } => {
                let cond_c = emit_expr(cond, structs);
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block(out, body, indent + 1, structs);
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::Break => {
                writeln!(out, "{pad}break;").unwrap();
            }
            TypedStmt::Continue => {
                writeln!(out, "{pad}continue;").unwrap();
            }
            TypedStmt::Expr(expr) => {
                let expr_c = emit_expr(expr, structs);
                if expr.ty == Type::Void {
                    writeln!(out, "{pad}{expr_c};").unwrap();
                } else {
                    writeln!(out, "{pad}(void){expr_c};").unwrap();
                }
            }
        }
    }
}

fn emit_lvalue(expr: &TypedExpr, structs: &[TypedStructDef]) -> String {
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
                format!("{}.noor_{field}", emit_lvalue(base, structs))
            } else {
                format!("({}).noor_{field}", emit_expr(base, structs))
            }
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

fn emit_place_addr(expr: &TypedExpr, structs: &[TypedStructDef]) -> String {
    if let TypedExprKind::Var {
        name,
        is_mut_param: true,
    } = &expr.kind
    {
        format!("noor_{name}")
    } else {
        format!("&{}", emit_lvalue(expr, structs))
    }
}

fn emit_expr(expr: &TypedExpr, structs: &[TypedStructDef]) -> String {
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
        TypedExprKind::FieldAccess { .. } => emit_lvalue(expr, structs),
        TypedExprKind::StructLit { struct_id, fields } => {
            let s = &structs[struct_id.0];
            if fields.is_empty() {
                format!("((noor_{}){{ 0 }})", s.name)
            } else {
                let inits = fields
                    .iter()
                    .map(|f| format!(".noor_{} = {}", f.name, emit_expr(&f.value, structs)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("((noor_{}){{ {inits} }})", s.name)
            }
        }
        TypedExprKind::Unary { op, expr: inner } => {
            let inner_c = emit_expr(inner, structs);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner_c})")
        }
        TypedExprKind::Binary { left, op, right } => {
            let left_c = emit_expr(left, structs);
            let right_c = emit_expr(right, structs);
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
                        emit_place_addr(&arg.expr, structs)
                    } else {
                        emit_expr(&arg.expr, structs)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("{c_callee}({args_c})")
        }
        TypedExprKind::Println { arg } => {
            let arg_c = emit_expr(arg, structs);
            match arg.ty {
                Type::Int => format!("printf(\"%lld\\n\", {arg_c})"),
                Type::Float => format!("printf(\"%g\\n\", {arg_c})"),
                Type::Bool => format!("printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::Void | Type::Struct(_) => {
                    unreachable!("typecheck rejects Void/Struct in println")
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
    fn emits_structs_methods_and_field_mut_places() {
        let src = r#"
            struct Profile { age: Int, }
            struct User { profile: Profile, }

            impl Profile {
                fun new(age: Int) Profile {
                    return Profile { age: age };
                }

                fun birthday(mut self) {
                    self.age += 1;
                }
            }

            fun bump_age(mut age: Int) {
                age += 10;
            }

            fun main() {
                let mut u = User { profile: Profile.new(20) };
                u.profile.birthday();
                bump_age(mut u.profile.age);
                println(u.profile.age);
            }
        "#;
        let tokens = tokenize(src).unwrap();
        let program = parse(tokens).unwrap();
        let typed = check(&program).unwrap();
        let c_code = emit_program(&typed);

        assert!(c_code.contains("struct noor_Profile {"));
        assert!(c_code.contains("struct noor_User {"));
        assert!(c_code.contains("noor_self->noor_age += 1LL;"));
        assert!(c_code.contains("noor_impl_Profile_birthday(&noor_u.noor_profile);"));
        assert!(c_code.contains("noor_bump_age(&noor_u.noor_profile.noor_age);"));
    }
}
