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
        BinaryOp::Shl => match left_ty {
            Type::Int => format!("noor_shl_i64({l_c}, {r_c})"),
            Type::Int32 => format!("noor_shl_i32({l_c}, {r_c})"),
            Type::Int16 => format!("noor_shl_i16({l_c}, {r_c})"),
            Type::Int8 => format!("noor_shl_i8({l_c}, {r_c})"),
            Type::UInt64 => format!("noor_shl_u64({l_c}, {r_c})"),
            Type::UInt32 => format!("noor_shl_u32({l_c}, {r_c})"),
            Type::UInt16 => format!("noor_shl_u16({l_c}, {r_c})"),
            Type::UInt8 => format!("noor_shl_u8({l_c}, {r_c})"),
            _ => unreachable!(),
        },
        BinaryOp::Shr => match left_ty {
            Type::Int => format!("noor_shr_i64({l_c}, {r_c})"),
            Type::Int32 => format!("noor_shr_i32({l_c}, {r_c})"),
            Type::Int16 => format!("noor_shr_i16({l_c}, {r_c})"),
            Type::Int8 => format!("noor_shr_i8({l_c}, {r_c})"),
            Type::UInt64 => format!("noor_shr_u64({l_c}, {r_c})"),
            Type::UInt32 => format!("noor_shr_u32({l_c}, {r_c})"),
            Type::UInt16 => format!("noor_shr_u16({l_c}, {r_c})"),
            Type::UInt8 => format!("noor_shr_u8({l_c}, {r_c})"),
            _ => unreachable!(),
        },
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
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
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
            let Type::List(lid) = base.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr_c = emit_place_or_temp_addr(base, program);
            let idx_c = emit_expr(index, program);
            format!("noor_list_at_{lc}({ptr_c}, {idx_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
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
                write!(out, "\\x{other:02x}").unwrap();
            }
        }
    }
    out.push('"');
    out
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
        IrExprKind::ListWithSplitMut {
            list,
            mid,
            callback,
            ..
        } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_addr(list, program);
            let mid_c = emit_expr(mid, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_list_with_split_mut_{lc}({ptr}, {mid_c}, {cb_c})")
        }
        IrExprKind::SpanNew { start, len } => {
            format!(
                "noor_span_new({}, {})",
                emit_expr(start, program),
                emit_expr(len, program)
            )
        }
        IrExprKind::SpanStart { expr } => {
            format!("((long long)({}).start)", emit_expr(expr, program))
        }
        IrExprKind::SpanLen { expr } => {
            format!("((long long)({}).len)", emit_expr(expr, program))
        }
        IrExprKind::StringSlice { s, span } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let sp_c = emit_expr(span, program);
            format!("noor_str_slice({ptr}, {sp_c})")
        }
        IrExprKind::StringTrySlice { s, span, .. } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let sp_c = emit_expr(span, program);
            format!("noor_str_try_slice({ptr}, {sp_c})")
        }
        IrExprKind::StringContains { s, arg } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let arg_ptr = emit_place_or_temp_addr(arg, program);
            format!("noor_str_contains({ptr}, {arg_ptr})")
        }
        IrExprKind::StringStartsWith { s, arg } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let arg_ptr = emit_place_or_temp_addr(arg, program);
            format!("noor_str_starts_with({ptr}, {arg_ptr})")
        }
        IrExprKind::StringCompare { s, arg } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let arg_ptr = emit_place_or_temp_addr(arg, program);
            format!("noor_str_compare({ptr}, {arg_ptr})")
        }
        IrExprKind::StringEndsWith { s, arg } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let arg_ptr = emit_place_or_temp_addr(arg, program);
            format!("noor_str_ends_with({ptr}, {arg_ptr})")
        }
        IrExprKind::StringTrim { s } => {
            let ptr = emit_place_or_temp_addr(s, program);
            format!("noor_str_trim({ptr})")
        }
        IrExprKind::StringSplit { s, arg, list_id } => {
            let ptr = emit_place_or_temp_addr(s, program);
            let arg_ptr = emit_place_or_temp_addr(arg, program);
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_str_split_{lc}({ptr}, {arg_ptr})")
        }
        IrExprKind::ArenaNew => "noor_arena_new()".to_string(),
        IrExprKind::ArenaAllocStr { arena, s } => {
            let a_c = emit_expr(arena, program);
            let ptr = emit_place_or_temp_addr(s, program);
            format!("noor_arena_alloc_str({a_c}, {ptr})")
        }
        IrExprKind::ArenaSlice { arena, span } => {
            let a_c = emit_expr(arena, program);
            let sp_c = emit_expr(span, program);
            format!("noor_arena_slice({a_c}, {sp_c})")
        }
        IrExprKind::ArenaBytesUsed { arena } => {
            format!("noor_arena_bytes_used({})", emit_expr(arena, program))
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
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            format!("(*noor_arena_ptr_{rc}({a_c}, {r_c}))")
        }
        IrExprKind::ArenaSet { arena, r, val, .. } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
            let a_c = emit_expr(arena, program);
            let r_c = emit_expr(r, program);
            let val_c = emit_expr(val, program);
            format!("noor_arena_set_{rc}({a_c}, {r_c}, {val_c})")
        }
        IrExprKind::ArenaWithMut {
            arena, r, callback, ..
        } => {
            let Type::ArenaRef(rid) = r.ty else {
                unreachable!();
            };
            let rc = &program.arena_refs[rid.0].c_name;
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
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_contains_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapInsert { map, key, val } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            let val_c = emit_expr(val, program);
            format!("noor_map_insert_{mc}({ptr}, {key_c}, {val_c})")
        }
        IrExprKind::MapRemove { map, key, .. } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_addr(map, program);
            let key_c = emit_expr(key, program);
            format!("noor_map_remove_{mc}({ptr}, {key_c})")
        }
        IrExprKind::MapWith { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let key_c = emit_expr(key, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_map_with_{mc}({ptr}, {key_c}, {cb_c})")
        }
        IrExprKind::MapWithMut { map, key, callback } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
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
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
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
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let val_c = emit_expr(val, program);
            format!("noor_pool_insert_{pc}({ptr}, {val_c})")
        }
        IrExprKind::PoolContains { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_contains_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolRemove { pool, handle, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_remove_{pc}({ptr}, {h_c})")
        }
        IrExprKind::PoolGet { pool, handle } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("(*noor_pool_ptr_{pc}({ptr}, {h_c}))")
        }
        IrExprKind::PoolTryGet { pool, handle, .. } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
            let ptr = emit_place_or_temp_addr(pool, program);
            let h_c = emit_expr(handle, program);
            format!("noor_pool_try_get_{pc}({ptr}, {h_c})")
        }
        IrExprKind::ListTryGet { list, index, .. } => {
            let Type::List(lid) = list.ty else {
                unreachable!();
            };
            let lc = &program.lists[lid.0].c_name;
            let ptr = emit_place_or_temp_addr(list, program);
            let idx_c = emit_expr(index, program);
            format!("noor_list_try_get_{lc}({ptr}, {idx_c})")
        }
        IrExprKind::MapTryGet { map, key, .. } => {
            let Type::Map(mid) = map.ty else {
                unreachable!();
            };
            let mc = &program.maps[mid.0].c_name;
            let ptr = emit_place_or_temp_addr(map, program);
            let k_c = emit_expr(key, program);
            format!("noor_map_try_get_{mc}({ptr}, {k_c})")
        }
        IrExprKind::PoolWith {
            pool,
            handle,
            callback,
        } => {
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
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
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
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
            let Type::Pool(pid) = pool.ty else {
                unreachable!();
            };
            let pc = &program.pools[pid.0].c_name;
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
            let Type::Shared(sid) = shared.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(shared, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_shared_with_{sc}({s_c}, {cb_c})")
        }
        IrExprKind::SharedGet { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_get_{sc}({s_c})")
        }
        IrExprKind::SharedDowngrade { expr, .. } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_downgrade_{sc}({s_c})")
        }
        IrExprKind::SharedStrongCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_strong_count_{sc}({s_c})")
        }
        IrExprKind::SharedWeakCount { expr } => {
            let Type::Shared(sid) = expr.ty else {
                unreachable!();
            };
            let sc = &program.shares[sid.0].c_name;
            let s_c = emit_expr(expr, program);
            format!("noor_shared_weak_count_{sc}({s_c})")
        }
        IrExprKind::WeakUpgrade { weak, .. } => {
            let Type::Weak(wid) = weak.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(weak, program);
            format!("noor_weak_upgrade_{wc}({w_c})")
        }
        IrExprKind::WeakStrongCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
            let w_c = emit_expr(expr, program);
            format!("noor_weak_strong_count_{wc}({w_c})")
        }
        IrExprKind::WeakWeakCount { expr } => {
            let Type::Weak(wid) = expr.ty else {
                unreachable!();
            };
            let wc = &program.weaks[wid.0].c_name;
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
            if is_handle_niche_option(e).is_some() {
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
        IrExprKind::MutexNew { mutex_id, val } => {
            let mc = &program.mutexes[mutex_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_mutex_new_{mc}({val_c})")
        }
        IrExprKind::MutexLock { mutex, callback } => {
            let Type::Mutex(mid) = mutex.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(mutex, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_mutex_lock_{mc}({m_c}, {cb_c})")
        }
        IrExprKind::MutexGet { expr } => {
            let Type::Mutex(mid) = expr.ty else {
                unreachable!();
            };
            let mc = &program.mutexes[mid.0].c_name;
            let m_c = emit_expr(expr, program);
            format!("noor_mutex_get_{mc}({m_c})")
        }
        IrExprKind::RwLockNew { rwlock_id, val } => {
            let rc = &program.rwlocks[rwlock_id.0].c_name;
            let val_c = emit_expr(val, program);
            format!("noor_rwlock_new_{rc}({val_c})")
        }
        IrExprKind::RwLockRead { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_read_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockWrite { rwlock, callback } => {
            let Type::RwLock(rid) = rwlock.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
            let rw_c = emit_expr(rwlock, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_rwlock_write_{rc}({rw_c}, {cb_c})")
        }
        IrExprKind::RwLockGet { expr } => {
            let Type::RwLock(rid) = expr.ty else {
                unreachable!();
            };
            let rc = &program.rwlocks[rid.0].c_name;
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
            let Type::Thread(tid) = thread.ty else {
                unreachable!();
            };
            let tc = &program.threads[tid.0].c_name;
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
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_sender_{cc}({ch_c})")
        }
        IrExprKind::ChannelReceiver { channel, .. } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            format!("noor_chan_receiver_{cc}({ch_c})")
        }
        IrExprKind::ChannelSend { channel, val } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            let val_c = emit_expr(val, program);
            format!("noor_chan_send_{cc}(({ch_c}).state, {val_c})")
        }
        IrExprKind::ChannelRecv {
            channel,
            non_blocking,
            ..
        } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
            let ch_c = emit_expr(channel, program);
            let func = if *non_blocking { "noor_chan_try_recv" } else { "noor_chan_recv" };
            format!("{func}_{cc}(({ch_c}).state)")
        }
        IrExprKind::ChannelClose { channel } => {
            let Type::Channel(cid) = channel.ty else {
                unreachable!();
            };
            let cc = &program.channels[cid.0].c_name;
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
                | Type::ArenaRef(_) => {
                    unreachable!("typecheck rejects unsupported types in println")
                }
            }
        }
        IrExprKind::Assert { cond, msg } => {
            let cond_c = emit_expr(cond, program);
            let msg_lit = emit_c_string_literal(msg);
            format!("(__extension__ ({{ if (NOOR_UNLIKELY(!({cond_c}))) noor_panic({msg_lit}); }}))")
        }
        IrExprKind::StringByteAt { s, index } => {
            let s_ptr = emit_place_or_temp_addr(s, program);
            let idx_c = emit_expr(index, program);
            format!("noor_str_byte_at({s_ptr}, {idx_c})")
        }
        IrExprKind::StringWithCstr { s, callback } => {
            let s_c = emit_expr(s, program);
            let cb_c = emit_call_arg_c(callback, program);
            format!("noor_str_with_cstr({s_c}, {cb_c})")
        }
        IrExprKind::PtrNull => "((void *)0)".to_string(),
        IrExprKind::PtrIsNull { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("(({p_c}) == (void *)0)")
        }
        IrExprKind::PtrOffset { ptr, bytes } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(bytes, program);
            format!("noor_ptr_offset({p_c}, {b_c})")
        }
        IrExprKind::PtrReadByte { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_byte({p_c})")
        }
        IrExprKind::PtrWriteByte { ptr, byte } => {
            let p_c = emit_expr(ptr, program);
            let b_c = emit_expr(byte, program);
            format!("noor_ptr_write_byte({p_c}, {b_c})")
        }
        IrExprKind::PtrReadInt { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_read_int({p_c})")
        }
        IrExprKind::PtrWriteInt { ptr, val } => {
            let p_c = emit_expr(ptr, program);
            let v_c = emit_expr(val, program);
            format!("noor_ptr_write_int({p_c}, {v_c})")
        }
        IrExprKind::PtrToString { ptr } => {
            let p_c = emit_expr(ptr, program);
            format!("noor_ptr_to_string({p_c})")
        }
        IrExprKind::PtrToStringLen { ptr, len } => {
            let p_c = emit_expr(ptr, program);
            let len_c = emit_expr(len, program);
            format!("noor_ptr_to_string_len({p_c}, {len_c})")
        }
        IrExprKind::IntToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_int_to_string({e_c})")
        }
        IrExprKind::UIntToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_uint_to_string({e_c})")
        }
        IrExprKind::FloatToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_float_to_string({e_c})")
        }
        IrExprKind::BoolToString { expr } => {
            let e_c = emit_expr(expr, program);
            format!("noor_bool_to_string({e_c})")
        }
        IrExprKind::StringFromByte { byte } => {
            let b_c = emit_expr(byte, program);
            format!("noor_str_from_byte({b_c})")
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
        IrExprKind::FileOpen {
            path,
            mode,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let m_c = emit_expr(mode, program);
            format!("noor_file_open_{ec}({p_c}, {m_c})")
        }
        IrExprKind::FileReadAll { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_read_all({f_c})")
        }
        IrExprKind::FileReadLine { file, option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            format!("noor_file_read_line_{ec}({f_ptr})")
        }
        IrExprKind::FileWriteStr {
            file,
            s,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let f_ptr = emit_place_addr(file, program);
            let s_c = emit_expr(s, program);
            format!("noor_file_write_str_{ec}({f_ptr}, {s_c})")
        }
        IrExprKind::FileFlush { file } => {
            let f_c = emit_expr(file, program);
            format!("noor_file_flush({f_c})")
        }
        IrExprKind::FileClose { file } => {
            let f_ptr = emit_place_addr(file, program);
            format!("noor_drop_File({f_ptr})")
        }
        IrExprKind::ReadFile { path, result_enum } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            format!("noor_read_file_{ec}({p_c})")
        }
        IrExprKind::WriteFile {
            path,
            contents,
            result_enum,
        } => {
            let ec = &program.enums[result_enum.0].c_name;
            let p_c = emit_expr(path, program);
            let c_c = emit_expr(contents, program);
            format!("noor_write_file_{ec}({p_c}, {c_c})")
        }
        IrExprKind::StdinReadLine { option_enum } => {
            let ec = &program.enums[option_enum.0].c_name;
            format!("noor_stdin_read_line_{ec}()")
        }
        IrExprKind::ProgramArgs { list_id } => {
            let lc = &program.lists[list_id.0].c_name;
            format!("noor_program_args_{lc}()")
        }
        IrExprKind::EnumVariantTagIs { expr, tag } => {
            let Type::Enum(eid) = expr.ty else {
                unreachable!();
            };
            let e = &program.enums[eid.0];
            let expr_c = emit_expr(expr, program);
            if is_handle_niche_option(e).is_some() {
                if *tag == 0 {
                    format!("(({expr_c}).gen != 0U)")
                } else {
                    format!("(({expr_c}).gen == 0U)")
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
            if let Some(handle_ty) = is_handle_niche_option(e) {
                let h_c_ty = c_type(handle_ty, program);
                let ec = &e.c_name;
                format!(
                    "(__extension__ ({{ noor_{ec} __nh = ({expr_c}); ({h_c_ty}){{ .idx = __nh.idx, .gen = __nh.gen }}; }}))"
                )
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
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); __noor_next_wake_ms = -1LL; while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf)) break; __noor_reactor_wait(); }} __noor_reactor_drain_tasks(); }}))"
                )
            } else {
                let out_c = c_type(fut.out_ty, program);
                format!(
                    "(__extension__ ({{ noor_{fc} __bf = ({fut_c}); {out_c} __bout; __noor_next_wake_ms = -1LL; while (1) {{ __noor_reactor_poll_tasks(); if (noor_poll_{fc}(&__bf, &__bout)) break; __noor_reactor_wait(); }} __noor_reactor_drain_tasks(); __bout; }}))"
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
        IrExprKind::AtomicIntNew { val } => {
            let v_c = emit_expr(val, program);
            format!("noor_atomic_int_new({v_c})")
        }
        IrExprKind::AtomicIntLoad { atom } => {
            let a_c = emit_expr(atom, program);
            format!("noor_atomic_int_load({a_c})")
        }
        IrExprKind::AtomicIntStore { atom, val } => {
            let a_c = emit_expr(atom, program);
            let v_c = emit_expr(val, program);
            format!("noor_atomic_int_store({a_c}, {v_c})")
        }
        IrExprKind::AtomicIntSwap { atom, val } => {
            let a_c = emit_expr(atom, program);
            let v_c = emit_expr(val, program);
            format!("noor_atomic_int_swap({a_c}, {v_c})")
        }
        IrExprKind::AtomicIntFetchAdd { atom, delta } => {
            let a_c = emit_expr(atom, program);
            let d_c = emit_expr(delta, program);
            format!("noor_atomic_int_fetch_add({a_c}, {d_c})")
        }
        IrExprKind::AtomicIntFetchSub { atom, delta } => {
            let a_c = emit_expr(atom, program);
            let d_c = emit_expr(delta, program);
            format!("noor_atomic_int_fetch_sub({a_c}, {d_c})")
        }
        IrExprKind::AtomicIntCmpExch {
            atom,
            expected,
            desired,
        } => {
            let a_c = emit_expr(atom, program);
            let e_c = emit_expr(expected, program);
            let d_c = emit_expr(desired, program);
            format!("noor_atomic_int_cas({a_c}, {e_c}, {d_c})")
        }
        IrExprKind::AtomicBoolNew { val } => {
            let v_c = emit_expr(val, program);
            format!("noor_atomic_bool_new({v_c})")
        }
        IrExprKind::AtomicBoolLoad { atom } => {
            let a_c = emit_expr(atom, program);
            format!("noor_atomic_bool_load({a_c})")
        }
        IrExprKind::AtomicBoolStore { atom, val } => {
            let a_c = emit_expr(atom, program);
            let v_c = emit_expr(val, program);
            format!("noor_atomic_bool_store({a_c}, {v_c})")
        }
        IrExprKind::AtomicBoolSwap { atom, val } => {
            let a_c = emit_expr(atom, program);
            let v_c = emit_expr(val, program);
            format!("noor_atomic_bool_swap({a_c}, {v_c})")
        }
        IrExprKind::AtomicBoolCmpExch {
            atom,
            expected,
            desired,
        } => {
            let a_c = emit_expr(atom, program);
            let e_c = emit_expr(expected, program);
            let d_c = emit_expr(desired, program);
            format!("noor_atomic_bool_cas({a_c}, {e_c}, {d_c})")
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
