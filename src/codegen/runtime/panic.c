#ifdef __TINYC__
#include <stdatomic.h>
#define __builtin_unreachable() ((void)0)
#endif
#if defined(__TINYC__)
#define NOOR_CPU_PAUSE() ((void)0)
#elif defined(__x86_64__) || defined(__i386__)
#define NOOR_CPU_PAUSE() __builtin_ia32_pause()
#elif defined(__aarch64__) || defined(__arm__)
#define NOOR_CPU_PAUSE() __asm__ __volatile__("yield" ::: "memory")
#else
#define NOOR_CPU_PAUSE() ((void)0)
#endif
#if defined(__SANITIZE_THREAD__)
#define NOOR_TSAN_ENABLED 1
#elif defined(__has_feature)
#if __has_feature(thread_sanitizer)
#define NOOR_TSAN_ENABLED 1
#endif
#endif
#ifdef NOOR_TSAN_ENABLED
#define NOOR_STORE_SEQ_FENCE(ptr, val) __atomic_store_n((ptr), (val), __ATOMIC_SEQ_CST)
#else
#define NOOR_STORE_SEQ_FENCE(ptr, val) do { __atomic_store_n((ptr), (val), __ATOMIC_RELEASE); __atomic_thread_fence(__ATOMIC_SEQ_CST); } while (0)
#endif
#if defined(__GNUC__) || defined(__clang__)
#define NOOR_LIKELY(x) __builtin_expect(!!(x), 1)
#define NOOR_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define NOOR_UNUSED __attribute__((unused))
#ifndef __TINYC__
#define NOOR_NOINLINE __attribute__((noinline))
#else
#define NOOR_NOINLINE
#endif
__attribute__((cold, noreturn))
#else
#define NOOR_LIKELY(x) (x)
#define NOOR_UNLIKELY(x) (x)
#define NOOR_UNUSED
#define NOOR_NOINLINE
#endif
NOOR_UNUSED static inline void noor_panic(const char *msg) {
    printf("noor panic: %s\n", msg);
    fflush(0);
    abort();
}

NOOR_UNUSED static inline long long noor_sdiv_i64(long long a, long long b) {
    if (NOOR_UNLIKELY(b == 0LL)) noor_panic("integer division by zero");
    if (NOOR_UNLIKELY(a == (-9223372036854775807LL - 1LL) && b == -1LL)) noor_panic("integer division overflow");
    return a / b;
}
NOOR_UNUSED static inline long long noor_smod_i64(long long a, long long b) {
    if (NOOR_UNLIKELY(b == 0LL)) noor_panic("integer modulo by zero");
    if (NOOR_UNLIKELY(a == (-9223372036854775807LL - 1LL) && b == -1LL)) noor_panic("integer modulo overflow");
    return a % b;
}
NOOR_UNUSED static inline int noor_sdiv_i32(int a, int b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer division by zero");
    if (NOOR_UNLIKELY(a == (-2147483647 - 1) && b == -1)) noor_panic("integer division overflow");
    return a / b;
}
NOOR_UNUSED static inline int noor_smod_i32(int a, int b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer modulo by zero");
    if (NOOR_UNLIKELY(a == (-2147483647 - 1) && b == -1)) noor_panic("integer modulo overflow");
    return a % b;
}
NOOR_UNUSED static inline short noor_sdiv_i16(short a, short b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer division by zero");
    if (NOOR_UNLIKELY(a == -32768 && b == -1)) noor_panic("integer division overflow");
    return (short)(a / b);
}
NOOR_UNUSED static inline short noor_smod_i16(short a, short b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer modulo by zero");
    if (NOOR_UNLIKELY(a == -32768 && b == -1)) noor_panic("integer modulo overflow");
    return (short)(a % b);
}
NOOR_UNUSED static inline signed char noor_sdiv_i8(signed char a, signed char b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer division by zero");
    if (NOOR_UNLIKELY(a == -128 && b == -1)) noor_panic("integer division overflow");
    return (signed char)(a / b);
}
NOOR_UNUSED static inline signed char noor_smod_i8(signed char a, signed char b) {
    if (NOOR_UNLIKELY(b == 0)) noor_panic("integer modulo by zero");
    if (NOOR_UNLIKELY(a == -128 && b == -1)) noor_panic("integer modulo overflow");
    return (signed char)(a % b);
}
NOOR_UNUSED static inline unsigned long long noor_udiv_u64(unsigned long long a, unsigned long long b) {
    if (NOOR_UNLIKELY(b == 0ULL)) noor_panic("integer division by zero");
    return a / b;
}
NOOR_UNUSED static inline unsigned long long noor_umod_u64(unsigned long long a, unsigned long long b) {
    if (NOOR_UNLIKELY(b == 0ULL)) noor_panic("integer modulo by zero");
    return a % b;
}
NOOR_UNUSED static inline long long noor_f64_to_i64(double x) {
    if (NOOR_UNLIKELY(x != x)) return 0LL;
    if (NOOR_UNLIKELY(x <= -9223372036854775808.0)) return (-9223372036854775807LL - 1LL);
    if (NOOR_UNLIKELY(x >= 9223372036854775808.0)) return 9223372036854775807LL;
    return (long long)x;
}
NOOR_UNUSED static inline int noor_f64_to_i32(double x) {
    if (NOOR_UNLIKELY(x != x)) return 0;
    if (NOOR_UNLIKELY(x <= -2147483648.0)) return (-2147483647 - 1);
    if (NOOR_UNLIKELY(x >= 2147483647.0)) return 2147483647;
    return (int)x;
}
NOOR_UNUSED static inline short noor_f64_to_i16(double x) {
    if (NOOR_UNLIKELY(x != x)) return 0;
    if (NOOR_UNLIKELY(x <= -32768.0)) return (short)-32768;
    if (NOOR_UNLIKELY(x >= 32767.0)) return (short)32767;
    return (short)x;
}
NOOR_UNUSED static inline signed char noor_f64_to_i8(double x) {
    if (NOOR_UNLIKELY(x != x)) return 0;
    if (NOOR_UNLIKELY(x <= -128.0)) return (signed char)-128;
    if (NOOR_UNLIKELY(x >= 127.0)) return (signed char)127;
    return (signed char)x;
}
NOOR_UNUSED static inline unsigned long long noor_f64_to_u64(double x) {
    if (NOOR_UNLIKELY(x != x || x <= 0.0)) return 0ULL;
    if (NOOR_UNLIKELY(x >= 18446744073709551616.0)) return 18446744073709551615ULL;
    return (unsigned long long)x;
}
NOOR_UNUSED static inline unsigned int noor_f64_to_u32(double x) {
    if (NOOR_UNLIKELY(x != x || x <= 0.0)) return 0U;
    if (NOOR_UNLIKELY(x >= 4294967295.0)) return 4294967295U;
    return (unsigned int)x;
}
NOOR_UNUSED static inline unsigned short noor_f64_to_u16(double x) {
    if (NOOR_UNLIKELY(x != x || x <= 0.0)) return (unsigned short)0U;
    if (NOOR_UNLIKELY(x >= 65535.0)) return (unsigned short)65535U;
    return (unsigned short)x;
}
NOOR_UNUSED static inline unsigned char noor_f64_to_u8(double x) {
    if (NOOR_UNLIKELY(x != x || x <= 0.0)) return (unsigned char)0U;
    if (NOOR_UNLIKELY(x >= 255.0)) return (unsigned char)255U;
    return (unsigned char)x;
}

