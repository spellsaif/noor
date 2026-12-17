use std::collections::{HashMap, HashSet};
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
    ptr_vars: HashSet<String>,
    async_scopes: Vec<String>,
    async_scope_joins: usize,
    flags: Vec<String>,
    awaits: Vec<(usize, FutureId)>,
    for_loops: Vec<(usize, Type, bool)>,
}

fn collect_vars_in_stmts(
    stmts: &[IrStmt],
    vars: &mut Vec<(String, Type)>,
    var_set: &mut HashSet<String>,
    async_scopes: &mut Vec<String>,
    async_scope_joins: &mut usize,
    flags: &mut Vec<String>,
    flag_set: &mut HashSet<String>,
    awaits: &mut Vec<(usize, FutureId)>,
    for_loops: &mut Vec<(usize, Type, bool)>,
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
                collect_vars_in_stmts(drops, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
            }
            IrStmt::SetDropFlag { flag_name, .. } | IrStmt::DropIfFlag { flag_name, .. } => {
                if flag_set.insert(flag_name.clone()) {
                    flags.push(flag_name.clone());
                }
            }
            IrStmt::Scope(body) | IrStmt::SyncScope { body, .. } => {
                collect_vars_in_stmts(body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
            }
            IrStmt::AsyncScope { scope_var, body } => {
                async_scopes.push(scope_var.clone());
                collect_vars_in_stmts(body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
            }
            IrStmt::AsyncScopeJoin { .. } => {
                *async_scope_joins += 1;
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_awaits_in_expr(cond, awaits);
                collect_vars_in_stmts(then_body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
                if let Some(eb) = else_body {
                    collect_vars_in_stmts(eb, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
                }
            }
            IrStmt::While { cond, body } => {
                collect_awaits_in_expr(cond, awaits);
                collect_vars_in_stmts(body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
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
                collect_vars_in_stmts(body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
            }
            IrStmt::For {
                var_c_name,
                elem_ty,
                iter,
                drop_temp_iter,
                body,
                ..
            } => {
                collect_awaits_in_expr(iter, awaits);
                let lid = for_loops.len();
                for_loops.push((lid, iter.ty, *drop_temp_iter));
                if var_set.insert(var_c_name.clone()) {
                    vars.push((var_c_name.clone(), *elem_ty));
                }
                collect_vars_in_stmts(body, vars, var_set, async_scopes, async_scope_joins, flags, flag_set, awaits, for_loops);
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
                    collect_vars_in_stmts(
                        &arm.body,
                        vars,
                        var_set,
                        async_scopes,
                        async_scope_joins,
                        flags,
                        flag_set,
                        awaits,
                        for_loops,
                    );
                }
            }
            IrStmt::DropDirect { .. }
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::Line(_)
            | IrStmt::SyncScopeSpawn { .. }
            | IrStmt::SyncScopeJoin { .. }
            | IrStmt::AsyncScopeSpawn { .. } => {}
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
        IrExprKind::BlockOn { future, .. } | IrExprKind::SpawnTask { future, .. } => {
            collect_awaits_in_expr(future, awaits)
        }
        IrExprKind::SleepMs { ms, .. } => collect_awaits_in_expr(ms, awaits),
        IrExprKind::JoinFutures { f1, f2, .. } | IrExprKind::SelectFutures { f1, f2, .. } => {
            collect_awaits_in_expr(f1, awaits);
            collect_awaits_in_expr(f2, awaits);
        }
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Cast { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
        | IrExprKind::StringLen { expr: e }
        | IrExprKind::IntToString { expr: e }
        | IrExprKind::ListLen { expr: e }
        | IrExprKind::ListPop { list: e, .. }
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
    let mut ptr_vars = HashSet::new();
    let mut async_scopes = Vec::new();
    let mut async_scope_joins = 0usize;
    let mut flags = Vec::new();
    let mut flag_set = HashSet::new();
    let mut awaits = Vec::new();
    let mut for_loops = Vec::new();

    for p in &func.params {
        if let IrParam::Value { mode, c_name, ty, .. } = p {
            if var_set.insert(c_name.clone()) {
                vars.push((c_name.clone(), *ty));
            }
            if *mode == ParamMode::Mut {
                ptr_vars.insert(c_name.clone());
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
        &mut async_scopes,
        &mut async_scope_joins,
        &mut flags,
        &mut flag_set,
        &mut awaits,
        &mut for_loops,
    );

    AsyncFrameInfo {
        fut_c: fut.c_name.clone(),
        out_ty: fut.out_ty,
        vars,
        var_set,
        ptr_vars,
        async_scopes,
        async_scope_joins,
        flags,
        awaits,
        for_loops,
    }
}

fn emit_reactor_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <windows.h>
static long long __noor_now_ms(void) {
    return (long long)GetTickCount64();
}
static void __noor_sleep_ms(long long ms) {
    if (ms > 0) Sleep((DWORD)ms);
}
#else
#include <time.h>
#include <poll.h>
static long long __noor_now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000LL + (long long)(ts.tv_nsec / 1000000LL);
}
static void __noor_sleep_ms(long long ms) {
    if (ms > 0) {
        struct timespec req;
        req.tv_sec = ms / 1000LL;
        req.tv_nsec = (ms % 1000LL) * 1000000LL;
        nanosleep(&req, 0);
    }
}
#endif
#if defined(_MSC_VER)
#define NOOR_TLS __declspec(thread)
#elif defined(__TINYC__)
#define NOOR_TLS __thread
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#define NOOR_TLS _Thread_local
#else
#define NOOR_TLS __thread
#endif
NOOR_TLS static long long __noor_next_wake_ms = -1LL;
NOOR_TLS static int __noor_yielded = 0;
enum { __NOOR_MAX_WATCH_FDS = 256 };
typedef struct __NoorWatchFd { int fd; short events; } __NoorWatchFd;
NOOR_TLS static __NoorWatchFd __noor_watch_fds[__NOOR_MAX_WATCH_FDS];
NOOR_TLS static int __noor_watch_count = 0;

NOOR_UNUSED void noor_reactor_watch_fd(int fd, int write_mode) {
    if (fd < 0) return;
    short ev = write_mode ? POLLOUT : POLLIN;
    for (int i = 0; i < __noor_watch_count; i++) {
        if (__noor_watch_fds[i].fd == fd) {
            __noor_watch_fds[i].events |= ev;
            return;
        }
    }
    if (__noor_watch_count < __NOOR_MAX_WATCH_FDS) {
        __noor_watch_fds[__noor_watch_count].fd = fd;
        __noor_watch_fds[__noor_watch_count].events = ev;
        __noor_watch_count++;
    }
}

typedef struct __NoorTaskNode {
    void *frame;
    int (*poll)(void *);
    void (*drop)(void *);
    struct __NoorTaskNode *next;
} __NoorTaskNode;
NOOR_TLS static __NoorTaskNode *__noor_task_head = 0;
NOOR_TLS static __NoorTaskNode *__noor_task_tail = 0;

NOOR_UNUSED static void __noor_spawn_task(void *frame, int (*poll)(void *), void (*drop)(void *)) {
    __NoorTaskNode *node = (__NoorTaskNode *)malloc(sizeof(__NoorTaskNode));
    node->frame = frame;
    node->poll = poll;
    node->drop = drop;
    node->next = 0;
    if (__noor_task_tail) {
        __noor_task_tail->next = node;
    } else {
        __noor_task_head = node;
    }
    __noor_task_tail = node;
}

NOOR_UNUSED static void __noor_reactor_poll_tasks(void) {
    __NoorTaskNode *stop_at = __noor_task_tail;
    __NoorTaskNode *prev = 0;
    __NoorTaskNode *cur = __noor_task_head;
    while (cur) {
        __NoorTaskNode *next = cur->next;
        int reached_stop = (cur == stop_at);
        if (cur->poll(cur->frame)) {
            if (prev) prev->next = next;
            else __noor_task_head = next;
            if (__noor_task_tail == cur) __noor_task_tail = prev;
            cur->drop(cur->frame);
            free(cur->frame);
            free(cur);
        } else {
            prev = cur;
        }
        if (reached_stop) break;
        cur = next;
    }
}

NOOR_UNUSED static void __noor_reactor_drain_tasks(void) {
    __NoorTaskNode *cur = __noor_task_head;
    while (cur) {
        __NoorTaskNode *next = cur->next;
        cur->drop(cur->frame);
        free(cur->frame);
        free(cur);
        cur = next;
    }
    __noor_task_head = 0;
    __noor_task_tail = 0;
    __noor_watch_count = 0;
}

NOOR_UNUSED static inline void __noor_reactor_wait(void) {
    int timeout_ms = 0;
    int yielded = __noor_yielded;
    __noor_yielded = 0;
    if (yielded && __noor_watch_count == 0) {
        __noor_next_wake_ms = -1LL;
        return;
    }
    if (__noor_next_wake_ms >= 0LL) {
        long long now = __noor_now_ms();
        long long diff = __noor_next_wake_ms - now;
        timeout_ms = (diff <= 0) ? 0 : (diff > 1000000LL ? 1000000 : (int)diff);
        __noor_next_wake_ms = -1LL;
    } else if (__noor_watch_count > 0) {
        timeout_ms = 50;
    } else {
        return;
    }
    if (__noor_watch_count > 0) {
#ifdef _WIN32
        WSAPOLLFD pfds[__NOOR_MAX_WATCH_FDS];
        for (int i = 0; i < __noor_watch_count; i++) {
            pfds[i].fd = (SOCKET)__noor_watch_fds[i].fd;
            pfds[i].events = __noor_watch_fds[i].events;
            pfds[i].revents = 0;
        }
        WSAPoll(pfds, (ULONG)__noor_watch_count, timeout_ms);
#else
        struct pollfd pfds[__NOOR_MAX_WATCH_FDS];
        for (int i = 0; i < __noor_watch_count; i++) {
            pfds[i].fd = __noor_watch_fds[i].fd;
            pfds[i].events = __noor_watch_fds[i].events;
            pfds[i].revents = 0;
        }
        poll(pfds, (nfds_t)__noor_watch_count, timeout_ms);
#endif
        __noor_watch_count = 0;
    } else if (timeout_ms > 0) {
        __noor_sleep_ms((long long)timeout_ms);
    }
}

typedef struct {
    void *frame;
    int (*poll)(void *);
    void (*drop)(void *);
    int done;
} __NoorAsyncScopeItem;

typedef struct {
    __NoorAsyncScopeItem *items;
    size_t count;
    size_t cap;
    __NoorAsyncScopeItem inline_items[8];
} __NoorAsyncScope;

NOOR_UNUSED static inline void __noor_async_scope_init(__NoorAsyncScope *s) {
    s->items = s->inline_items;
    s->count = 0;
    s->cap = 8;
}

NOOR_UNUSED static inline void __noor_async_scope_push(
    __NoorAsyncScope *s,
    void *frame,
    int (*poll)(void *),
    void (*drop)(void *)
) {
    if (s->count == s->cap) {
        size_t new_cap = s->cap * 2;
        __NoorAsyncScopeItem *next = (__NoorAsyncScopeItem *)malloc(new_cap * sizeof(__NoorAsyncScopeItem));
        if (NOOR_UNLIKELY(!next)) abort();
        memcpy(next, s->items, s->count * sizeof(__NoorAsyncScopeItem));
        if (s->items != s->inline_items) free(s->items);
        s->items = next;
        s->cap = new_cap;
    }
    s->items[s->count].frame = frame;
    s->items[s->count].poll = poll;
    s->items[s->count].drop = drop;
    s->items[s->count].done = 0;
    s->count++;
}

NOOR_UNUSED static inline int __noor_async_scope_poll(__NoorAsyncScope *s) {
    int all_done = 1;
    for (size_t i = 0; i < s->count; i++) {
        if (s->items[i].done) continue;
        if (s->items[i].poll(s->items[i].frame)) {
            s->items[i].drop(s->items[i].frame);
            free(s->items[i].frame);
            s->items[i].frame = 0;
            s->items[i].done = 1;
        } else {
            all_done = 0;
        }
    }
    if (all_done) {
        if (s->items && s->items != s->inline_items) free(s->items);
        s->items = s->inline_items;
        s->count = 0;
        s->cap = 8;
    }
    return all_done;
}

NOOR_UNUSED static inline void __noor_async_scope_drop(__NoorAsyncScope *s) {
    for (size_t i = s->count; i > 0; i--) {
        size_t idx = i - 1;
        if (!s->items[idx].done && s->items[idx].frame) {
            s->items[idx].drop(s->items[idx].frame);
            free(s->items[idx].frame);
            s->items[idx].frame = 0;
            s->items[idx].done = 1;
        }
    }
    if (s->items && s->items != s->inline_items) free(s->items);
    s->items = 0;
    s->count = 0;
    s->cap = 0;
}

"#,
    );
}

pub(super) fn emit_all_async_frames_and_decls(out: &mut String, program: &IrProgram) {
    emit_reactor_runtime(out);

    let mut fn_by_fid: HashMap<FutureId, &IrFunction> = HashMap::new();
    for func in &program.functions {
        if let Some(fid) = func.future_id {
            fn_by_fid.insert(fid, func);
        }
    }

    let mut emitted = vec![false; program.futures.len()];
    let mut visiting = vec![false; program.futures.len()];

    fn emit_one(
        fid: FutureId,
        program: &IrProgram,
        fn_by_fid: &HashMap<FutureId, &IrFunction>,
        emitted: &mut [bool],
        visiting: &mut [bool],
        out: &mut String,
    ) {
        if emitted[fid.0] || visiting[fid.0] {
            return;
        }
        visiting[fid.0] = true;
        let fut = &program.futures[fid.0];
        match fut.kind {
            FutureKind::Yield => {
                let fc = &fut.c_name;
                writeln!(out, "struct noor_{fc} {{ int __state; }};").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{ if (__f->__state == 0) {{ __f->__state = 1; __noor_yielded = 1; return 0; }} __f->__state = -1; return 1; }}"
                )
                .unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Sleep => {
                let fc = &fut.c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; long long ms; long long deadline_ms; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{ if (__f) __f->__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    long long now = __noor_now_ms();").unwrap();
                writeln!(out, "    if (__f->__state == 0) {{").unwrap();
                writeln!(
                    out,
                    "        __f->deadline_ms = now + (__f->ms > 0LL ? __f->ms : 0LL);"
                )
                .unwrap();
                writeln!(out, "        __f->__state = 1;").unwrap();
                writeln!(out, "    }}").unwrap();
                writeln!(out, "    if (now >= __f->deadline_ms) {{").unwrap();
                writeln!(out, "        __f->__state = -1;").unwrap();
                writeln!(out, "        return 1;").unwrap();
                writeln!(out, "    }}").unwrap();
                writeln!(
                    out,
                    "    if (__noor_next_wake_ms < 0LL || __f->deadline_ms < __noor_next_wake_ms) __noor_next_wake_ms = __f->deadline_ms;"
                )
                .unwrap();
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Join(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1c = &program.futures[f1.0].c_name;
                let f2c = &program.futures[f2.0].c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; _Bool d1; _Bool d2; noor_{f1c} s1; noor_{f2c} s2; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
                writeln!(out, "    if (!__f->d1) noor_drop_{f1c}(&__f->s1);").unwrap();
                writeln!(out, "    if (!__f->d2) noor_drop_{f2c}(&__f->s2);").unwrap();
                writeln!(out, "    __f->__state = -1;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (__f->__state < 0) return 1;").unwrap();
                writeln!(out, "    __f->__state = 1;").unwrap();
                writeln!(
                    out,
                    "    if (!__f->d1 && noor_poll_{f1c}(&__f->s1)) {{ __f->d1 = 1; __f->s1.__state = -1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "    if (!__f->d2 && noor_poll_{f2c}(&__f->s2)) {{ __f->d2 = 1; __f->s2.__state = -1; }}"
                )
                .unwrap();
                writeln!(out, "    if (__f->d1 && __f->d2) {{ __f->__state = -1; return 1; }}").unwrap();
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::Select(f1, f2) => {
                emit_one(f1, program, fn_by_fid, emitted, visiting, out);
                emit_one(f2, program, fn_by_fid, emitted, visiting, out);
                let fc = &fut.c_name;
                let f1_fut = &program.futures[f1.0];
                let f2_fut = &program.futures[f2.0];
                let f1c = &f1_fut.c_name;
                let f2c = &f2_fut.c_name;
                writeln!(
                    out,
                    "struct noor_{fc} {{ int __state; noor_{f1c} s1; noor_{f2c} s2; }};"
                )
                .unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static inline void noor_drop_{fc}(noor_{fc} *__f) {{"
                )
                .unwrap();
                writeln!(out, "    if (!__f || __f->__state < 0) return;").unwrap();
                writeln!(out, "    noor_drop_{f1c}(&__f->s1);").unwrap();
                writeln!(out, "    noor_drop_{f2c}(&__f->s2);").unwrap();
                writeln!(out, "    __f->__state = -1;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(
                    out,
                    "NOOR_UNUSED static int noor_poll_{fc}(noor_{fc} *__f, long long *__noor_out) {{"
                )
                .unwrap();
                writeln!(out, "    if (__f->__state < 0) return 1;").unwrap();
                writeln!(out, "    __f->__state = 1;").unwrap();
                if f1_fut.out_ty == Type::Void {
                    writeln!(
                        out,
                        "    if (noor_poll_{f1c}(&__f->s1)) {{ __f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }}"
                    )
                    .unwrap();
                } else {
                    let o1c = c_type(f1_fut.out_ty, program);
                    let drop_r1 = if type_needs_drop(f1_fut.out_ty, program) {
                        format!("{}(&__r1); ", drop_fn_name(f1_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    writeln!(
                        out,
                        "    {{ {o1c} __r1; if (noor_poll_{f1c}(&__f->s1, &__r1)) {{ {drop_r1}__f->s1.__state = -1; noor_drop_{f2c}(&__f->s2); __f->__state = -1; *__noor_out = 0LL; return 1; }} }}"
                    )
                    .unwrap();
                }
                if f2_fut.out_ty == Type::Void {
                    writeln!(
                        out,
                        "    if (noor_poll_{f2c}(&__f->s2)) {{ __f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }}"
                    )
                    .unwrap();
                } else {
                    let o2c = c_type(f2_fut.out_ty, program);
                    let drop_r2 = if type_needs_drop(f2_fut.out_ty, program) {
                        format!("{}(&__r2); ", drop_fn_name(f2_fut.out_ty, program))
                    } else {
                        String::new()
                    };
                    writeln!(
                        out,
                        "    {{ {o2c} __r2; if (noor_poll_{f2c}(&__f->s2, &__r2)) {{ {drop_r2}__f->s2.__state = -1; noor_drop_{f1c}(&__f->s1); __f->__state = -1; *__noor_out = 1LL; return 1; }} }}"
                    )
                    .unwrap();
                }
                writeln!(out, "    return 0;").unwrap();
                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
            FutureKind::User => {
                let func = fn_by_fid[&fid];
                let info = build_frame_info(func, program);
                for (_, sub_fid) in &info.awaits {
                    emit_one(*sub_fid, program, fn_by_fid, emitted, visiting, out);
                }
                emit_async_frame_struct(out, &info, program);
                emit_async_drop_and_poll_decl(out, &info, program);
            }
        }
        visiting[fid.0] = false;
        emitted[fid.0] = true;
        if fut.out_ty == Type::Void {
            let fc = &fut.c_name;
            writeln!(
                out,
                "NOOR_UNUSED static int __noor_task_poll_{fc}(void *__p) {{ return noor_poll_{fc}((noor_{fc} *)__p); }}"
            )
            .unwrap();
            writeln!(
                out,
                "NOOR_UNUSED static void __noor_task_drop_{fc}(void *__p) {{ noor_drop_{fc}((noor_{fc} *)__p); }}"
            )
            .unwrap();
            writeln!(
                out,
                "NOOR_UNUSED static inline void __noor_spawn_{fc}(noor_{fc} __fut) {{ noor_{fc} *__h = (noor_{fc} *)malloc(sizeof(noor_{fc})); *__h = __fut; __noor_spawn_task(__h, __noor_task_poll_{fc}, __noor_task_drop_{fc}); }}"
            )
            .unwrap();
            writeln!(out).unwrap();
        }
    }

    for i in 0..program.futures.len() {
        emit_one(
            FutureId(i),
            program,
            &fn_by_fid,
            &mut emitted,
            &mut visiting,
            out,
        );
    }
}

fn emit_async_frame_struct(out: &mut String, info: &AsyncFrameInfo, program: &IrProgram) {
    let fut_c = &info.fut_c;

    writeln!(out, "struct noor_{fut_c} {{").unwrap();
    writeln!(out, "    int __state;").unwrap();
    for (v_c, v_ty) in &info.vars {
        let ct = c_type(*v_ty, program);
        if info.ptr_vars.contains(v_c) {
            writeln!(out, "    {ct} *{v_c};").unwrap();
        } else {
            writeln!(out, "    {ct} {v_c};").unwrap();
            if type_needs_drop(*v_ty, program) {
                writeln!(out, "    _Bool __init_{v_c};").unwrap();
            }
        }
    }
    for scope_var in &info.async_scopes {
        writeln!(out, "    __NoorAsyncScope {scope_var};").unwrap();
    }
    for fname in &info.flags {
        writeln!(out, "    _Bool {fname};").unwrap();
    }
    for (lid, iter_ty, drop_temp) in &info.for_loops {
        writeln!(out, "    long long __fl_i_{lid};").unwrap();
        writeln!(out, "    long long __fl_len_{lid};").unwrap();
        if *drop_temp {
            let it_c = c_type(*iter_ty, program);
            writeln!(out, "    {it_c} __fl_iter_{lid};").unwrap();
            writeln!(out, "    _Bool __fl_init_{lid};").unwrap();
        }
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

fn emit_async_drop_and_poll_decl(out: &mut String, info: &AsyncFrameInfo, program: &IrProgram) {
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
    for (lid, iter_ty, drop_temp) in info.for_loops.iter().rev() {
        if *drop_temp {
            let df = drop_fn_name(*iter_ty, program);
            writeln!(
                out,
                "    if (__f->__fl_init_{lid}) {{ {df}(&__f->__fl_iter_{lid}); __f->__fl_init_{lid} = 0; }}"
            )
            .unwrap();
        }
    }
    for scope_var in info.async_scopes.iter().rev() {
        writeln!(out, "    __noor_async_scope_drop(&__f->{scope_var});").unwrap();
    }
    for (v_c, v_ty) in info.vars.iter().rev() {
        if !info.ptr_vars.contains(v_c) && type_needs_drop(*v_ty, program) {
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
        format!(", {} *__noor_out", c_type(info.out_ty, program))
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
    scope_join_counter: usize,
    for_counter: usize,
    temp_counter: usize,
}

impl<'a> PollEmitter<'a> {
    fn rewrite_expr_vars(&self, expr: &IrExpr) -> IrExpr {
        let mut cloned = expr.clone();
        self.rewrite_expr_in_place(&mut cloned);
        cloned
    }

    fn rewrite_call_arg_in_place(&self, arg: &mut IrCallArg) {
        match arg {
            IrCallArg::Value { expr, .. } => self.rewrite_expr_in_place(expr),
            IrCallArg::CallbackLiteral { captures, .. } => {
                for cap in captures {
                    if self.info.var_set.contains(&cap.outer_c_name) {
                        cap.outer_c_name = format!("__f->{}", cap.outer_c_name);
                    }
                }
            }
            IrCallArg::CallbackParam { .. } => {}
        }
    }

    fn rewrite_expr_in_place(&self, expr: &mut IrExpr) {
        match &mut expr.kind {
            IrExprKind::Var { c_name, .. } => {
                if self.info.var_set.contains(c_name) {
                    *c_name = format!("__f->{c_name}");
                }
            }
            IrExprKind::Unary { expr: e, .. }
            | IrExprKind::Cast { expr: e, .. }
            | IrExprKind::Clone { expr: e }
            | IrExprKind::FieldAccess { base: e, .. }
            | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
            | IrExprKind::StringLen { expr: e }
            | IrExprKind::IntToString { expr: e }
            | IrExprKind::ListLen { expr: e }
            | IrExprKind::ListPop { list: e, .. }
            | IrExprKind::Await { future: e, .. }
            | IrExprKind::BlockOn { future: e, .. }
            | IrExprKind::SpawnTask { future: e, .. }
            | IrExprKind::SleepMs { ms: e, .. }
            | IrExprKind::EnumVariantTagIs { expr: e, .. }
            | IrExprKind::EnumVariantField { expr: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. }
            | IrExprKind::MapLen { expr: e }
            | IrExprKind::PoolLen { expr: e }
            | IrExprKind::SharedGet { expr: e }
            | IrExprKind::SharedDowngrade { expr: e, .. }
            | IrExprKind::SharedWeakCount { expr: e }
            | IrExprKind::SharedStrongCount { expr: e }
            | IrExprKind::WeakUpgrade { weak: e, .. }
            | IrExprKind::WeakStrongCount { expr: e }
            | IrExprKind::WeakWeakCount { expr: e }
            | IrExprKind::SpanStart { expr: e }
            | IrExprKind::SpanLen { expr: e }
            | IrExprKind::ArenaBytesUsed { arena: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::PtrIsNull { ptr: e }
            | IrExprKind::PtrReadByte { ptr: e }
            | IrExprKind::PtrReadInt { ptr: e }
            | IrExprKind::PtrToString { ptr: e }
            | IrExprKind::FileReadAll { file: e }
            | IrExprKind::FileReadLine { file: e, .. }
            | IrExprKind::FileFlush { file: e }
            | IrExprKind::FileClose { file: e }
            | IrExprKind::ReadFile { path: e, .. }
            | IrExprKind::ChannelBounded { cap: e, .. }
            | IrExprKind::SharedNew { val: e, .. }
            | IrExprKind::MutexNew { val: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockNew { val: e, .. }
            | IrExprKind::RwLockGet { expr: e } => self.rewrite_expr_in_place(e),
            IrExprKind::StringWithCstr { s: e, callback }
            | IrExprKind::SharedWith { shared: e, callback }
            | IrExprKind::MutexLock { mutex: e, callback }
            | IrExprKind::RwLockRead { rwlock: e, callback }
            | IrExprKind::RwLockWrite { rwlock: e, callback } => {
                self.rewrite_expr_in_place(e);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::JoinFutures { f1, f2, .. }
            | IrExprKind::SelectFutures { f1, f2, .. }
            | IrExprKind::ChannelSend {
                channel: f1,
                val: f2,
            }
            | IrExprKind::SenderSend {
                sender: f1,
                val: f2,
            }
            | IrExprKind::ListPush { list: f1, item: f2 }
            | IrExprKind::MapContains { map: f1, key: f2 }
            | IrExprKind::PoolInsert {
                pool: f1,
                val: f2,
                ..
            }
            | IrExprKind::PoolContains {
                pool: f1,
                handle: f2,
            }
            | IrExprKind::PoolRemove {
                pool: f1,
                handle: f2,
                ..
            } => {
                self.rewrite_expr_in_place(f1);
                self.rewrite_expr_in_place(f2);
            }
            IrExprKind::ListSwap { list, i, j } => {
                self.rewrite_expr_in_place(list);
                self.rewrite_expr_in_place(i);
                self.rewrite_expr_in_place(j);
            }
            IrExprKind::MapInsert { map, key, val } => {
                self.rewrite_expr_in_place(map);
                self.rewrite_expr_in_place(key);
                self.rewrite_expr_in_place(val);
            }
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right }
            | IrExprKind::StringByteAt { s: left, index: right }
            | IrExprKind::StringSlice { s: left, span: right }
            | IrExprKind::Index { base: left, index: right }
            | IrExprKind::SpanNew { start: left, len: right }
            | IrExprKind::ArenaAllocStr { arena: left, s: right }
            | IrExprKind::ArenaSlice { arena: left, span: right }
            | IrExprKind::ArenaAlloc { arena: left, val: right, .. }
            | IrExprKind::ArenaGet { arena: left, r: right, .. }
            | IrExprKind::MapRemove { map: left, key: right, .. }
            | IrExprKind::PoolGet { pool: left, handle: right }
            | IrExprKind::PtrOffset { ptr: left, bytes: right }
            | IrExprKind::PtrWriteByte { ptr: left, byte: right }
            | IrExprKind::PtrWriteInt { ptr: left, val: right }
            | IrExprKind::PtrToStringLen { ptr: left, len: right }
            | IrExprKind::FileOpen { path: left, mode: right, .. }
            | IrExprKind::FileWriteStr { file: left, s: right, .. }
            | IrExprKind::WriteFile { path: left, contents: right, .. } => {
                self.rewrite_expr_in_place(left);
                self.rewrite_expr_in_place(right);
            }
            IrExprKind::MapWith { map: left, key: right, callback }
            | IrExprKind::MapWithMut { map: left, key: right, callback }
            | IrExprKind::PoolWith { pool: left, handle: right, callback }
            | IrExprKind::PoolWithMut { pool: left, handle: right, callback }
            | IrExprKind::ArenaWithMut { arena: left, r: right, callback, .. } => {
                self.rewrite_expr_in_place(left);
                self.rewrite_expr_in_place(right);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::MapUpsert { map, key, default_val, callback } => {
                self.rewrite_expr_in_place(map);
                self.rewrite_expr_in_place(key);
                self.rewrite_expr_in_place(default_val);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, callback } => {
                self.rewrite_expr_in_place(pool);
                self.rewrite_expr_in_place(h1);
                self.rewrite_expr_in_place(h2);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::ListWithPairMut { list, i, j, callback, .. } => {
                self.rewrite_expr_in_place(list);
                self.rewrite_expr_in_place(i);
                self.rewrite_expr_in_place(j);
                self.rewrite_call_arg_in_place(callback);
            }
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                self.rewrite_expr_in_place(arena);
                self.rewrite_expr_in_place(r);
                self.rewrite_expr_in_place(val);
            }
            IrExprKind::ExternCall { args, .. } => {
                for a in args {
                    self.rewrite_expr_in_place(a);
                }
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                for a in args {
                    self.rewrite_call_arg_in_place(a);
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
            IrExprKind::Cast {
                expr: inner,
                target_ty,
            } => {
                let e = self.emit_expr_hoisting_awaits(out, inner, pad);
                let ct = c_type(*target_ty, self.program);
                format!("(({ct})({e}))")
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
            IrExprKind::StructLit { struct_id, fields } => {
                let sc = &self.program.structs[struct_id.0].c_name;
                let mut inits = Vec::with_capacity(fields.len());
                for f in fields {
                    let v_c = self.emit_expr_hoisting_awaits(out, &f.value, pad);
                    inits.push(format!(".noor_{} = {v_c}", f.name));
                }
                format!("((noor_{sc}){{ {} }})", inits.join(", "))
            }
            IrExprKind::EnumLit {
                enum_id,
                variant_idx,
                fields,
            } => {
                let ec = &self.program.enums[enum_id.0].c_name;
                let vname = &self.program.enums[enum_id.0].variants[*variant_idx].name;
                if fields.is_empty() {
                    format!("((noor_{ec}){{ .tag = noor_{ec}_Tag_{vname} }})")
                } else {
                    let mut inits = Vec::with_capacity(fields.len());
                    for (i, f) in fields.iter().enumerate() {
                        let fc = self.emit_expr_hoisting_awaits(out, f, pad);
                        inits.push(format!(".f{i} = {fc}"));
                    }
                    format!(
                        "((noor_{ec}){{ .tag = noor_{ec}_Tag_{vname}, .payload = {{ .v_{vname} = {{ {} }} }} }})",
                        inits.join(", ")
                    )
                }
            }
            IrExprKind::ListLit { list_id, items } => {
                let lc = &self.program.lists[list_id.0].c_name;
                let tmp = format!("__await_list_{}", self.next_tmp());
                writeln!(out, "{pad}noor_{lc} {tmp} = noor_list_new_{lc}();").unwrap();
                for item in items {
                    let ic = self.emit_expr_hoisting_awaits(out, item, pad);
                    writeln!(out, "{pad}noor_list_push_{lc}(&{tmp}, {ic});").unwrap();
                }
                tmp
            }
            IrExprKind::JoinFutures {
                f1,
                f2,
                future_id,
                ..
            } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let f1_c = self.emit_expr_hoisting_awaits(out, f1, pad);
                let f2_c = self.emit_expr_hoisting_awaits(out, f2, pad);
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
                let fc = &self.program.futures[future_id.0].c_name;
                let f1_c = self.emit_expr_hoisting_awaits(out, f1, pad);
                let f2_c = self.emit_expr_hoisting_awaits(out, f2, pad);
                format!(
                    "((noor_{fc}){{ .__state = 0, .s1 = ({f1_c}), .s2 = ({f2_c}) }})"
                )
            }
            IrExprKind::SpawnTask { future, future_id } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let fut_c = self.emit_expr_hoisting_awaits(out, future, pad);
                format!("__noor_spawn_{fc}({fut_c})")
            }
            IrExprKind::SleepMs { ms, future_id } => {
                let fc = &self.program.futures[future_id.0].c_name;
                let ms_c = self.emit_expr_hoisting_awaits(out, ms, pad);
                format!("((noor_{fc}){{ .__state = 0, .ms = ({ms_c}), .deadline_ms = 0LL }})")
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
                        writeln!(out, "{pad}*__noor_out = {val_c};").unwrap();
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
                IrStmt::AsyncScope { scope_var, body } => {
                    writeln!(out, "{pad}__noor_async_scope_init(&__f->{scope_var});").unwrap();
                    writeln!(out, "{pad}{{").unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                }
                IrStmt::AsyncScopeSpawn {
                    scope_var,
                    future_id,
                    fn_c_name,
                    captures,
                } => {
                    let fc = &self.program.futures[future_id.0].c_name;
                    let args_c = captures
                        .iter()
                        .map(|cap| {
                            let base = if self.info.var_set.contains(&cap.outer_c_name) {
                                format!("__f->{}", cap.outer_c_name)
                            } else {
                                cap.outer_c_name.clone()
                            };
                            if cap.outer_is_mut_param {
                                base
                            } else {
                                format!("&{base}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let tmp_sp = format!("__noor_asp_{}", self.next_tmp());
                    writeln!(out, "{pad}noor_{fc} *{tmp_sp} = (noor_{fc} *)malloc(sizeof(noor_{fc}));").unwrap();
                    writeln!(out, "{pad}if (NOOR_UNLIKELY(!{tmp_sp})) abort();").unwrap();
                    writeln!(out, "{pad}*{tmp_sp} = {fn_c_name}({args_c});").unwrap();
                    writeln!(
                        out,
                        "{pad}__noor_async_scope_push(&__f->{scope_var}, {tmp_sp}, __noor_task_poll_{fc}, __noor_task_drop_{fc});"
                    )
                    .unwrap();
                }
                IrStmt::AsyncScopeJoin { scope_var } => {
                    self.scope_join_counter += 1;
                    let join_idx = self.scope_join_counter;
                    let state_id = self.info.awaits.len() + join_idx;
                    writeln!(out, "{pad}__f->__state = {state_id};").unwrap();
                    writeln!(out, "__noor_ascope_join_{join_idx}:").unwrap();
                    writeln!(
                        out,
                        "{pad}if (!__noor_async_scope_poll(&__f->{scope_var})) return 0;"
                    )
                    .unwrap();
                }
                IrStmt::SyncScope { .. }
                | IrStmt::SyncScopeSpawn { .. }
                | IrStmt::SyncScopeJoin { .. } => {
                    unreachable!("sync scope statements do not occur in task fun")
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
                IrStmt::For {
                    var_c_name,
                    iter,
                    drop_temp_iter,
                    body,
                    ..
                } => {
                    let lid = self.for_counter;
                    self.for_counter += 1;
                    let iter_c = self.emit_expr_hoisting_awaits(out, iter, &pad);
                    let iter_ref = if *drop_temp_iter {
                        writeln!(out, "{pad}__f->__fl_iter_{lid} = {iter_c};").unwrap();
                        writeln!(out, "{pad}__f->__fl_init_{lid} = 1;").unwrap();
                        format!("__f->__fl_iter_{lid}")
                    } else {
                        iter_c
                    };
                    let data_field = if matches!(iter.ty, Type::Pool(_)) {
                        "values"
                    } else {
                        "data"
                    };
                    writeln!(out, "{pad}__f->__fl_len_{lid} = ({iter_ref}).len;").unwrap();
                    writeln!(
                        out,
                        "{pad}for (__f->__fl_i_{lid} = 0LL; __f->__fl_i_{lid} < __f->__fl_len_{lid}; __f->__fl_i_{lid}++) {{"
                    )
                    .unwrap();
                    let inner_pad = "    ".repeat(indent + 1);
                    writeln!(
                        out,
                        "{inner_pad}__f->{var_c_name} = ({iter_ref}).{data_field}[__f->__fl_i_{lid}];"
                    )
                    .unwrap();
                    self.emit_stmts(out, body, indent + 1);
                    writeln!(out, "{pad}}}").unwrap();
                    if *drop_temp_iter {
                        let df = drop_fn_name(iter.ty, self.program);
                        writeln!(out, "{pad}{df}(&__f->__fl_iter_{lid});").unwrap();
                        writeln!(out, "{pad}__f->__fl_init_{lid} = 0;").unwrap();
                    }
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
                IrStmt::Line(_) => {}
            }
        }
    }
}

fn expr_has_await(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Await { .. } => true,
        IrExprKind::BlockOn { future, .. } | IrExprKind::SpawnTask { future, .. } => {
            expr_has_await(future)
        }
        IrExprKind::SleepMs { ms, .. } => expr_has_await(ms),
        IrExprKind::JoinFutures { f1, f2, .. } | IrExprKind::SelectFutures { f1, f2, .. } => {
            expr_has_await(f1) || expr_has_await(f2)
        }
        IrExprKind::Unary { expr: e, .. }
        | IrExprKind::Cast { expr: e, .. }
        | IrExprKind::Clone { expr: e }
        | IrExprKind::FieldAccess { base: e, .. }
        | IrExprKind::Println { arg: e }
        | IrExprKind::Assert { cond: e, .. }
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
        if let IrParam::Value { mode, c_name, ty, .. } = p {
            if *mode == ParamMode::Mut {
                param_strs.push(format!("{} *{c_name}", c_type(*ty, program)));
            } else {
                param_strs.push(format!("{} {c_name}", c_type(*ty, program)));
            }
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
        if let IrParam::Value { mode, c_name, ty, .. } = p {
            writeln!(out, "    __f.{c_name} = {c_name};").unwrap();
            if *mode != ParamMode::Mut && type_needs_drop(*ty, program) {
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
        format!(", {} *__noor_out", c_type(info.out_ty, program))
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
    for join_idx in 1..=info.async_scope_joins {
        let state_id = info.awaits.len() + join_idx;
        writeln!(out, "        case {state_id}: goto __noor_ascope_join_{join_idx};").unwrap();
    }
    writeln!(out, "        default: return 1;").unwrap();
    writeln!(out, "    }}").unwrap();

    let mut emitter = PollEmitter {
        info: &info,
        program,
        await_counter: 0,
        scope_join_counter: 0,
        for_counter: 0,
        temp_counter: 0,
    };
    emitter.emit_stmts(out, &func.body, 1);

    writeln!(out, "    __f->__state = -1;").unwrap();
    writeln!(out, "    return 1;").unwrap();
    writeln!(out, "}}").unwrap();
}
