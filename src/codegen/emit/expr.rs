use super::*;

pub(in crate::codegen) fn emit_safe_unary(op: UnaryOp, inner_ty: Type, inner_c: &str) -> String {
    match op {
        UnaryOp::Not => format!("(!{inner_c})"),
        UnaryOp::Neg => match inner_ty {
            Type::Int => format!("((long long)(0ULL - (unsigned long long)({inner_c})))"),
            Type::Int32 => format!("((int)(0U - (unsigned int)({inner_c})))"),
            Type::Int16 => format!("((short)(0U - (unsigned int)(unsigned short)({inner_c})))"),
            Type::Int8 => format!("((signed char)(0U - (unsigned int)(unsigned char)({inner_c})))"),
            _ => format!("(-{inner_c})"),
        },
        UnaryOp::BitNot => match inner_ty {
            Type::Int => format!("((long long)(~(unsigned long long)({inner_c})))"),
            Type::Int32 => format!("((int)(~(unsigned int)({inner_c})))"),
            Type::Int16 => format!("((short)(~(unsigned int)(unsigned short)({inner_c})))"),
            Type::Int8 => format!("((signed char)(~(unsigned int)(unsigned char)({inner_c})))"),
            Type::UInt64 => format!("(~(unsigned long long)({inner_c}))"),
            Type::UInt32 => format!("(~(unsigned int)({inner_c}))"),
            Type::UInt16 => format!("((unsigned short)(~(unsigned int)({inner_c})))"),
            Type::UInt8 => format!("((unsigned char)(~(unsigned int)({inner_c})))"),
            _ => unreachable!(),
        },
    }
}

pub(in crate::codegen) fn emit_safe_cast(inner_ty: Type, target_ty: Type, inner_c: &str, program: &IrProgram) -> String {
    if inner_ty.is_float() && target_ty.is_int() {
        let fn_name = match target_ty {
            Type::Int => "noor_f64_to_i64",
            Type::Int32 => "noor_f64_to_i32",
            Type::Int16 => "noor_f64_to_i16",
            Type::Int8 => "noor_f64_to_i8",
            Type::UInt64 => "noor_f64_to_u64",
            Type::UInt32 => "noor_f64_to_u32",
            Type::UInt16 => "noor_f64_to_u16",
            Type::UInt8 => "noor_f64_to_u8",
            _ => unreachable!(),
        };
        return format!("{fn_name}((double)({inner_c}))");
    }
    let ct = c_type(target_ty, program);
    format!("(({ct})({inner_c}))")
}

fn parse_literal_shift(raw: &str, bit_width: u32) -> Option<u32> {
    let mut s = raw.trim();
    loop {
        let unwrapped = strip_outer_parens(s).trim();
        if unwrapped.len() < s.len() {
            s = unwrapped;
            continue;
        }
        // Unwrap a single leading standard C integer cast prefix like `(int)` or `(unsigned int)`.
        if let Some(rest) = s.strip_prefix('(')
            && let Some(close) = rest.find(')')
        {
            let cast_ty = rest[..close].trim();
            if matches!(
                cast_ty,
                "signed char"
                    | "unsigned char"
                    | "short"
                    | "unsigned short"
                    | "int"
                    | "unsigned int"
                    | "long"
                    | "unsigned long"
                    | "long long"
                    | "unsigned long long"
            ) {
                s = rest[close + 1..].trim();
                continue;
            }
        }
        break;
    }
    let digits = s
        .strip_suffix("ULL")
        .or_else(|| s.strip_suffix("LL"))
        .or_else(|| s.strip_suffix("UL"))
        .or_else(|| s.strip_suffix('U'))
        .or_else(|| s.strip_suffix('L'))
        .unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let val = digits.parse::<u32>().ok()?;
    if val < bit_width { Some(val) } else { None }
}

fn int_bit_width_for_shift(ty: Type) -> Option<u32> {
    match ty {
        Type::Int | Type::UInt64 => Some(64),
        Type::Int32 | Type::UInt32 => Some(32),
        Type::Int16 | Type::UInt16 => Some(16),
        Type::Int8 | Type::UInt8 => Some(8),
        _ => None,
    }
}

