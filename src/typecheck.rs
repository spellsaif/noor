use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::{
    self, AssignOp, BinaryOp, Block, Expr, ExprKind, Function, ParamMode, Program, Span, Stmt,
    TypeRef, UnaryOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Float,
    Bool,
    Void,
    Struct(StructId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedStructDef {
    pub id: StructId,
    pub name: String,
    pub fields: Vec<TypedFieldDef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFieldDef {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedProgram {
    pub structs: Vec<TypedStructDef>,
    pub struct_order: Vec<StructId>,
    pub functions: Vec<TypedFunction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedFunction {
    pub name: String,
    pub c_name: String,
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
        target: TypedExpr,
        op: AssignOp,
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
pub struct TypedFieldInit {
    pub name: String,
    pub value: TypedExpr,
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
    FieldAccess {
        base: Box<TypedExpr>,
        field: String,
    },
    StructLit {
        struct_id: StructId,
        fields: Vec<TypedFieldInit>,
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
        c_callee: String,
        args: Vec<TypedCallArg>,
    },
    Println {
        arg: Box<TypedExpr>,
    },
}

#[derive(Clone)]
struct FuncSig {
    c_name: String,
    has_self: bool,
    self_mode: Option<ParamMode>,
    params: Vec<(ParamMode, String, Type)>,
    return_type: Type,
}

#[derive(Clone, Copy)]
struct VarInfo {
    ty: Type,
    mutable: bool,
    is_mut_param: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct PlacePath {
    root: String,
    fields: Vec<String>,
}

struct PlaceArg {
    is_mut: bool,
    place: Option<PlacePath>,
    span: Span,
    label: String,
}

pub fn check(program: &Program) -> Result<TypedProgram, String> {
    let mut structs_by_name: HashMap<String, StructId> = HashMap::new();
    let mut struct_defs: Vec<TypedStructDef> = Vec::with_capacity(program.structs.len());

    // Pass 1: register struct names.
    for (idx, s) in program.structs.iter().enumerate() {
        if matches!(s.name.as_str(), "Int" | "Float" | "Bool" | "Void") {
            return Err(err(
                s.span,
                &format!("cannot define struct with reserved primitive name '{}'", s.name),
            ));
        }
        if structs_by_name.contains_key(&s.name) {
            return Err(err(
                s.span,
                &format!("duplicate struct definition '{}'", s.name),
            ));
        }
        let id = StructId(idx);
        structs_by_name.insert(s.name.clone(), id);
        struct_defs.push(TypedStructDef {
            id,
            name: s.name.clone(),
            fields: Vec::new(),
        });
    }

    // Pass 2: resolve struct fields.
    for (idx, s) in program.structs.iter().enumerate() {
        let mut seen_fields = HashSet::new();
        let mut fields = Vec::with_capacity(s.fields.len());
        for f in &s.fields {
            if !seen_fields.insert(f.name.as_str()) {
                return Err(err(
                    f.span,
                    &format!("duplicate field '{}' in struct '{}'", f.name, s.name),
                ));
            }
            let ty = resolve_value_type(&f.ty, &structs_by_name)?;
            fields.push(TypedFieldDef {
                name: f.name.clone(),
                ty,
            });
        }
        struct_defs[idx].fields = fields;
    }

    // Pass 3: check recursive value structs and compute topological C emission order.
    let struct_order = topo_sort_structs(&struct_defs, &program.structs)?;

    // Pass 4: register top-level functions and `impl` methods/associated functions.
    let mut funcs: HashMap<String, FuncSig> = HashMap::new();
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
        let sig = build_func_sig(
            func,
            None,
            format!("noor_{}", func.name),
            &structs_by_name,
        )?;
        funcs.insert(func.name.clone(), sig);
    }

    let mut impl_funcs: HashMap<(StructId, String), FuncSig> = HashMap::new();
    for imp in &program.impls {
        let sid = *structs_by_name.get(&imp.target).ok_or_else(|| {
            err(imp.span, &format!("impl for unknown struct '{}'", imp.target))
        })?;

        for method in &imp.methods {
            if impl_funcs.contains_key(&(sid, method.name.clone())) {
                return Err(err(
                    method.span,
                    &format!(
                        "duplicate method or associated function '{}.{}'",
                        imp.target, method.name
                    ),
                ));
            }
            let c_name = format!("noor_impl_{}_{}", imp.target, method.name);
            let sig = build_func_sig(method, Some(sid), c_name, &structs_by_name)?;
            impl_funcs.insert((sid, method.name.clone()), sig);
        }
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
                    format_type(main_sig.return_type, &struct_defs)
                ));
            }
        }
    }

    // Pass 5: typecheck all function and method bodies.
    let env = CheckEnv {
        structs: &struct_defs,
        structs_by_name: &structs_by_name,
        funcs: &funcs,
        impl_funcs: &impl_funcs,
    };

    let mut typed_functions = Vec::new();
    for func in &program.functions {
        let sig = &funcs[&func.name];
        let checker = FuncChecker::new(&env, sig);
        typed_functions.push(checker.check_function(func)?);
    }
    for imp in &program.impls {
        let sid = structs_by_name[&imp.target];
        for method in &imp.methods {
            let sig = &impl_funcs[&(sid, method.name.clone())];
            let checker = FuncChecker::new(&env, sig);
            typed_functions.push(checker.check_function(method)?);
        }
    }

    Ok(TypedProgram {
        structs: struct_defs,
        struct_order,
        functions: typed_functions,
    })
}

fn build_func_sig(
    func: &Function,
    impl_struct: Option<StructId>,
    c_name: String,
    structs_by_name: &HashMap<String, StructId>,
) -> Result<FuncSig, String> {
    let mut seen_params = HashSet::new();
    let mut has_self = false;
    let mut self_mode = None;
    let mut params = Vec::new();

    for (idx, p) in func.params.iter().enumerate() {
        if !seen_params.insert(p.name.as_str()) {
            return Err(err(
                p.span,
                &format!("duplicate parameter '{}' in function '{}'", p.name, func.name),
            ));
        }

        if p.is_self {
            let Some(sid) = impl_struct else {
                return Err(err(
                    p.span,
                    "`self` parameter is only valid inside an `impl` block",
                ));
            };
            if idx != 0 {
                return Err(err(p.span, "`self` must be the first parameter"));
            }
            has_self = true;
            self_mode = Some(p.mode);
            params.push((p.mode, "self".to_string(), Type::Struct(sid)));
        } else {
            let ty_ref = p.ty.as_ref().ok_or_else(|| {
                err(p.span, &format!("parameter '{}' requires a type annotation", p.name))
            })?;
            let ty = resolve_value_type(ty_ref, structs_by_name)?;
            params.push((p.mode, p.name.clone(), ty));
        }
    }

    let return_type = match &func.return_type {
        Some(t) => resolve_value_type(t, structs_by_name)?,
        None => Type::Void,
    };

    Ok(FuncSig {
        c_name,
        has_self,
        self_mode,
        params,
        return_type,
    })
}

fn topo_sort_structs(
    struct_defs: &[TypedStructDef],
    raw_structs: &[ast::StructDef],
) -> Result<Vec<StructId>, String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Visit {
        Unvisited,
        Visiting,
        Done,
    }

    fn dfs(
        id: usize,
        struct_defs: &[TypedStructDef],
        raw_structs: &[ast::StructDef],
        state: &mut [Visit],
        order: &mut Vec<StructId>,
    ) -> Result<(), String> {
        match state[id] {
            Visit::Done => return Ok(()),
            Visit::Visiting => {
                return Err(err(
                    raw_structs[id].span,
                    &format!(
                        "recursive struct definition '{}' has infinite size",
                        struct_defs[id].name
                    ),
                ));
            }
            Visit::Unvisited => {}
        }

        state[id] = Visit::Visiting;
        for f in &struct_defs[id].fields {
            if let Type::Struct(dep) = f.ty {
                dfs(dep.0, struct_defs, raw_structs, state, order)?;
            }
        }
        state[id] = Visit::Done;
        order.push(StructId(id));
        Ok(())
    }

    let mut state = vec![Visit::Unvisited; struct_defs.len()];
    let mut order = Vec::with_capacity(struct_defs.len());
    for i in 0..struct_defs.len() {
        dfs(i, struct_defs, raw_structs, &mut state, &mut order)?;
    }
    Ok(order)
}

fn resolve_value_type(
    ty_ref: &TypeRef,
    structs_by_name: &HashMap<String, StructId>,
) -> Result<Type, String> {
    match ty_ref.name.as_str() {
        "Int" => Ok(Type::Int),
        "Float" => Ok(Type::Float),
        "Bool" => Ok(Type::Bool),
        "Void" => Err(err(
            ty_ref.span,
            "'Void' is not a value type; omit the return type for void functions",
        )),
        other => structs_by_name
            .get(other)
            .copied()
            .map(Type::Struct)
            .ok_or_else(|| err(ty_ref.span, &format!("unknown type '{other}'"))),
    }
}

fn format_type(ty: Type, structs: &[TypedStructDef]) -> String {
    match ty {
        Type::Int => "Int".to_string(),
        Type::Float => "Float".to_string(),
        Type::Bool => "Bool".to_string(),
        Type::Void => "Void".to_string(),
        Type::Struct(id) => structs[id.0].name.clone(),
    }
}

fn err(span: Span, msg: &str) -> String {
    format!("line {}, col {}: {msg}", span.line, span.col)
}

struct CheckEnv<'a> {
    structs: &'a [TypedStructDef],
    structs_by_name: &'a HashMap<String, StructId>,
    funcs: &'a HashMap<String, FuncSig>,
    impl_funcs: &'a HashMap<(StructId, String), FuncSig>,
}

