#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <windows.h>
#include <stdlib.h>
#include <string.h>
typedef HMODULE noor_tls_lib_t;
static noor_tls_lib_t noor_tls_dlopen(const char *name) { return LoadLibraryA(name); }
static void *noor_tls_dlsym(noor_tls_lib_t lib, const char *sym) { return (void *)GetProcAddress(lib, sym); }
static void noor_tls_close_socket(int fd) { closesocket((SOCKET)fd); }
static int noor_tls_is_timeout_err(void) {
    int e = WSAGetLastError();
    return (e == WSAETIMEDOUT || e == WSAEWOULDBLOCK) ? 1 : 0;
}
#else
#include <dlfcn.h>
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
typedef void *noor_tls_lib_t;
static noor_tls_lib_t noor_tls_dlopen(const char *name) { return dlopen(name, RTLD_LAZY | RTLD_LOCAL); }
static void *noor_tls_dlsym(noor_tls_lib_t lib, const char *sym) { return dlsym(lib, sym); }
static void noor_tls_close_socket(int fd) { close(fd); }
static int noor_tls_is_timeout_err(void) {
    return (errno == EAGAIN || errno == EWOULDBLOCK) ? 1 : 0;
}
#endif

typedef struct {
    int loaded;
    int ok;
    const void *(*TLS_client_method)(void);
    void *(*SSL_CTX_new)(const void *);
    void (*SSL_CTX_free)(void *);
    int (*SSL_CTX_set_default_verify_paths)(void *);
    int (*SSL_CTX_load_verify_locations)(void *, const char *, const char *);
    void (*SSL_CTX_set_verify)(void *, int, void *);
    unsigned long long (*SSL_CTX_set_options)(void *, unsigned long long);
    void *(*SSL_new)(void *);
    void (*SSL_free)(void *);
    int (*SSL_set_fd)(void *, int);
    long (*SSL_ctrl)(void *, int, long, void *);
    int (*SSL_set1_host)(void *, const char *);
    int (*SSL_connect)(void *);
    int (*SSL_read)(void *, void *, int);
    int (*SSL_write)(void *, const void *, int);
    int (*SSL_shutdown)(void *);
    int (*SSL_get_error)(const void *, int);
} NoorTlsApi;

static NoorTlsApi __noor_tls_api = {0};

