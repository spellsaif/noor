#include <stdint.h>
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
