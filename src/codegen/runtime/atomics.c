typedef struct { long long *ptr; } noor_AtomicInt;
typedef struct { unsigned char *ptr; } noor_AtomicBool;

NOOR_UNUSED static inline void noor_drop_AtomicInt(noor_AtomicInt *a) {
    if (a && a->ptr) { free(a->ptr); a->ptr = (long long *)0; }
}
NOOR_UNUSED static inline void noor_drop_AtomicBool(noor_AtomicBool *a) {
    if (a && a->ptr) { free(a->ptr); a->ptr = (unsigned char *)0; }
}
NOOR_UNUSED static inline noor_AtomicInt noor_atomic_int_new(long long val) {
    long long *p = (long long *)malloc(sizeof(long long));
    if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
    __atomic_store_n(p, val, __ATOMIC_RELAXED);
    return (noor_AtomicInt){ p };
}
NOOR_UNUSED static inline long long noor_atomic_int_load(noor_AtomicInt a) {
    return __atomic_load_n(a.ptr, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline void noor_atomic_int_store(noor_AtomicInt a, long long val) {
    __atomic_store_n(a.ptr, val, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_swap(noor_AtomicInt a, long long val) {
    return __atomic_exchange_n(a.ptr, val, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_fetch_add(noor_AtomicInt a, long long delta) {
    return __atomic_fetch_add(a.ptr, delta, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline long long noor_atomic_int_fetch_sub(noor_AtomicInt a, long long delta) {
    return __atomic_fetch_sub(a.ptr, delta, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline _Bool noor_atomic_int_cas(noor_AtomicInt a, long long expected, long long desired) {
    return __atomic_compare_exchange_n(a.ptr, &expected, desired, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST) ? 1 : 0;
}
NOOR_UNUSED static inline noor_AtomicBool noor_atomic_bool_new(_Bool val) {
    unsigned char *p = (unsigned char *)malloc(sizeof(unsigned char));
    if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
    __atomic_store_n(p, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_RELAXED);
    return (noor_AtomicBool){ p };
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_load(noor_AtomicBool a) {
    return __atomic_load_n(a.ptr, __ATOMIC_SEQ_CST) != 0;
}
NOOR_UNUSED static inline void noor_atomic_bool_store(noor_AtomicBool a, _Bool val) {
    __atomic_store_n(a.ptr, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_SEQ_CST);
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_swap(noor_AtomicBool a, _Bool val) {
    return __atomic_exchange_n(a.ptr, val ? (unsigned char)1 : (unsigned char)0, __ATOMIC_SEQ_CST) != 0;
}
NOOR_UNUSED static inline _Bool noor_atomic_bool_cas(noor_AtomicBool a, _Bool expected, _Bool desired) {
    unsigned char exp = expected ? (unsigned char)1 : (unsigned char)0;
    unsigned char des = desired ? (unsigned char)1 : (unsigned char)0;
    return __atomic_compare_exchange_n(a.ptr, &exp, des, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST) ? 1 : 0;
}

