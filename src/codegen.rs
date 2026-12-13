use std::fmt::Write;

use crate::ast::{BinaryOp, Expr, Program, Stmt, UnaryOp};

/// Generates a standalone C program from a parsed Noor AST.
pub fn emit_program(program: &Program) -> String {
    let mut out = String::new();

    writeln!(out, "#include <stdint.h>").unwrap();
    writeln!(out, "#include <stdio.h>").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "int main(void) {{").unwrap();

    let last_idx = program.statements.len().saturating_sub(1);

    for (idx, stmt) in program.statements.iter().enumerate() {
        let is_last = idx == last_idx;
        match stmt {
            Stmt::Let { name, value } => {
                // Prefix user variables with `noor_` so names like `int` or `main` never clash with C!
                let expr_c = emit_expr(value);
                writeln!(out, "    int64_t noor_{name} = {expr_c};").unwrap();
            }
            Stmt::Expr(expr) if is_last => {
                // Print the final expression of the program so we can see its result immediately.
                let expr_c = emit_expr(expr);
                writeln!(out, "    int64_t __noor_result = {expr_c};").unwrap();
                writeln!(out, "    printf(\"%lld\\n\", (long long)__noor_result);").unwrap();
            }
            Stmt::Expr(expr) => {
                let expr_c = emit_expr(expr);
                writeln!(out, "    (void){expr_c};").unwrap();
            }
        }
    }

    writeln!(out, "    return 0;").unwrap();
    writeln!(out, "}}").unwrap();
    out
}

/// Recursively translates a Noor expression node into a parenthesized C expression.
fn emit_expr(expr: &Expr) -> String {
    match expr {
        Expr::Int(n) => format!("{n}LL"),
        // In Phase 1B (before our Phase 2 Type Checker), booleans lower to 1 and 0.
        Expr::Bool(true) => "1LL".to_string(),
        Expr::Bool(false) => "0LL".to_string(),
        Expr::Var(name) => format!("noor_{name}"),
        Expr::Unary { op, expr } => {
            let inner = emit_expr(expr);
            let op_c = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op_c}{inner})")
        }
        Expr::Binary { left, op, right } => {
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
            };
            format!("({left_c} {op_c} {right_c})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;

    #[test]
    fn emits_let_and_math_expression() {
        let tokens = tokenize("let score = 10 + 2 * 3\nscore == 16").unwrap();
        let program = parse(tokens).unwrap();
        let c_code = emit_program(&program);

        assert!(c_code.contains("int64_t noor_score = (10LL + (2LL * 3LL));"));
        assert!(c_code.contains("int64_t __noor_result = (noor_score == 16LL);"));
    }

    #[test]
    fn emits_unary_negation() {
        let tokens = tokenize("-999").unwrap();
        let program = parse(tokens).unwrap();
        let c_code = emit_program(&program);

        assert!(c_code.contains("int64_t __noor_result = (-999LL);"));
    }
}