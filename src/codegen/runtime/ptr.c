NOOR_UNUSED static inline void *noor_ptr_offset(void *p, long long bytes) {
    if (NOOR_UNLIKELY(!p && bytes != 0LL)) noor_panic("null pointer offset");
    return p ? (void *)((char *)p + bytes) : (void *)0;
}

NOOR_UNUSED static inline long long noor_ptr_read_byte(const void *p) {
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer dereference");
    return (long long)*(const unsigned char *)p;
}

NOOR_UNUSED static inline void noor_ptr_write_byte(void *p, long long b) {
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer dereference");
    *(unsigned char *)p = (unsigned char)b;
}

NOOR_UNUSED static inline long long noor_ptr_read_int(const void *p) {
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer dereference");
    long long v; memcpy(&v, p, sizeof(long long)); return v;
}

NOOR_UNUSED static inline void noor_ptr_write_int(void *p, long long v) {
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer dereference");
    memcpy(p, &v, sizeof(long long));
}

NOOR_UNUSED NOOR_NOINLINE static noor_String noor_ptr_to_string(const void *p) {
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer passed to Ptr.to_string");
    const char *s = (const char *)p;
    unsigned long long n = 0ULL; while (s[n] != '\0') n++;
    return noor_str_from_bytes(s, n);
}

NOOR_UNUSED NOOR_NOINLINE static noor_String noor_ptr_to_string_len(const void *p, long long len) {
    if (NOOR_UNLIKELY(len < 0LL)) noor_panic("negative length passed to Ptr.to_string_len");
    if (len == 0LL) return noor_str_from_bytes("", 0ULL);
    if (NOOR_UNLIKELY(!p)) noor_panic("null pointer passed to Ptr.to_string_len");
    return noor_str_from_bytes((const char *)p, (unsigned long long)len);
}

