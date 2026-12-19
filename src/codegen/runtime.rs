use std::collections::HashSet;
use std::fmt::Write;

use super::*;

pub(super) fn emit_panic_macro_and_fn(out: &mut String) {
    out.push_str(include_str!("runtime/panic.c"));
}

pub(super) fn emit_string_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/string.c"));
}

pub(super) fn emit_ptr_runtime(out: &mut String) {
    out.push_str(include_str!("runtime/ptr.c"));
}

pub(super) fn emit_span_runtime(out: &mut String, has_string: bool) {
    out.push_str(include_str!("runtime/span.c"));
    if has_string {
        out.push_str(include_str!("runtime/span_str.c"));
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_arena_runtime(out: &mut String, has_string: bool) {
    out.push_str(include_str!("runtime/arena.c"));
    if has_string {
        out.push_str(include_str!("runtime/arena_str.c"));
    }
    writeln!(out).unwrap();
}

pub(super) fn abi_c_type(abi: ExternAbiType) -> &'static str {
    match abi {
        ExternAbiType::Int => "long long",
        ExternAbiType::CInt => "int",
        ExternAbiType::CUsize => "noor_usize",
        ExternAbiType::Float => "double",
        ExternAbiType::Bool => "_Bool",
        ExternAbiType::Ptr => "void *",
        ExternAbiType::CStr => "const char *",
        ExternAbiType::Void => "void",
    }
}

pub(super) fn program_has_expr(program: &IrProgram, pred: &dyn Fn(&IrExpr) -> bool) -> bool {
    crate::ir::visit::any_in_program(program, &mut |e| pred(e))
}

pub(super) fn uses_atomics(program: &IrProgram) -> bool {
    program.structs.iter().any(|s| s.fields.iter().any(|f| matches!(f.ty, Type::AtomicInt | Type::AtomicBool)))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.iter().any(|t| matches!(t, Type::AtomicInt | Type::AtomicBool))))
        || program.lists.iter().any(|l| matches!(l.elem_ty, Type::AtomicInt | Type::AtomicBool))
        || program.shares.iter().any(|s| matches!(s.elem_ty, Type::AtomicInt | Type::AtomicBool))
        || program_has_expr(program, &|e| {
            matches!(e.ty, Type::AtomicInt | Type::AtomicBool)
                || matches!(
                    e.kind,
                    IrExprKind::AtomicIntNew { .. }
                        | IrExprKind::AtomicIntLoad { .. }
                        | IrExprKind::AtomicIntStore { .. }
                        | IrExprKind::AtomicIntSwap { .. }
                        | IrExprKind::AtomicIntFetchAdd { .. }
                        | IrExprKind::AtomicIntFetchSub { .. }
                        | IrExprKind::AtomicIntCmpExch { .. }
                        | IrExprKind::AtomicBoolNew { .. }
                        | IrExprKind::AtomicBoolLoad { .. }
                        | IrExprKind::AtomicBoolStore { .. }
                        | IrExprKind::AtomicBoolSwap { .. }
                        | IrExprKind::AtomicBoolCmpExch { .. }
                )
        })
}

