use std::fmt::Write;

use crate::ast::{AssignOp, BinaryOp, ParamMode, UnaryOp};
use crate::typecheck::{
    Type, TypedExpr, TypedExprKind, TypedFunction, TypedProgram, TypedStmt,
};

/// Generates minimal-header C code (forward declarations only) from a type-checked Noor program.
pub fn emit_program(program: &TypedProgram) -> String {
    let mut out = String::new();

    writeln!(out, "extern int printf(const char *fmt, ...);").unwrap();
    writeln!(out).unwrap();

    // Forward declarations for all user functions.
    for func in &program.functions {
        writeln!(out, "{};", emit_signature(func)).unwrap();
    }
    writeln!(out).unwrap();

    // Function definitions.
    for func in &program.functions {
        emit_function(&mut out, func);
        writeln!(out).unwrap();
    }

    // C entry point calling `noor_main`.
    let main_ret = program
        .functions
        .iter()
        .find(|f| f.name == "main")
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

fn c_type(ty: Type) -> &'static str {
    match ty {
        Type::Int => "long long",
        Type::Float => "double",
        Type::Bool => "_Bool",
        Type::Void => "void",
    }
}

fn emit_signature(func: &TypedFunction) -> String {
    let ret = c_type(func.return_type);
    let params = if func.params.is_empty() {
        "void".to_string()
    } else {
        func.params
            .iter()
            .map(|p| {
                let base = c_type(p.ty);
                match p.mode {
                    ParamMode::In => format!("{base} noor_{}", p.name),
                    ParamMode::Mut => format!("{base} *noor_{}", p.name),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("{ret} noor_{}({params})", func.name)
}

fn emit_function(out: &mut String, func: &TypedFunction) {
    writeln!(out, "{} {{", emit_signature(func)).unwrap();
    emit_block(out, &func.body, 1);
    writeln!(out, "}}").unwrap();
}

fn emit_block(out: &mut String, stmts: &[TypedStmt], indent: usize) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            TypedStmt::Let { name, ty, value } => {
                let c_ty = c_type(*ty);
                let val_c = emit_expr(value);
                writeln!(out, "{pad}{c_ty} noor_{name} = {val_c};").unwrap();
            }
            TypedStmt::Assign {
                name,
                is_mut_param,
                op,
                value,
                ..
            } => {
                let target = if *is_mut_param {
                    format!("(*noor_{name})")
                } else {
                    format!("noor_{name}")
                };
                let op_c = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                    AssignOp::ModAssign => "%=",
                };
                let val_c = emit_expr(value);
                writeln!(out, "{pad}{target} {op_c} {val_c};").unwrap();
            }
            TypedStmt::Return { value: Some(expr) } => {
                let val_c = emit_expr(expr);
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
                let cond_c = emit_expr(cond);
                writeln!(out, "{pad}if ({cond_c}) {{").unwrap();
                emit_block(out, then_body, indent + 1);
                if let Some(eb) = else_body {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    emit_block(out, eb, indent + 1);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::While { cond, body } => {
                let cond_c = emit_expr(cond);
                writeln!(out, "{pad}while ({cond_c}) {{").unwrap();
                emit_block(out, body, indent + 1);
                writeln!(out, "{pad}}}").unwrap();
            }
            TypedStmt::Break => {
                writeln!(out, "{pad}break;").unwrap();
            }
            TypedStmt::Continue => {
                writeln!(out, "{pad}continue;").unwrap();
            }
            TypedStmt::Expr(expr) => {
                let expr_c = emit_expr(expr);
                if expr.ty == Type::Void {
                    writeln!(out, "{pad}{expr_c};").unwrap();
                } else {
                    writeln!(out, "{pad}(void){expr_c};").unwrap();
                }
            }
        }
    }
}

fn emit_expr(expr: &TypedExpr) -> String {
    match &expr.kind {
        TypedExprKind::Int(n) => format!("{n}LL"),
        TypedExprKind::Float(f) => format!("{f:?}"),
        TypedExprKind::Bool(true) => "1".to_string(),
        TypedExprKind::Bool(false) => "0".to_string(),
        TypedExprKind::Var { name, is_mut_param } => {
            if *is_mut_param {
                format!("(*noor_{name})")
            } else {
                format!("noor_{name}")
            }
        }
        TypedExprKind::Unary { op, expr: inner } => {
            let inner_c = emit_expr(inner);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner_c})")
        }
        TypedExprKind::Binary { left, op, right } => {
            let left_c = emit_expr(left);
            let right_c = emit_expr(right);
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
        TypedExprKind::Call { callee, args } => {
            let args_c = args
                .iter()
                .map(|arg| {
                    if arg.is_mut {
                        match &arg.expr.kind {
                            TypedExprKind::Var { name, is_mut_param } => {
                                if *is_mut_param {
                                    format!("noor_{name}")
                                } else {
                                    format!("&noor_{name}")
                                }
                            }
                            _ => unreachable!("typecheck guarantees mut arg is Var"),
                        }
                    } else {
                        emit_expr(&arg.expr)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("noor_{callee}({args_c})")
        }
        TypedExprKind::Println { arg } => {
            let arg_c = emit_expr(arg);
            match arg.ty {
                Type::Int => format!("printf(\"%lld\\n\", {arg_c})"),
                Type::Float => format!("printf(\"%g\\n\", {arg_c})"),
                Type::Bool => format!("printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::Void => unreachable!("typecheck rejects Void in println"),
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
}