struct FuncChecker<'a> {
    env: &'a CheckEnv<'a>,
    sig: &'a FuncSig,
    scopes: Vec<HashMap<String, VarInfo>>,
    loop_depth: usize,
}

impl<'a> FuncChecker<'a> {
    fn new(env: &'a CheckEnv<'a>, sig: &'a FuncSig) -> Self {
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
            env,
            sig,
            scopes: vec![root_scope],
            loop_depth: 0,
        }
    }

    fn fmt_ty(&self, ty: Type) -> String {
        format_type(ty, self.env.structs)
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
        let params = self
            .sig
            .params
            .iter()
            .map(|(mode, name, ty)| TypedParam {
                mode: *mode,
                name: name.clone(),
                ty: *ty,
            })
            .collect();

        let (body, definitely_returns) = self.check_block(&func.body, false)?;
        if self.sig.return_type != Type::Void && !definitely_returns {
            return Err(err(
                func.span,
                &format!(
                    "function '{}' returns {} but not all control paths return a value",
                    func.name,
                    self.fmt_ty(self.sig.return_type)
                ),
            ));
        }

        Ok(TypedFunction {
            name: func.name.clone(),
            c_name: self.sig.c_name.clone(),
            params,
            return_type: self.sig.return_type,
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
                    let expected = resolve_value_type(annotated, self.env.structs_by_name)?;
                    if expected != typed_val.ty {
                        return Err(err(
                            *span,
                            &format!(
                                "type mismatch for '{}': expected {}, found {}",
                                name,
                                self.fmt_ty(expected),
                                self.fmt_ty(typed_val.ty)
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
                target,
                op,
                value,
                span,
            } => {
                let place = extract_place(target).ok_or_else(|| {
                    err(*span, "invalid assignment target (expected variable or field path)")
                })?;
                let root_info = self.lookup_var(&place.root).ok_or_else(|| {
                    err(*span, &format!("undefined variable '{}'", place.root))
                })?;
                if !root_info.mutable {
                    return Err(err(
                        *span,
                        &format!(
                            "cannot assign to immutable binding '{}' (declare with `let mut` or `mut` parameter)",
                            place.root
                        ),
                    ));
                }

                let typed_target = self.check_expr(target)?;
                let typed_val = self.check_expr(value)?;
                if typed_val.ty != typed_target.ty {
                    return Err(err(
                        *span,
                        &format!(
                            "cannot assign {} to place of type {}",
                            self.fmt_ty(typed_val.ty),
                            self.fmt_ty(typed_target.ty)
                        ),
                    ));
                }

                match op {
                    AssignOp::Assign => {}
                    AssignOp::AddAssign
                    | AssignOp::SubAssign
                    | AssignOp::MulAssign
                    | AssignOp::DivAssign => {
                        if !matches!(typed_target.ty, Type::Int | Type::Float) {
                            return Err(err(
                                *span,
                                &format!(
                                    "compound arithmetic assignment requires Int or Float, found {}",
                                    self.fmt_ty(typed_target.ty)
                                ),
                            ));
                        }
                    }
                    AssignOp::ModAssign => {
                        if typed_target.ty != Type::Int {
                            return Err(err(
                                *span,
                                &format!("%= requires Int, found {}", self.fmt_ty(typed_target.ty)),
                            ));
                        }
                    }
                }

                Ok((
                    TypedStmt::Assign {
                        target: typed_target,
                        op: *op,
                        value: typed_val,
                    },
                    false,
                ))
            }

            Stmt::Return { value, span } => match (self.sig.return_type, value) {
                (Type::Void, None) => Ok((TypedStmt::Return { value: None }, true)),
                (Type::Void, Some(_)) => {
                    Err(err(*span, "cannot return a value from a Void function"))
                }
                (expected, None) => Err(err(
                    *span,
                    &format!("expected return value of type {}", self.fmt_ty(expected)),
                )),
                (expected, Some(expr)) => {
                    let typed_val = self.check_expr(expr)?;
                    if typed_val.ty != expected {
                        return Err(err(
                            *span,
                            &format!(
                                "return type mismatch: expected {}, found {}",
                                self.fmt_ty(expected),
                                self.fmt_ty(typed_val.ty)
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
                        &format!(
                            "`if` condition must be Bool, found {}",
                            self.fmt_ty(typed_cond.ty)
                        ),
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
                        &format!(
                            "`while` condition must be Bool, found {}",
                            self.fmt_ty(typed_cond.ty)
                        ),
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
            ExprKind::FieldAccess { base, field } => {
                let typed_base = self.check_expr(base)?;
                let Type::Struct(sid) = typed_base.ty else {
                    return Err(err(
                        expr.span,
                        &format!(
                            "cannot access field '{field}' on non-struct type {}",
                            self.fmt_ty(typed_base.ty)
                        ),
                    ));
                };
                let sdef = &self.env.structs[sid.0];
                let field_def = sdef.fields.iter().find(|f| f.name == *field).ok_or_else(|| {
                    err(
                        expr.span,
                        &format!("struct '{}' has no field '{field}'", sdef.name),
                    )
                })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::FieldAccess {
                        base: Box::new(typed_base),
                        field: field.clone(),
                    },
                    ty: field_def.ty,
                })
            }
            ExprKind::StructLit { name, fields } => {
                let sid = *self.env.structs_by_name.get(name).ok_or_else(|| {
                    err(expr.span, &format!("unknown struct '{name}'"))
                })?;
                let sdef = &self.env.structs[sid.0];
                let mut seen = HashSet::new();
                let mut inits: HashMap<String, TypedExpr> = HashMap::new();

                for f in fields {
                    if !seen.insert(f.name.as_str()) {
                        return Err(err(
                            f.span,
                            &format!("duplicate field '{}' in '{}' literal", f.name, sdef.name),
                        ));
                    }
                    let expected_ty = sdef
                        .fields
                        .iter()
                        .find(|def| def.name == f.name)
                        .map(|def| def.ty)
                        .ok_or_else(|| {
                            err(
                                f.span,
                                &format!("struct '{}' has no field '{}'", sdef.name, f.name),
                            )
                        })?;
                    let typed_val = self.check_expr(&f.value)?;
                    if typed_val.ty != expected_ty {
                        return Err(err(
                            f.span,
                            &format!(
                                "field '{}.{}' expected {}, found {}",
                                sdef.name,
                                f.name,
                                self.fmt_ty(expected_ty),
                                self.fmt_ty(typed_val.ty)
                            ),
                        ));
                    }
                    inits.insert(f.name.clone(), typed_val);
                }

                // Order field initializers in declaration order and check for missing fields.
                let mut ordered = Vec::with_capacity(sdef.fields.len());
                for def in &sdef.fields {
                    let val = inits.remove(&def.name).ok_or_else(|| {
                        err(
                            expr.span,
                            &format!("missing field '{}' in '{}' literal", def.name, sdef.name),
                        )
                    })?;
                    ordered.push(TypedFieldInit {
                        name: def.name.clone(),
                        value: val,
                    });
                }

                Ok(TypedExpr {
                    kind: TypedExprKind::StructLit {
                        struct_id: sid,
                        fields: ordered,
                    },
                    ty: Type::Struct(sid),
                })
            }
            ExprKind::Unary { op, expr: inner } => {
                let typed_inner = self.check_expr(inner)?;
                match op {
                    UnaryOp::Neg => {
                        if !matches!(typed_inner.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "unary '-' requires Int or Float, found {}",
                                    self.fmt_ty(typed_inner.ty)
                                ),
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
                                &format!(
                                    "unary '!' requires Bool, found {}",
                                    self.fmt_ty(typed_inner.ty)
                                ),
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
                            self.fmt_ty(tl.ty),
                            self.fmt_ty(tr.ty)
                        ),
                    ));
                }

                let result_ty = match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "arithmetic requires Int or Float, found {}",
                                    self.fmt_ty(tl.ty)
                                ),
                            ));
                        }
                        tl.ty
                    }
                    BinaryOp::Mod => {
                        if tl.ty != Type::Int {
                            return Err(err(
                                expr.span,
                                &format!("'%' requires Int, found {}", self.fmt_ty(tl.ty)),
                            ));
                        }
                        Type::Int
                    }
                    BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                        if !matches!(tl.ty, Type::Int | Type::Float) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "comparison requires Int or Float, found {}",
                                    self.fmt_ty(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Neq => {
                        if !matches!(tl.ty, Type::Int | Type::Float | Type::Bool) {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "equality comparison not supported for {}",
                                    self.fmt_ty(tl.ty)
                                ),
                            ));
                        }
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if tl.ty != Type::Bool {
                            return Err(err(
                                expr.span,
                                &format!(
                                    "logical operator requires Bool, found {}",
                                    self.fmt_ty(tl.ty)
                                ),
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
            ExprKind::Call { callee, args } => self.check_free_call(callee, args, expr.span),
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => self.check_method_or_assoc_call(receiver, method, args, expr.span),
        }
    }

    fn check_free_call(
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
                return Err(err(
                    args[0].span,
                    "`println` takes an `in` argument, not `mut`",
                ));
            }
            let typed_arg = self.check_expr(&args[0].expr)?;
            if !matches!(typed_arg.ty, Type::Int | Type::Float | Type::Bool) {
                return Err(err(
                    args[0].span,
                    &format!(
                        "`println` supports Int, Float, or Bool, found {}",
                        self.fmt_ty(typed_arg.ty)
                    ),
                ));
            }
            return Ok(TypedExpr {
                kind: TypedExprKind::Println {
                    arg: Box::new(typed_arg),
                },
                ty: Type::Void,
            });
        }

        let sig = self
            .env
            .funcs
            .get(callee)
            .ok_or_else(|| err(span, &format!("undefined function '{callee}'")))?;

        let typed_args = self.check_call_args(callee, &sig.params, args, None, span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name.clone(),
                args: typed_args,
            },
            ty: sig.return_type,
        })
    }

    fn check_method_or_assoc_call(
        &self,
        receiver: &Expr,
        method: &str,
        args: &[ast::CallArg],
        span: Span,
    ) -> Result<TypedExpr, String> {
        // Associated function call: `StructName.func(...)` when `StructName` is not shadowed by a local.
        if let ExprKind::Var(name) = &receiver.kind {
            if self.lookup_var(name).is_none() {
                if let Some(&sid) = self.env.structs_by_name.get(name) {
                    let sig = self
                        .env
                        .impl_funcs
                        .get(&(sid, method.to_string()))
                        .ok_or_else(|| {
                            err(
                                span,
                                &format!("struct '{name}' has no associated function '{method}'"),
                            )
                        })?;
                    if sig.has_self {
                        return Err(err(
                            span,
                            &format!(
                                "'{name}.{method}' is a method taking `self`; call it on a value"
                            ),
                        ));
                    }
                    let full_name = format!("{name}.{method}");
                    let typed_args =
                        self.check_call_args(&full_name, &sig.params, args, None, span)?;
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Call {
                            c_callee: sig.c_name.clone(),
                            args: typed_args,
                        },
                        ty: sig.return_type,
                    });
                }
            }
        }

        // Instance method call: `expr.method(...)`.
        let typed_receiver = self.check_expr(receiver)?;
        let Type::Struct(sid) = typed_receiver.ty else {
            return Err(err(
                span,
                &format!(
                    "cannot call method '{method}' on non-struct type {}",
                    self.fmt_ty(typed_receiver.ty)
                ),
            ));
        };
        let struct_name = &self.env.structs[sid.0].name;
        let sig = self
            .env
            .impl_funcs
            .get(&(sid, method.to_string()))
            .ok_or_else(|| {
                err(
                    span,
                    &format!("struct '{struct_name}' has no method '{method}'"),
                )
            })?;
        if !sig.has_self {
            return Err(err(
                span,
                &format!(
                    "'{struct_name}.{method}' is an associated function without `self`; call '{struct_name}.{method}(...)'"
                ),
            ));
        }

        let self_mode = sig.self_mode.expect("has_self implies self_mode");
        let self_is_mut = self_mode == ParamMode::Mut;
        let recv_place = extract_place(receiver);

        if self_is_mut {
            let place = recv_place.as_ref().ok_or_else(|| {
                err(
                    receiver.span,
                    &format!(
                        "method '{struct_name}.{method}' requires a mutable `self` place expression"
                    ),
                )
            })?;
            let root_info = self.lookup_var(&place.root).ok_or_else(|| {
                err(receiver.span, &format!("undefined variable '{}'", place.root))
            })?;
            if !root_info.mutable {
                return Err(err(
                    receiver.span,
                    &format!(
                        "cannot call `mut self` method '{struct_name}.{method}' on immutable binding '{}'",
                        place.root
                    ),
                ));
            }
        }

        let self_place_arg = PlaceArg {
            is_mut: self_is_mut,
            place: recv_place,
            span: receiver.span,
            label: format_place_or_expr(receiver),
        };

        let full_name = format!("{struct_name}.{method}");
        let mut typed_args = self.check_call_args(
            &full_name,
            &sig.params[1..],
            args,
            Some(self_place_arg),
            span,
        )?;

        let mut all_args = Vec::with_capacity(1 + typed_args.len());
        all_args.push(TypedCallArg {
            is_mut: self_is_mut,
            expr: typed_receiver,
        });
        all_args.append(&mut typed_args);

        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                c_callee: sig.c_name.clone(),
                args: all_args,
            },
            ty: sig.return_type,
        })
    }

    fn check_call_args(
        &self,
        callee_label: &str,
        expected_params: &[(ParamMode, String, Type)],
        args: &[ast::CallArg],
        receiver_place: Option<PlaceArg>,
        span: Span,
    ) -> Result<Vec<TypedCallArg>, String> {
        if args.len() != expected_params.len() {
            return Err(err(
                span,
                &format!(
                    "function '{callee_label}' expects {} argument(s), found {}",
                    expected_params.len(),
                    args.len()
                ),
            ));
        }

        let mut place_args: Vec<PlaceArg> = Vec::with_capacity(args.len() + 1);
        if let Some(recv) = receiver_place {
            place_args.push(recv);
        }

        let mut typed_args = Vec::with_capacity(args.len());
        for (arg, (param_mode, param_name, param_ty)) in args.iter().zip(expected_params.iter()) {
            match param_mode {
                ParamMode::In => {
                    if arg.is_mut {
                        return Err(err(
                            arg.span,
                            &format!(
                                "parameter '{param_name}' of '{callee_label}' is `in`; remove `mut` at call site"
                            ),
                        ));
                    }
                    let typed_expr = self.check_expr(&arg.expr)?;
                    if typed_expr.ty != *param_ty {
                        return Err(err(
                            arg.span,
                            &format!(
                                "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                self.fmt_ty(*param_ty),
                                self.fmt_ty(typed_expr.ty)
                            ),
                        ));
                    }
                    place_args.push(PlaceArg {
                        is_mut: false,
                        place: extract_place(&arg.expr),
                        span: arg.span,
                        label: format_place_or_expr(&arg.expr),
                    });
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
                                "parameter '{param_name}' of '{callee_label}' is `mut`; pass it as `mut <place>`"
                            ),
                        ));
                    }
                    let place = extract_place(&arg.expr).ok_or_else(|| {
                        err(
                            arg.span,
                            "`mut` argument must be a mutable variable or field path",
                        )
                    })?;
                    let root_info = self.lookup_var(&place.root).ok_or_else(|| {
                        err(arg.span, &format!("undefined variable '{}'", place.root))
                    })?;
                    if !root_info.mutable {
                        return Err(err(
                            arg.span,
                            &format!(
                                "cannot pass immutable binding '{}' as `mut` (declare with `let mut`)",
                                place.root
                            ),
                        ));
                    }

                    let typed_expr = self.check_expr(&arg.expr)?;
                    if typed_expr.ty != *param_ty {
                        return Err(err(
                            arg.span,
                            &format!(
                                "argument for '{param_name}' of '{callee_label}': expected {}, found {}",
                                self.fmt_ty(*param_ty),
                                self.fmt_ty(typed_expr.ty)
                            ),
                        ));
                    }

                    place_args.push(PlaceArg {
                        is_mut: true,
                        place: Some(place),
                        span: arg.span,
                        label: format_place_or_expr(&arg.expr),
                    });
                    typed_args.push(TypedCallArg {
                        is_mut: true,
                        expr: typed_expr,
                    });
                }
            }
        }

        check_place_aliasing(&place_args)?;
        Ok(typed_args)
    }
}