pub(super) fn emit_atomics_runtime(out: &mut String) {
    out.push_str(
        r#"typedef struct { long long *ptr; } noor_AtomicInt;
typedef struct { unsigned char *ptr; } noor_AtomicBool;

NOOR_UNUSED static inline void noor_drop_AtomicInt(noor_AtomicInt *a) {
    if (a && a->ptr) { free(a->ptr); a->ptr = (long long *)0; }
}
NOOR_UNUSED static inline void noor_drop_AtomicBool(noor_AtomicBool *a) {
    if (a && a->ptr) { free(a->ptr); a->ptr = (unsigned char *)0; }
}
NOOR_UNUSED static inline noor_AtomicInt noor_atomic_int_new(long long val) {
    long long *p = (long long *)malloc(sizeof(long long));
    if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
    __atomic_store_n(p, val, __ATOMIC_RELAXED);
    return (noor_AtomicInt){ p };
}
NOOR_UNUSED static inline long long noor_atomic_int_load(noor_AtomicInt a) {
    return __atomic_load_n(a.ptr, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline void noor_atomic_int_store(noor_AtomicInt a, long long val) {
    __atomic_store_n(a.ptr, val, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_swap(noor_AtomicInt a, long long val) {
    return __atomic_exchange_n(a.ptr, val, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_fetch_add(noor_AtomicInt a, long long delta) {
    return __atomic_fetch_add(a.ptr, delta, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_fetch_sub(noor_AtomicInt a, long long delta) {
    return __atomic_fetch_sub(a.ptr, delta, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline _Bool noor_atomic_int_cas(noor_AtomicInt a, long long expected, long long desired) {
    return __atomic_compare_exchange_n(a.ptr, &expected, desired, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST) ? 1 : 0;
}
NOOR_UNUSED static inline noor_AtomicBool noor_atomic_bool_new(_Bool val) {
    unsigned char *p = (unsigned char *)malloc(sizeof(unsigned char));
    if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
    __atomic_store_n(p, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_RELAXED);
    return (noor_AtomicBool){ p };
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_load(noor_AtomicBool a) {
    return __atomic_load_n(a.ptr, __ATOMIC_SEQ_CST) != 0;
}
NOOR_UNUSED static inline void noor_atomic_bool_store(noor_AtomicBool a, _Bool val) {
    __atomic_store_n(a.ptr, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_swap(noor_AtomicBool a, _Bool val) {
    return __atomic_exchange_n(a.ptr, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_SEQ_CST) != 0;
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_cas(noor_AtomicBool a, _Bool expected, _Bool desired) {
    unsigned char exp = expected ? (unsigned char)1 : (unsigned char)0;
    unsigned char des = desired ? (unsigned char)1 : (unsigned char)0;
    return __atomic_compare_exchange_n(a.ptr, &exp, des, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST) ? 1 : 0;
}

"#,
    );
}

pub(super) fn uses_file(program: &IrProgram) -> bool {
    program.structs.iter().any(|s| s.fields.iter().any(|f| f.ty == Type::File))
        || program.enums.iter().any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::File)))
        || program.lists.iter().any(|l| l.elem_ty == Type::File)
        || program_has_expr(program, &|e| {
            e.ty == Type::File
                || matches!(
                    e.kind,
                    IrExprKind::FileOpen { .. }
                        | IrExprKind::FileReadAll { .. }
                        | IrExprKind::FileReadLine { .. }
                        | IrExprKind::FileWriteStr { .. }
                        | IrExprKind::FileFlush { .. }
                        | IrExprKind::FileClose { .. }
                        | IrExprKind::ReadFile { .. }
                        | IrExprKind::WriteFile { .. }
                        | IrExprKind::StdinReadLine { .. }
                )
        })
}

pub(super) fn uses_ptr_ops(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| {
        matches!(
            e.kind,
            IrExprKind::PtrOffset { .. }
                | IrExprKind::PtrReadByte { .. }
                | IrExprKind::PtrWriteByte { .. }
                | IrExprKind::PtrReadInt { .. }
                | IrExprKind::PtrWriteInt { .. }
                | IrExprKind::PtrToString { .. }
                | IrExprKind::PtrToStringLen { .. }
        )
    })
}

pub(super) fn uses_args(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::ProgramArgs { .. }))
}

pub(super) fn uses_with_cstr(program: &IrProgram) -> bool {
    program_has_expr(program, &|e| matches!(e.kind, IrExprKind::StringWithCstr { .. }))
}

pub(super) fn emit_file_runtime_helpers(out: &mut String, program: &IrProgram) {
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_read_fp_all(FILE *fp) {{"
    )
    .unwrap();
    writeln!(out, "    noor_usize cap = 256ULL, len = 0ULL;").unwrap();
    writeln!(out, "    char *buf = (char *)malloc(cap);").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    for (;;) {{").unwrap();
    writeln!(
        out,
        "        noor_usize n = fread(buf + len, 1ULL, cap - len, fp);"
    )
    .unwrap();
    writeln!(out, "        len += n;").unwrap();
    writeln!(out, "        if (len < cap) break;").unwrap();
    writeln!(out, "        cap *= 2ULL;").unwrap();
    writeln!(out, "        char *nb = (char *)realloc(buf, cap);").unwrap();
    writeln!(out, "        if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "        buf = nb;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(
        out,
        "    noor_String s = noor_str_from_bytes(buf, (unsigned long long)len);"
    )
    .unwrap();
    writeln!(out, "    free(buf);").unwrap();
    writeln!(out, "    return s;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline noor_String noor_file_read_all(noor_File f) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot read from closed File\");"
    )
    .unwrap();
    writeln!(out, "    return noor_read_fp_all((FILE *)f.fp);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_file_flush(noor_File f) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    if (NOOR_UNLIKELY(!f.fp)) noor_panic(\"cannot flush closed File\");"
    )
    .unwrap();
    writeln!(out, "    fflush((FILE *)f.fp);").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline _Bool noor_read_stream_line(FILE *fp, noor_String *out_s) {{"
    )
    .unwrap();
    writeln!(out, "    noor_usize cap = 64ULL, len = 0ULL;").unwrap();
    writeln!(out, "    char *buf = (char *)malloc(cap);").unwrap();
    writeln!(out, "    if (NOOR_UNLIKELY(!buf)) noor_panic(\"out of memory\");").unwrap();
    writeln!(out, "    int ch;").unwrap();
    writeln!(out, "    while ((ch = fgetc(fp)) != EOF) {{").unwrap();
    writeln!(out, "        if (ch == '\\n') break;").unwrap();
    writeln!(out, "        if (len == cap) {{").unwrap();
    writeln!(out, "            cap *= 2ULL;").unwrap();
    writeln!(out, "            char *nb = (char *)realloc(buf, cap);").unwrap();
    writeln!(
        out,
        "            if (NOOR_UNLIKELY(!nb)) noor_panic(\"out of memory\");"
    )
    .unwrap();
    writeln!(out, "            buf = nb;").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "        buf[len++] = (char)ch;").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "    if (len == 0ULL && ch == EOF) {{ free(buf); return 0; }}").unwrap();
    writeln!(out, "    if (len > 0ULL && buf[len - 1ULL] == '\\r') len--;").unwrap();
    writeln!(
        out,
        "    *out_s = noor_str_from_bytes(buf, (unsigned long long)len);"
    )
    .unwrap();
    writeln!(out, "    free(buf);").unwrap();
    writeln!(out, "    return 1;").unwrap();
    writeln!(out, "}}").unwrap();

    let mut emitted_file_open = HashSet::new();
    let mut emitted_file_write = HashSet::new();
    let mut emitted_file_line = HashSet::new();
    let mut emitted_read_file = HashSet::new();
    let mut emitted_write_file = HashSet::new();
    let mut emitted_stdin_line = HashSet::new();

    for e in &program.enums {
        let ec = &e.c_name;
        if e.base_name == "Result" && e.type_args == [Type::File, Type::String] {
            if emitted_file_open.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_open_{ec}(noor_String path, noor_String mode) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    char *cm = noor_dup_cstr(mode);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, cm);").unwrap();
                writeln!(out, "    free(cm);").unwrap();
                writeln!(out, "    if (fp) {{ free(cp); return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (noor_File){{ fp }} }} }} }}; }}").unwrap();
                writeln!(out, "    noor_String msg = noor_str_concat(noor_str_from_bytes(\"failed to open: \", 16ULL), path);").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = msg }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Result" && e.type_args == [Type::Int, Type::String] {
            if emitted_file_write.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_write_str_{ec}(noor_File *f, noor_String s) {{"
                )
                .unwrap();
                writeln!(out, "    if (NOOR_UNLIKELY(!f->fp)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"file is closed\", 14ULL) }} }} }};").unwrap();
                writeln!(out, "    long long n = noor_str_len(&s);").unwrap();
                writeln!(out, "    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&s), 1ULL, (noor_usize)n, (FILE *)f->fp) : 0ULL;").unwrap();
                writeln!(out, "    if ((long long)w != n) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
            if emitted_write_file.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_write_file_{ec}(noor_String path, noor_String contents) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, \"wb\");").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for writing\", 31ULL) }} }} }};").unwrap();
                writeln!(out, "    long long n = noor_str_len(&contents);").unwrap();
                writeln!(out, "    noor_usize w = (n > 0LL) ? fwrite(noor_str_ptr(&contents), 1ULL, (noor_usize)n, fp) : 0ULL;").unwrap();
                writeln!(out, "    int cerr = fclose(fp);").unwrap();
                writeln!(out, "    if ((long long)w != n || cerr != 0) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"write failed\", 12ULL) }} }} }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = (long long)w }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Result" && e.type_args == [Type::String, Type::String] {
            if emitted_read_file.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_read_file_{ec}(noor_String path) {{"
                )
                .unwrap();
                writeln!(out, "    char *cp = noor_dup_cstr(path);").unwrap();
                writeln!(out, "    FILE *fp = fopen(cp, \"rb\");").unwrap();
                writeln!(out, "    free(cp);").unwrap();
                writeln!(out, "    if (!fp) return (noor_{ec}){{ .tag = noor_{ec}_Tag_Err, .payload = {{ .v_Err = {{ .f0 = noor_str_from_bytes(\"failed to open file for reading\", 31ULL) }} }} }};").unwrap();
                writeln!(out, "    noor_String text = noor_read_fp_all(fp);").unwrap();
                writeln!(out, "    fclose(fp);").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Ok, .payload = {{ .v_Ok = {{ .f0 = text }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        } else if e.base_name == "Option" && e.type_args == [Type::String] {
            if emitted_file_line.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_file_read_line_{ec}(noor_File *f) {{"
                )
                .unwrap();
                writeln!(out, "    if (NOOR_UNLIKELY(!f->fp)) noor_panic(\"cannot read from closed File\");").unwrap();
                writeln!(out, "    noor_String line;").unwrap();
                writeln!(out, "    if (!noor_read_stream_line((FILE *)f->fp, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
            if emitted_stdin_line.insert(e.id) {
                writeln!(
                    out,
                    "NOOR_UNUSED static inline noor_{ec} noor_stdin_read_line_{ec}(void) {{"
                )
                .unwrap();
                writeln!(out, "    noor_String line;").unwrap();
                writeln!(out, "    if (!noor_read_stream_line(stdin, &line)) return (noor_{ec}){{ .tag = noor_{ec}_Tag_None }};").unwrap();
                writeln!(out, "    return (noor_{ec}){{ .tag = noor_{ec}_Tag_Some, .payload = {{ .v_Some = {{ .f0 = line }} }} }};").unwrap();
                writeln!(out, "}}").unwrap();
            }
        }
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_args_runtime_helpers(out: &mut String, program: &IrProgram) {
    for l in &program.lists {
        if l.elem_ty == Type::String {
            let lc = &l.c_name;
            writeln!(
                out,
                "NOOR_UNUSED static inline noor_{lc} noor_program_args_{lc}(void) {{"
            )
            .unwrap();
            writeln!(out, "    noor_{lc} out = noor_list_new_{lc}();").unwrap();
            writeln!(out, "    for (int i = 0; i < __noor_argc; i++) {{").unwrap();
            writeln!(out, "        const char *s = __noor_argv[i];").unwrap();
            writeln!(out, "        unsigned long long n = 0ULL; while (s[n] != '\\0') n++;").unwrap();
            writeln!(out, "        noor_list_push_{lc}(&out, noor_str_from_bytes(s, n));").unwrap();
            writeln!(out, "    }}").unwrap();
            writeln!(out, "    return out;").unwrap();
            writeln!(out, "}}").unwrap();
        }
    }
    writeln!(out).unwrap();
}

pub(super) fn emit_net_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#ifdef _MSC_VER
#pragma comment(lib, "ws2_32.lib")
#endif
static void __noor_net_wsa_init(void) {
    static int done = 0;
    if (!done) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) == 0) done = 1;
    }
}
int noor_net_tcp_connect(const char *host, int port) {
    __noor_net_wsa_init();
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    if (connect(fd, (const struct sockaddr *)&sa, (int)sizeof(sa)) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    __noor_net_wsa_init();
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char *)&opt, (int)sizeof(opt));
    if (bind(fd, (const struct sockaddr *)&sa, (int)sizeof(sa)) != 0) {
        closesocket(fd);
        return -1;
    }
    if (listen(fd, 128) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    int len = (int)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname((SOCKET)fd, (struct sockaddr *)&sa, &len) != 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    SOCKET c = accept((SOCKET)fd, 0, 0);
    return (c == INVALID_SOCKET) ? -1 : (int)c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    return (long long)recv((SOCKET)fd, (char *)buf, (int)len, 0);
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
    return (long long)send((SOCKET)fd, (const char *)buf, (int)len, 0);
}
int noor_net_tcp_close(int fd) {
    return closesocket((SOCKET)fd);
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    SOCKET c = accept((SOCKET)fd, 0, 0);
    if (c == INVALID_SOCKET) {
        return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2 : -1;
    }
    u_long mode = 1;
    ioctlsocket(c, FIONBIO, &mode);
    return (int)c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
    int n = recv((SOCKET)fd, (char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
    int n = send((SOCKET)fd, (const char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
#else
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
int noor_net_tcp_connect(const char *host, int port) {
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    if (connect(fd, (const struct sockaddr *)&sa, (socklen_t)sizeof(sa)) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &opt, (socklen_t)sizeof(opt));
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    if (bind(fd, (const struct sockaddr *)&sa, (socklen_t)sizeof(sa)) < 0) {
        close(fd);
        return -1;
    }
    if (listen(fd, 128) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    socklen_t len = (socklen_t)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname(fd, (struct sockaddr *)&sa, &len) < 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    int c = accept(fd, 0, 0);
#ifdef SO_NOSIGPIPE
    if (c >= 0) {
        int nosig = 1;
        setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
    }
#endif
    return c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    return (long long)recv(fd, buf, len, 0);
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
#ifdef MSG_NOSIGNAL
    return (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    return (long long)send(fd, buf, len, 0);
#endif
}
int noor_net_tcp_close(int fd) {
    return close(fd);
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    int c = accept(fd, 0, 0);
    if (c < 0) {
        return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2 : -1;
    }
    int fl = fcntl(c, F_GETFL, 0);
    if (fl >= 0) fcntl(c, F_SETFL, fl | O_NONBLOCK);
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    return c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
#ifdef MSG_DONTWAIT
    long long n = (long long)recv(fd, buf, len, MSG_DONTWAIT);
#else
    long long n = (long long)recv(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
#if defined(MSG_NOSIGNAL) && defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL | MSG_DONTWAIT);
#elif defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_DONTWAIT);
#elif defined(MSG_NOSIGNAL)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    long long n = (long long)send(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
#endif
"#,
    );
}

pub(super) fn emit_time_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
long long noor_time_now_ms(void) {
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    unsigned long long t = (((unsigned long long)ft.dwHighDateTime) << 32) | (unsigned long long)ft.dwLowDateTime;
    return (long long)((t - 116444736000000000ULL) / 10000ULL);
}
long long noor_time_monotonic_ms(void) {
    LARGE_INTEGER freq, now;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&now);
    return (long long)((now.QuadPart / freq.QuadPart) * 1000LL
        + ((now.QuadPart % freq.QuadPart) * 1000LL) / freq.QuadPart);
}
void noor_time_sleep_ms(long long ms) {
    if (ms > 0) Sleep((DWORD)ms);
}
#else
#include <time.h>
long long noor_time_now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (long long)ts.tv_sec * 1000LL + (long long)(ts.tv_nsec / 1000000LL);
}
long long noor_time_monotonic_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000LL + (long long)(ts.tv_nsec / 1000000LL);
}
void noor_time_sleep_ms(long long ms) {
    if (ms > 0) {
        struct timespec req;
        req.tv_sec = ms / 1000LL;
        req.tv_nsec = (ms % 1000LL) * 1000000LL;
        nanosleep(&req, 0);
    }
}
#endif
"#,
    );
}

pub(super) fn emit_io_runtime(out: &mut String) {
    out.push_str(
        r#"void noor_io_print_cstr(const char *s) {
    fputs(s, stdout);
}
void noor_io_eprint_cstr(const char *s) {
    fputs(s, stderr);
}
void noor_io_flush_stdout(void) {
    fflush(stdout);
}
void noor_io_flush_stderr(void) {
    fflush(stderr);
}
void *noor_io_read_line_ptr(void) {
    size_t cap = 64;
    size_t len = 0;
    char *buf = (char *)malloc(cap);
    if (!buf) return (void *)0;
    int ch;
    while ((ch = fgetc(stdin)) != EOF) {
        if (ch == '\n') break;
        if (len + 1 >= cap) {
            size_t next_cap = cap * 2;
            char *next = (char *)realloc(buf, next_cap);
            if (!next) { free(buf); return (void *)0; }
            buf = next;
            cap = next_cap;
        }
        buf[len++] = (char)ch;
    }
    if (ch == EOF && len == 0) {
        free(buf);
        return (void *)0;
    }
    if (len > 0 && buf[len - 1] == '\r') {
        len--;
    }
    buf[len] = '\0';
    return (void *)buf;
}
void noor_io_free_ptr(void *p) {
    free(p);
}
"#,
    );
}

pub(super) fn emit_fs_runtime(out: &mut String) {
    out.push_str(
        r#"#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <direct.h>
#include <stdio.h>
int noor_fs_exists(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return attr != INVALID_FILE_ATTRIBUTES ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && !(attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    DWORD attr = GetFileAttributesA(path);
    return (attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return _mkdir(path);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return _rmdir(path);
}
#else
#include <sys/stat.h>
#include <unistd.h>
#include <stdio.h>
int noor_fs_exists(const char *path) {
    struct stat st;
    return stat(path, &st) == 0 ? 1 : 0;
}
int noor_fs_is_file(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISREG(st.st_mode)) ? 1 : 0;
}
int noor_fs_is_dir(const char *path) {
    struct stat st;
    return (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) ? 1 : 0;
}
int noor_fs_mkdir(const char *path) {
    return mkdir(path, 0755);
}
int noor_fs_remove_file(const char *path) {
    return remove(path);
}
int noor_fs_remove_dir(const char *path) {
    return rmdir(path);
}
#endif
"#,
    );
}


pub(super) fn emit_env_runtime(out: &mut String) {
    out.push_str(
        r#"#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <direct.h>
#else
#include <unistd.h>
#include <errno.h>
#endif
static char *__noor_env_strdup(const char *s) {
    if (!s) return (char *)0;
    size_t n = strlen(s);
    char *copy = (char *)malloc(n + 1);
    if (!copy) return (char *)0;
    memcpy(copy, s, n + 1);
    return copy;
}
void *noor_env_get(const char *key) {
    if (!key) return (void *)0;
    const char *v = getenv(key);
    return (void *)__noor_env_strdup(v);
}
int noor_env_set(const char *key, const char *val) {
    if (!key || !val) return -1;
#ifdef _WIN32
    return _putenv_s(key, val) == 0 ? 0 : -1;
#else
    return setenv(key, val, 1);
#endif
}
int noor_env_remove(const char *key) {
    if (!key) return -1;
#ifdef _WIN32
    return _putenv_s(key, "") == 0 ? 0 : -1;
#else
    return unsetenv(key);
#endif
}
void *noor_env_getcwd(void) {
    size_t cap = 256;
    while (cap <= 65536) {
        char *buf = (char *)malloc(cap);
        if (!buf) return (void *)0;
#ifdef _WIN32
        if (_getcwd(buf, (int)cap) != (char *)0) return (void *)buf;
#else
        if (getcwd(buf, cap) != (char *)0) return (void *)buf;
#endif
        free(buf);
#ifndef _WIN32
        if (errno != ERANGE) return (void *)0;
#endif
        cap *= 2;
    }
    return (void *)0;
}
int noor_env_chdir(const char *path) {
    if (!path) return -1;
#ifdef _WIN32
    return _chdir(path);
#else
    return chdir(path);
#endif
}
void noor_env_free_str(void *p) {
    free(p);
}
void *noor_env_os(void) {
#if defined(_WIN32)
    return (void *)"windows";
#elif defined(__APPLE__)
    return (void *)"macos";
#elif defined(__linux__)
    return (void *)"linux";
#else
    return (void *)"unknown";
#endif
}
void *noor_env_arch(void) {
#if defined(__x86_64__) || defined(_M_X64)
    return (void *)"x86_64";
#elif defined(__aarch64__) || defined(_M_ARM64)
    return (void *)"aarch64";
#elif defined(__i386__) || defined(_M_IX86)
    return (void *)"x86";
#elif defined(__arm__) || defined(_M_ARM)
    return (void *)"arm";
#else
    return (void *)"unknown";
#endif
}
"#,
    );
}

pub(super) fn emit_process_runtime(out: &mut String) {
    out.push_str(
        r#"#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <process.h>
#else
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <poll.h>
#include <sys/types.h>
#include <sys/wait.h>
#endif

typedef struct __NoorProcCmd {
    char *program;
    char **args;
    size_t arg_len;
    size_t arg_cap;
    char *cwd;
    char **env_keys;
    char **env_vals;
    size_t env_len;
    size_t env_cap;
} __NoorProcCmd;

typedef struct __NoorProcRes {
    int ok;
    int status;
    char *stdout_buf;
    long long stdout_len;
    char *stderr_buf;
    long long stderr_len;
    char *error_msg;
} __NoorProcRes;

static char *__noor_proc_strdup(const char *s) {
    if (!s) return (char *)0;
    size_t n = strlen(s);
    char *p = (char *)malloc(n + 1);
    if (!p) return (char *)0;
    memcpy(p, s, n + 1);
    return p;
}

long long noor_proc_pid(void) {
#ifdef _WIN32
    return (long long)_getpid();
#else
    return (long long)getpid();
#endif
}

void noor_proc_exit(int code) {
    exit(code);
}

void *noor_proc_cmd_new(const char *program) {
    if (!program) return (void *)0;
    __NoorProcCmd *c = (__NoorProcCmd *)calloc(1, sizeof(__NoorProcCmd));
    if (!c) return (void *)0;
    c->program = __noor_proc_strdup(program);
    if (!c->program) { free(c); return (void *)0; }
    return (void *)c;
}

int noor_proc_cmd_arg(void *raw, const char *arg) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c || !arg) return -1;
    if (c->arg_len == c->arg_cap) {
        size_t next_cap = c->arg_cap ? c->arg_cap * 2 : 8;
        char **next = (char **)realloc(c->args, next_cap * sizeof(char *));
        if (!next) return -1;
        c->args = next;
        c->arg_cap = next_cap;
    }
    char *dup = __noor_proc_strdup(arg);
    if (!dup) return -1;
    c->args[c->arg_len++] = dup;
    return 0;
}

int noor_proc_cmd_cwd(void *raw, const char *dir) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c || !dir) return -1;
    char *dup = __noor_proc_strdup(dir);
    if (!dup) return -1;
    free(c->cwd);
    c->cwd = dup;
    return 0;
}

int noor_proc_cmd_env(void *raw, const char *key, const char *val) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c || !key || !val) return -1;
    if (c->env_len == c->env_cap) {
        size_t next_cap = c->env_cap ? c->env_cap * 2 : 4;
        char **nk = (char **)realloc(c->env_keys, next_cap * sizeof(char *));
        if (!nk) return -1;
        c->env_keys = nk;
        char **nv = (char **)realloc(c->env_vals, next_cap * sizeof(char *));
        if (!nv) return -1;
        c->env_vals = nv;
        c->env_cap = next_cap;
    }
    char *dk = __noor_proc_strdup(key);
    char *dv = __noor_proc_strdup(val);
    if (!dk || !dv) { free(dk); free(dv); return -1; }
    c->env_keys[c->env_len] = dk;
    c->env_vals[c->env_len] = dv;
    c->env_len++;
    return 0;
}

void noor_proc_cmd_free(void *raw) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c) return;
    free(c->program);
    for (size_t i = 0; i < c->arg_len; i++) free(c->args[i]);
    free(c->args);
    free(c->cwd);
    for (size_t i = 0; i < c->env_len; i++) {
        free(c->env_keys[i]);
        free(c->env_vals[i]);
    }
    free(c->env_keys);
    free(c->env_vals);
    free(c);
}

int noor_proc_res_ok(void *raw) { return raw ? ((__NoorProcRes *)raw)->ok : 0; }
int noor_proc_res_status(void *raw) { return raw ? ((__NoorProcRes *)raw)->status : -1; }
void *noor_proc_res_stdout_ptr(void *raw) { return raw ? (void *)((__NoorProcRes *)raw)->stdout_buf : (void *)0; }
long long noor_proc_res_stdout_len(void *raw) { return raw ? ((__NoorProcRes *)raw)->stdout_len : 0LL; }
void *noor_proc_res_stderr_ptr(void *raw) { return raw ? (void *)((__NoorProcRes *)raw)->stderr_buf : (void *)0; }
long long noor_proc_res_stderr_len(void *raw) { return raw ? ((__NoorProcRes *)raw)->stderr_len : 0LL; }
void *noor_proc_res_error_ptr(void *raw) { return raw ? (void *)((__NoorProcRes *)raw)->error_msg : (void *)0; }
void noor_proc_res_free(void *raw) {
    __NoorProcRes *r = (__NoorProcRes *)raw;
    if (!r) return;
    free(r->stdout_buf);
    free(r->stderr_buf);
    free(r->error_msg);
    free(r);
}

static int __noor_proc_buf_append(char **buf, size_t *len, size_t *cap, const char *chunk, size_t n) {
    if (n == 0) return 0;
    if (*len + n > *cap) {
        size_t next_cap = *cap ? *cap * 2 : 1024;
        while (next_cap < *len + n) next_cap *= 2;
        char *next = (char *)realloc(*buf, next_cap);
        if (!next) return -1;
        *buf = next;
        *cap = next_cap;
    }
    memcpy(*buf + *len, chunk, n);
    *len += n;
    return 0;
}

#ifndef _WIN32
static void __noor_proc_child_exec(__NoorProcCmd *c, int err_write_fd) {
    if (c->cwd && chdir(c->cwd) != 0) {
        int e = errno;
        ssize_t _w = write(err_write_fd, &e, sizeof(e));
        (void)_w;
        _exit(127);
    }
    for (size_t i = 0; i < c->env_len; i++) {
        setenv(c->env_keys[i], c->env_vals[i], 1);
    }
    char **argv = (char **)malloc((c->arg_len + 2) * sizeof(char *));
    if (!argv) _exit(127);
    argv[0] = c->program;
    for (size_t i = 0; i < c->arg_len; i++) argv[i + 1] = c->args[i];
    argv[c->arg_len + 1] = (char *)0;
    execvp(c->program, argv);
    int e = errno;
    ssize_t _w = write(err_write_fd, &e, sizeof(e));
    (void)_w;
    _exit(127);
}

void *noor_proc_cmd_run_capture(void *raw) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c) return (void *)0;
    __NoorProcRes *res = (__NoorProcRes *)calloc(1, sizeof(__NoorProcRes));
    if (!res) return (void *)0;

    int out_p[2] = {-1, -1};
    int err_p[2] = {-1, -1};
    int exec_p[2] = {-1, -1};
    if (pipe(out_p) != 0 || pipe(err_p) != 0 || pipe(exec_p) != 0) {
        if (out_p[0] >= 0) { close(out_p[0]); close(out_p[1]); }
        if (err_p[0] >= 0) { close(err_p[0]); close(err_p[1]); }
        if (exec_p[0] >= 0) { close(exec_p[0]); close(exec_p[1]); }
        res->error_msg = __noor_proc_strdup("pipe() failed");
        return (void *)res;
    }
    fcntl(exec_p[1], F_SETFD, FD_CLOEXEC);

    pid_t pid = fork();
    if (pid < 0) {
        close(out_p[0]); close(out_p[1]);
        close(err_p[0]); close(err_p[1]);
        close(exec_p[0]); close(exec_p[1]);
        res->error_msg = __noor_proc_strdup("fork() failed");
        return (void *)res;
    }
    if (pid == 0) {
        close(out_p[0]);
        close(err_p[0]);
        close(exec_p[0]);
        dup2(out_p[1], STDOUT_FILENO);
        dup2(err_p[1], STDERR_FILENO);
        close(out_p[1]);
        close(err_p[1]);
        __noor_proc_child_exec(c, exec_p[1]);
    }

    close(out_p[1]);
    close(err_p[1]);
    close(exec_p[1]);

    int child_errno = 0;
    ssize_t en = read(exec_p[0], &child_errno, sizeof(child_errno));
    close(exec_p[0]);

    size_t out_len = 0, out_cap = 0;
    size_t err_len = 0, err_cap = 0;
    int out_open = 1, err_open = 1;
    char tmp[4096];
    while (out_open || err_open) {
        struct pollfd pfds[2];
        int nfds = 0;
        int out_idx = -1, err_idx = -1;
        if (out_open) {
            out_idx = nfds;
            pfds[nfds].fd = out_p[0];
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            nfds++;
        }
        if (err_open) {
            err_idx = nfds;
            pfds[nfds].fd = err_p[0];
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            nfds++;
        }
        int pr = poll(pfds, (nfds_t)nfds, -1);
        if (pr < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (out_idx >= 0 && (pfds[out_idx].revents & (POLLIN | POLLHUP | POLLERR))) {
            ssize_t r = read(out_p[0], tmp, sizeof(tmp));
            if (r > 0) {
                __noor_proc_buf_append(&res->stdout_buf, &out_len, &out_cap, tmp, (size_t)r);
            } else {
                close(out_p[0]);
                out_open = 0;
            }
        }
        if (err_idx >= 0 && (pfds[err_idx].revents & (POLLIN | POLLHUP | POLLERR))) {
            ssize_t r = read(err_p[0], tmp, sizeof(tmp));
            if (r > 0) {
                __noor_proc_buf_append(&res->stderr_buf, &err_len, &err_cap, tmp, (size_t)r);
            } else {
                close(err_p[0]);
                err_open = 0;
            }
        }
    }
    if (out_open) close(out_p[0]);
    if (err_open) close(err_p[0]);

    int wstatus = 0;
    while (waitpid(pid, &wstatus, 0) < 0 && errno == EINTR) {}

    if (en == (ssize_t)sizeof(child_errno)) {
        res->ok = 0;
        res->error_msg = __noor_proc_strdup(strerror(child_errno));
        return (void *)res;
    }

    res->ok = 1;
    res->stdout_len = (long long)out_len;
    res->stderr_len = (long long)err_len;
    if (WIFEXITED(wstatus)) {
        res->status = WEXITSTATUS(wstatus);
    } else if (WIFSIGNALED(wstatus)) {
        res->status = 128 + WTERMSIG(wstatus);
    } else {
        res->status = -1;
    }
    return (void *)res;
}

int noor_proc_cmd_run_status(void *raw) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c) return -1;
    int exec_p[2] = {-1, -1};
    if (pipe(exec_p) != 0) return -1;
    fcntl(exec_p[1], F_SETFD, FD_CLOEXEC);

    pid_t pid = fork();
    if (pid < 0) {
        close(exec_p[0]); close(exec_p[1]);
        return -1;
    }
    if (pid == 0) {
        close(exec_p[0]);
        __noor_proc_child_exec(c, exec_p[1]);
    }
    close(exec_p[1]);
    int child_errno = 0;
    ssize_t en = read(exec_p[0], &child_errno, sizeof(child_errno));
    close(exec_p[0]);

    int wstatus = 0;
    while (waitpid(pid, &wstatus, 0) < 0 && errno == EINTR) {}
    if (en == (ssize_t)sizeof(child_errno)) return -1;
    if (WIFEXITED(wstatus)) return WEXITSTATUS(wstatus);
    if (WIFSIGNALED(wstatus)) return 128 + WTERMSIG(wstatus);
    return -1;
}
#else
typedef struct {
    HANDLE pipe_r;
    char *buf;
    size_t len;
    size_t cap;
} __NoorWinPipeDrain;

static DWORD WINAPI __noor_win_drain_pipe(LPVOID arg) {
    __NoorWinPipeDrain *d = (__NoorWinPipeDrain *)arg;
    char tmp[4096];
    DWORD got = 0;
    while (ReadFile(d->pipe_r, tmp, sizeof(tmp), &got, NULL) && got > 0) {
        __noor_proc_buf_append(&d->buf, &d->len, &d->cap, tmp, (size_t)got);
    }
    return 0;
}

static char *__noor_proc_build_win_cmdline(__NoorProcCmd *c) {
    size_t len = 0, cap = 128;
    char *buf = (char *)malloc(cap);
    if (!buf) return (char *)0;
    for (size_t idx = 0; idx <= c->arg_len; idx++) {
        const char *s = (idx == 0) ? c->program : c->args[idx - 1];
        if (idx > 0) __noor_proc_buf_append(&buf, &len, &cap, " ", 1);
        __noor_proc_buf_append(&buf, &len, &cap, "\"", 1);
        for (const char *p = s; *p; p++) {
            if (*p == '"') __noor_proc_buf_append(&buf, &len, &cap, "\\\"", 2);
            else __noor_proc_buf_append(&buf, &len, &cap, p, 1);
        }
        __noor_proc_buf_append(&buf, &len, &cap, "\"", 1);
    }
    __noor_proc_buf_append(&buf, &len, &cap, "\0", 1);
    return buf;
}

void *noor_proc_cmd_run_capture(void *raw) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c) return (void *)0;
    __NoorProcRes *res = (__NoorProcRes *)calloc(1, sizeof(__NoorProcRes));
    if (!res) return (void *)0;

    SECURITY_ATTRIBUTES sa;
    sa.nLength = sizeof(SECURITY_ATTRIBUTES);
    sa.bInheritHandle = TRUE;
    sa.lpSecurityDescriptor = NULL;

    HANDLE out_r = NULL, out_w = NULL, err_r = NULL, err_w = NULL;
    if (!CreatePipe(&out_r, &out_w, &sa, 0) || !CreatePipe(&err_r, &err_w, &sa, 0)) {
        if (out_r) CloseHandle(out_r);
        if (out_w) CloseHandle(out_w);
        if (err_r) CloseHandle(err_r);
        if (err_w) CloseHandle(err_w);
        res->error_msg = __noor_proc_strdup("CreatePipe failed");
        return (void *)res;
    }
    SetHandleInformation(out_r, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(err_r, HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si));
    ZeroMemory(&pi, sizeof(pi));
    si.cb = sizeof(si);
    si.hStdOutput = out_w;
    si.hStdError = err_w;
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    si.dwFlags |= STARTF_USESTDHANDLES;

    for (size_t i = 0; i < c->env_len; i++) _putenv_s(c->env_keys[i], c->env_vals[i]);
    char *cmdline = __noor_proc_build_win_cmdline(c);
    BOOL ok = CreateProcessA(NULL, cmdline, NULL, NULL, TRUE, 0, NULL, c->cwd, &si, &pi);
    free(cmdline);
    CloseHandle(out_w);
    CloseHandle(err_w);
    if (!ok) {
        CloseHandle(out_r);
        CloseHandle(err_r);
        res->error_msg = __noor_proc_strdup("CreateProcessA failed");
        return (void *)res;
    }

    __NoorWinPipeDrain err_drain = { err_r, (char *)0, 0, 0 };
    HANDLE err_thread = CreateThread(NULL, 0, __noor_win_drain_pipe, &err_drain, 0, NULL);

    size_t out_len = 0, out_cap = 0;
    char tmp[4096];
    DWORD got = 0;
    while (ReadFile(out_r, tmp, sizeof(tmp), &got, NULL) && got > 0) {
        __noor_proc_buf_append(&res->stdout_buf, &out_len, &out_cap, tmp, (size_t)got);
    }
    if (err_thread) {
        WaitForSingleObject(err_thread, INFINITE);
        CloseHandle(err_thread);
    } else {
        __noor_win_drain_pipe(&err_drain);
    }
    res->stderr_buf = err_drain.buf;
    size_t err_len = err_drain.len;
    CloseHandle(out_r);
    CloseHandle(err_r);
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);

    res->ok = 1;
    res->status = (int)code;
    res->stdout_len = (long long)out_len;
    res->stderr_len = (long long)err_len;
    return (void *)res;
}

int noor_proc_cmd_run_status(void *raw) {
    __NoorProcCmd *c = (__NoorProcCmd *)raw;
    if (!c) return -1;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si));
    ZeroMemory(&pi, sizeof(pi));
    si.cb = sizeof(si);
    for (size_t i = 0; i < c->env_len; i++) _putenv_s(c->env_keys[i], c->env_vals[i]);
    char *cmdline = __noor_proc_build_win_cmdline(c);
    BOOL ok = CreateProcessA(NULL, cmdline, NULL, NULL, FALSE, 0, NULL, c->cwd, &si, &pi);
    free(cmdline);
    if (!ok) return -1;
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    return (int)code;
}
#endif
"#,
    );
}

pub(super) fn emit_math_runtime(out: &mut String) {
    out.push_str(
        r#"#include <math.h>

double noor_math_inf(void) { return (double)INFINITY; }
double noor_math_nan(void) { return (double)NAN; }
int noor_math_is_nan(double x) { return isnan(x) ? 1 : 0; }
int noor_math_is_inf(double x) { return isinf(x) ? 1 : 0; }
int noor_math_is_finite(double x) { return isfinite(x) ? 1 : 0; }
double noor_math_abs(double x) { return fabs(x); }
double noor_math_min(double a, double b) { return fmin(a, b); }
double noor_math_max(double a, double b) { return fmax(a, b); }
double noor_math_floor(double x) { return floor(x); }
double noor_math_ceil(double x) { return ceil(x); }
double noor_math_round(double x) { return round(x); }
double noor_math_trunc(double x) { return trunc(x); }
double noor_math_fmod(double x, double y) { return fmod(x, y); }
double noor_math_sqrt(double x) { return sqrt(x); }
double noor_math_cbrt(double x) { return cbrt(x); }
double noor_math_pow(double base, double exp) { return pow(base, exp); }
double noor_math_hypot(double x, double y) { return hypot(x, y); }
double noor_math_exp(double x) { return exp(x); }
double noor_math_exp2(double x) { return exp2(x); }
double noor_math_ln(double x) { return log(x); }
double noor_math_log2(double x) { return log2(x); }
double noor_math_log10(double x) { return log10(x); }
double noor_math_sin(double x) { return sin(x); }
double noor_math_cos(double x) { return cos(x); }
double noor_math_tan(double x) { return tan(x); }
double noor_math_asin(double x) { return asin(x); }
double noor_math_acos(double x) { return acos(x); }
double noor_math_atan(double x) { return atan(x); }
double noor_math_atan2(double y, double x) { return atan2(y, x); }
double noor_math_sinh(double x) { return sinh(x); }
double noor_math_cosh(double x) { return cosh(x); }
double noor_math_tanh(double x) { return tanh(x); }
"#,
    );
}

pub(super) fn emit_rand_runtime(out: &mut String) {
    out.push_str(
        r#"#include <stdint.h>
#include <time.h>
#if defined(_WIN32)
#include <windows.h>
#include <process.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

static uint64_t __noor_rand_mix64(uint64_t z) {
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

long long noor_rand_os_seed(void) {
    static uint64_t fallback_seq = 0;
    uint64_t val = 0;
    int got = 0;
#if defined(_WIN32)
    LARGE_INTEGER perf;
    QueryPerformanceCounter(&perf);
    val = ((uint64_t)perf.QuadPart) ^ ((uint64_t)GetCurrentProcessId() << 32) ^ ((uint64_t)GetTickCount64() << 16);
    val ^= (uint64_t)(uintptr_t)&val;
    got = 1;
#else
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd >= 0) {
        ssize_t n = read(fd, &val, sizeof(val));
        close(fd);
        if (n == (ssize_t)sizeof(val)) {
            got = 1;
        }
    }
#endif
    if (!got) {
        fallback_seq += 0x9e3779b97f4a7c15ULL;
        val = ((uint64_t)time(0) << 32) ^ (uint64_t)clock() ^ fallback_seq ^ (uint64_t)(uintptr_t)&val;
#if !defined(_WIN32)
        val ^= ((uint64_t)getpid() << 17);
#endif
    }
    return (long long)__noor_rand_mix64(val);
}

long long noor_rand_step(long long state) {
    return (long long)((uint64_t)state + 0x9e3779b97f4a7c15ULL);
}

long long noor_rand_mix(long long state) {
    return (long long)__noor_rand_mix64((uint64_t)state);
}

double noor_rand_to_float(long long bits) {
    return (double)((uint64_t)bits >> 11) * (1.0 / 9007199254740992.0);
}

long long noor_rand_bound_try(long long bits, long long bound) {
    if (bound <= 0) return -1;
    uint64_t ubound = (uint64_t)bound;
    uint64_t threshold = (0ULL - ubound) % ubound;
    uint64_t u = (uint64_t)bits;
    if (u < threshold) return -1;
    return (long long)(u % ubound);
}
"#,
    );
}

pub(super) fn emit_bytes_runtime(out: &mut String) {
    out.push_str(
        r#"#include <stdint.h>

long long noor_bytes_byte_at(long long v, long long shift) {
    unsigned int sh = (unsigned int)(shift & 63LL);
    return (long long)(((uint64_t)v >> sh) & 0xFFULL);
}

long long noor_bytes_or_shift(long long acc, long long byte, long long shift) {
    unsigned int sh = (unsigned int)(shift & 63LL);
    return (long long)((uint64_t)acc | (((uint64_t)(byte & 0xFFLL)) << sh));
}

long long noor_bytes_crc32_step(long long crc, long long byte) {
    uint32_t c = ((uint32_t)crc) ^ ((uint32_t)(byte & 0xFFLL));
    for (int i = 0; i < 8; i++) {
        uint32_t mask = (uint32_t)(-(int32_t)(c & 1U));
        c = (c >> 1) ^ (0xEDB88320U & mask);
    }
    return (long long)c;
}

long long noor_bytes_crc32_finish(long long crc) {
    return (long long)(((uint32_t)crc) ^ 0xFFFFFFFFU);
}
"#,
    );
}

pub(super) fn emit_crypto_runtime(out: &mut String) {
    out.push_str(
        r#"#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if defined(_WIN32)
#include <windows.h>
#include <wincrypt.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

static void __noor_crypto_zero(void *p, size_t n) {
    volatile unsigned char *vp = (volatile unsigned char *)p;
    for (size_t i = 0; i < n; i++) vp[i] = 0;
}

static inline uint32_t __noor_rotr32(uint32_t x, unsigned int n) {
    return (x >> n) | (x << (32U - n));
}

static const uint32_t __noor_sha256_k[64] = {
    0x428a2f98U, 0x71374491U, 0xb5c0fbcfU, 0xe9b5dba5U, 0x3956c25bU, 0x59f111f1U, 0x923f82a4U, 0xab1c5ed5U,
    0xd807aa98U, 0x12835b01U, 0x243185beU, 0x550c7dc3U, 0x72be5d74U, 0x80deb1feU, 0x9bdc06a7U, 0xc19bf174U,
    0xe49b69c1U, 0xefbe4786U, 0x0fc19dc6U, 0x240ca1ccU, 0x2de92c6fU, 0x4a7484aaU, 0x5cb0a9dcU, 0x76f988daU,
    0x983e5152U, 0xa831c66dU, 0xb00327c8U, 0xbf597fc7U, 0xc6e00bf3U, 0xd5a79147U, 0x06ca6351U, 0x14292967U,
    0x27b70a85U, 0x2e1b2138U, 0x4d2c6dfcU, 0x53380d13U, 0x650a7354U, 0x766a0abbU, 0x81c2c92eU, 0x92722c85U,
    0xa2bfe8a1U, 0xa81a664bU, 0xc24b8b70U, 0xc76c51a3U, 0xd192e819U, 0xd6990624U, 0xf40e3585U, 0x106aa070U,
    0x19a4c116U, 0x1e376c08U, 0x2748774cU, 0x34b0bcb5U, 0x391c0cb3U, 0x4ed8aa4aU, 0x5b9cca4fU, 0x682e6ff3U,
    0x748f82eeU, 0x78a5636fU, 0x84c87814U, 0x8cc70208U, 0x90befffaU, 0xa4506cebU, 0xbef9a3f7U, 0xc67178f2U
};

typedef struct {
    uint32_t h[8];
    uint8_t buf[64];
    size_t buf_len;
    uint64_t total_bits;
} __NoorSha256Ctx;

static void __noor_sha256_compress(__NoorSha256Ctx *ctx, const uint8_t block[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)block[i * 4] << 24)
             | ((uint32_t)block[i * 4 + 1] << 16)
             | ((uint32_t)block[i * 4 + 2] << 8)
             | ((uint32_t)block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = __noor_rotr32(w[i - 15], 7) ^ __noor_rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = __noor_rotr32(w[i - 2], 17) ^ __noor_rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->h[0], b = ctx->h[1], c = ctx->h[2], d = ctx->h[3];
    uint32_t e = ctx->h[4], f = ctx->h[5], g = ctx->h[6], h = ctx->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = __noor_rotr32(e, 6) ^ __noor_rotr32(e, 11) ^ __noor_rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + S1 + ch + __noor_sha256_k[i] + w[i];
        uint32_t S0 = __noor_rotr32(a, 2) ^ __noor_rotr32(a, 13) ^ __noor_rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = S0 + maj;
        h = g; g = f; f = e; e = d + temp1;
        d = c; c = b; b = a; a = temp1 + temp2;
    }
    ctx->h[0] += a; ctx->h[1] += b; ctx->h[2] += c; ctx->h[3] += d;
    ctx->h[4] += e; ctx->h[5] += f; ctx->h[6] += g; ctx->h[7] += h;
}

static void __noor_sha256_init(__NoorSha256Ctx *ctx) {
    ctx->h[0] = 0x6a09e667U; ctx->h[1] = 0xbb67ae85U;
    ctx->h[2] = 0x3c6ef372U; ctx->h[3] = 0xa54ff53aU;
    ctx->h[4] = 0x510e527fU; ctx->h[5] = 0x9b05688cU;
    ctx->h[6] = 0x1f83d9abU; ctx->h[7] = 0x5be0cd19U;
    ctx->buf_len = 0;
    ctx->total_bits = 0;
}

static void __noor_sha256_update(__NoorSha256Ctx *ctx, const uint8_t *data, size_t len) {
    ctx->total_bits += (uint64_t)len * 8ULL;
    size_t off = 0;
    if (ctx->buf_len > 0) {
        size_t take = 64 - ctx->buf_len;
        if (take > len) take = len;
        memcpy(ctx->buf + ctx->buf_len, data, take);
        ctx->buf_len += take;
        off += take;
        if (ctx->buf_len == 64) {
            __noor_sha256_compress(ctx, ctx->buf);
            ctx->buf_len = 0;
        }
    }
    while (off + 64 <= len) {
        __noor_sha256_compress(ctx, data + off);
        off += 64;
    }
    if (off < len) {
        ctx->buf_len = len - off;
        memcpy(ctx->buf, data + off, ctx->buf_len);
    }
}

static void __noor_sha256_final(__NoorSha256Ctx *ctx, uint8_t out[32]) {
    ctx->buf[ctx->buf_len++] = 0x80U;
    if (ctx->buf_len > 56) {
        while (ctx->buf_len < 64) ctx->buf[ctx->buf_len++] = 0;
        __noor_sha256_compress(ctx, ctx->buf);
        ctx->buf_len = 0;
    }
    while (ctx->buf_len < 56) ctx->buf[ctx->buf_len++] = 0;
    for (int i = 0; i < 8; i++) {
        ctx->buf[56 + i] = (uint8_t)((ctx->total_bits >> (56 - i * 8)) & 0xFFU);
    }
    __noor_sha256_compress(ctx, ctx->buf);
    for (int i = 0; i < 8; i++) {
        out[i * 4]     = (uint8_t)((ctx->h[i] >> 24) & 0xFFU);
        out[i * 4 + 1] = (uint8_t)((ctx->h[i] >> 16) & 0xFFU);
        out[i * 4 + 2] = (uint8_t)((ctx->h[i] >> 8) & 0xFFU);
        out[i * 4 + 3] = (uint8_t)(ctx->h[i] & 0xFFU);
    }
    __noor_crypto_zero(ctx, sizeof(*ctx));
}

static void __noor_sha256_oneshot(const uint8_t *data, size_t len, uint8_t out[32]) {
    __NoorSha256Ctx ctx;
    __noor_sha256_init(&ctx);
    if (len > 0 && data) __noor_sha256_update(&ctx, data, len);
    __noor_sha256_final(&ctx, out);
}

static void __noor_hmac_sha256_oneshot(
    const uint8_t *key, size_t key_len,
    const uint8_t *data, size_t data_len,
    uint8_t out[32]
) {
    uint8_t k_block[64];
    memset(k_block, 0, 64);
    if (key_len > 64) {
        __noor_sha256_oneshot(key, key_len, k_block);
    } else if (key_len > 0 && key) {
        memcpy(k_block, key, key_len);
    }
    uint8_t ipad[64], opad[64];
    for (int i = 0; i < 64; i++) {
        ipad[i] = (uint8_t)(k_block[i] ^ 0x36U);
        opad[i] = (uint8_t)(k_block[i] ^ 0x5cU);
    }
    uint8_t inner[32];
    __NoorSha256Ctx ctx;
    __noor_sha256_init(&ctx);
    __noor_sha256_update(&ctx, ipad, 64);
    if (data_len > 0 && data) __noor_sha256_update(&ctx, data, data_len);
    __noor_sha256_final(&ctx, inner);

    __noor_sha256_init(&ctx);
    __noor_sha256_update(&ctx, opad, 64);
    __noor_sha256_update(&ctx, inner, 32);
    __noor_sha256_final(&ctx, out);

    __noor_crypto_zero(k_block, 64);
    __noor_crypto_zero(ipad, 64);
    __noor_crypto_zero(opad, 64);
    __noor_crypto_zero(inner, 32);
}

static void *__noor_bytes_to_hex_alloc(const uint8_t *bytes, size_t n) {
    static const char hex[] = "0123456789abcdef";
    char *out = (char *)malloc(n * 2 + 1);
    if (!out) return 0;
    for (size_t i = 0; i < n; i++) {
        out[i * 2]     = hex[(bytes[i] >> 4) & 0x0FU];
        out[i * 2 + 1] = hex[bytes[i] & 0x0FU];
    }
    out[n * 2] = '\0';
    return (void *)out;
}

void *noor_crypto_sha256_hex(const char *data, long long len) {
    uint8_t digest[32];
    size_t n = (len > 0) ? (size_t)len : 0;
    __noor_sha256_oneshot((const uint8_t *)data, n, digest);
    void *hex = __noor_bytes_to_hex_alloc(digest, 32);
    __noor_crypto_zero(digest, 32);
    return hex;
}

void *noor_crypto_sha256_raw(const char *data, long long len) {
    uint8_t *digest = (uint8_t *)malloc(32);
    if (!digest) return 0;
    size_t n = (len > 0) ? (size_t)len : 0;
    __noor_sha256_oneshot((const uint8_t *)data, n, digest);
    return (void *)digest;
}

void *noor_crypto_hmac_sha256_hex(const char *key, long long key_len, const char *data, long long data_len) {
    uint8_t digest[32];
    size_t kn = (key_len > 0) ? (size_t)key_len : 0;
    size_t dn = (data_len > 0) ? (size_t)data_len : 0;
    __noor_hmac_sha256_oneshot((const uint8_t *)key, kn, (const uint8_t *)data, dn, digest);
    void *hex = __noor_bytes_to_hex_alloc(digest, 32);
    __noor_crypto_zero(digest, 32);
    return hex;
}

void *noor_crypto_hmac_sha256_raw(const char *key, long long key_len, const char *data, long long data_len) {
    uint8_t *digest = (uint8_t *)malloc(32);
    if (!digest) return 0;
    size_t kn = (key_len > 0) ? (size_t)key_len : 0;
    size_t dn = (data_len > 0) ? (size_t)data_len : 0;
    __noor_hmac_sha256_oneshot((const uint8_t *)key, kn, (const uint8_t *)data, dn, digest);
    return (void *)digest;
}

int noor_crypto_ct_eq(const char *a, long long a_len, const char *b, long long b_len) {
    if (a_len < 0 || b_len < 0 || a_len != b_len) return 0;
    unsigned char diff = 0;
    for (long long i = 0; i < a_len; i++) {
        diff |= (unsigned char)((unsigned char)a[i] ^ (unsigned char)b[i]);
    }
    return (diff == 0) ? 1 : 0;
}

void *noor_crypto_random_hex(long long num_bytes) {
    if (num_bytes <= 0 || num_bytes > 1024) return 0;
    size_t n = (size_t)num_bytes;
    uint8_t *raw = (uint8_t *)malloc(n);
    if (!raw) return 0;
    int ok = 0;
#if defined(_WIN32)
    HCRYPTPROV prov = 0;
    if (CryptAcquireContextA(&prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT)) {
        if (CryptGenRandom(prov, (DWORD)n, raw)) ok = 1;
        CryptReleaseContext(prov, 0);
    }
#else
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd >= 0) {
        size_t got = 0;
        while (got < n) {
            ssize_t r = read(fd, raw + got, n - got);
            if (r <= 0) break;
            got += (size_t)r;
        }
        close(fd);
        if (got == n) ok = 1;
    }
#endif
    void *hex = ok ? __noor_bytes_to_hex_alloc(raw, n) : 0;
    __noor_crypto_zero(raw, n);
    free(raw);
    return hex;
}

void noor_crypto_free(void *p, long long len) {
    if (!p) return;
    if (len > 0) __noor_crypto_zero(p, (size_t)len);
    free(p);
}
"#,
    );
}

