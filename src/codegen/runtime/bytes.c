#include <stdint.h>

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
