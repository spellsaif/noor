typedef struct { unsigned int start; unsigned int len; } noor_Span;
NOOR_UNUSED static inline noor_Span noor_span_new(long long start, long long len) {
    if (NOOR_UNLIKELY(start < 0LL || len < 0LL || (unsigned long long)start > 0xFFFFFFFFULL || (unsigned long long)len > 0xFFFFFFFFULL)) noor_panic("invalid span");
    return (noor_Span){ (unsigned int)start, (unsigned int)len };
}
NOOR_UNUSED static inline _Bool noor_span_eq(noor_Span a, noor_Span b) { return a.start == b.start && a.len == b.len; }