pub(super) fn uses_pthread(program: &IrProgram) -> bool {
    !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
        || !program.lifted_threads.is_empty()
        || !program.lifted_scope_spawns.is_empty()
}

pub(super) fn uses_string_or_list(program: &IrProgram) -> bool {
    !program.lists.is_empty()
        || !program.maps.is_empty()
        || !program.pools.is_empty()
        || !program.handles.is_empty()
        || !program.shares.is_empty()
        || !program.weaks.is_empty()
        || !program.mutexes.is_empty()
        || !program.rwlocks.is_empty()
        || !program.threads.is_empty()
        || !program.channels.is_empty()
        || program_has_expr(program, &|e| matches!(e.kind, IrExprKind::Assert { .. }))
        || !program.arena_refs.is_empty()
        || uses_span(program)
        || uses_arena(program)
        || uses_string(program)
}

pub(super) fn uses_span(program: &IrProgram) -> bool {
    fn ty_has_span(ty: Type) -> bool {
        ty == Type::Span
    }
    fn stmts_have_span(stmts: &[IrStmt]) -> bool {
        crate::ir::visit::find_in_stmts(
            stmts,
            &mut |s| match s {
                IrStmt::Let { ty, .. } if ty_has_span(*ty) => Some(()),
                IrStmt::Return { value: Some((_, t)), .. } if ty_has_span(*t) => Some(()),
                IrStmt::For { elem_ty, .. } if ty_has_span(*elem_ty) => Some(()),
                IrStmt::Match { scrutinee_ty, .. } if ty_has_span(*scrutinee_ty) => Some(()),
                _ => None,
            },
            &mut |e| {
                (ty_has_span(e.ty)
                    || matches!(
                        e.kind,
                        IrExprKind::SpanNew { .. }
                            | IrExprKind::StringSlice { .. }
                            | IrExprKind::StringTrySlice { .. }
                            | IrExprKind::ArenaAllocStr { .. }
                            | IrExprKind::ArenaSlice { .. }
                    ))
                .then_some(())
            },
        )
        .is_some()
    }

    program
        .structs
        .iter()
        .any(|s| s.fields.iter().any(|f| f.ty == Type::Span))
        || program
            .enums
            .iter()
            .any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::Span)))
        || program.lists.iter().any(|l| l.elem_ty == Type::Span)
        || program
            .maps
            .iter()
            .any(|m| m.key_ty == Type::Span || m.val_ty == Type::Span)
        || program.pools.iter().any(|p| p.elem_ty == Type::Span)
        || program.handles.iter().any(|h| h.elem_ty == Type::Span)
        || program.arena_refs.iter().any(|a| a.elem_ty == Type::Span)
        || program.functions.iter().any(|f| {
            ty_has_span(f.return_type) || stmts_have_span(&f.body)
        })
        || program
            .callbacks
            .iter()
            .any(|cb| ty_has_span(cb.return_type) || stmts_have_span(&cb.body))
}