NOOR_UNUSED static inline long long noor_shl_i64(long long a, long long b) {
    if (NOOR_UNLIKELY(b < 0LL || b >= 64LL)) noor_panic("shift amount out of range");
    return (long long)((unsigned long long)a << (unsigned int)b);
}
NOOR_UNUSED static inline long long noor_shr_i64(long long a, long long b) {
    if (NOOR_UNLIKELY(b < 0LL || b >= 64LL)) noor_panic("shift amount out of range");
    unsigned int sh = (unsigned int)b;
    if (a >= 0LL) return (long long)((unsigned long long)a >> sh);
    return (long long)(~((~(unsigned long long)a) >> sh));
}
NOOR_UNUSED static inline int noor_shl_i32(int a, int b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 32)) noor_panic("shift amount out of range");
    return (int)((unsigned int)a << (unsigned int)b);
}
NOOR_UNUSED static inline int noor_shr_i32(int a, int b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 32)) noor_panic("shift amount out of range");
    unsigned int sh = (unsigned int)b;
    if (a >= 0) return (int)((unsigned int)a >> sh);
    return (int)(~((~(unsigned int)a) >> sh));
}
NOOR_UNUSED static inline short noor_shl_i16(short a, short b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 16)) noor_panic("shift amount out of range");
    return (short)((unsigned int)(unsigned short)a << (unsigned int)b);
}
NOOR_UNUSED static inline short noor_shr_i16(short a, short b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 16)) noor_panic("shift amount out of range");
    unsigned int sh = (unsigned int)b;
    if (a >= 0) return (short)((unsigned int)(unsigned short)a >> sh);
    return (short)(~((~(unsigned int)(unsigned short)a) >> sh));
}
NOOR_UNUSED static inline signed char noor_shl_i8(signed char a, signed char b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 8)) noor_panic("shift amount out of range");
    return (signed char)((unsigned int)(unsigned char)a << (unsigned int)b);
}
NOOR_UNUSED static inline signed char noor_shr_i8(signed char a, signed char b) {
    if (NOOR_UNLIKELY(b < 0 || b >= 8)) noor_panic("shift amount out of range");
    unsigned int sh = (unsigned int)b;
    if (a >= 0) return (signed char)((unsigned int)(unsigned char)a >> sh);
    return (signed char)(~((~(unsigned int)(unsigned char)a) >> sh));
}
NOOR_UNUSED static inline unsigned long long noor_shl_u64(unsigned long long a, unsigned long long b) {
    if (NOOR_UNLIKELY(b >= 64ULL)) noor_panic("shift amount out of range");
    return a << (unsigned int)b;
}
NOOR_UNUSED static inline unsigned long long noor_shr_u64(unsigned long long a, unsigned long long b) {
    if (NOOR_UNLIKELY(b >= 64ULL)) noor_panic("shift amount out of range");
    return a >> (unsigned int)b;
}
NOOR_UNUSED static inline unsigned int noor_shl_u32(unsigned int a, unsigned int b) {
    if (NOOR_UNLIKELY(b >= 32U)) noor_panic("shift amount out of range");
    return a << b;
}
NOOR_UNUSED static inline unsigned int noor_shr_u32(unsigned int a, unsigned int b) {
    if (NOOR_UNLIKELY(b >= 32U)) noor_panic("shift amount out of range");
    return a >> b;
}
NOOR_UNUSED static inline unsigned short noor_shl_u16(unsigned short a, unsigned short b) {
    if (NOOR_UNLIKELY(b >= 16U)) noor_panic("shift amount out of range");
    return (unsigned short)((unsigned int)a << (unsigned int)b);
}
NOOR_UNUSED static inline unsigned short noor_shr_u16(unsigned short a, unsigned short b) {
    if (NOOR_UNLIKELY(b >= 16U)) noor_panic("shift amount out of range");
    return (unsigned short)((unsigned int)a >> (unsigned int)b);
}
NOOR_UNUSED static inline unsigned char noor_shl_u8(unsigned char a, unsigned char b) {
    if (NOOR_UNLIKELY(b >= 8U)) noor_panic("shift amount out of range");
    return (unsigned char)((unsigned int)a << (unsigned int)b);
}
NOOR_UNUSED static inline unsigned char noor_shr_u8(unsigned char a, unsigned char b) {
    if (NOOR_UNLIKELY(b >= 8U)) noor_panic("shift amount out of range");
    return (unsigned char)((unsigned int)a >> (unsigned int)b);
}

