#include <stdlib.h>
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
