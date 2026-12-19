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

NOOR_UNUSED static inline long long noor_str_compare(const noor_String *a, const noor_String *b) {
    long long la = noor_str_len(a);
    long long lb = noor_str_len(b);
    long long min_l = (la < lb) ? la : lb;
    if (min_l > 0LL) {
        int c = memcmp(noor_str_ptr(a), noor_str_ptr(b), (noor_usize)min_l);
        if (c < 0) return -1LL;
        if (c > 0) return 1LL;
    }
    if (la < lb) return -1LL;
    if (la > lb) return 1LL;
    return 0LL;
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

NOOR_UNUSED static inline noor_String noor_uint_to_string(unsigned long long u) {
    char buf[32];
    int pos = 32;
    do { buf[--pos] = (char)('0' + (int)(u % 10ULL)); u /= 10ULL; } while (u != 0ULL);
    return noor_str_from_bytes(buf + pos, (unsigned long long)(32 - pos));
}

NOOR_UNUSED static inline noor_String noor_bool_to_string(_Bool b) {
    return b ? noor_str_from_bytes("true", 4ULL) : noor_str_from_bytes("false", 5ULL);
}

NOOR_UNUSED static inline noor_String noor_float_to_string(double v) {
    if (v != v) return noor_str_from_bytes("NaN", 3ULL);
    if (v > 1.7976931348623157e+308) return noor_str_from_bytes("inf", 3ULL);
    if (v < -1.7976931348623157e+308) return noor_str_from_bytes("-inf", 4ULL);
    if (v == 0.0) return noor_str_from_bytes("0", 1ULL);
    char buf[64];
    int n = snprintf(buf, sizeof(buf), "%.17g", v);
    if (n <= 0) return noor_str_from_bytes("0", 1ULL);
    if ((noor_usize)n >= sizeof(buf)) n = (int)sizeof(buf) - 1;
    return noor_str_from_bytes(buf, (unsigned long long)n);
}

NOOR_UNUSED static inline noor_String noor_str_from_byte(long long b) {
    if (NOOR_UNLIKELY(b < 0LL || b > 255LL)) noor_panic("String.from_byte out of range 0..255");
    char c = (char)(unsigned char)b;
    return noor_str_from_bytes(&c, 1ULL);
}

NOOR_UNUSED static inline _Bool noor_str_contains(const noor_String *s, const noor_String *sub) {
    long long slen = noor_str_len(s);
    long long sublen = noor_str_len(sub);
    if (sublen == 0LL) return 1;
    if (sublen > slen) return 0;
    const char *sp = noor_str_ptr(s);
    const char *subp = noor_str_ptr(sub);
    unsigned char first = (unsigned char)subp[0];
    const char *end = sp + (slen - sublen);
    const char *cur = sp;
    while (cur <= end) {
        const char *hit = (const char *)memchr(cur, (int)first, (noor_usize)(end - cur + 1));
        if (!hit) return 0;
        if (sublen == 1LL || memcmp(hit + 1, subp + 1, (noor_usize)(sublen - 1LL)) == 0) return 1;
        cur = hit + 1;
    }
    return 0;
}

NOOR_UNUSED static inline _Bool noor_str_starts_with(const noor_String *s, const noor_String *prefix) {
    long long slen = noor_str_len(s);
    long long plen = noor_str_len(prefix);
    if (plen == 0LL) return 1;
    if (plen > slen) return 0;
    return memcmp(noor_str_ptr(s), noor_str_ptr(prefix), (noor_usize)plen) == 0 ? 1 : 0;
}

NOOR_UNUSED static inline _Bool noor_str_ends_with(const noor_String *s, const noor_String *suffix) {
    long long slen = noor_str_len(s);
    long long xlen = noor_str_len(suffix);
    if (xlen == 0LL) return 1;
    if (xlen > slen) return 0;
    return memcmp(noor_str_ptr(s) + (slen - xlen), noor_str_ptr(suffix), (noor_usize)xlen) == 0 ? 1 : 0;
}

NOOR_UNUSED static inline noor_String noor_str_trim(const noor_String *s) {
    long long n = noor_str_len(s);
    const char *sp = noor_str_ptr(s);
    long long start = 0LL;
    while (start < n) {
        char c = sp[start];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') start++;
        else break;
    }
    long long end = n;
    while (end > start) {
        char c = sp[end - 1LL];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') end--;
        else break;
    }
    return noor_str_from_bytes(sp + start, (unsigned long long)(end - start));
}