/// Extracts a field-sensitive place path (`root.field_a.field_b`) from an expression.
fn extract_place(expr: &Expr) -> Option<PlacePath> {
    match &expr.kind {
        ExprKind::Var(name) => Some(PlacePath {
            root: name.clone(),
            fields: Vec::new(),
        }),
        ExprKind::FieldAccess { base, field } => {
            let mut parent = extract_place(base)?;
            parent.fields.push(field.clone());
            Some(parent)
        }
        _ => None,
    }
}

fn format_place_or_expr(expr: &Expr) -> String {
    match extract_place(expr) {
        Some(p) if p.fields.is_empty() => p.root,
        Some(p) => format!("{}.{}", p.root, p.fields.join(".")),
        None => "<expr>".to_string(),
    }
}

fn places_overlap(a: &PlacePath, b: &PlacePath) -> bool {
    if a.root != b.root {
        return false;
    }
    let min_len = a.fields.len().min(b.fields.len());
    a.fields[..min_len] == b.fields[..min_len]
}

fn check_place_aliasing(args: &[PlaceArg]) -> Result<(), String> {
    if !args.iter().any(|a| a.is_mut) {
        return Ok(());
    }

    for i in 0..args.len() {
        let Some(p1) = &args[i].place else {
            continue;
        };
        for j in (i + 1)..args.len() {
            if !args[i].is_mut && !args[j].is_mut {
                continue;
            }
            let Some(p2) = &args[j].place else {
                continue;
            };
            if places_overlap(p1, p2) {
                return Err(err(
                    args[j].span,
                    &format!(
                        "aliasing violation: '{}' conflicts with '{}' in the same call",
                        args[j].label, args[i].label
                    ),
                ));
            }
        }
    }

    Ok(())
}

