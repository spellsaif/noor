NOOR_UNUSED static inline noor_String noor_str_slice(const noor_String *s, noor_Span sp) {
    unsigned long long s_len = (unsigned long long)noor_str_len(s);
    unsigned long long end = (unsigned long long)sp.start + (unsigned long long)sp.len;
    if (NOOR_UNLIKELY(end > s_len)) noor_panic("span out of bounds");
    return noor_str_from_bytes(noor_str_ptr(s) + sp.start, (noor_usize)sp.len);
}
