use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::*;
use crate::ir::*;
use crate::typecheck::*;

use super::containers::{drop_fn_name, type_needs_drop};
use super::emit::{collect_pattern_checks, emit_expr, emit_place_addr};
use super::{CodegenOptions, c_type};

struct AsyncFrameInfo {
    fut_c: String,
    out_ty: Type,
    vars: Vec<(String, Type)>,
    var_set: HashSet<String>,
    flags: Vec<String>,
    awaits: Vec<(usize, FutureId)>,
}

fn collect_vars_in_stmts(
    stmts: &[IrStmt],
    vars: &mut Vec<(String, Type)>,
    var_set: &mut HashSet<String>,
    flags: &mut Vec<String>,
    flag_set: &mut HashSet<String>,
    awaits: &mut Vec<(usize, FutureId)>,
) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let {
                c_name,
                ty,
                value,
                drop_flags,
                ..
            } => {
                collect_awaits_in_expr(value, awaits);
                if var_set.insert(c_name.clone()) {
                    vars.push((c_name.clone(), *ty));
                }
                for (_, fname) in drop_flags {
                    if flag_set.insert(fname.clone()) {
                        flags.push(fname.clone());
                    }
                }
            }
            IrStmt::Assign { target, value, .. } => {
                collect_awaits_in_expr(target, awaits);
                collect_awaits_in_expr(value, awaits);
            }
            IrStmt::Expr(e) | IrStmt::DropTemp { expr: e } => collect_awaits_in_expr(e, awaits),
            IrStmt::Return { value, drops } => {
                if let Some((v, _)) = value {
                    collect_awaits_in_expr(v, awaits);
                }
                collect_vars_in_stmts(drops, vars, var_set, flags, flag_set, awaits);
            }
            IrStmt::SetDropFlag { flag_name, .. } => {
                if flag_set.insert(flag_name.clone()) {
                    flags.push(flag_name.clone());
                }
            }
            IrStmt::DropIfFlag { flag_name, .. } => {
                if flag_set.insert(flag_name.clone()) {
                    flags.push(flag_name.clone());
                }
            }
            IrStmt::Scope(body) => {
                collect_vars_in_stmts(body, vars, var_set, flags, flag_set, awaits);
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_awaits_in_expr(cond, awaits);
                collect_vars_in_stmts(then_body, vars, var_set, flags, flag_set, awaits);
                if let Some(eb) = else_body {
                    collect_vars_in_stmts(eb, vars, var_set, flags, flag_set, awaits);
                }
            }
            IrStmt::While { cond, body } => {
                collect_awaits_in_expr(cond, awaits);
                collect_vars_in_stmts(body, vars, var_set, flags, flag_set, awaits);
            }
            IrStmt::ForRange {
                var_c_name,
                start,
                end,
                body,
            } => {
                collect_awaits_in_expr(start, awaits);
                collect_awaits_in_expr(end, awaits);
                if var_set.insert(var_c_name.clone()) {
                    vars.push((var_c_name.clone(), Type::Int));
                }
                collect_vars_in_stmts(body, vars, var_set, flags, flag_set, awaits);
            }
            IrStmt::Match { expr, arms, .. } => {
                collect_awaits_in_expr(expr, awaits);
                for arm in arms {
                    collect_pattern_vars(&arm.pattern, vars, var_set);
                    for (_, fname) in &arm.arm_drop_flags {
                        if flag_set.insert(fname.clone()) {
                            flags.push(fname.clone());
                        }
                    }
                    if let Some(g) = &arm.guard {
                        collect_awaits_in_expr(g, awaits);
                    }
                    collect_vars_in_stmts(&arm.body, vars, var_set, flags, flag_set, awaits);
                }
            }
            IrStmt::For { body, .. } => {
                collect_vars_in_stmts(body, vars, var_set, flags, flag_set, awaits);
            }
            IrStmt::DropDirect { .. } | IrStmt::Break | IrStmt::Continue | IrStmt::Line(_) => {}
        }
    }
}

fn collect_pattern_vars(
    pat: &IrPattern,
    vars: &mut Vec<(String, Type)>,
    var_set: &mut HashSet<String>,
) {
    match pat {
        IrPattern::Binding { c_name, ty, .. } => {
            if var_set.insert(c_name.clone()) {
                vars.push((c_name.clone(), *ty));
            }
        }
        IrPattern::Variant { bindings, .. } => {
            for f in bindings {
                collect_pattern_vars(f, vars, var_set);
            }
        }
        IrPattern::Or(pats) => {
            if let Some(first) = pats.first() {
                collect_pattern_vars(first, vars, var_set);
            }
        }
        IrPattern::Wildcard | IrPattern::Int(_) | IrPattern::Bool(_) | IrPattern::String(_) => {}
    }
}