pub(super) fn uses_arena(program: &IrProgram) -> bool {
    fn stmts_have_arena(stmts: &[IrStmt]) -> bool {
        crate::ir::visit::find_in_stmts(
            stmts,
            &mut |s| match s {
                IrStmt::Let { ty, value, .. }
                    if *ty == Type::Arena || matches!(value.kind, IrExprKind::ArenaNew) =>
                {
                    Some(())
                }
                _ => None,
            },
            &mut |_| None,
        )
        .is_some()
    }
    !program.arena_refs.is_empty()
        || program.functions.iter().any(|f| {
            f.params
                .iter()
                .any(|p| matches!(p, IrParam::Value { ty: Type::Arena, .. }))
                || stmts_have_arena(&f.body)
        })
        || program
            .callbacks
            .iter()
            .any(|cb| stmts_have_arena(&cb.body))
}


pub(super) fn emit_arena_ref_helpers(
    out: &mut String,
    ar: &crate::typecheck::MonoArenaRefDef,
    program: &IrProgram,
) {
    let rc = &ar.c_name;
    let elem_c = c_type(ar.elem_ty, program);
    writeln!(
        out,
        "NOOR_UNUSED static inline noor_{rc} noor_arena_alloc_{rc}(noor_Arena a, {elem_c} val) {{"
    )
    .unwrap();
    writeln!(out, "    noor_{rc} r = {{ 0ULL, 0U, 0U }};").unwrap();
    writeln!(
        out,
        "    {elem_c} *slot = ({elem_c} *)noor_arena_alloc_raw(a, sizeof({elem_c}), __alignof__({elem_c}), &r.gen, &r.chunk, &r.off);"
    )
    .unwrap();
    writeln!(out, "    *slot = val;").unwrap();
    writeln!(out, "    return r;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline {elem_c} *noor_arena_ptr_{rc}(noor_Arena a, noor_{rc} r) {{"
    )
    .unwrap();
    writeln!(
        out,
        "    noor_ArenaState *st = a.state; if (NOOR_UNLIKELY(!st || r.gen == 0ULL || r.gen != st->gen || (noor_usize)r.chunk >= st->num_chunks || (noor_usize)r.off + sizeof({elem_c}) > st->chunks[r.chunk].used)) noor_panic(\"stale or invalid ArenaRef\");"
    )
    .unwrap();
    writeln!(
        out,
        "    return ({elem_c} *)(st->chunks[r.chunk].data + r.off);"
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_arena_set_{rc}(noor_Arena a, noor_{rc} r, {elem_c} val) {{"
    )
    .unwrap();
    writeln!(out, "    *noor_arena_ptr_{rc}(a, r) = val;").unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "NOOR_UNUSED static inline void noor_arena_with_mut_{rc}(noor_Arena a, noor_{rc} r, void *__env, void (*__cb)(void *, {elem_c} *)) {{"
    )
    .unwrap();
    writeln!(out, "    {elem_c} *p = noor_arena_ptr_{rc}(a, r);").unwrap();
    writeln!(out, "    __cb(__env, p);").unwrap();
    writeln!(out, "}}").unwrap();
    writeln!(out).unwrap();
}



pub(super) fn uses_string(program: &IrProgram) -> bool {
    fn ty_has_str(ty: Type) -> bool {
        ty == Type::String
    }
    fn expr_has_str(expr: &IrExpr) -> bool {
        if ty_has_str(expr.ty) {
            return true;
        }
        match &expr.kind {
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Clone { expr: base }
            | IrExprKind::Print { arg: base }
            | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base } => expr_has_str(base),
            IrExprKind::ListLit { items, .. } => items.iter().any(expr_has_str),
            IrExprKind::Index { base, index } => expr_has_str(base) || expr_has_str(index),
            IrExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_has_str(&f.value)),
            IrExprKind::EnumLit { fields, .. } => fields.iter().any(expr_has_str),
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => expr_has_str(left) || expr_has_str(right),
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => args.iter().any(|a| match a {
                IrCallArg::Value { expr, .. } => expr_has_str(expr),
                IrCallArg::CallbackLiteral { .. } | IrCallArg::CallbackParam { .. } => false,
            }),
            IrExprKind::ListPush { list, item } => expr_has_str(list) || expr_has_str(item),
            IrExprKind::ListPop { list, .. } => expr_has_str(list),
            IrExprKind::ListSwap { list, i, j } => {
                expr_has_str(list) || expr_has_str(i) || expr_has_str(j)
            }
            IrExprKind::ListWithPairMut {
                list,
                i,
                j,
                elem_ty,
                ..
            } => ty_has_str(*elem_ty) || expr_has_str(list) || expr_has_str(i) || expr_has_str(j),
            IrExprKind::StringSlice { s, span }
            | IrExprKind::StringTrySlice { s, span, .. } => expr_has_str(s) || expr_has_str(span),
            IrExprKind::ArenaAllocStr { arena, s } => expr_has_str(arena) || expr_has_str(s),
            IrExprKind::ArenaSlice { arena, span } => expr_has_str(arena) || expr_has_str(span),
            IrExprKind::ArenaBytesUsed { arena } => expr_has_str(arena),
            IrExprKind::ArenaAlloc { arena, val, .. } => expr_has_str(arena) || expr_has_str(val),
            IrExprKind::ArenaGet { arena, r, .. } => expr_has_str(arena) || expr_has_str(r),
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                expr_has_str(arena) || expr_has_str(r) || expr_has_str(val)
            }
            IrExprKind::ArenaWithMut { arena, r, .. } => expr_has_str(arena) || expr_has_str(r),
            IrExprKind::SpanNew { start, len } => expr_has_str(start) || expr_has_str(len),
            IrExprKind::SpanStart { expr }
            | IrExprKind::SpanLen { expr }
            | IrExprKind::MapLen { expr } => expr_has_str(expr),
            IrExprKind::MapContains { map, key }
            | IrExprKind::MapRemove { map, key, .. }
            | IrExprKind::MapWith { map, key, .. }
            | IrExprKind::MapWithMut { map, key, .. } => expr_has_str(map) || expr_has_str(key),
            IrExprKind::MapInsert { map, key, val } => {
                expr_has_str(map) || expr_has_str(key) || expr_has_str(val)
            }
            IrExprKind::MapUpsert {
                map,
                key,
                default_val,
                ..
            } => expr_has_str(map) || expr_has_str(key) || expr_has_str(default_val),
            IrExprKind::PoolLen { expr } => expr_has_str(expr),
            IrExprKind::PoolInsert { pool, val, .. } => expr_has_str(pool) || expr_has_str(val),
            IrExprKind::PoolContains { pool, handle }
            | IrExprKind::PoolRemove { pool, handle, .. }
            | IrExprKind::PoolGet { pool, handle }
            | IrExprKind::PoolTryGet { pool, handle, .. }
            | IrExprKind::ListTryGet { list: pool, index: handle, .. }
            | IrExprKind::MapTryGet { map: pool, key: handle, .. }
            | IrExprKind::PoolWith { pool, handle, .. }
            | IrExprKind::PoolWithMut { pool, handle, .. } => {
                expr_has_str(pool) || expr_has_str(handle)
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => {
                expr_has_str(pool) || expr_has_str(h1) || expr_has_str(h2)
            }
            IrExprKind::MutexNew { val, .. }
            | IrExprKind::RwLockNew { val, .. } => expr_has_str(val),
            IrExprKind::ChannelSend { channel: a, val: b }
            | IrExprKind::SenderSend { sender: a, val: b } => expr_has_str(a) || expr_has_str(b),
            IrExprKind::MutexLock { mutex: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockRead { rwlock: e, .. }
            | IrExprKind::RwLockWrite { rwlock: e, .. }
            | IrExprKind::RwLockGet { expr: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. }
            | IrExprKind::SharedGet { expr: e }
            | IrExprKind::SharedDowngrade { expr: e, .. }
            | IrExprKind::SharedStrongCount { expr: e }
            | IrExprKind::SharedWeakCount { expr: e }
            | IrExprKind::WeakUpgrade { weak: e, .. }
            | IrExprKind::WeakStrongCount { expr: e }
            | IrExprKind::WeakWeakCount { expr: e } => expr_has_str(e),
            IrExprKind::SharedNew { val, .. } => expr_has_str(val),
            IrExprKind::SharedWith { shared, .. } => expr_has_str(shared),
            IrExprKind::SpawnThread { captures, .. } => {
                captures.iter().any(|c| ty_has_str(c.ty) || expr_has_str(&c.value))
            }
            _ => false,
        }
    }
    fn stmts_have_str(stmts: &[IrStmt]) -> bool {
        stmts.iter().any(|s| match s {
            IrStmt::Let { ty, value, .. } => ty_has_str(*ty) || expr_has_str(value),
            IrStmt::Assign { target, value, .. } => expr_has_str(target) || expr_has_str(value),
            IrStmt::DropDirect { ty, .. } | IrStmt::DropIfFlag { ty, .. } => ty_has_str(*ty),
            IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => expr_has_str(expr),
            IrStmt::Return { value, drops } => {
                value.as_ref().is_some_and(|(e, t)| ty_has_str(*t) || expr_has_str(e))
                    || stmts_have_str(drops)
            }
            IrStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                expr_has_str(cond)
                    || stmts_have_str(then_body)
                    || else_body.as_deref().is_some_and(stmts_have_str)
            }
            IrStmt::While { cond, body } => expr_has_str(cond) || stmts_have_str(body),
            IrStmt::ForRange {
                start, end, body, ..
            } => expr_has_str(start) || expr_has_str(end) || stmts_have_str(body),
            IrStmt::For {
                elem_ty,
                iter,
                body,
                ..
            } => ty_has_str(*elem_ty) || expr_has_str(iter) || stmts_have_str(body),
            IrStmt::Scope(body)
            | IrStmt::SyncScope { body, .. }
            | IrStmt::AsyncScope { body, .. } => stmts_have_str(body),
            IrStmt::Match {
                expr,
                scrutinee_ty,
                arms,
                ..
            } => {
                ty_has_str(*scrutinee_ty)
                    || expr_has_str(expr)
                    || arms.iter().any(|a| stmts_have_str(&a.body))
            }
            _ => false,
        })
    }

    fn param_has_str(p: &IrParam) -> bool {
        match p {
            IrParam::Value { ty, .. } => ty_has_str(*ty),
            IrParam::Callback { sig, .. } => {
                ty_has_str(sig.return_type) || sig.params.iter().any(|cp| ty_has_str(cp.ty))
            }
        }
    }

    program
        .structs
        .iter()
        .any(|s| s.fields.iter().any(|f| f.ty == Type::String))
        || program
            .enums
            .iter()
            .any(|e| e.variants.iter().any(|v| v.fields.contains(&Type::String)))
        || program.lists.iter().any(|l| l.elem_ty == Type::String)
        || program
            .maps
            .iter()
            .any(|m| m.key_ty == Type::String || m.val_ty == Type::String)
        || program.pools.iter().any(|p| p.elem_ty == Type::String)
        || program.handles.iter().any(|h| h.elem_ty == Type::String)
        || program.shares.iter().any(|s| s.elem_ty == Type::String)
        || program.weaks.iter().any(|w| w.elem_ty == Type::String)
        || program.mutexes.iter().any(|m| m.elem_ty == Type::String)
        || program.rwlocks.iter().any(|r| r.elem_ty == Type::String)
        || program.threads.iter().any(|t| t.ret_ty == Type::String)
        || program.channels.iter().any(|c| c.elem_ty == Type::String)
        || program.functions.iter().any(|f| {
            ty_has_str(f.return_type)
                || f.params.iter().any(param_has_str)
                || stmts_have_str(&f.body)
        })
        || program.callbacks.iter().any(|cb| {
            ty_has_str(cb.return_type)
                || cb.params.iter().any(param_has_str)
                || stmts_have_str(&cb.body)
        })
        || program.lifted_threads.iter().any(|th| {
            ty_has_str(th.return_type)
                || th.captures.iter().any(|(_, _, t)| ty_has_str(*t))
                || stmts_have_str(&th.body)
        })
        || program.lifted_scope_spawns.iter().any(|sp| {
            sp.captures.iter().any(|(_, c)| match &c.kind {
                IrCaptureKind::Value { ty, .. } => ty_has_str(*ty),
                IrCaptureKind::Callback { .. } => false,
            }) || stmts_have_str(&sp.body)
        })
}

