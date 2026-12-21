#include <stdlib.h>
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