pub(in crate::codegen) fn emit_safe_binary(op: BinaryOp, left_ty: Type, l_c: &str, r_c: &str) -> String {
    match op {
        BinaryOp::Div if left_ty.is_int() => match left_ty {
            Type::Int => format!("noor_sdiv_i64({l_c}, {r_c})"),
            Type::Int32 => format!("noor_sdiv_i32({l_c}, {r_c})"),
            Type::Int16 => format!("noor_sdiv_i16({l_c}, {r_c})"),
            Type::Int8 => format!("noor_sdiv_i8({l_c}, {r_c})"),
            Type::UInt64 => format!("noor_udiv_u64({l_c}, {r_c})"),
            Type::UInt32 => format!("((unsigned int)noor_udiv_u64({l_c}, {r_c}))"),
            Type::UInt16 => format!("((unsigned short)noor_udiv_u64({l_c}, {r_c}))"),
            Type::UInt8 => format!("((unsigned char)noor_udiv_u64({l_c}, {r_c}))"),
            _ => unreachable!(),
        },
        BinaryOp::Mod if left_ty.is_int() => match left_ty {
            Type::Int => format!("noor_smod_i64({l_c}, {r_c})"),
            Type::Int32 => format!("noor_smod_i32({l_c}, {r_c})"),
            Type::Int16 => format!("noor_smod_i16({l_c}, {r_c})"),
            Type::Int8 => format!("noor_smod_i8({l_c}, {r_c})"),
            Type::UInt64 => format!("noor_umod_u64({l_c}, {r_c})"),
            Type::UInt32 => format!("((unsigned int)noor_umod_u64({l_c}, {r_c}))"),
            Type::UInt16 => format!("((unsigned short)noor_umod_u64({l_c}, {r_c}))"),
            Type::UInt8 => format!("((unsigned char)noor_umod_u64({l_c}, {r_c}))"),
            _ => unreachable!(),
        },
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul if left_ty.is_signed_int() => {
            let op_c = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                _ => unreachable!(),
            };
            match left_ty {
                Type::Int => format!("((long long)((unsigned long long)({l_c}) {op_c} (unsigned long long)({r_c})))"),
                Type::Int32 => format!("((int)((unsigned int)({l_c}) {op_c} (unsigned int)({r_c})))"),
                Type::Int16 => format!("((short)((unsigned int)(unsigned short)({l_c}) {op_c} (unsigned int)(unsigned short)({r_c})))"),
                Type::Int8 => format!("((signed char)((unsigned int)(unsigned char)({l_c}) {op_c} (unsigned int)(unsigned char)({r_c})))"),
                _ => unreachable!(),
            }
        }
        BinaryOp::Shl => {
            if let Some(bw) = int_bit_width_for_shift(left_ty)
                && let Some(sh) = parse_literal_shift(r_c, bw)
            {
                return match left_ty {
                    Type::Int => format!("((long long)((unsigned long long)({l_c}) << {sh}U))"),
                    Type::Int32 => format!("((int)((unsigned int)({l_c}) << {sh}U))"),
                    Type::Int16 => format!("((short)((unsigned int)(unsigned short)({l_c}) << {sh}U))"),
                    Type::Int8 => format!("((signed char)((unsigned int)(unsigned char)({l_c}) << {sh}U))"),
                    Type::UInt64 => format!("((unsigned long long)({l_c}) << {sh}U)"),
                    Type::UInt32 => format!("((unsigned int)({l_c}) << {sh}U)"),
                    Type::UInt16 => format!("((unsigned short)((unsigned int)({l_c}) << {sh}U))"),
                    Type::UInt8 => format!("((unsigned char)((unsigned int)({l_c}) << {sh}U))"),
                    _ => unreachable!(),
                };
            }
            match left_ty {
                Type::Int => format!("noor_shl_i64({l_c}, {r_c})"),
                Type::Int32 => format!("noor_shl_i32({l_c}, {r_c})"),
                Type::Int16 => format!("noor_shl_i16({l_c}, {r_c})"),
                Type::Int8 => format!("noor_shl_i8({l_c}, {r_c})"),
                Type::UInt64 => format!("noor_shl_u64({l_c}, {r_c})"),
                Type::UInt32 => format!("noor_shl_u32({l_c}, {r_c})"),
                Type::UInt16 => format!("noor_shl_u16({l_c}, {r_c})"),
                Type::UInt8 => format!("noor_shl_u8({l_c}, {r_c})"),
                _ => unreachable!(),
            }
        }
        BinaryOp::Shr => {
            if let Some(bw) = int_bit_width_for_shift(left_ty)
                && let Some(sh) = parse_literal_shift(r_c, bw)
            {
                return match left_ty {
                    // Arithmetic (sign-extending) right shift matching noor_shr_i* semantics.
                    Type::Int => format!("((long long)({l_c}) >> {sh}U)"),
                    Type::Int32 => format!("((int)({l_c}) >> {sh}U)"),
                    Type::Int16 => format!("((short)((int)({l_c}) >> {sh}U))"),
                    Type::Int8 => format!("((signed char)((int)({l_c}) >> {sh}U))"),
                    Type::UInt64 => format!("((unsigned long long)({l_c}) >> {sh}U)"),
                    Type::UInt32 => format!("((unsigned int)({l_c}) >> {sh}U)"),
                    Type::UInt16 => format!("((unsigned short)((unsigned int)({l_c}) >> {sh}U))"),
                    Type::UInt8 => format!("((unsigned char)((unsigned int)({l_c}) >> {sh}U))"),
                    _ => unreachable!(),
                };
            }
            match left_ty {
                Type::Int => format!("noor_shr_i64({l_c}, {r_c})"),
                Type::Int32 => format!("noor_shr_i32({l_c}, {r_c})"),
                Type::Int16 => format!("noor_shr_i16({l_c}, {r_c})"),
                Type::Int8 => format!("noor_shr_i8({l_c}, {r_c})"),
                Type::UInt64 => format!("noor_shr_u64({l_c}, {r_c})"),
                Type::UInt32 => format!("noor_shr_u32({l_c}, {r_c})"),
                Type::UInt16 => format!("noor_shr_u16({l_c}, {r_c})"),
                Type::UInt8 => format!("noor_shr_u8({l_c}, {r_c})"),
                _ => unreachable!(),
            }
        }
        BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
            let op_c = match op {
                BinaryOp::BitAnd => "&",
                BinaryOp::BitOr => "|",
                BinaryOp::BitXor => "^",
                _ => unreachable!(),
            };
            match left_ty {
                Type::Int => format!("((long long)((unsigned long long)({l_c}) {op_c} (unsigned long long)({r_c})))"),
                Type::Int32 => format!("((int)((unsigned int)({l_c}) {op_c} (unsigned int)({r_c})))"),
                Type::Int16 => format!("((short)((unsigned int)(unsigned short)({l_c}) {op_c} (unsigned int)(unsigned short)({r_c})))"),
                Type::Int8 => format!("((signed char)((unsigned int)(unsigned char)({l_c}) {op_c} (unsigned int)(unsigned char)({r_c})))"),
                Type::UInt64 => format!("((unsigned long long)({l_c}) {op_c} (unsigned long long)({r_c}))"),
                Type::UInt32 => format!("((unsigned int)({l_c}) {op_c} (unsigned int)({r_c}))"),
                Type::UInt16 => format!("((unsigned short)((unsigned int)({l_c}) {op_c} (unsigned int)({r_c})))"),
                Type::UInt8 => format!("((unsigned char)((unsigned int)({l_c}) {op_c} (unsigned int)({r_c})))"),
                _ => unreachable!(),
            }
        }
        _ => {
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
                BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Shl | BinaryOp::Shr => unreachable!(),
            };
            format!("({l_c} {op_c} {r_c})")
        }
    }
}

pub(in crate::codegen) fn emit_lvalue(expr: &IrExpr, program: &IrProgram) -> String {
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
            let idx_c = emit_expr(index, program);
            if let IrExprKind::Var {
                c_name,
                is_mut_param,
            } = &base.kind
            {
                if let Some(fast_ptr) = super::opt::fast_list_ptr(c_name) {
                    return format!("({fast_ptr}[{idx_c}])");
                }
                if *is_mut_param && super::opt::is_cached_slice(c_name) {
                    return format!("(*noor_slice_at_{lc}({c_name}__data, {c_name}__len, {idx_c}))");
                }
            }
            let ptr_c = emit_place_or_temp_addr(base, program);
            format!("(*noor_list_at_{lc}({ptr_c}, {idx_c}))")
        }
        _ => unreachable!("typecheck guarantees assignment/mut target is a place expression"),
    }
}