pub(super) fn collect_used_clones(program: &IrProgram) -> HashSet<Type> {
    fn mark_type(ty: Type, program: &IrProgram, set: &mut HashSet<Type>) {
        if !matches!(
            ty,
            Type::String
                | Type::Struct(_)
                | Type::Enum(_)
                | Type::List(_)
                | Type::Map(_)
                | Type::Pool(_)
                | Type::Shared(_)
                | Type::Weak(_)
                | Type::Channel(_)
                | Type::Sender(_)
                | Type::Receiver(_)
        ) || !set.insert(ty)
        {
            return;
        }
        match ty {
            Type::Struct(sid) => {
                for f in &program.structs[sid.0].fields {
                    mark_type(f.ty, program, set);
                }
            }
            Type::Enum(eid) => {
                for v in &program.enums[eid.0].variants {
                    for &fty in &v.fields {
                        mark_type(fty, program, set);
                    }
                }
            }
            Type::List(lid) => {
                mark_type(program.lists[lid.0].elem_ty, program, set);
            }
            Type::Map(mid) => {
                let m = &program.maps[mid.0];
                mark_type(m.key_ty, program, set);
                mark_type(m.val_ty, program, set);
            }
            Type::Pool(pid) => {
                mark_type(program.pools[pid.0].elem_ty, program, set);
            }
            _ => {}
        }
    }

    fn scan_expr(expr: &IrExpr, program: &IrProgram, set: &mut HashSet<Type>) {
        match &expr.kind {
            IrExprKind::Clone { expr: inner } => {
                mark_type(inner.ty, program, set);
                scan_expr(inner, program, set);
            }
            IrExprKind::FieldAccess { base, .. }
            | IrExprKind::Unary { expr: base, .. }
        | IrExprKind::Cast { expr: base, .. }
            | IrExprKind::Print { arg: base }
            | IrExprKind::Println { arg: base }
        | IrExprKind::Assert { cond: base, .. }
            | IrExprKind::StringLen { expr: base }
            | IrExprKind::ListLen { expr: base } => scan_expr(base, program, set),
            IrExprKind::ListLit { items, .. } => {
                for i in items {
                    scan_expr(i, program, set);
                }
            }
            IrExprKind::Index { base, index } => {
                scan_expr(base, program, set);
                scan_expr(index, program, set);
            }
            IrExprKind::StructLit { fields, .. } => {
                for f in fields {
                    scan_expr(&f.value, program, set);
                }
            }
            IrExprKind::EnumLit { fields, .. } => {
                for f in fields {
                    scan_expr(f, program, set);
                }
            }
            IrExprKind::Binary { left, right, .. }
            | IrExprKind::StringConcat { left, right } => {
                scan_expr(left, program, set);
                scan_expr(right, program, set);
            }
            IrExprKind::Call { args, .. } | IrExprKind::CallbackCall { args, .. } => {
                for a in args {
                    if let IrCallArg::Value { expr, .. } = a {
                        scan_expr(expr, program, set);
                    }
                }
            }
            IrExprKind::ListPush { list, item } => {
                scan_expr(list, program, set);
                scan_expr(item, program, set);
            }
            IrExprKind::ListPop { list, .. }
            | IrExprKind::Await { future: list, .. }
            | IrExprKind::BlockOn { future: list, .. }
            | IrExprKind::SpawnTask { future: list, .. }
            | IrExprKind::SleepMs { ms: list, .. } => scan_expr(list, program, set),
            IrExprKind::JoinFutures { f1, f2, .. }
            | IrExprKind::SelectFutures { f1, f2, .. } => {
                scan_expr(f1, program, set);
                scan_expr(f2, program, set);
            }
            IrExprKind::ListSwap { list, i, j } | IrExprKind::ListWithPairMut { list, i, j, .. } => {
                scan_expr(list, program, set);
                scan_expr(i, program, set);
                scan_expr(j, program, set);
            }
            IrExprKind::StringSlice { s, span } | IrExprKind::StringTrySlice { s, span, .. } => {
                scan_expr(s, program, set);
                scan_expr(span, program, set);
            }
            IrExprKind::ArenaAllocStr { arena, s } => {
                scan_expr(arena, program, set);
                scan_expr(s, program, set);
            }
            IrExprKind::ArenaSlice { arena, span } => {
                scan_expr(arena, program, set);
                scan_expr(span, program, set);
            }
            IrExprKind::ArenaAlloc { arena, val, .. } => {
                scan_expr(arena, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::ArenaGet { arena, r, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
            }
            IrExprKind::ArenaSet { arena, r, val, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::ArenaWithMut { arena, r, .. } => {
                scan_expr(arena, program, set);
                scan_expr(r, program, set);
            }
            IrExprKind::MapLen { expr } => scan_expr(expr, program, set),
            IrExprKind::MapContains { map, key }
            | IrExprKind::MapRemove { map, key, .. }
            | IrExprKind::MapWith { map, key, .. }
            | IrExprKind::MapWithMut { map, key, .. } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
            }
            IrExprKind::MapInsert { map, key, val } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::MapUpsert {
                map,
                key,
                default_val,
                ..
            } => {
                scan_expr(map, program, set);
                scan_expr(key, program, set);
                scan_expr(default_val, program, set);
            }
            IrExprKind::PoolLen { expr } => scan_expr(expr, program, set),
            IrExprKind::PoolInsert { pool, val, .. } => {
                scan_expr(pool, program, set);
                scan_expr(val, program, set);
            }
            IrExprKind::PoolContains { pool, handle }
            | IrExprKind::PoolRemove { pool, handle, .. }
            | IrExprKind::PoolGet { pool, handle }
            | IrExprKind::PoolTryGet { pool, handle, .. }
            | IrExprKind::ListTryGet { list: pool, index: handle, .. }
            | IrExprKind::MapTryGet { map: pool, key: handle, .. }
            | IrExprKind::PoolWith { pool, handle, .. }
            | IrExprKind::PoolWithMut { pool, handle, .. } => {
                scan_expr(pool, program, set);
                scan_expr(handle, program, set);
            }
            IrExprKind::PoolWithPairMut { pool, h1, h2, .. } => {
                scan_expr(pool, program, set);
                scan_expr(h1, program, set);
                scan_expr(h2, program, set);
            }
            IrExprKind::SharedNew { val, .. } => scan_expr(val, program, set),
            IrExprKind::SharedWith { shared, .. } => scan_expr(shared, program, set),
            IrExprKind::SharedGet { expr }
            | IrExprKind::SharedDowngrade { expr, .. }
            | IrExprKind::SharedStrongCount { expr }
            | IrExprKind::SharedWeakCount { expr }
            | IrExprKind::WeakStrongCount { expr }
            | IrExprKind::WeakWeakCount { expr } => scan_expr(expr, program, set),
            IrExprKind::WeakUpgrade { weak, .. } => scan_expr(weak, program, set),
            IrExprKind::MutexNew { val, .. } | IrExprKind::RwLockNew { val, .. } => {
                scan_expr(val, program, set)
            }
            IrExprKind::MutexLock { mutex: e, .. }
            | IrExprKind::MutexGet { expr: e }
            | IrExprKind::RwLockRead { rwlock: e, .. }
            | IrExprKind::RwLockWrite { rwlock: e, .. }
            | IrExprKind::RwLockGet { expr: e }
            | IrExprKind::ThreadJoin { thread: e }
            | IrExprKind::ChannelSender { channel: e, .. }
            | IrExprKind::ChannelReceiver { channel: e, .. }
            | IrExprKind::ChannelRecv { channel: e, .. }
            | IrExprKind::ChannelClose { channel: e }
            | IrExprKind::SenderClose { sender: e }
            | IrExprKind::ReceiverRecv { receiver: e, .. } => scan_expr(e, program, set),
            IrExprKind::ChannelSend { channel: a, val: b }
            | IrExprKind::SenderSend { sender: a, val: b } => {
                scan_expr(a, program, set);
                scan_expr(b, program, set);
            }
            IrExprKind::SpawnThread { captures, .. } => {
                for c in captures {
                    scan_expr(&c.value, program, set);
                }
            }
            _ => {}
        }
    }

    fn scan_stmts(stmts: &[IrStmt], program: &IrProgram, set: &mut HashSet<Type>) {
        for s in stmts {
            match s {
                IrStmt::Let { value, .. } | IrStmt::Assign { value, .. } => {
                    scan_expr(value, program, set);
                }
                IrStmt::DropTemp { expr } | IrStmt::Expr(expr) => scan_expr(expr, program, set),
                IrStmt::Return { value, drops } => {
                    if let Some((e, _)) = value {
                        scan_expr(e, program, set);
                    }
                    scan_stmts(drops, program, set);
                }
                IrStmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    scan_expr(cond, program, set);
                    scan_stmts(then_body, program, set);
                    if let Some(eb) = else_body {
                        scan_stmts(eb, program, set);
                    }
                }
                IrStmt::While { cond, body } => {
                    scan_expr(cond, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::For { iter, body, .. } => {
                    scan_expr(iter, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::ForRange {
                    start, end, body, ..
                } => {
                    scan_expr(start, program, set);
                    scan_expr(end, program, set);
                    scan_stmts(body, program, set);
                }
                IrStmt::Scope(body)
                | IrStmt::SyncScope { body, .. }
                | IrStmt::AsyncScope { body, .. } => {
                    scan_stmts(body, program, set);
                }
                IrStmt::Match { expr, arms, .. } => {
                    scan_expr(expr, program, set);
                    for arm in arms {
                        scan_stmts(&arm.body, program, set);
                    }
                }
                _ => {}
            }
        }
    }

    let mut set = HashSet::new();
    for cb in &program.callbacks {
        scan_stmts(&cb.body, program, &mut set);
    }
    for th in &program.lifted_threads {
        scan_stmts(&th.body, program, &mut set);
    }
    for sp in &program.lifted_scope_spawns {
        scan_stmts(&sp.body, program, &mut set);
    }
    for f in &program.functions {
        scan_stmts(&f.body, program, &mut set);
    }
    set
}

pub(super) fn is_handle_niche_option(e: &MonoEnumDef) -> Option<Type> {
    if e.drop_fn.is_none()
        && e.c_name.starts_with("Option__")
        && e.variants.len() == 2
        && e.variants[0].name == "Some"
        && e.variants[0].fields.len() == 1
        && matches!(e.variants[0].fields[0], Type::Handle(_))
        && e.variants[1].name == "None"
        && e.variants[1].fields.is_empty()
    {
        Some(e.variants[0].fields[0])
    } else {
        None
    }
}

