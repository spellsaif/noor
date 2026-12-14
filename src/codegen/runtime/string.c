// 24-byte Small-String Optimized (SSO) String:
// byte 23 bit 7 == 0 => inline SSO (len = byte 23, data in bytes 0..22)
// byte 23 bit 7 == 1 => heap buffer (`ptr`, `len`, flag `0x80` at byte 23)
typedef struct noor_String {
    union {
        struct {
            char buf[23];
            unsigned char meta;
        } sso;
        struct {
            char *ptr;
            unsigned long long len;
            unsigned char _pad[7];
            unsigned char flag;
        } heap;
    } u;
} noor_String;
typedef char noor_assert_string_24[sizeof(noor_String) == 24 ? 1 : -1];

NOOR_UNUSED static inline long long noor_str_len(const noor_String *s) {
    return (s->u.sso.meta & 0x80u) ? (long long)s->u.heap.len : (long long)(s->u.sso.meta & 0x7fu);
}

NOOR_UNUSED static inline const char *noor_str_ptr(const noor_String *s) {
    return (s->u.sso.meta & 0x80u) ? s->u.heap.ptr : s->u.sso.buf;
}

NOOR_UNUSED static inline noor_String noor_str_from_bytes(const char *src, unsigned long long len) {
    noor_String s;
    if (len <= 23ULL) {
        if (len > 0ULL) memcpy(s.u.sso.buf, src, (noor_usize)len);
        s.u.sso.meta = (unsigned char)len;
    } else {
        char *p = (char *)malloc((noor_usize)len);
        if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
        memcpy(p, src, (noor_usize)len);
        s.u.heap.ptr = p;
        s.u.heap.len = len;
        s.u.heap.flag = 0x80u;
    }
    return s;
}

NOOR_UNUSED static inline void noor_drop_String(noor_String *s) {
    if (s->u.sso.meta & 0x80u) {
        free(s->u.heap.ptr);
        s->u.sso.meta = 0;
    }
}

NOOR_UNUSED static inline noor_String noor_clone_String(noor_String s) {
    if (s.u.sso.meta & 0x80u) {
        return noor_str_from_bytes(s.u.heap.ptr, s.u.heap.len);
    }
    return s;
}

NOOR_UNUSED static inline noor_String noor_str_concat(noor_String a, noor_String b) {
    unsigned long long la = (unsigned long long)noor_str_len(&a);
    unsigned long long lb = (unsigned long long)noor_str_len(&b);
    unsigned long long total = la + lb;
    noor_String out;
    const char *pa = noor_str_ptr(&a);
    const char *pb = noor_str_ptr(&b);
    if (total <= 23ULL) {
        if (la > 0ULL) memcpy(out.u.sso.buf, pa, (noor_usize)la);
        if (lb > 0ULL) memcpy(out.u.sso.buf + la, pb, (noor_usize)lb);
        out.u.sso.meta = (unsigned char)total;
    } else {
        char *p = (char *)malloc((noor_usize)total);
        if (NOOR_UNLIKELY(!p)) noor_panic("out of memory");
        if (la > 0ULL) memcpy(p, pa, (noor_usize)la);
        if (lb > 0ULL) memcpy(p + la, pb, (noor_usize)lb);
        out.u.heap.ptr = p;
        out.u.heap.len = total;
        out.u.heap.flag = 0x80u;
    }
    return out;
}

NOOR_UNUSED static inline _Bool noor_str_eq(noor_String a, noor_String b) {
    long long la = noor_str_len(&a);
    long long lb = noor_str_len(&b);
    if (la != lb) return 0;
    if (la == 0LL) return 1;
    return memcmp(noor_str_ptr(&a), noor_str_ptr(&b), (noor_usize)la) == 0;
}

NOOR_UNUSED static inline _Bool noor_str_eq_lit(noor_String a, const char *lit, unsigned long long len) {
    if ((unsigned long long)noor_str_len(&a) != len) return 0;
    if (len == 0ULL) return 1;
    return memcmp(noor_str_ptr(&a), lit, (noor_usize)len) == 0;
}

NOOR_UNUSED static inline long long noor_str_byte_at(const noor_String *s, long long idx) {
    long long n = noor_str_len(s);
    if (NOOR_UNLIKELY(idx < 0LL || idx >= n)) noor_panic("String.byte_at index out of bounds");
    return (long long)(unsigned char)noor_str_ptr(s)[idx];
}

NOOR_UNUSED static inline char *noor_dup_cstr(noor_String s) {
    long long n = noor_str_len(&s);
    char *buf = (char *)malloc((noor_usize)(n + 1LL));
    if (NOOR_UNLIKELY(!buf)) noor_panic("out of memory");
    if (n > 0LL) memcpy(buf, noor_str_ptr(&s), (noor_usize)n);
    buf[n] = '\0';
    return buf;
}

NOOR_UNUSED static inline void noor_str_with_cstr(noor_String s, void *__env, void (*__cb)(void *, void *)) {
    long long n = noor_str_len(&s);
    if (n <= 23LL) {
        char stack_buf[24];
        if (n > 0LL) memcpy(stack_buf, noor_str_ptr(&s), (noor_usize)n);
        stack_buf[n] = '\0';
        __cb(__env, (void *)stack_buf);
    } else {
        char *heap_buf = noor_dup_cstr(s);
        __cb(__env, (void *)heap_buf);
        free(heap_buf);
    }
}

NOOR_UNUSED static inline noor_String noor_int_to_string(long long v) {
    char buf[32];
    int pos = 32;
    unsigned long long u = (v < 0LL) ? (unsigned long long)(-(v + 1LL)) + 1ULL : (unsigned long long)v;
    do { buf[--pos] = (char)('0' + (int)(u % 10ULL)); u /= 10ULL; } while (u != 0ULL);
    if (v < 0LL) buf[--pos] = '-';
    return noor_str_from_bytes(buf + pos, (unsigned long long)(32 - pos));
}