pub(in crate::codegen) fn emit_place_addr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Var {
            c_name,
            is_mut_param: true,
        } => c_name.clone(),
        IrExprKind::Index { base, index } => {
            let lc = container_c_name(base, program);
            let idx_c = emit_expr(index, program);
            if let IrExprKind::Var {
                c_name,
                is_mut_param,
            } = &base.kind
            {
                if let Some(fast_ptr) = super::opt::fast_list_ptr(c_name) {
                    return format!("(&{fast_ptr}[{idx_c}])");
                }
                if *is_mut_param && super::opt::is_cached_slice(c_name) {
                    return format!("noor_slice_at_{lc}({c_name}__data, {c_name}__len, {idx_c})");
                }
            }
            let ptr_c = emit_place_or_temp_addr(base, program);
            format!("noor_list_at_{lc}({ptr_c}, {idx_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let pc = container_c_name(pool, program);
            let ptr_c = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_ptr_{pc}({ptr_c}, {h_c})")
        }
        _ => format!("&{}", emit_lvalue(expr, program)),
    }
}

pub(in crate::codegen) fn emit_place_or_temp_addr(expr: &IrExpr, program: &IrProgram) -> String {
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

pub(in crate::codegen) fn emit_c_string_literal(s: &str) -> String {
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
                emit!(out, "\\x{other:02x}");
            }
        }
    }
    out.push('"');
    out
}

fn container_c_name<'a>(expr: &IrExpr, program: &'a IrProgram) -> &'a str {
    match expr.ty {
        Type::List(id) => &program.lists[id.0].c_name,
        Type::Map(id) => &program.maps[id.0].c_name,
        Type::Pool(id) => &program.pools[id.0].c_name,
        Type::Shared(id) => &program.shares[id.0].c_name,
        Type::Weak(id) => &program.weaks[id.0].c_name,
        Type::Channel(id) => &program.channels[id.0].c_name,
        Type::Mutex(id) => &program.mutexes[id.0].c_name,
        Type::RwLock(id) => &program.rwlocks[id.0].c_name,
        Type::ArenaRef(id) => &program.arena_refs[id.0].c_name,
        Type::Thread(id) => &program.threads[id.0].c_name,
        _ => unreachable!("expected container/handle type"),
    }
}