fn collect_awaits_in_expr(expr: &IrExpr, awaits: &mut Vec<(usize, FutureId)>) {
    match &expr.kind {
        IrExprKind::Await { future, future_id } => {
            collect_awaits_in_expr(future, awaits);
            let k = awaits.len() + 1;
            awaits.push((k, *future_id));
        }
        IrExprKind::BlockOn { future, .. } => collect_awaits_in_expr(future, awaits),
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Println { arg: e }
        | IrExprKind::StringLen { expr: e }
        | IrExprKind::IntToString { expr: e }
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => collect_awaits_in_expr(e, awaits),
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::Index { base: left, index: right } => {
            collect_awaits_in_expr(left, awaits);
            collect_awaits_in_expr(right, awaits);
        }
        IrExprKind::Call { args, .. } => {
            for a in args {
                if let IrCallArg::Value { expr, .. } = a {
                    collect_awaits_in_expr(expr, awaits);
                }
            }
        }
        IrExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_awaits_in_expr(&f.value, awaits);
            }
        }
        IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
            for f in fields {
                collect_awaits_in_expr(f, awaits);
            }
        }
        _ => {}
    }
}

fn build_frame_info(func: &IrFunction, program: &IrProgram) -> AsyncFrameInfo {
    let fid = func.future_id.expect("async function has future_id");
    let fut = &program.futures[fid.0];
    let mut vars = Vec::new();
    let mut var_set = HashSet::new();
    let mut flags = Vec::new();
    let mut flag_set = HashSet::new();
    let mut awaits = Vec::new();

    for p in &func.params {
        if let IrParam::Value { c_name, ty, .. } = p {
            if var_set.insert(c_name.clone()) {
                vars.push((c_name.clone(), *ty));
            }
        }
    }
    for (_, fname) in &func.param_drop_flags {
        if flag_set.insert(fname.clone()) {
            flags.push(fname.clone());
        }
    }
    collect_vars_in_stmts(
        &func.body,
        &mut vars,
        &mut var_set,
        &mut flags,
        &mut flag_set,
        &mut awaits,
    );

    AsyncFrameInfo {
        fut_c: fut.c_name.clone(),
        out_ty: fut.out_ty,
        vars,
        var_set,
        flags,
        awaits,
    }
}

pub(super) fn emit_async_frame_struct(
    out: &mut String,
    func: &IrFunction,
    program: &IrProgram,
) {
    let info = build_frame_info(func, program);
    let fut_c = &info.fut_c;

    writeln!(out, "struct noor_{fut_c} {{").unwrap();
    writeln!(out, "    int __state;").unwrap();
    for (v_c, v_ty) in &info.vars {
        let ct = c_type(*v_ty, program);
        writeln!(out, "    {ct} {v_c};").unwrap();
        if type_needs_drop(*v_ty, program) {
            writeln!(out, "    _Bool __init_{v_c};").unwrap();
        }
    }
    for fname in &info.flags {
        writeln!(out, "    _Bool {fname};").unwrap();
    }
    for (k, sub_fid) in &info.awaits {
        let sub = &program.futures[sub_fid.0];
        writeln!(out, "    noor_{} __sub_{k};", sub.c_name).unwrap();
        if sub.out_ty != Type::Void {
            let sub_out_c = c_type(sub.out_ty, program);
            writeln!(out, "    {sub_out_c} __ares_{k};").unwrap();
        }
    }
    writeln!(out, "}};").unwrap();
    writeln!(out).unwrap();
}

