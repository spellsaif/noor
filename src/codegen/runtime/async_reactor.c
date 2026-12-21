#ifdef _WIN32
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
#define NOOR_REACTOR_INLINE_CAP 64
NOOR_TLS static long long __noor_next_wake_ms = -1LL;
NOOR_TLS static int __noor_yielded = 0;
typedef struct __NoorWatchFd { int fd; short events; } __NoorWatchFd;
NOOR_TLS static __NoorWatchFd __noor_watch_inline[NOOR_REACTOR_INLINE_CAP];
NOOR_TLS static __NoorWatchFd *__noor_watch_fds = 0;
NOOR_TLS static int __noor_watch_count = 0;
NOOR_TLS static int __noor_watch_cap = 0;
#ifdef _WIN32
NOOR_TLS static WSAPOLLFD __noor_pfds_inline[NOOR_REACTOR_INLINE_CAP];
NOOR_TLS static WSAPOLLFD *__noor_pfds = 0;
#else
NOOR_TLS static struct pollfd __noor_pfds_inline[NOOR_REACTOR_INLINE_CAP];
NOOR_TLS static struct pollfd *__noor_pfds = 0;
#endif
NOOR_TLS static int __noor_pfds_cap = 0;

NOOR_UNUSED void noor_reactor_watch_fd(int fd, int write_mode) {
    if (fd < 0) return;
    if (!__noor_watch_fds) {
        __noor_watch_fds = __noor_watch_inline;
        __noor_watch_cap = NOOR_REACTOR_INLINE_CAP;
    }
    short ev = write_mode ? POLLOUT : POLLIN;
    for (int i = 0; i < __noor_watch_count; i++) {
        if (__noor_watch_fds[i].fd == fd) {
            __noor_watch_fds[i].events |= ev;
            return;
        }
    }
    if (__noor_watch_count >= __noor_watch_cap) {
        int next_cap = __noor_watch_cap > 0 ? __noor_watch_cap * 2 : NOOR_REACTOR_INLINE_CAP;
        __NoorWatchFd *next;
        if (__noor_watch_fds == __noor_watch_inline) {
            next = (__NoorWatchFd *)malloc((size_t)next_cap * sizeof(__NoorWatchFd));
            if (NOOR_UNLIKELY(!next)) abort();
            memcpy(next, __noor_watch_inline, (size_t)__noor_watch_count * sizeof(__NoorWatchFd));
        } else {
            next = (__NoorWatchFd *)realloc(__noor_watch_fds, (size_t)next_cap * sizeof(__NoorWatchFd));
            if (NOOR_UNLIKELY(!next)) abort();
        }
        __noor_watch_fds = next;
        __noor_watch_cap = next_cap;
    }
    __noor_watch_fds[__noor_watch_count].fd = fd;
    __noor_watch_fds[__noor_watch_count].events = ev;
    __noor_watch_count++;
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
    if (NOOR_UNLIKELY(!node)) abort();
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
        int reached_stop = (cur == stop_at);
        int done = cur->poll(cur->frame);
        __NoorTaskNode *next = cur->next;
        if (done) {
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
    if (__noor_watch_fds && __noor_watch_fds != __noor_watch_inline) {
        free(__noor_watch_fds);
    }
    __noor_watch_fds = 0;
    __noor_watch_cap = 0;
    if (__noor_pfds && __noor_pfds != __noor_pfds_inline) {
        free(__noor_pfds);
    }
    __noor_pfds = 0;
    __noor_pfds_cap = 0;
}

typedef struct __NoorReactorFrame {
    long long prev_next_wake_ms;
    int prev_yielded;
    __NoorTaskNode *prev_task_head;
    __NoorTaskNode *prev_task_tail;
    __NoorWatchFd *prev_watch_fds;
    int prev_watch_count;
    int prev_watch_cap;
#ifdef _WIN32
    WSAPOLLFD *prev_pfds;
#else
    struct pollfd *prev_pfds;
#endif
    int prev_pfds_cap;
} __NoorReactorFrame;

NOOR_UNUSED static inline void __noor_reactor_enter(__NoorReactorFrame *rf) {
    rf->prev_next_wake_ms = __noor_next_wake_ms;
    rf->prev_yielded = __noor_yielded;
    rf->prev_task_head = __noor_task_head;
    rf->prev_task_tail = __noor_task_tail;
    if (__noor_watch_count > 0 && __noor_watch_fds == __noor_watch_inline) {
        __NoorWatchFd *spilled = (__NoorWatchFd *)malloc((size_t)__noor_watch_count * sizeof(__NoorWatchFd));
        if (NOOR_UNLIKELY(!spilled)) abort();
        memcpy(spilled, __noor_watch_inline, (size_t)__noor_watch_count * sizeof(__NoorWatchFd));
        rf->prev_watch_fds = spilled;
        rf->prev_watch_count = __noor_watch_count;
        rf->prev_watch_cap = __noor_watch_count;
    } else if (__noor_watch_fds == __noor_watch_inline) {
        rf->prev_watch_fds = 0;
        rf->prev_watch_count = 0;
        rf->prev_watch_cap = 0;
    } else {
        rf->prev_watch_fds = __noor_watch_fds;
        rf->prev_watch_count = __noor_watch_count;
        rf->prev_watch_cap = __noor_watch_cap;
    }
    if (__noor_pfds == __noor_pfds_inline) {
        rf->prev_pfds = 0;
        rf->prev_pfds_cap = 0;
    } else {
        rf->prev_pfds = __noor_pfds;
        rf->prev_pfds_cap = __noor_pfds_cap;
    }
    __noor_next_wake_ms = -1LL;
    __noor_yielded = 0;
    __noor_task_head = 0;
    __noor_task_tail = 0;
    __noor_watch_fds = 0;
    __noor_watch_count = 0;
    __noor_watch_cap = 0;
    __noor_pfds = 0;
    __noor_pfds_cap = 0;
}

NOOR_UNUSED static inline void __noor_reactor_leave(__NoorReactorFrame *rf) {
    __noor_reactor_drain_tasks();
    __noor_next_wake_ms = rf->prev_next_wake_ms;
    __noor_yielded = rf->prev_yielded;
    __noor_task_head = rf->prev_task_head;
    __noor_task_tail = rf->prev_task_tail;
    __noor_watch_fds = rf->prev_watch_fds;
    __noor_watch_count = rf->prev_watch_count;
    __noor_watch_cap = rf->prev_watch_cap;
    __noor_pfds = rf->prev_pfds;
    __noor_pfds_cap = rf->prev_pfds_cap;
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
        if (!__noor_pfds) {
            __noor_pfds = __noor_pfds_inline;
            __noor_pfds_cap = NOOR_REACTOR_INLINE_CAP;
        }
#ifdef _WIN32
        if (__noor_watch_count > __noor_pfds_cap) {
            int next_cap = __noor_pfds_cap > 0 ? __noor_pfds_cap : NOOR_REACTOR_INLINE_CAP;
            while (next_cap < __noor_watch_count) next_cap *= 2;
            WSAPOLLFD *next = (__noor_pfds == __noor_pfds_inline)
                ? (WSAPOLLFD *)malloc((size_t)next_cap * sizeof(WSAPOLLFD))
                : (WSAPOLLFD *)realloc(__noor_pfds, (size_t)next_cap * sizeof(WSAPOLLFD));
            if (NOOR_UNLIKELY(!next)) abort();
            __noor_pfds = next;
            __noor_pfds_cap = next_cap;
        }
        for (int i = 0; i < __noor_watch_count; i++) {
            __noor_pfds[i].fd = (SOCKET)__noor_watch_fds[i].fd;
            __noor_pfds[i].events = __noor_watch_fds[i].events;
            __noor_pfds[i].revents = 0;
        }
        WSAPoll(__noor_pfds, (ULONG)__noor_watch_count, timeout_ms);
#else
        if (__noor_watch_count > __noor_pfds_cap) {
            int next_cap = __noor_pfds_cap > 0 ? __noor_pfds_cap : NOOR_REACTOR_INLINE_CAP;
            while (next_cap < __noor_watch_count) next_cap *= 2;
            struct pollfd *next = (__noor_pfds == __noor_pfds_inline)
                ? (struct pollfd *)malloc((size_t)next_cap * sizeof(struct pollfd))
                : (struct pollfd *)realloc(__noor_pfds, (size_t)next_cap * sizeof(struct pollfd));
            if (NOOR_UNLIKELY(!next)) abort();
            __noor_pfds = next;
            __noor_pfds_cap = next_cap;
        }
        for (int i = 0; i < __noor_watch_count; i++) {
            __noor_pfds[i].fd = __noor_watch_fds[i].fd;
            __noor_pfds[i].events = __noor_watch_fds[i].events;
            __noor_pfds[i].revents = 0;
        }
        poll(__noor_pfds, (nfds_t)__noor_watch_count, timeout_ms);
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