pub(in crate::codegen) fn emit_expr(expr: &IrExpr, program: &IrProgram) -> String {
    match &expr.kind {
        IrExprKind::Int(n) => match expr.ty {
            Type::UInt64 => format!("{}ULL", *n as u64),
            Type::UInt32 => format!("((unsigned int){}ULL)", *n as u64),
            Type::UInt16 => format!("((unsigned short){}ULL)", *n as u64),
            Type::UInt8 => format!("((unsigned char){}ULL)", *n as u64),
            Type::Int32 => format!("((int){n}LL)"),
            Type::Int16 => format!("((short){n}LL)"),
            Type::Int8 => format!("((signed char){n}LL)"),
            _ => {
                if *n == i64::MIN {
                    "(-9223372036854775807LL - 1LL)".to_string()
                } else {
                    format!("{n}LL")
                }
            }
        },
        IrExprKind::Float(f) => match expr.ty {
            Type::Float32 => format!("((float){f:?})"),
            _ => format!("{f:?}"),
        },
        IrExprKind::Bool(true) => "1".to_string(),
        IrExprKind::Bool(false) => "0".to_string(),
        IrExprKind::StringLit(s) => {
            let escaped = emit_c_string_literal(s);
            let len = s.len();
            format!("noor_str_from_bytes({escaped}, {len}ULL)")
        }
        IrExprKind::ZeroInit => match expr.ty {
            Type::Int | Type::Int32 | Type::Int16 | Type::Int8
            | Type::UInt64 | Type::UInt32 | Type::UInt16 | Type::UInt8
            | Type::Float | Type::Float32 | Type::Bool => "0".to_string(),
            Type::Ptr => "NULL".to_string(),
            ty => format!("(({}){{0}})", c_type(ty, program)),
        },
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
        IrExprKind::ListWithCapacity { list_id, cap } => {
            let lc = &program.lists[list_id.0].c_name;
            let cap_c = emit_expr(cap, program);
            format!("noor_list_with_capacity_{lc}({cap_c})")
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
        IrExprKind::BuiltinCall { op, args } => emit_builtin_call(*op, args, expr.ty, program),
        IrExprKind::ListLen { expr: inner } => {
            if let IrExprKind::Var {
                c_name,
                is_mut_param: true,
            } = &inner.kind
                && super::opt::is_cached_slice(c_name)
            {
                return format!("{c_name}__len");
            }
            let inner_c = emit_expr(inner, program);
            format!("({inner_c}).len")
        }
        IrExprKind::ListPush { list, item } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            let item_c = emit_expr(item, program);
            format!("noor_list_push_{lc}({ptr}, {item_c})")
        }
        IrExprKind::ListPop { list, .. } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            format!("noor_list_pop_{lc}({ptr})")
        }
        IrExprKind::ListReserve { list, additional } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            let add_c = emit_expr(additional, program);
            format!("noor_list_reserve_{lc}({ptr}, {add_c})")
        }
        IrExprKind::ListClear { list } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            format!("noor_list_clear_{lc}({ptr})")
        }
        IrExprKind::ListTruncate { list, new_len } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            let len_c = emit_expr(new_len, program);
            format!("noor_list_truncate_{lc}({ptr}, {len_c})")
        }
        IrExprKind::ListSwap { list, i, j } => {
            let lc = container_c_name(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            if let IrExprKind::Var {
                c_name,
                is_mut_param: true,
            } = &list.kind
                && super::opt::is_cached_slice(c_name)
            {
                return format!("noor_slice_swap_{lc}({c_name}__data, {c_name}__len, {i_c}, {j_c})");
            }
            let ptr = emit_place_addr(list, program);
            format!("noor_list_swap_{lc}({ptr}, {i_c}, {j_c})")
        }
        IrExprKind::ListWithPairMut {
            list,
            i,
            j,
            callback,
            ..
        } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            let i_c = emit_expr(i, program);
            let j_c = emit_expr(j, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_list_with_pair_mut_{lc}({ptr}, {i_c}, {j_c}, {cb_c})")
        }
        IrExprKind::ListWithSplitMut {
            list,
            mid,
            callback,
            ..
        } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_addr(list, program);
            let mid_c = emit_expr(mid, program);
            let cb_c = emit_call_arg_c(callback, program);
            let is_view = matches!(
                callback.as_ref(),
                IrCallArg::CallbackLiteral { cb_id, .. } if super::opt::is_split_view_cb(*cb_id)
            );
            let helper = if is_view {
                "noor_list_with_split_mut_view"
            } else {
                "noor_list_with_split_mut"
            };
            format!("{helper}_{lc}({ptr}, {mid_c}, {cb_c})")
        }
        IrExprKind::ArenaAlloc {
            arena,
            ref_id,
            val,
            ..
        } => {
            let rc = &program.arena_refs[ref_id.0].c_name;
            let a_c = emit_expr(arena, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_alloc_{rc}({a_c}, {val_c})")
        }
        IrExprKind::ArenaGet { arena, r, .. } => {
            let rc = container_c_name(r, program);
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            format!("(*noor_arena_ptr_{rc}({a_c}, {r_c}))")
        }
        IrExprKind::ArenaSet { arena, r, val, .. } => {
            let rc = container_c_name(r, program);
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_set_{rc}({a_c}, {r_c}, {val_c})")
        }
        IrExprKind::ArenaWithMut {
            arena, r, callback, ..
        } => {
            let rc = container_c_name(r, program);
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_arena_with_mut_{rc}({a_c}, {r_c}, {cb_c})")
        }
        IrExprKind::MapNew { map_id } => {
            let mc = &program.maps[map_id.0].c_name;
            format!("noor_map_new_{mc}()")
        }
        IrExprKind::MapKeys { map, map_id, .. } => {
            let ptr = emit_place_or_temp_addr(map, program);
            let mc = &program.maps[map_id.0].c_name;
            format!("noor_{mc}_keys({ptr})")
        }
        IrExprKind::MapLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::MapContains { map, key } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_contains_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapInsert { map, key, val } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let val_c = emit_expr(val, program);
            format!("noor_map_insert_{mc}({ptr}, {key_c}, {val_c})")
        }
        IrExprKind::MapRemove { map, key, .. } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_remove_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapWith { map, key, callback } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapWithMut { map, key, callback } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_mut_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapUpsert {
            map,
            key,
            default_val,
            callback,
        } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let def_c = emit_expr(default_val, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_upsert_{mc}({ptr}, {key_c}, {def_c}, {cb_c})")
        }
        IrExprKind::PoolNew { pool_id } => {
            let pc = &program.pools[pool_id.0].c_name;
            format!("noor_pool_new_{pc}()")
        }
        IrExprKind::PoolLen { expr } => {
            format!("({}).len", emit_expr(expr, program))
        }
        IrExprKind::PoolInsert { pool, val, .. } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_addr(pool, program);
            let val_c = emit_expr(val, program);
            format!("noor_pool_insert_{pc}({ptr}, {val_c})")
        }
        IrExprKind::PoolContains { pool, handle } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_contains_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolRemove { pool, handle, .. } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_remove_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("(*noor_pool_ptr_{pc}({ptr}, {h_c}))")
        }
        IrExprKind::PoolTryGet { pool, handle, .. } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_try_get_{pc}({ptr}, {h_c})")
        }
        IrExprKind::ListTryGet { list, index, .. } => {
            let lc = container_c_name(list, program);
            let ptr = emit_place_or_temp_addr(list, program);
            let idx_c = emit_expr(index, program);
            format!("noor_list_try_get_{lc}({ptr}, {idx_c})")
        }
        IrExprKind::MapTryGet { map, key, .. } => {
            let mc = container_c_name(map, program);
            let ptr = emit_place_or_temp_addr(map, program);
            let k_c = emit_expr(key, program);
            format!("noor_map_try_get_{mc}({ptr}, {k_c})")
        }
        IrExprKind::PoolWith {
            pool,
            handle,
            callback,
        } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithMut {
            pool,
            handle,
            callback,
        } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_mut_{pc}({ptr}, {h_c}, {cb_c})")
        }
        IrExprKind::PoolWithPairMut {
            pool,
            h1,
            h2,
            callback,
        } => {
            let pc = container_c_name(pool, program);
            let ptr = emit_place_addr(pool, program);
            let h1_c = emit_expr(h1, program);
            let h2_c = emit_expr(h2, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_pool_with_pair_mut_{pc}({ptr}, {h1_c}, {h2_c}, {cb_c})")
        }
        IrExprKind::SharedNew { shared_id, val } => {
            let sc = &program.shares[shared_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_shared_new_{sc}({val_c})")
        }
        IrExprKind::SharedWith { shared, callback } => {
            let sc = container_c_name(shared, program);
            let s_c = emit_expr(shared, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_shared_with_{sc}({s_c}, {cb_c})")
        }
        IrExprKind::SharedGet { expr } => {
            let sc = container_c_name(expr, program);
            let s_c = emit_expr(expr, program);
            format!("noor_shared_get_{sc}({s_c})")
        }
        IrExprKind::SharedDowngrade { expr, .. } => {
            let sc = container_c_name(expr, program);
            let s_c = emit_expr(expr, program);
            format!("noor_shared_downgrade_{sc}({s_c})")
        }
        IrExprKind::SharedStrongCount { expr } => {
            let sc = container_c_name(expr, program);
            let s_c = emit_expr(expr, program);
            format!("noor_shared_strong_count_{sc}({s_c})")
        }
        IrExprKind::SharedWeakCount { expr } => {
            let sc = container_c_name(expr, program);
            let s_c = emit_expr(expr, program);
            format!("noor_shared_weak_count_{sc}({s_c})")
        }
        IrExprKind::WeakUpgrade { weak, .. } => {
            let wc = container_c_name(weak, program);
            let w_c = emit_expr(weak, program);
            format!("noor_weak_upgrade_{wc}({w_c})")
        }
        IrExprKind::WeakStrongCount { expr } => {
            let wc = container_c_name(expr, program);
            let w_c = emit_expr(expr, program);
            format!("noor_weak_strong_count_{wc}({w_c})")
        }
        IrExprKind::WeakWeakCount { expr } => {
            let wc = container_c_name(expr, program);
            let w_c = emit_expr(expr, program);
            format!("noor_weak_weak_count_{wc}({w_c})")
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
            if niche_option_kind(e).is_some() {
                if v.name == "Some" {
                    let val_c = emit_expr(&fields[0], program);
                    emit_option_some_c(*enum_id, &val_c, program)
                } else {
                    emit_option_none_c(*enum_id, program)
                }
            } else if fields.is_empty() {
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
            emit_safe_unary(*op, inner.ty, &inner_c)
        }
        IrExprKind::Cast {
            expr: inner,
            target_ty,
        } => {
            let inner_c = emit_expr(inner, program);
            emit_safe_cast(inner.ty, *target_ty, &inner_c, program)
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
            if left.ty == Type::Span {
                let eq_call = format!(
                    "noor_span_eq({}, {})",
                    emit_expr(left, program),
                    emit_expr(right, program)
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::ArenaRef(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ra = {l_c}; __typeof__({r_c}) __rb = {r_c}; (__ra.gen == __rb.gen && __ra.chunk == __rb.chunk && __ra.off == __rb.off); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            if matches!(left.ty, Type::Handle(_)) {
                let l_c = emit_expr(left, program);
                let r_c = emit_expr(right, program);
                let eq_call = format!(
                    "(__extension__ ({{ __typeof__({l_c}) __ha = {l_c}; __typeof__({r_c}) __hb = {r_c}; (__ha.idx == __hb.idx && __ha.gen == __hb.gen); }}))"
                );
                return match op {
                    BinaryOp::Eq => eq_call,
                    BinaryOp::Neq => format!("(!{eq_call})"),
                    _ => unreachable!(),
                };
            }
            let left_c = emit_expr(left, program);
            let right_c = emit_expr(right, program);
            emit_safe_binary(*op, left.ty, &left_c, &right_c)
        }
        IrExprKind::Call { c_callee, args } => {
            let args_c = args
                .iter()
                .enumerate()
                .map(|(idx, arg)| {
                    if super::opt::is_slice_abi_param(c_callee, idx)
                        && let IrCallArg::Value { expr: a_expr, .. } = arg
                    {
                        if let IrExprKind::Var {
                            c_name,
                            is_mut_param: true,
                        } = &a_expr.kind
                            && super::opt::is_cached_slice(c_name)
                        {
                            return format!("{c_name}__data, {c_name}__len");
                        }
                        let ptr = emit_place_or_temp_addr(a_expr, program);
                        return format!("({ptr})->data, ({ptr})->len");
                    }
                    emit_call_arg_c(arg, program)
                })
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
        IrExprKind::MutexNew { mutex_id, val } => {
            let mc = &program.mutexes[mutex_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_mutex_new_{mc}({val_c})")
        }
        IrExprKind::MutexLock { mutex, callback } => {
            let mc = container_c_name(mutex, program);
            let m_c = emit_expr(mutex, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_mutex_lock_{mc}({m_c}, {cb_c})")
        }
        IrExprKind::MutexGet { expr } => {
            let mc = container_c_name(expr, program);
            let m_c = emit_expr(expr, program);
            format!("noor_mutex_get_{mc}({m_c})")
        }
        IrExprKind::RwLockNew { rwlock_id, val } => {
            let rc = &program.rwlocks[rwlock_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_rwlock_new_{rc}({val_c})")
        }
        IrExprKind::RwLockRead { rwlock, callback } => {
            let rc = container_c_name(rwlock, program);
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_read_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockWrite { rwlock, callback } => {
            let rc = container_c_name(rwlock, program);
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_write_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockGet { expr } => {
            let rc = container_c_name(expr, program);
            let rw_c = emit_expr(expr, program);
            format!("noor_rwlock_get_{rc}({rw_c})")
        }
        IrExprKind::SpawnThread {
            lifted_id,
            captures,
            ..
        } => {
            let args_c = captures
                .iter()
                .map(|c| emit_expr(&c.value, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("noor_spawn_helper_{lifted_id}({args_c})")
        }
        IrExprKind::ThreadJoin { thread } => {
            let tc = container_c_name(thread, program);
            let t_c = emit_expr(thread, program);
            format!("noor_thread_join_{tc}({t_c})")
        }
        IrExprKind::ChannelNew { channel_id } => {
            let cc = &program.channels[channel_id.0].c_name;
            format!("noor_chan_new_{cc}(0LL)")
        }
        IrExprKind::ChannelBounded { channel_id, cap } => {
            let cc = &program.channels[channel_id.0].c_name;
            let cap_c = emit_expr(cap, program);
            format!("noor_chan_new_{cc}({cap_c})")
        }
        IrExprKind::ChannelSender { channel, .. } => {
            let cc = container_c_name(channel, program);
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_sender_{cc}({ch_c})")
        }
        IrExprKind::ChannelReceiver { channel, .. } => {
            let cc = container_c_name(channel, program);
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_receiver_{cc}({ch_c})")
        }
        IrExprKind::ChannelSend { channel, val } => {
            let cc = container_c_name(channel, program);
            let ch_c = emit_expr(channel, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({ch_c}).state, {val_c})")
        }
        IrExprKind::ChannelRecv {
            channel,
            non_blocking,
            ..
        } => {
            let cc = container_c_name(channel, program);
            let ch_c = emit_expr(channel, program);
            let func = if *non_blocking { "noor_chan_try_recv" } else { "noor_chan_recv" };
            format!("{func}_{cc}(({ch_c}).state)")
        }
        IrExprKind::ChannelClose { channel } => {
            let cc = container_c_name(channel, program);
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_close_{cc}(({ch_c}).state)")
        }
        IrExprKind::SenderSend { sender, val } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({tx_c}).state, {val_c})")
        }
        IrExprKind::SenderClose { sender } => {
            let Type::Sender(sid) = sender.ty else {
                unreachable!();
            };
            let cid = program.senders[sid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let tx_c = emit_expr(sender, program);
            format!("noor_chan_close_{cc}(({tx_c}).state)")
        }
        IrExprKind::ReceiverRecv {
            receiver,
            non_blocking,
            ..
        } => {
            let Type::Receiver(rid) = receiver.ty else {
                unreachable!();
            };
            let cid = program.receivers[rid.0].channel_id;
            let cc = &program.channels[cid.0].c_name;
            let rx_c = emit_expr(receiver, program);
            let func = if *non_blocking { "noor_chan_try_recv" } else { "noor_chan_recv" };
            format!("{func}_{cc}(({rx_c}).state)")
        }
        IrExprKind::Print { arg } | IrExprKind::Println { arg } => {
            let nl = if matches!(expr.kind, IrExprKind::Println { .. }) {
                "\\n"
            } else {
                ""
            };
            let arg_c = emit_expr(arg, program);
            match arg.ty {
                Type::Int => format!("printf(\"%lld{nl}\", {arg_c})"),
                Type::Int32 | Type::Int16 | Type::Int8 => {
                    format!("printf(\"%d{nl}\", (int)({arg_c}))")
                }
                Type::UInt64 => format!("printf(\"%llu{nl}\", {arg_c})"),
                Type::UInt32 | Type::UInt16 | Type::UInt8 => {
                    format!("printf(\"%u{nl}\", (unsigned int)({arg_c}))")
                }
                Type::Float | Type::Float32 => format!("printf(\"%g{nl}\", (double)({arg_c}))"),
                Type::Bool => format!("printf(\"%s{nl}\", ({arg_c}) ? \"true\" : \"false\")"),
                Type::String => {
                    let ptr = emit_place_or_temp_addr(arg, program);
                    format!(
                        "(__extension__ ({{ const noor_String *__ps = {ptr}; printf(\"%.*s{nl}\", (int)noor_str_len(__ps), noor_str_ptr(__ps)); }}))"
                    )
                }
                Type::Void
                | Type::Span
                | Type::Arena
                | Type::Ptr
                | Type::File
                | Type::AtomicInt
                | Type::AtomicBool
                | Type::Struct(_)
                | Type::Enum(_)
                | Type::List(_)
                | Type::Map(_)
                | Type::Pool(_)
                | Type::Handle(_)
                | Type::Shared(_)
                | Type::Weak(_)
                | Type::Mutex(_)
                | Type::RwLock(_)
                | Type::Thread(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
                | Type::Future(_)
                | Type::ArenaRef(_)
                | Type::DynTrait(_)
                | Type::BoxDynTrait(_)
                | Type::BoxClosure(_) => {
                    unreachable!("typecheck rejects unsupported types in println")
                }
            }
        }
        IrExprKind::Assert { cond, msg } => {
            let cond_c = emit_expr(cond, program);
            let msg_lit = emit_c_string_literal(msg);
            format!("(__extension__ ({{ if (NOOR_UNLIKELY(!({cond_c}))) noor_panic({msg_lit}); }}))")
        }
        IrExprKind::StringWithCstr { s, callback } => {
            let s_c = emit_expr(s, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_str_with_cstr({s_c}, {cb_c})")
        }
        IrExprKind::StringWithBytes { s, callback, .. } => {
            let s_addr = emit_place_or_temp_addr(s, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_str_with_bytes({s_addr}, {cb_c})")
        }
        IrExprKind::ExternCall {
            name,
            args,
            arg_abis,
            ret_abi,
        } => {
            let formatted_args: Vec<String> = args
                .iter()
                .zip(arg_abis.iter())
                .map(|(a, abi)| {
                    let ac = emit_expr(a, program);
                    match abi {
                        ExternAbiType::CInt => format!("(int)({ac})"),
                        ExternAbiType::CUsize => format!("(noor_usize)({ac})"),
                        ExternAbiType::CStr => format!("(const char *)({ac})"),
                        _ => ac,
                    }
                })
                .collect();
            let call = format!("{name}({})", formatted_args.join(", "));
            match ret_abi {
                ExternAbiType::CInt | ExternAbiType::CUsize => format!("((long long)({call}))"),
                ExternAbiType::CStr => format!("((void *)({call}))"),
                _ => call,
            }
        }
        IrExprKind::EnumVariantTagIs { expr, tag } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if let Some(niche) = niche_option_kind(e) {
                let zero = niche.zero_gen();
                if *tag == 0 {
                    format!("(({expr_c}).gen != {zero})")
                } else {
                    format!("(({expr_c}).gen == {zero})")
                }
            } else {
                let vname = &e.variants[*tag].name;
                format!("(({expr_c}).tag == noor_{}_Tag_{vname})", e.c_name)
            }
        }
        IrExprKind::EnumVariantField {
            expr,
            variant_idx,
            field_idx,
        } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if let Some(niche) = niche_option_kind(e) {
                let inner_c = c_type(niche.inner_ty(), program);
                let ec = &e.c_name;
                match niche {
                    NicheOptionKind::Handle(_) => format!(
                        "(__extension__ ({{ noor_{ec} __nh = ({expr_c}); ({inner_c}){{ .idx = __nh.idx, .gen = __nh.gen }}; }}))"
                    ),
                    NicheOptionKind::ArenaRef(_) => format!(
                        "(__extension__ ({{ noor_{ec} __nr = ({expr_c}); ({inner_c}){{ .gen = __nr.gen, .chunk = __nr.chunk, .off = __nr.off }}; }}))"
                    ),
                }
            } else {
                let vname = &e.variants[*variant_idx].name;
                format!("(({expr_c}).payload.v_{vname}.f{field_idx})")
            }
        }
        IrExprKind::Await { .. } => {
            unreachable!("`.await` is lowered inside async_emit")
        }
        IrExprKind::BlockOn { future, future_id } => {
            let fut_c = emit_expr(future, program);
            let fut = &program.futures[future_id.0];
            let fc = &fut.c_name;
            if fut.out_ty == Type::Void {
                format!(
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); __NoorReactorFrame __rf; __noor_reactor_enter(&__rf); while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf)) break; __noor_reactor_wait(); }} __noor_reactor_leave(&__rf); }}))"
                )
            } else {
                let out_c = c_type(fut.out_ty, program);
                format!(
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); {out_c} __bout = {{0}}; __NoorReactorFrame __rf; __noor_reactor_enter(&__rf); while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf, &__bout)) break; __noor_reactor_wait(); }} __noor_reactor_leave(&__rf); __bout; }}))"
                )
            }
        }
        IrExprKind::YieldNow { future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            format!("((noor_{fc}){{ .__state = 0 }})")
        }
        IrExprKind::SleepMs { ms, future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            let ms_c = emit_expr(ms, program);
            format!("((noor_{fc}){{ .__state = 0, .ms = ({ms_c}), .deadline_ms = 0LL }})")
        }
        IrExprKind::JoinFutures {
            f1,
            f2,
            future_id,
            ..
        } => {
            let fc = &program.futures[future_id.0].c_name;
            let f1_c = emit_expr(f1, program);
            let f2_c = emit_expr(f2, program);
            format!(
                "((noor_{fc}){{ .__state = 0, .d1 = 0, .d2 = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
            )
        }
        IrExprKind::SelectFutures {
            f1,
            f2,
            future_id,
            ..
        } => {
            let fc = &program.futures[future_id.0].c_name;
            let f1_c = emit_expr(f1, program);
            let f2_c = emit_expr(f2, program);
            format!(
                "((noor_{fc}){{ .__state = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
            )
        }
        IrExprKind::SpawnTask { future, future_id } => {
            let fc = &program.futures[future_id.0].c_name;
            let fut_c = emit_expr(future, program);
            format!("__noor_spawn_{fc}({fut_c})")
        }
        IrExprKind::DynCoerce {
            dyn_id,
            vtable_idx,
            expr,
        } => {
            if *vtable_idx == usize::MAX {
                emit_expr(expr, program)
            } else {
                let dyn_c = &program.dyn_traits[dyn_id.0].c_name;
                let vt_c = &program.vtables[*vtable_idx].c_name;
                let addr = emit_place_or_temp_addr(expr, program);
                format!("(({dyn_c}){{ .data = (void *)({addr}), .vtable = &{vt_c} }})")
            }
        }
        IrExprKind::BoxDynNew {
            vtable_idx, expr, ..
        } => {
            let vt_c = &program.vtables[*vtable_idx].c_name;
            let val_c = emit_expr(expr, program);
            format!("noor_box_new_{vt_c}({val_c})")
        }
        IrExprKind::DynMethodCall {
            dyn_id,
            method_idx,
            receiver,
            args,
        } => {
            let dt = &program.dyn_traits[dyn_id.0];
            let dyn_c = &dt.c_name;
            let mname = &dt.methods[*method_idx].name;
            let recv_c = emit_expr(receiver, program);
            let mut call_args = vec!["__d.data".to_string()];
            for a in args {
                call_args.push(emit_call_arg_c(a, program));
            }
            format!(
                "(__extension__ ({{ {dyn_c} __d = {recv_c}; __d.vtable->m_{mname}({}); }}))",
                call_args.join(", ")
            )
        }
        IrExprKind::ClosureNew {
            lifted_id,
            captures,
            ..
        } => {
            let args_c = captures
                .iter()
                .map(|c| emit_expr(&c.value, program))
                .collect::<Vec<_>>()
                .join(", ");
            format!("noor_clos_new_{lifted_id}({args_c})")
        }
        IrExprKind::ClosureCall {
            callee,
            closure_id,
            args,
        } => {
            let bc_c = &program.box_closures[closure_id.0].c_name;
            let cal_c = emit_expr(callee, program);
            let mut call_args = vec!["__cl.env".to_string()];
            for a in args {
                call_args.push(emit_call_arg_c(a, program));
            }
            format!(
                "(__extension__ ({{ {bc_c} __cl = {cal_c}; __cl.call_fn({}); }}))",
                call_args.join(", ")
            )
        }
    }
}