pub(super) fn emit_async_drop_and_poll_decl(
    out: &mut String,
    func: &IrFunction,
    program: &IrProgram,
) {
    let info = build_frame_info(func, program);
    let fut_c = &info.fut_c;

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_drop_{fut_c}(noor_{fut_c} *__f) {{"
    )
    .unwrap();
    writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
    if !info.awaits.is_empty() {
        writeln!(out, "    switch (__f->__state) {{").unwrap();
        for (k, sub_fid) in &info.awaits {
            let sub_c = &program.futures[sub_fid.0].c_name;
            writeln!(
                out,
                "        case {k}: noor_drop_{sub_c}(&__f->__sub_{k}); break;"
            )
            .unwrap();
        }
        writeln!(out, "        default: break;").unwrap();
        writeln!(out, "    }}").unwrap();
    }
    for (v_c, v_ty) in info.vars.iter().rev() {
        if type_needs_drop(*v_ty, program) {
            let df = drop_fn_name(*v_ty, program);
            writeln!(
                out,
                "    if (__f->__init_{v_c}) {{ {df}(&__f->{v_c}); __f->__init_{v_c} = 0; }}"
            )
            .unwrap();
        }
    }
    writeln!(out, "    __f->__state = -1;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__out", c_type(info.out_ty, program))
    };
    writeln!(
        out,
        "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param});"
    )
    .unwrap();
}

struct PollEmitter<'a> {
    info: &'a AsyncFrameInfo,
    program: &'a IrProgram,
    await_counter: usize,
    temp_counter: usize,
}

impl<'a> PollEmitter<'a> {
    fn rewrite_expr_vars(&self, expr: &IrExpr) -> IrExpr {
        let mut cloned = expr.clone();
        self.rewrite_expr_in_place(&mut cloned);
        cloned
    }

