typedef struct { char *data; noor_usize used; noor_usize cap; } noor_ArenaChunk;
typedef struct {
    unsigned long long gen;
    noor_ArenaChunk *chunks;
    noor_usize num_chunks;
    noor_usize cap_chunks;
    char *str_buf;
    noor_usize str_used;
    noor_usize str_cap;
    noor_ArenaChunk inline_chunks[4];
    union { long double align; char buf[4096]; } inline_slab;
} noor_ArenaState;
typedef struct { noor_ArenaState *state; } noor_Arena;
static unsigned long long __noor_arena_next_gen = 1ULL;
NOOR_UNUSED static inline noor_Arena noor_arena_new(void) {
    noor_ArenaState *st = (noor_ArenaState *)malloc(sizeof(noor_ArenaState));
    if (NOOR_UNLIKELY(!st)) noor_panic("out of memory");
    st->gen = __atomic_fetch_add(&__noor_arena_next_gen, 1ULL, __ATOMIC_RELAXED);
    st->chunks = st->inline_chunks;
    st->num_chunks = 1;
    st->cap_chunks = 4;
    st->inline_chunks[0] = (noor_ArenaChunk){ st->inline_slab.buf, 0, 4096 };
    st->str_buf = 0; st->str_used = 0; st->str_cap = 0;
    return (noor_Arena){ st };
}
NOOR_UNUSED static inline void noor_drop_arena(noor_Arena *a) {
    noor_ArenaState *st = a->state;
    if (!st) return;
    for (noor_usize i = 1; i < st->num_chunks; i++) free(st->chunks[i].data);
    if (st->chunks != st->inline_chunks) free(st->chunks);
    free(st->str_buf);
    st->gen = 0ULL;
    free(st);
    a->state = 0;
}
NOOR_UNUSED static inline long long noor_arena_bytes_used(noor_Arena a) {
    noor_ArenaState *st = a.state;
    noor_usize total = st->str_used;
    for (noor_usize i = 0; i < st->num_chunks; i++) total += st->chunks[i].used;
    return (long long)total;
}
NOOR_UNUSED static inline char *noor_arena_alloc_raw(noor_Arena a, noor_usize size, noor_usize align, unsigned long long *out_gen, unsigned int *out_chunk, unsigned int *out_off) {
    noor_ArenaState *st = a.state;
    noor_ArenaChunk *cur = &st->chunks[st->num_chunks - 1];
    noor_usize off = (cur->used + align - 1) & ~(align - 1);
    if (NOOR_LIKELY(off + size <= cur->cap)) {
        cur->used = off + size;
        *out_gen = st->gen; *out_chunk = (unsigned int)(st->num_chunks - 1); *out_off = (unsigned int)off;
        return cur->data + off;
    }
    noor_usize slab_cap = cur->cap * 2;
    if (slab_cap > 1048576) slab_cap = 1048576;
    if (size > slab_cap) slab_cap = size;
    if (st->num_chunks == st->cap_chunks) {
        noor_usize nc = st->cap_chunks * 2;
        noor_ArenaChunk *arr;
        if (st->chunks == st->inline_chunks) {
            arr = (noor_ArenaChunk *)malloc(nc * sizeof(noor_ArenaChunk));
            if (NOOR_UNLIKELY(!arr)) noor_panic("out of memory");
            memcpy(arr, st->inline_chunks, st->num_chunks * sizeof(noor_ArenaChunk));
        } else {
            arr = (noor_ArenaChunk *)realloc(st->chunks, nc * sizeof(noor_ArenaChunk));
            if (NOOR_UNLIKELY(!arr)) noor_panic("out of memory");
        }
        st->chunks = arr; st->cap_chunks = nc;
    }
    char *buf = (char *)malloc(slab_cap);
    if (NOOR_UNLIKELY(!buf)) noor_panic("out of memory");
    noor_usize idx = st->num_chunks++;
    st->chunks[idx] = (noor_ArenaChunk){ buf, size, slab_cap };
    *out_gen = st->gen; *out_chunk = (unsigned int)idx; *out_off = 0U;
    return buf;
}