pub(in crate::codegen) fn emit_call_arg_c(arg: &IrCallArg, program: &IrProgram) -> String {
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

fn emit_builtin_call(op: BuiltinOp, args: &[IrExpr], ret_ty: Type, program: &IrProgram) -> String {
    let val = |i: usize| emit_expr(&args[i], program);
    let addr = |i: usize| emit_place_or_temp_addr(&args[i], program);
    let place = |i: usize| emit_place_addr(&args[i], program);
    let enum_c = || match ret_ty {
        Type::Enum(eid) => program.enums[eid.0].c_name.as_str(),
        _ => unreachable!("expected Enum return type for builtin {op:?}"),
    };
    let list_c = || match ret_ty {
        Type::List(lid) => program.lists[lid.0].c_name.as_str(),
        _ => unreachable!("expected List return type for builtin {op:?}"),
    };

    // Pure by-value C runtime functions: c_fn(val(0), val(1), ...)
    let simple_fn = match op {
        BuiltinOp::SpanNew => Some("noor_span_new"),
        BuiltinOp::StringConcat => Some("noor_str_concat"),
        BuiltinOp::ArenaNew => Some("noor_arena_new"),
        BuiltinOp::ArenaSlice => Some("noor_arena_slice"),
        BuiltinOp::ArenaBytesUsed => Some("noor_arena_bytes_used"),
        BuiltinOp::PtrOffset => Some("noor_ptr_offset"),
        BuiltinOp::PtrReadByte => Some("noor_ptr_read_byte"),
        BuiltinOp::PtrWriteByte => Some("noor_ptr_write_byte"),
        BuiltinOp::PtrReadInt => Some("noor_ptr_read_int"),
        BuiltinOp::PtrWriteInt => Some("noor_ptr_write_int"),
        BuiltinOp::PtrToString => Some("noor_ptr_to_string"),
        BuiltinOp::PtrToStringLen => Some("noor_ptr_to_string_len"),
        BuiltinOp::IntToString => Some("noor_int_to_string"),
        BuiltinOp::UIntToString => Some("noor_uint_to_string"),
        BuiltinOp::FloatToString => Some("noor_float_to_string"),
        BuiltinOp::BoolToString => Some("noor_bool_to_string"),
        BuiltinOp::StringFromByte => Some("noor_str_from_byte"),
        BuiltinOp::FileReadAll => Some("noor_file_read_all"),
        BuiltinOp::FileFlush => Some("noor_file_flush"),
        BuiltinOp::AtomicIntNew => Some("noor_atomic_int_new"),
        BuiltinOp::AtomicIntLoad => Some("noor_atomic_int_load"),
        BuiltinOp::AtomicIntStore => Some("noor_atomic_int_store"),
        BuiltinOp::AtomicIntSwap => Some("noor_atomic_int_swap"),
        BuiltinOp::AtomicIntFetchAdd => Some("noor_atomic_int_fetch_add"),
        BuiltinOp::AtomicIntFetchSub => Some("noor_atomic_int_fetch_sub"),
        BuiltinOp::AtomicIntCmpExch => Some("noor_atomic_int_cas"),
        BuiltinOp::AtomicBoolNew => Some("noor_atomic_bool_new"),
        BuiltinOp::AtomicBoolLoad => Some("noor_atomic_bool_load"),
        BuiltinOp::AtomicBoolStore => Some("noor_atomic_bool_store"),
        BuiltinOp::AtomicBoolSwap => Some("noor_atomic_bool_swap"),
        BuiltinOp::AtomicBoolCmpExch => Some("noor_atomic_bool_cas"),
        _ => None,
    };
    if let Some(c_fn) = simple_fn {
        let rendered: Vec<String> = args.iter().map(|a| emit_expr(a, program)).collect();
        return format!("{c_fn}({})", rendered.join(", "));
    }

    match op {
        BuiltinOp::SpanStart => format!("((long long)({}).start)", val(0)),
        BuiltinOp::SpanLen => format!("((long long)({}).len)", val(0)),
        BuiltinOp::PtrNull => "((void *)0)".to_string(),
        BuiltinOp::PtrIsNull => format!("(({}) == (void *)0)", val(0)),
        BuiltinOp::StringLen => format!("noor_str_len({})", addr(0)),
        BuiltinOp::StringTrim => format!("noor_str_trim({})", addr(0)),
        BuiltinOp::StringSlice => format!("noor_str_slice({}, {})", addr(0), val(1)),
        BuiltinOp::StringTrySlice => format!("noor_str_try_slice({}, {})", addr(0), val(1)),
        BuiltinOp::StringByteAt => {
            if let IrExprKind::Var {
                c_name,
                is_mut_param: false,
            } = &args[0].kind
                && let Some((p_var, l_var)) = opt::fast_string_view(c_name)
            {
                let idx_c = val(1);
                format!(
                    "(__extension__ ({{ long long __noor_bi = ({idx_c}); if (NOOR_UNLIKELY(__noor_bi < 0LL || __noor_bi >= {l_var})) noor_panic(\"String.byte_at index out of bounds\"); (long long){p_var}[__noor_bi]; }}))"
                )
            } else {
                format!("noor_str_byte_at({}, {})", addr(0), val(1))
            }
        }
        BuiltinOp::StringFindByte => {
            format!("noor_str_find_byte({}, {}, {})", addr(0), val(1), val(2))
        }
        BuiltinOp::StringFind => {
            format!("noor_str_find({}, {}, {})", addr(0), addr(1), val(2))
        }
        BuiltinOp::StringContains => format!("noor_str_contains({}, {})", addr(0), addr(1)),
        BuiltinOp::StringStartsWith => format!("noor_str_starts_with({}, {})", addr(0), addr(1)),
        BuiltinOp::StringCompare => format!("noor_str_compare({}, {})", addr(0), addr(1)),
        BuiltinOp::StringEndsWith => format!("noor_str_ends_with({}, {})", addr(0), addr(1)),
        BuiltinOp::StringSplit => format!("noor_str_split_{}({}, {})", list_c(), addr(0), addr(1)),
        BuiltinOp::StringFromBytes => {
            let lc = c_type(args[0].ty, program);
            let ptr = addr(0);
            format!(
                "(__extension__ ({{ const {lc} *__sb = {ptr}; __sb->len > 0LL ? noor_str_from_bytes((const char *)__sb->data, (unsigned long long)__sb->len) : noor_str_from_bytes(\"\", 0ULL); }}))"
            )
        }
        BuiltinOp::ArenaAllocStr => format!("noor_arena_alloc_str({}, {})", val(0), addr(1)),
        BuiltinOp::FileOpen => format!("noor_file_open_{}({}, {})", enum_c(), val(0), val(1)),
        BuiltinOp::FileReadLine => format!("noor_file_read_line_{}({})", enum_c(), place(0)),
        BuiltinOp::FileWriteStr => {
            format!("noor_file_write_str_{}({}, {})", enum_c(), place(0), val(1))
        }
        BuiltinOp::FileClose => format!("noor_drop_File({})", place(0)),
        BuiltinOp::ReadFile => format!("noor_read_file_{}({})", enum_c(), val(0)),
        BuiltinOp::WriteFile => format!("noor_write_file_{}({}, {})", enum_c(), val(0), val(1)),
        BuiltinOp::StdinReadLine => format!("noor_stdin_read_line_{}()", enum_c()),
        BuiltinOp::ProgramArgs => format!("noor_program_args_{}()", list_c()),
        _ => unreachable!("handled by simple_fn above"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_literal_shift_variants() {
        assert_eq!(parse_literal_shift("0LL", 64), Some(0));
        assert_eq!(parse_literal_shift("8LL", 64), Some(8));
        assert_eq!(parse_literal_shift("63ULL", 64), Some(63));
        assert_eq!(parse_literal_shift("64LL", 64), None);
        assert_eq!(parse_literal_shift("((int)(8LL))", 32), Some(8));
        assert_eq!(parse_literal_shift("((int)31LL)", 32), Some(31));
        assert_eq!(parse_literal_shift("((int)(32LL))", 32), None);
        assert_eq!(parse_literal_shift("(((unsigned int)((int)(7LL))))", 8), Some(7));
        assert_eq!(parse_literal_shift("((unsigned char)(8ULL))", 8), None);
        assert_eq!(parse_literal_shift("((int)(-1LL))", 32), None);
        assert_eq!(parse_literal_shift("((unsigned char)(257LL))", 64), None);
        assert_eq!(parse_literal_shift("noor_s", 64), None);
        assert_eq!(parse_literal_shift("((int)(noor_s))", 32), None);
        assert_eq!(parse_literal_shift("(int)(1LL) + 2LL", 32), None);
    }

    #[test]
    fn emit_safe_binary_folds_only_in_range_constant_shifts() {
        assert_eq!(
            emit_safe_binary(BinaryOp::Shr, Type::Int32, "x", "((int)(8LL))"),
            "((int)(x) >> 8U)"
        );
        assert_eq!(
            emit_safe_binary(BinaryOp::Shl, Type::Int, "x", "16LL"),
            "((long long)((unsigned long long)(x) << 16U))"
        );
        assert_eq!(
            emit_safe_binary(BinaryOp::Shr, Type::Int32, "x", "((int)(32LL))"),
            "noor_shr_i32(x, ((int)(32LL)))"
        );
        assert_eq!(
            emit_safe_binary(BinaryOp::Shr, Type::Int32, "x", "noor_s"),
            "noor_shr_i32(x, noor_s)"
        );
    }
}