    fn rewrite_expr_in_place(&self, expr: &mut IrExpr) {
        match &mut expr.kind {
            IrExprKind::Var { c_name, .. } => {
                if self.info.var_set.contains(c_name) {
                    *c_name = format!("__f->{c_name}");
                }
            }
            IrExprKind::Unary { expr: e, .. }
            | IrExprKind::Clone { expr: e }
            | IrExprKind::FieldAccess { base: e, .. }
            | IrExprKind::Println { arg: e }
            | IrExprKind::StringLen { expr: e }
            | IrExprKind::IntToString { expr: e }
            | IrExprKind::ListLen { expr: e }
            | IrExprKind::ListPop { list: e, .. }
            | IrExprKind::Await { future: e, .. }
            | IrExprKind::BlockOn { future: e, .. }
            | IrExprKind::EnumVariantTagIs { expr: e, .. }
            | IrExprKind::EnumVariantField { expr: e, .. } => self.rewrite_expr_in_place(e),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right }
            | IrExprKind::StringByteAt { s: left, index: right }
            | IrExprKind::StringSlice { s: left, span: right }
            | IrExprKind::Index { base: left, index: right } => {
                self.rewrite_expr_in_place(left);
                self.rewrite_expr_in_place(right);
            }
            IrExprKind::Call { args, .. } => {
                for a in args {
                    if let IrCallArg::Value { expr, .. } = a {
                        self.rewrite_expr_in_place(expr);
                    }
                }
            }
            IrExprKind::StructLit { fields, .. } => {
                for f in fields {
                    self.rewrite_expr_in_place(&mut f.value);
                }
            }
            IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
                for f in fields {
                    self.rewrite_expr_in_place(f);
                }
            }
            _ => {}
        }
    }

    fn emit_expr_hoisting_awaits(
        &mut self,
        out: &mut String,
        expr: &IrExpr,
        pad: &str,
    ) -> String {
        match &expr.kind {
            IrExprKind::Await { future, future_id } => {
                let fut_c = self.emit_expr_hoisting_awaits(out, future, pad);
                self.await_counter += 1;
                let k = self.await_counter;
                let sub = &self.program.futures[future_id.0];
                let sub_c = &sub.c_name;
                writeln!(out, "{pad}__f->__sub_{k} = {fut_c};").unwrap();
                writeln!(out, "{pad}__f->__state = {k};").unwrap();
                writeln!(out, "__noor_await_{k}:").unwrap();
                let res_arg = if sub.out_ty == Type::Void {
                    String::new()
                } else {
                    format!(", &__f->__ares_{k}")
                };
                writeln!(
                    out,
                    "{pad}if (!noor_poll_{sub_c}(&__f->__sub_{k}{res_arg})) return 0;"
                )
                .unwrap();
                writeln!(out, "{pad}__f->__sub_{k}.__state = -1;").unwrap();
                if sub.out_ty == Type::Void {
                    "((void)0)".to_string()
                } else {
                    format!("__f->__ares_{k}")
                }
            }
            _ if !expr_has_await(expr) => {
                let rw = self.rewrite_expr_vars(expr);
                emit_expr(&rw, self.program)
            }
            IrExprKind::Binary { left, op, right } => {
                let l = self.emit_expr_hoisting_awaits(out, left, pad);
                let r = self.emit_expr_hoisting_awaits(out, right, pad);
                let tmp = format!("__await_tmp_{}", self.next_tmp());
                let ct = c_type(expr.ty, self.program);
                let op_str = match op {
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
                writeln!(out, "{pad}{ct} {tmp} = ({l} {op_str} {r});").unwrap();
                tmp
            }
            IrExprKind::Unary { op, expr: inner } => {
                let e = self.emit_expr_hoisting_awaits(out, inner, pad);
                let op_str = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                };
                format!("({op_str}{e})")
            }
            IrExprKind::StringConcat { left, right } => {
                let l = self.emit_expr_hoisting_awaits(out, left, pad);
                let r = self.emit_expr_hoisting_awaits(out, right, pad);
                format!("noor_str_concat({l}, {r})")
            }
            IrExprKind::Call { c_callee, args } => {
                let mut arg_strs = Vec::new();
                for a in args {
                    if let IrCallArg::Value { mode, expr: ae } = a {
                        if *mode == ParamMode::Mut {
                            let rw = self.rewrite_expr_vars(ae);
                            arg_strs.push(emit_place_addr(&rw, self.program));
                        } else {
                            arg_strs.push(self.emit_expr_hoisting_awaits(out, ae, pad));
                        }
                    }
                }
                format!("{c_callee}({})", arg_strs.join(", "))
            }
            _ => {
                let rw = self.rewrite_expr_vars(expr);
                emit_expr(&rw, self.program)
            }
        }
    }

    fn next_tmp(&mut self) -> usize {
        let id = self.temp_counter;
        self.temp_counter += 1;
        id
    }

    fn emit_stmts(&mut self, out: &mut String, stmts: &[IrStmt], indent: usize) {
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
                    let val_c = self.emit_expr_hoisting_awaits(out, value, &pad);
                    writeln!(out, "{pad}__f->{c_name} = {val_c};").unwrap();
                    if type_needs_drop(*ty, self.program) {
                        writeln!(out, "{pad}__f->__init_{c_name} = 1;").unwrap();
                    }
                    for (_, fname) in drop_flags {
                        writeln!(out, "{pad}__f->{fname} = 1;").unwrap();
                    }
                }
                IrStmt::Assign {
                    target,
                    op,
                    value,
                    drop_old,
                } => {
                    let rw_target = self.rewrite_expr_vars(target);
                    let target_ptr = emit_place_addr(&rw_target, self.program);
                    let val_c = self.emit_expr_hoisting_awaits(out, value, &pad);
                    if *drop_old && type_needs_drop(target.ty, self.program) {
                        let df = drop_fn_name(target.ty, self.program);
                        writeln!(out, "{pad}{df}({target_ptr});").unwrap();
                    }
                    let op_str = match op {
                        AssignOp::Assign => "=",
                        AssignOp::AddAssign => "+=",
                        AssignOp::SubAssign => "-=",
                        AssignOp::MulAssign => "*=",
                        AssignOp::DivAssign => "/=",
                        AssignOp::ModAssign => "%=",
                    };
                    writeln!(out, "{pad}*({target_ptr}) {op_str} {val_c};").unwrap();
                }
                IrStmt::Expr(e) => {
                    let e_c = self.emit_expr_hoisting_awaits(out, e, &pad);
                    if !matches!(e.kind, IrExprKind::Await { .. }) {
                        if e.ty != Type::Void {
                            writeln!(out, "{pad}(void){e_c};").unwrap();
                        } else {
                            writeln!(out, "{pad}{e_c};").unwrap();
                        }
                    }
                }
                IrStmt::Return { value, drops } => {
                    if let Some((v, _)) = value {
                        let val_c = self.emit_expr_hoisting_awaits(out, v, &pad);
                        writeln!(out, "{pad}*__out = {val_c};").unwrap();
                    }
                    self.emit_stmts(out, drops, indent);
                    writeln!(out, "{pad}__f->__state = -1;").unwrap();
                    writeln!(out, "{pad}return 1;").unwrap();
                }
                IrStmt::DropDirect {
                    local_c_name,
                    path,
                    ty,
                } => {
                    let df = drop_fn_name(*ty, self.program);
                    if path.is_empty() {
                        writeln!(out, "{pad}{df}(&__f->{local_c_name});").unwrap();
                        writeln!(out, "{pad}__f->__init_{local_c_name} = 0;").unwrap();
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        writeln!(out, "{pad}{df}(&__f->{local_c_name}.{field_path});").unwrap();
                    }
                }
                IrStmt::DropIfFlag {
                    flag_name,
                    local_c_name,
                    path,
                    ty,
                } => {
                    let df = drop_fn_name(*ty, self.program);
                    if path.is_empty() {
                        writeln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}); __f->{flag_name} = 0; __f->__init_{local_c_name} = 0; }}"
                        )
                        .unwrap();
                    } else {
                        let field_path = path
                            .iter()
                            .map(|f| format!("noor_{f}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        writeln!(
                            out,
                            "{pad}if (__f->{flag_name}) {{ {df}(&__f->{local_c_name}.{field_path}); __f->{flag_name} = 0; }}"
                        )
                        .unwrap();
                    }
                }
                IrStmt::DropTemp { expr } => {
                    let rw = self.rewrite_expr_vars(expr);
                    let df = drop_fn_name(expr.ty, self.program);
                    let ptr = emit_place_addr(&rw, self.program);
                    writeln!(out, "{pad}{df}({ptr});").unwrap();
                }
                IrStmt::SetDropFlag { flag_name, active } => {
                    let v = if *active { 1 } else { 0 };
                    writeln!(out, "{pad}__f->{flag_name} = {v};").unwrap();
                }
                IrStmt::Scope(body) => {
                    writeln!(out, "{pad}{{").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let cond_c = self.emit_expr_hoisting_awaits(out, cond, &pad);
                    writeln!(out, "{pad}if (!!({cond_c})) {{").unwrap();
                    self.emit_stmts(out, then_body, indent + 1);
                    if let Some(eb) = else_body {
                        writeln!(out, "{pad}}} else {{").unwrap();
                        self.emit_stmts(out, eb, indent + 1);
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::While { cond, body } => {
                    writeln!(out, "{pad}while (1) {{").unwrap();
                    let inner_pad = "    ".repeat(indent + 1);
                    let cond_c = self.emit_expr_hoisting_awaits(out, cond, &inner_pad);
                    writeln!(out, "{inner_pad}if (!({cond_c})) break;").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::ForRange {
                    var_c_name,
                    start,
                    end,
                    body,
                } => {
                    let s_c = self.emit_expr_hoisting_awaits(out, start, &pad);
                    let e_c = self.emit_expr_hoisting_awaits(out, end, &pad);
                    writeln!(
                        out,
                        "{pad}for (__f->{var_c_name} = {s_c}; __f->{var_c_name} < {e_c}; __f->{var_c_name}++) {{"
                    )
                    .unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::Break => writeln!(out, "{pad}break;").unwrap(),
                IrStmt::Continue => writeln!(out, "{pad}continue;").unwrap(),
                IrStmt::Match { expr, arms, .. } => {
                    let scrut_c = self.emit_expr_hoisting_awaits(out, expr, &pad);
                    let tmp_id = self.next_tmp();
                    let tmp_name = format!("__noor_amatch_{tmp_id}");
                    let scrut_ty = c_type(expr.ty, self.program);
                    writeln!(out, "{pad}{scrut_ty} {tmp_name} = {scrut_c};").unwrap();
                    let end_label = format!("__noor_amatch_end_{tmp_id}");
                    for arm in arms {
                        let mut conds = Vec::new();
                        let mut bindings = Vec::new();
                        collect_pattern_checks(
                            &arm.pattern,
                            &tmp_name,
                            self.program,
                            &mut conds,
                            &mut bindings,
                        );
                        let cond_str = if conds.is_empty() {
                            "1".to_string()
                        } else {
                            conds.join(" && ")
                        };
                        writeln!(out, "{pad}if ({cond_str}) {{").unwrap();
                        let inner_pad = "    ".repeat(indent + 1);
                        for (var_c_name, _, access_expr) in bindings {
                            writeln!(out, "{inner_pad}__f->{var_c_name} = {access_expr};").unwrap();
                        }
                        if let Some(guard) = &arm.guard {
                            let g_c = self.emit_expr_hoisting_awaits(out, guard, &inner_pad);
                            writeln!(out, "{inner_pad}if ({g_c}) {{").unwrap();
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{inner_pad}    __f->{fname} = 1;").unwrap();
                            }
                            self.emit_stmts(out, &arm.body, indent + 2);
                            writeln!(out, "{inner_pad}    goto {end_label};").unwrap();
                            writeln!(out, "{inner_pad}}}").unwrap();
                        } else {
                            for (_, fname) in &arm.arm_drop_flags {
                                writeln!(out, "{inner_pad}__f->{fname} = 1;").unwrap();
                            }
                            self.emit_stmts(out, &arm.body, indent + 1);
                            writeln!(out, "{inner_pad}goto {end_label};").unwrap();
                        }
                        writeln!(out, "{pad}}}").unwrap();
                    }
                    writeln!(out, "{pad}abort(); __builtin_unreachable();").unwrap();
                    writeln!(out, "{end_label}: (void)0;").unwrap();
                }
                IrStmt::Line(_) | IrStmt::For { .. } => {}
            }
        }
    }
}

