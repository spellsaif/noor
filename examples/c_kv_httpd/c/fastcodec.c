#include "fastcodec.h"

long long fastcodec_fnv1a64(const char *s) {
    uint64_t h = 14695981039346656037ULL;
    if (!s) return 0;
    while (*s) {
        h ^= (uint64_t)(unsigned char)(*s++);
        h *= 1099511628211ULL;
    }
    return (long long)(h & 0x7FFFFFFFFFFFFFFFULL);
}

long long fastcodec_checksum(const char *s, long long len) {
    uint64_t acc = 0x9E3779B97F4A7C15ULL;
    if (!s || len <= 0) return 0;
    for (long long i = 0; i < len; ++i) {
        acc = (acc * 31ULL) ^ (uint64_t)(unsigned char)s[i];
    }
    return (long long)(acc & 0x7FFFFFFFFFFFFFFFULL);
}