impl fmt::Display for StructId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StructId({})", self.0)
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
    fn allows_disjoint_struct_field_mut_borrows() {
        let src = r#"
            struct Profile { age: Int, score: Float, }
            struct Settings { level: Int, }
            struct User { profile: Profile, settings: Settings, }

            fun update_pair(mut age: Int, mut level: Int) {
                age += 1;
                level += 1;
            }

            fun main() {
                let mut user = User {
                    profile: Profile { age: 20, score: 9.5 },
                    settings: Settings { level: 1 },
                };
                update_pair(mut user.profile.age, mut user.settings.level);
                println(user.profile.age);
            }
        "#;
        assert!(check_src(src).is_ok());
    }

    #[test]
    fn rejects_overlapping_struct_field_aliasing() {
        let src = r#"
            struct Profile { age: Int, }
            struct User { profile: Profile, }

            fun inspect(mut u: User, p: Profile) {
                u.profile.age = p.age + 1;
            }

            fun main() {
                let mut user = User { profile: Profile { age: 20 } };
                inspect(mut user, user.profile);
            }
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("aliasing violation"));
    }

    #[test]
    fn rejects_recursive_value_struct() {
        let src = r#"
            struct Node { value: Int, next: Node, }
            fun main() {}
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("recursive struct definition"));
    }

    #[test]
    fn rejects_mut_method_on_immutable_struct() {
        let src = r#"
            struct Counter { val: Int, }
            impl Counter {
                fun inc(mut self) { self.val += 1; }
            }
            fun main() {
                let c = Counter { val: 0 };
                c.inc();
            }
        "#;
        let err = check_src(src).unwrap_err();
        assert!(err.contains("immutable binding 'c'"));
    }

    #[test]
    fn rejects_type_mismatch_between_int_and_bool() {
        let err = check_src("fun main() { let x = 1 + true; }").unwrap_err();
        assert!(err.contains("type mismatch"));
    }

    #[test]
    fn rejects_assigning_to_immutable_variable() {
        let err = check_src("fun main() { let x = 1; x = 2; }").unwrap_err();
        assert!(err.contains("immutable binding 'x'"));
    }

    #[test]
    fn rejects_missing_call_site_mut_and_aliasing() {
        let err1 = check_src(
            "fun bump(mut x: Int) { x += 1; } fun main() { let mut a = 1; bump(a); }",
        )
        .unwrap_err();
        assert!(err1.contains("pass it as `mut <place>`"));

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