NOOR_UNUSED static inline int noor_checked_add_i64(long long a, long long b, long long *out) {
#if (defined(__GNUC__) || defined(__clang__)) && !defined(__TINYC__)
    return !__builtin_add_overflow(a, b, out);
#else
    long long r = (long long)((unsigned long long)a + (unsigned long long)b);
    if (NOOR_UNLIKELY(((a ^ r) & (b ^ r)) < 0LL)) return 0;
    *out = r;
    return 1;
#endif
}

NOOR_UNUSED static inline int noor_checked_mul_i64(long long a, long long b, long long *out) {
#if (defined(__GNUC__) || defined(__clang__)) && !defined(__TINYC__)
    return !__builtin_mul_overflow(a, b, out);
#else
    if (a == 0LL || b == 0LL) {
        *out = 0LL;
        return 1;
    }
    if (NOOR_UNLIKELY((a == -1LL && b == (-9223372036854775807LL - 1LL)) ||
                      (b == -1LL && a == (-9223372036854775807LL - 1LL)))) {
        return 0;
    }
    long long r = (long long)((unsigned long long)a * (unsigned long long)b);
    if (NOOR_UNLIKELY(r / b != a)) return 0;
    *out = r;
    return 1;
#endif
}

NOOR_UNUSED static inline int noor_bce_range_ok(
    long long base,
    long long start,
    long long lim,
    long long stride,
    unsigned int shift_r,
    long long d_min,
    long long d_max,
    long long len
) {
    if (NOOR_UNLIKELY(start < 0LL || start >= lim || len <= 0LL || shift_r >= 64U)) return 0;
    long long q_min = (long long)((unsigned long long)start >> shift_r);
    long long q_max = (long long)((unsigned long long)(lim - 1LL) >> shift_r);
    long long lo_mul = 0LL, hi_mul = 0LL;
    if (stride >= 0LL) {
        if (NOOR_UNLIKELY(!noor_checked_mul_i64(q_min, stride, &lo_mul))) return 0;
        if (NOOR_UNLIKELY(!noor_checked_mul_i64(q_max, stride, &hi_mul))) return 0;
    } else {
        if (NOOR_UNLIKELY(!noor_checked_mul_i64(q_max, stride, &lo_mul))) return 0;
        if (NOOR_UNLIKELY(!noor_checked_mul_i64(q_min, stride, &hi_mul))) return 0;
    }
    long long min_t = 0LL, max_t = 0LL, min_idx = 0LL, max_idx = 0LL;
    if (NOOR_UNLIKELY(!noor_checked_add_i64(base, lo_mul, &min_t))) return 0;
    if (NOOR_UNLIKELY(!noor_checked_add_i64(base, hi_mul, &max_t))) return 0;
    if (NOOR_UNLIKELY(!noor_checked_add_i64(min_t, d_min, &min_idx))) return 0;
    if (NOOR_UNLIKELY(!noor_checked_add_i64(max_t, d_max, &max_idx))) return 0;
    return min_idx >= 0LL && max_idx < len;
}

