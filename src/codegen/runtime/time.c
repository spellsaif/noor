#ifdef _WIN32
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