static int __noor_tls_load(void) {
    if (__noor_tls_api.loaded) return __noor_tls_api.ok;
    __noor_tls_api.loaded = 1;
    static const char *const candidates[] = {
#ifdef _WIN32
        "libssl-3-x64.dll",
        "libssl-1_1-x64.dll",
        "libssl-3.dll",
        "libssl-1_1.dll",
#elif defined(__APPLE__)
        "libssl.3.dylib",
        "/opt/homebrew/opt/openssl@3/lib/libssl.3.dylib",
        "/usr/local/opt/openssl@3/lib/libssl.3.dylib",
        "libssl.dylib",
#else
        "libssl.so.3",
        "libssl.so.1.1",
        "libssl.so",
#endif
        (const char *)0
    };
    noor_tls_lib_t lib = (noor_tls_lib_t)0;
    for (int i = 0; candidates[i] != (const char *)0; i++) {
        lib = noor_tls_dlopen(candidates[i]);
        if (lib) break;
    }
    if (!lib) return 0;

    __noor_tls_api.TLS_client_method = (const void *(*)(void))noor_tls_dlsym(lib, "TLS_client_method");
    __noor_tls_api.SSL_CTX_new = (void *(*)(const void *))noor_tls_dlsym(lib, "SSL_CTX_new");
    __noor_tls_api.SSL_CTX_free = (void (*)(void *))noor_tls_dlsym(lib, "SSL_CTX_free");
    __noor_tls_api.SSL_CTX_set_default_verify_paths = (int (*)(void *))noor_tls_dlsym(lib, "SSL_CTX_set_default_verify_paths");
    __noor_tls_api.SSL_CTX_load_verify_locations = (int (*)(void *, const char *, const char *))noor_tls_dlsym(lib, "SSL_CTX_load_verify_locations");
    __noor_tls_api.SSL_CTX_set_verify = (void (*)(void *, int, void *))noor_tls_dlsym(lib, "SSL_CTX_set_verify");
    __noor_tls_api.SSL_CTX_set_options = (unsigned long long (*)(void *, unsigned long long))noor_tls_dlsym(lib, "SSL_CTX_set_options");
    __noor_tls_api.SSL_new = (void *(*)(void *))noor_tls_dlsym(lib, "SSL_new");
    __noor_tls_api.SSL_free = (void (*)(void *))noor_tls_dlsym(lib, "SSL_free");
    __noor_tls_api.SSL_set_fd = (int (*)(void *, int))noor_tls_dlsym(lib, "SSL_set_fd");
    __noor_tls_api.SSL_ctrl = (long (*)(void *, int, long, void *))noor_tls_dlsym(lib, "SSL_ctrl");
    __noor_tls_api.SSL_set1_host = (int (*)(void *, const char *))noor_tls_dlsym(lib, "SSL_set1_host");
    __noor_tls_api.SSL_connect = (int (*)(void *))noor_tls_dlsym(lib, "SSL_connect");
    __noor_tls_api.SSL_read = (int (*)(void *, void *, int))noor_tls_dlsym(lib, "SSL_read");
    __noor_tls_api.SSL_write = (int (*)(void *, const void *, int))noor_tls_dlsym(lib, "SSL_write");
    __noor_tls_api.SSL_shutdown = (int (*)(void *))noor_tls_dlsym(lib, "SSL_shutdown");
    __noor_tls_api.SSL_get_error = (int (*)(const void *, int))noor_tls_dlsym(lib, "SSL_get_error");

    if (!__noor_tls_api.TLS_client_method || !__noor_tls_api.SSL_CTX_new ||
        !__noor_tls_api.SSL_CTX_free || !__noor_tls_api.SSL_CTX_set_default_verify_paths ||
        !__noor_tls_api.SSL_CTX_load_verify_locations || !__noor_tls_api.SSL_CTX_set_verify ||
        !__noor_tls_api.SSL_new || !__noor_tls_api.SSL_free || !__noor_tls_api.SSL_set_fd ||
        !__noor_tls_api.SSL_ctrl || !__noor_tls_api.SSL_set1_host || !__noor_tls_api.SSL_connect ||
        !__noor_tls_api.SSL_read || !__noor_tls_api.SSL_write || !__noor_tls_api.SSL_shutdown ||
        !__noor_tls_api.SSL_get_error) {
        return 0;
    }
    __noor_tls_api.ok = 1;
    return 1;
}

typedef struct {
    void *ctx;
    void *ssl;
    int fd;
} NoorTlsConn;

int noor_tls_available(void) {
    return __noor_tls_load();
}