fn expr_has_await(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Await { .. } => true,
        IrExprKind::BlockOn { future, .. } => expr_has_await(future),
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Println { arg: e }
        | IrExprKind::StringLen { expr: e }
        | IrExprKind::IntToString { expr: e }
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::EnumVariantTagIs { expr: e, .. }
        | IrExprKind::EnumVariantField { expr: e, .. } => expr_has_await(e),
        IrExprKind::Binary { left, right, .. }
        | IrExprKind::StringConcat { left, right }
        | IrExprKind::StringByteAt { s: left, index: right }
        | IrExprKind::StringSlice { s: left, span: right }
        | IrExprKind::Index { base: left, index: right } => {
            expr_has_await(left) || expr_has_await(right)
        }
        IrExprKind::Call { args, .. } => args
            .iter()
            .any(|a| matches!(a, IrCallArg::Value { expr, .. } if expr_has_await(expr))),
        IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_has_await(&f.value)),
        IrExprKind::EnumLit { fields, .. } | IrExprKind::ListLit { items: fields, .. } => {
            fields.iter().any(expr_has_await)
        }
        _ => false,
    }
}

pub(super) fn emit_async_function(
    out: &mut String,
    func: &IrFunction,
    program: &IrProgram,
    _opts: CodegenOptions,
) {
    let info = build_frame_info(func, program);
    let fut_c = &info.fut_c;

    let mut param_strs = Vec::new();
    for p in &func.params {
        if let IrParam::Value { c_name, ty, .. } = p {
            param_strs.push(format!("{} {c_name}", c_type(*ty, program)));
        }
    }
    let sig_params = if param_strs.is_empty() {
        "void".to_string()
    } else {
        param_strs.join(", ")
    };
    writeln!(out, "noor_{fut_c} {}({sig_params}) {{", func.c_name).unwrap();
    writeln!(out, "    noor_{fut_c} __f = {{0}};").unwrap();
    writeln!(out, "    __f.__state = 0;").unwrap();
    for p in &func.params {
        if let IrParam::Value { c_name, ty, .. } = p {
            writeln!(out, "    __f.{c_name} = {c_name};").unwrap();
            if type_needs_drop(*ty, program) {
                writeln!(out, "    __f.__init_{c_name} = 1;").unwrap();
            }
        }
    }
    for (_, fname) in &func.param_drop_flags {
        writeln!(out, "    __f.{fname} = 1;").unwrap();
    }
    writeln!(out, "    return __f;").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();

    let out_param = if info.out_ty == Type::Void {
        String::new()
    } else {
        format!(", {} *__out", c_type(info.out_ty, program))
    };
    writeln!(
        out,
        "NOOR_UNUSED static int noor_poll_{fut_c}(noor_{fut_c} *__f{out_param}) {{"
    )
    .unwrap();
    writeln!(out, "    switch (__f->__state) {{").unwrap();
    writeln!(out, "        case 0: break;").unwrap();
    for (k, _) in &info.awaits {
        writeln!(out, "        case {k}: goto __noor_await_{k};").unwrap();
    }
    writeln!(out, "        default: return 1;").unwrap();
    writeln!(out, "    }}").unwrap();

    let mut emitter = PollEmitter {
        info: &info,
        program,
        await_counter: 0,
        temp_counter: 0,
    };
    emitter.emit_stmts(out, &func.body, 1);

    writeln!(out, "    __f->__state = -1;").unwrap();
    writeln!(out, "    return 1;").unwrap();
    writeln!(out, "}}").unwrap();
}
