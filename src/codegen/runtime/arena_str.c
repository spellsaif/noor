NOOR_UNUSED static inline noor_Span noor_arena_alloc_str(noor_Arena a, const noor_String *s) {
    noor_ArenaState *st = a.state;
    unsigned long long len = (unsigned long long)noor_str_len(s);
    unsigned long long start = (unsigned long long)st->str_used;
    if (NOOR_UNLIKELY(start + len > 0xFFFFFFFFULL)) noor_panic("arena string buffer overflow");
    if (NOOR_UNLIKELY(st->str_used + (noor_usize)len > st->str_cap)) {
        noor_usize nc = (st->str_cap == 0) ? 4096 : st->str_cap;
        while (nc < st->str_used + (noor_usize)len) nc *= 2;
        char *nb = (char *)realloc(st->str_buf, nc);
        if (NOOR_UNLIKELY(!nb)) noor_panic("out of memory");
        st->str_buf = nb; st->str_cap = nc;
    }
    if (len > 0ULL) memcpy(st->str_buf + st->str_used, noor_str_ptr(s), (noor_usize)len);
    st->str_used += (noor_usize)len;
    return (noor_Span){ (unsigned int)start, (unsigned int)len };
}
NOOR_UNUSED static inline noor_String noor_arena_slice(noor_Arena a, noor_Span sp) {
    noor_ArenaState *st = a.state;
    unsigned long long end = (unsigned long long)sp.start + (unsigned long long)sp.len;
    if (NOOR_UNLIKELY(end > (unsigned long long)st->str_used)) noor_panic("span out of bounds");
    return noor_str_from_bytes(st->str_buf + sp.start, (noor_usize)sp.len);
}