void *noor_tls_connect_fd(int fd, const char *host, const char *ca_file, int verify) {
    if (fd < 0 || !__noor_tls_load()) return (void *)0;
    const void *method = __noor_tls_api.TLS_client_method();
    if (!method) return (void *)0;
    void *ctx = __noor_tls_api.SSL_CTX_new(method);
    if (!ctx) return (void *)0;
    if (__noor_tls_api.SSL_CTX_set_options) {
        /* SSL_OP_IGNORE_UNEXPECTED_EOF (1ULL << 7) for OpenSSL 3.x interop */
        __noor_tls_api.SSL_CTX_set_options(ctx, 0x80ULL);
    }

    if (verify) {
        if (ca_file && ca_file[0] != '\0') {
            if (__noor_tls_api.SSL_CTX_load_verify_locations(ctx, ca_file, (const char *)0) != 1) {
                __noor_tls_api.SSL_CTX_free(ctx);
                return (void *)0;
            }
        } else {
            if (__noor_tls_api.SSL_CTX_set_default_verify_paths(ctx) != 1) {
                __noor_tls_api.SSL_CTX_free(ctx);
                return (void *)0;
            }
        }
        __noor_tls_api.SSL_CTX_set_verify(ctx, 1, (void *)0);
    } else {
        __noor_tls_api.SSL_CTX_set_verify(ctx, 0, (void *)0);
    }

    void *ssl = __noor_tls_api.SSL_new(ctx);
    if (!ssl) {
        __noor_tls_api.SSL_CTX_free(ctx);
        return (void *)0;
    }
    if (host && host[0] != '\0') {
        /* SSL_CTRL_SET_TLSEXT_HOSTNAME (55), TLSEXT_NAMETYPE_host_name (0) */
        __noor_tls_api.SSL_ctrl(ssl, 55, 0L, (void *)host);
        if (verify) {
            if (__noor_tls_api.SSL_set1_host(ssl, host) != 1) {
                __noor_tls_api.SSL_free(ssl);
                __noor_tls_api.SSL_CTX_free(ctx);
                return (void *)0;
            }
        }
    }
    if (__noor_tls_api.SSL_set_fd(ssl, fd) != 1) {
        __noor_tls_api.SSL_free(ssl);
        __noor_tls_api.SSL_CTX_free(ctx);
        return (void *)0;
    }
    if (__noor_tls_api.SSL_connect(ssl) != 1) {
        __noor_tls_api.SSL_free(ssl);
        __noor_tls_api.SSL_CTX_free(ctx);
        return (void *)0;
    }

    NoorTlsConn *conn = (NoorTlsConn *)malloc(sizeof(NoorTlsConn));
    if (!conn) {
        __noor_tls_api.SSL_shutdown(ssl);
        __noor_tls_api.SSL_free(ssl);
        __noor_tls_api.SSL_CTX_free(ctx);
        return (void *)0;
    }
    conn->ctx = ctx;
    conn->ssl = ssl;
    conn->fd = fd;
    return (void *)conn;
}

long long noor_tls_read(void *handle, void *buf, noor_usize len) {
    if (!handle || !__noor_tls_api.ok) return -1LL;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    int req = (len > 2147483647ULL) ? 2147483647 : (int)len;
    int n = __noor_tls_api.SSL_read(conn->ssl, buf, req);
    if (n > 0) return (long long)n;
    int err = __noor_tls_api.SSL_get_error(conn->ssl, n);
    if (err == 6) return 0LL; /* SSL_ERROR_ZERO_RETURN */
    if (n == 0 && err == 5) return 0LL; /* clean EOF without close_notify */
    if (err == 2 || err == 3 || (err == 5 && noor_tls_is_timeout_err())) return -2LL;
    return -1LL;
}

long long noor_tls_write(void *handle, void *buf, noor_usize len) {
    if (!handle || !__noor_tls_api.ok) return -1LL;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    int req = (len > 2147483647ULL) ? 2147483647 : (int)len;
    int n = __noor_tls_api.SSL_write(conn->ssl, (const void *)buf, req);
    if (n > 0) return (long long)n;
    return -1LL;
}

void *noor_tls_connect(const char *host, int port, const char *ca_file, int verify) {
    int fd = noor_net_tcp_connect(host, port);
    if (fd < 0) return (void *)0;
    void *h = noor_tls_connect_fd(fd, host, ca_file, verify);
    if (!h) {
        noor_net_tcp_close(fd);
        return (void *)0;
    }
    return h;
}
int noor_tls_set_read_timeout(void *handle, long long ms) {
    if (!handle) return -1;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    return noor_net_tcp_set_read_timeout(conn->fd, ms);
}
int noor_tls_set_write_timeout(void *handle, long long ms) {
    if (!handle) return -1;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    return noor_net_tcp_set_write_timeout(conn->fd, ms);
}
int noor_tls_set_nodelay(void *handle, int enabled) {
    if (!handle) return -1;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    return noor_net_tcp_set_nodelay(conn->fd, enabled);
}

void noor_tls_close(void *handle) {
    if (!handle) return;
    NoorTlsConn *conn = (NoorTlsConn *)handle;
    if (__noor_tls_api.ok) {
        if (conn->ssl) {
            __noor_tls_api.SSL_shutdown(conn->ssl);
            __noor_tls_api.SSL_free(conn->ssl);
        }
        if (conn->ctx) {
            __noor_tls_api.SSL_CTX_free(conn->ctx);
        }
    }
    if (conn->fd >= 0) {
        noor_tls_close_socket(conn->fd);
    }
    free(conn);
}
