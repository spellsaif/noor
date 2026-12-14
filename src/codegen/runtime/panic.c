#ifdef __TINYC__
#include <stdatomic.h>
#define __builtin_unreachable() ((void)0)
#endif
#if defined(__GNUC__) || defined(__clang__)
#define NOOR_LIKELY(x) __builtin_expect(!!(x), 1)
#define NOOR_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define NOOR_UNUSED __attribute__((unused))
__attribute__((cold, noreturn))
#else
#define NOOR_LIKELY(x) (x)
#define NOOR_UNLIKELY(x) (x)
#define NOOR_UNUSED
#endif
NOOR_UNUSED static inline void noor_panic(const char *msg) {
    printf("noor panic: %s\n", msg);
    fflush(0);
    abort();
}
