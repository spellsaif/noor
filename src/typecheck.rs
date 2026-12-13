use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::{
    self, AssignOp, BinaryOp, Block, Expr, ExprKind, Function, ParamMode, Program, Span, Stmt,
    TypeRef, UnaryOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Float,
    Bool,
    Void,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Int => write!(f, "Int"),
            Type::Float => write!(f, "Float"),
            Type::Bool => write!(f, "Bool"),
            Type::Void => write!(f, "Void"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedProgram {
    pub functions: Vec<TypedFunction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFunction {
    pub name: String,
    pub params: Vec<TypedParam>,
    pub return_type: Type,
    pub body: Vec<TypedStmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedParam {
    pub mode: ParamMode,
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedStmt {
    Let {
        name: String,
        ty: Type,
        value: TypedExpr,
    },
    Assign {
        name: String,
        is_mut_param: bool,
        op: AssignOp,
        ty: Type,
        value: TypedExpr,
    },
    Return {
        value: Option<TypedExpr>,
    },
    If {
        cond: TypedExpr,
        then_body: Vec<TypedStmt>,
        else_body: Option<Vec<TypedStmt>>,
    },
    While {
        cond: TypedExpr,
        body: Vec<TypedStmt>,
    },
    Break,
    Continue,
    Expr(TypedExpr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedCallArg {
    pub is_mut: bool,
    pub expr: TypedExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypedExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    Var {
        name: String,
        is_mut_param: bool,
    },
    Unary {
        op: UnaryOp,
        expr: Box<TypedExpr>,
    },
    Binary {
        left: Box<TypedExpr>,
        op: BinaryOp,
        right: Box<TypedExpr>,
    },
    Call {
        callee: String,
        args: Vec<TypedCallArg>,
    },
    Println {
        arg: Box<TypedExpr>,
    },
}

#[derive(Clone)]
struct FuncSig {
    params: Vec<(ParamMode, String, Type)>,
    return_type: Type,
}

#[derive(Clone, Copy)]
struct VarInfo {
    ty: Type,
    mutable: bool,
    is_mut_param: bool,
}

pub fn check(program: &Program) -> Result<TypedProgram, String> {
    let mut funcs = HashMap::new();

    for func in &program.functions {
        if func.name == "println" {
            return Err(err(
                func.span,
                "'println' is a built-in function and cannot be redefined",
            ));
        }
        if funcs.contains_key(&func.name) {
            return Err(err(
                func.span,
                &format!("duplicate function definition '{}'", func.name),
            ));
        }

        let mut seen_params = HashSet::new();
        let mut params = Vec::with_capacity(func.params.len());
        for p in &func.params {
            if !seen_params.insert(p.name.as_str()) {
                return Err(err(
                    p.span,
                    &format!("duplicate parameter '{}' in function '{}'", p.name, func.name),
                ));
            }
            let ty = resolve_value_type(&p.ty)?;
            params.push((p.mode, p.name.clone(), ty));
        }

        let return_type = match &func.return_type {
            Some(t) => resolve_value_type(t)?,
            None => Type::Void,
        };

        funcs.insert(
            func.name.clone(),
            FuncSig {
                params,
                return_type,
            },
        );
    }

    match funcs.get("main") {
        None => {
            return Err("missing entry point: expected `fun main() { ... }`".to_string());
        }
        Some(main_sig) => {
            if !main_sig.params.is_empty() {
                return Err("'main' must take 0 parameters".to_string());
            }
            if !matches!(main_sig.return_type, Type::Void | Type::Int) {
                return Err(format!(
                    "'main' must return Void or Int, found {}",
                    main_sig.return_type
                ));
            }
        }
    }

    let mut typed_functions = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        let checker = FuncChecker::new(&funcs, func);
        typed_functions.push(checker.check_function(func)?);
    }

    Ok(TypedProgram {
        functions: typed_functions,
    })
}

fn resolve_value_type(ty_ref: &TypeRef) -> Result<Type, String> {
    match ty_ref.name.as_str() {
        "Int" => Ok(Type::Int),
        "Float" => Ok(Type::Float),
        "Bool" => Ok(Type::Bool),
        "Void" => Err(err(
            ty_ref.span,
            "'Void' is not a value type; omit the return type for void functions",
        )),
        other => Err(err(ty_ref.span, &format!("unknown type '{other}'"))),
    }
}

fn err(span: Span, msg: &str) -> String {
    format!("line {}, col {}: {msg}", span.line, span.col)
}

struct FuncChecker<'a> {
    funcs: &'a HashMap<String, FuncSig>,
    return_type: Type,
    scopes: Vec<HashMap<String, VarInfo>>,
    loop_depth: usize,
}

impl<'a> FuncChecker<'a> {
    fn new(funcs: &'a HashMap<String, FuncSig>, func: &Function) -> Self {
        let sig = &funcs[&func.name];
        let mut root_scope = HashMap::new();
        for (mode, name, ty) in &sig.params {
            let is_mut = *mode == ParamMode::Mut;
            root_scope.insert(
                name.clone(),
                VarInfo {
                    ty: *ty,
                    mutable: is_mut,
                    is_mut_param: is_mut,
                },
            );
        }

        Self {
            funcs,
            return_type: sig.return_type,
            scopes: vec![root_scope],
            loop_depth: 0,
        }
    }

    fn lookup_var(&self, name: &str) -> Option<VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(*info);
            }
        }
        None
    }

    fn insert_var(&mut self, name: String, info: VarInfo) {
        self.scopes
            .last_mut()
            .expect("at least one scope")
            .insert(name, info);
    }

    fn check_function(mut self, func: &Function) -> Result<TypedFunction, String> {
        let sig = &self.funcs[&func.name];
        let params = sig
            .params
            .iter()
            .map(|(mode, name, ty)| TypedParam {
                mode: *mode,
                name: name.clone(),
                ty: *ty,
            })
            .collect();

        let (body, definitely_returns) = self.check_block(&func.body, false)?;
        if self.return_type != Type::Void && !definitely_returns {
            return Err(err(
                func.span,
                &format!(
                    "function '{}' returns {} but not all control paths return a value",
                    func.name, self.return_type
                ),
            ));
        }

        Ok(TypedFunction {
            name: func.name.clone(),
            params,
            return_type: self.return_type,
            body,
        })
    }

    fn check_block(
        &mut self,
        block: &Block,
        new_scope: bool,
    ) -> Result<(Vec<TypedStmt>, bool), String> {
        if new_scope {
            self.scopes.push(HashMap::new());
        }

        let mut typed = Vec::with_capacity(block.statements.len());
        let mut definitely_returns = false;

        for stmt in &block.statements {
            let (ts, returns) = self.check_stmt(stmt)?;
            if returns {
                definitely_returns = true;
            }
            typed.push(ts);
        }

        if new_scope {
            self.scopes.pop();
        }

        Ok((typed, definitely_returns))
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<(TypedStmt, bool), String> {
        match stmt {
            Stmt::Let {
                mutable,
                name,
                ty,
                value,
                span,
            } => {
                let typed_val = self.check_expr(value)?;
                if typed_val.ty == Type::Void {
                    return Err(err(*span, "cannot bind a Void expression to a variable"));
                }
                if let Some(annotated) = ty {
                    let expected = resolve_value_type(annotated)?;
                    if expected != typed_val.ty {
                        return Err(err(
                            *span,
                            &format!(
                                "type mismatch for '{}': expected {}, found {}",
                                name, expected, typed_val.ty
                            ),
                        ));
                    }
                }
                let var_ty = typed_val.ty;
                self.insert_var(
                    name.clone(),
                    VarInfo {
                        ty: var_ty,
                        mutable: *mutable,
                        is_mut_param: false,
                    },
                );
                Ok((
                    TypedStmt::Let {
                        name: name.clone(),
                        ty: var_ty,
                        value: typed_val,
                    },
                    false,
                ))
            }

            Stmt::Assign {
                name,
                op,
                value,
                span,
            } => {
                let info = self.lookup_var(name).ok_or_else(|| {
                    err(*span, &format!("undefined variable '{name}'"))
                })?;
                if !info.mutable {
                    return Err(err(
                        *span,
                        &format!("cannot assign to immutable variable '{name}' (declare with `let mut` or `mut` parameter)"),
                    ));
                }

                let typed_val = self.check_expr(value)?;
                if typed_val.ty != info.ty {
                    return Err(err(
                        *span,
                        &format!(
                            "cannot assign {} to '{}' of type {}",
                            typed_val.ty, name, info.ty
                        ),
                    ));
                }

                match op {
                    AssignOp::Assign => {}
                    AssignOp::AddAssign
                    | AssignOp::SubAssign
                    | AssignOp::MulAssign
                    | AssignOp::DivAssign => {
                        if !matches!(info.ty, Type::Int | Type::Float) {
                            return Err(err(
                                *span,
                                &format!("compound arithmetic assignment requires Int or Float, found {}", info.ty),
                            ));
                        }
                    }
                    AssignOp::ModAssign => {
                        if info.ty != Type::Int {
                            return Err(err(
                                *span,
                                &format!("'%=' requires Int, found {}", info.ty),
                            ));
                        }
                    }
                }

                Ok((
                    TypedStmt::Assign {
                        name: name.clone(),
                        is_mut_param: info.is_mut_param,
                        op: *op,
                        ty: info.ty,
                        value: typed_val,
                    },
                    false,
                ))
            }

            Stmt::Return { value, span } => match (self.return_type, value) {
                (Type::Void, None) => Ok((TypedStmt::Return { value: None }, true)),
                (Type::Void, Some(_)) => Err(err(
                    *span,
                    "cannot return a value from a Void function",
                )),
                (expected, None) => Err(err(
                    *span,
                    &format!("expected return value of type {expected}"),
                )),
                (expected, Some(expr)) => {
                    let typed_val = self.check_expr(expr)?;
                    if typed_val.ty != expected {
                        return Err(err(
                            *span,
                            &format!(
                                "return type mismatch: expected {expected}, found {}",
                                typed_val.ty
                            ),
                        ));
                    }
                    Ok((
                        TypedStmt::Return {
                            value: Some(typed_val),
                        },
                        true,
                    ))
                }
            },

            Stmt::If {
                cond,
                then_block,
                else_block,
                span,
            } => {
                let typed_cond = self.check_expr(cond)?;
                if typed_cond.ty != Type::Bool {
                    return Err(err(
                        *span,
                        &format!("`if` condition must be Bool, found {}", typed_cond.ty),
                    ));
                }

                let (then_body, then_returns) = self.check_block(then_block, true)?;
                let (else_body, else_returns) = match else_block {
                    Some(eb) => {
                        let (body, ret) = self.check_block(eb, true)?;
                        (Some(body), ret)
                    }
                    None => (None, false),
                };

                Ok((
                    TypedStmt::If {
                        cond: typed_cond,
                        then_body,
                        else_body,
                    },
                    then_returns && else_returns,
                ))
            }

            Stmt::While { cond, body, span } => {
                let typed_cond = self.check_expr(cond)?;
                if typed_cond.ty != Type::Bool {
                    return Err(err(
                        *span,
                        &format!("`while` condition must be Bool, found {}", typed_cond.ty),
                    ));
                }

                self.loop_depth += 1;
                let (typed_body, _) = self.check_block(body, true)?;
                self.loop_depth -= 1;

                Ok((
                    TypedStmt::While {
                        cond: typed_cond,
                        body: typed_body,
                    },
                    false,
                ))
            }

            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    return Err(err(*span, "`break` can only be used inside a loop"));
                }
                Ok((TypedStmt::Break, false))
            }

            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(err(*span, "`continue` can only be used inside a loop"));
                }
                Ok((TypedStmt::Continue, false))
            }

            Stmt::Expr { expr, .. } => {
                let typed_expr = self.check_expr(expr)?;
                Ok((TypedStmt::Expr(typed_expr), false))
            }
        }
    }

    fn check_expr(&self, expr: &Expr) -> Result<TypedExpr, String> {
        match &expr.kind {
            ExprKind::Int(n) => Ok(TypedExpr {
                kind: TypedExprKind::Int(*n),
                ty: Type::Int,
            }),
            ExprKind::Float(f) => Ok(TypedExpr {
                kind: TypedExprKind::Float(*f),
                ty: Type::Float,
            }),
            ExprKind::Bool(b) => Ok(TypedExpr {
                kind: TypedExprKind::Bool(*b),
                ty: Type::Bool,
            }),
            ExprKind::Var(name) => {
                let info = self.lookup_var(name).ok_or_else(|| {
                    err(expr.span, &format!("undefined variable '{name}'"))
                })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Var {
                        name: name.clone(),
                        is_mut_param: info.is_mut_param,
                    },
                    ty: info.ty,
                })
            }
            ExprKind::Unary { op, expr: inner } => {
                let typed_inner = self.check_expr(inner)?;
                match op {
                    UnaryOp::Neg => {
                        if !matches!(typed_inner.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!("unary '-' requires Int or Float, found {}", typed_inner.ty),
                            ));
                        }
                        let ty = typed_inner.ty;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty,
                        })
                    }
                    UnaryOp::Not => {
                        if typed_inner.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!("unary '!' requires Bool, found {}", typed_inner.ty),
                            ));
                        }
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: *op,
                                expr: Box::new(typed_inner),
                            },
                            ty: Type::Bool,
                        })
                    }
                }
            }
            ExprKind::Binary { left, op, right } => {
                let tl = self.check_expr(left)?;
                let tr = self.check_expr(right)?;

                if tl.ty != tr.ty {
                    return Err(err(
                        expr.span,
                        &format!(
                            "binary operator type mismatch: {} vs {}",
                            tl.ty, tr.ty
                        ),
                    ));
                }

                let result_ty = match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!("arithmetic requires Int or Float, found {}", tl.ty),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::Mod => {
                        if tl.ty != Type::Int {
                            return Err(err(
                                expr.span,
                                &format!("'%' requires Int, found {}", tl.ty),
                            ));
                        }
                        Type::Int
                    }
                    BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!("comparison requires Int or Float, found {}", tl.ty),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Neq => {
                        if tl.ty == Type::Void {
                            return Err(err(expr.span, "cannot compare Void values"));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if tl.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!("logical operator requires Bool, found {}", tl.ty),
                            ));
                        }
                        Type::Bool
                    }
                };

                Ok(TypedExpr {
                    kind: TypedExprKind::Binary {
                        left: Box::new(tl),
                        op: *op,
                        right: Box::new(tr),
                    },
                    ty: result_ty,
                })
            }
            ExprKind::Call { callee, args } => self.check_call(callee, args, expr.span),
        }
    }

    fn check_call(
        &self,
        callee: &str,
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<TypedExpr, String> {
        if callee == "println" {
            if args.len() != 1 {
                return Err(err(
                    span,
                    &format!("`println` expects 1 argument, found {}", args.len()),
                ));
            }
            if args[0].is_mut {
                return Err(err(args[0].span, "`println` takes an `in` argument, not `mut`"));
            }
            let typed_arg = self.check_expr(&args[0].expr)?;
            if typed_arg.ty == Type::Void {
                return Err(err(args[0].span, "cannot pass Void to `println`"));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Println {
                    arg: Box::new(typed_arg),
                },
                ty: Type::Void,
            });
        }

        let sig = self.funcs.get(callee).ok_or_else(|| {
            err(span, &format!("undefined function '{callee}'"))
        })?;

        if args.len() != sig.params.len() {
            return Err(err(
                span,
                &format!(
                    "function '{callee}' expects {} argument(s), found {}",
                    sig.params.len(),
                    args.len()
                ),
            ));
        }

        let has_mut_arg = sig.params.iter().any(|(m, _, _)| *m == ParamMode::Mut);
        let mut mut_vars = HashSet::new();
        let mut all_vars = HashSet::new();

        let mut typed_args = Vec::with_capacity(args.len());
        for (arg, (param_mode, param_name, param_ty)) in args.iter().zip(sig.params.iter()) {
            match param_mode {
                ParamMode::In => {
                    if arg.is_mut {
                        return Err(err(
                            arg.span,
                            &format!(
                                "parameter '{param_name}' of '{callee}' is `in`; remove `mut` at call site"
                            ),
                        ));
                    }
                    let typed_expr = self.check_expr(&arg.expr)?;
                    if typed_expr.ty != *param_ty {
                        return Err(err(
                            arg.span,
                            &format!(
                                "argument for '{param_name}' of '{callee}': expected {param_ty}, found {}",
                                typed_expr.ty
                            ),
                        ));
                    }
                    if has_mut_arg {
                        if let ExprKind::Var(var_name) = &arg.expr.kind {
                            if mut_vars.contains(var_name.as_str()) {
                                return Err(err(
                                    arg.span,
                                    &format!("aliasing violation: '{var_name}' is already borrowed as `mut` in this call"),
                                ));
                            }
                            all_vars.insert(var_name.as_str());
                        }
                    }
                    typed_args.push(TypedCallArg {
                        is_mut: false,
                        expr: typed_expr,
                    });
                }
                ParamMode::Mut => {
                    if !arg.is_mut {
                        return Err(err(
                            arg.span,
                            &format!(
                                "parameter '{param_name}' of '{callee}' is `mut`; pass it as `mut <var>`"
                            ),
                        ));
                    }
                    let var_name = match &arg.expr.kind {
                        ExprKind::Var(name) => name,
                        _ => {
                            return Err(err(
                                arg.span,
                                "`mut` argument must be a mutable variable",
                            ));
                        }
                    };
                    let info = self.lookup_var(var_name).ok_or_else(|| {
                        err(arg.span, &format!("undefined variable '{var_name}'"))
                    })?;
                    if !info.mutable {
                        return Err(err(
                            arg.span,
                            &format!(
                                "cannot pass immutable variable '{var_name}' as `mut` (declare with `let mut`)"
                            ),
                        ));
                    }
                    if info.ty != *param_ty {
                        return Err(err(
                            arg.span,
                            &format!(
                                "argument for '{param_name}' of '{callee}': expected {param_ty}, found {}",
                                info.ty
                            ),
                        ));
                    }
                    if !mut_vars.insert(var_name.as_str()) || all_vars.contains(var_name.as_str()) {
                        return Err(err(
                            arg.span,
                            &format!("aliasing violation: '{var_name}' cannot be passed as `mut` while already borrowed in this call"),
                        ));
                    }
                    all_vars.insert(var_name.as_str());

                    let typed_expr = self.check_expr(&arg.expr)?;
                    typed_args.push(TypedCallArg {
                        is_mut: true,
                        expr: typed_expr,
                    });
                }
            }
        }

        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                callee: callee.to_string(),
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::tokenize, parser::parse};

    fn check_src(src: &str) -> Result<TypedProgram, String> {
        let tokens = tokenize(src)?;
        let program = parse(tokens)?;
        check(&program)
    }

    #[test]
    fn accepts_valid_functions_mut_params_and_control_flow() {
        let src = r#"
            fun sum(in x: Int, mut y: Int) Int {
                y += x;
                return y;
            }

            fun main() {
                let mut total = 10;
                let res = sum(5, mut total);
                if res > 10 && true {
                    println(res);
                } else {
                    println(0);
                }
            }
        "#;
        assert!(check_src(src).is_ok());
    }

    #[test]
    fn rejects_type_mismatch_between_int_and_bool() {
        let err = check_src("fun main() { let x = 1 + true; }").unwrap_err();
        assert!(err.contains("type mismatch"));
    }

    #[test]
    fn rejects_assigning_to_immutable_variable() {
        let err = check_src("fun main() { let x = 1; x = 2; }").unwrap_err();
        assert!(err.contains("immutable variable 'x'"));
    }

    #[test]
    fn rejects_missing_call_site_mut_and_aliasing() {
        let err1 = check_src(
            "fun bump(mut x: Int) { x += 1; } fun main() { let mut a = 1; bump(a); }",
        )
        .unwrap_err();
        assert!(err1.contains("pass it as `mut <var>`"));

        let err2 = check_src(
            "fun add_both(in a: Int, mut b: Int) { b += a; } fun main() { let mut x = 1; add_both(x, mut x); }",
        )
        .unwrap_err();
        assert!(err2.contains("aliasing violation"));
    }

    #[test]
    fn rejects_missing_return_on_all_paths() {
        let err = check_src(
            "fun f(x: Int) Int { if x > 0 { return 1; } } fun main() { f(1); }",
        )
        .unwrap_err();
        assert!(err.contains("not all control paths return a value"));
    }
}
