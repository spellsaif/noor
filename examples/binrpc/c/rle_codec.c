#include "rle_codec.h"
#include <stdlib.h>
#include <string.h>

struct RleStats {
    int64_t frames;
    int64_t compressed_frames;
    int64_t bytes_in;
    int64_t bytes_out;
};

struct RleBuf {
    uint8_t *data;
    int64_t len;
};

RleStats *rle_stats_new(void) {
    return (RleStats *)calloc(1, sizeof(RleStats));
}

void rle_stats_record(RleStats *st, int64_t bytes_in, int64_t bytes_out, int compressed) {
    if (!st) return;
    st->frames += 1;
    if (compressed) {
        st->compressed_frames += 1;
    }
    st->bytes_in += bytes_in;
    st->bytes_out += bytes_out;
}

int64_t rle_stats_frames(const RleStats *st) {
    return st ? st->frames : 0;
}

int64_t rle_stats_compressed_frames(const RleStats *st) {
    return st ? st->compressed_frames : 0;
}

int64_t rle_stats_bytes_in(const RleStats *st) {
    return st ? st->bytes_in : 0;
}

int64_t rle_stats_bytes_out(const RleStats *st) {
    return st ? st->bytes_out : 0;
}

void rle_stats_free(RleStats *st) {
    free(st);
}

static RleBuf *rle_buf_wrap(uint8_t *data, int64_t len) {
    RleBuf *b = (RleBuf *)malloc(sizeof(RleBuf));
    if (!b) {
        free(data);
        return NULL;
    }
    b->data = data;
    b->len = len;
    return b;
}

const uint8_t *rle_buf_data(const RleBuf *b) {
    return b ? b->data : NULL;
}

int64_t rle_buf_len(const RleBuf *b) {
    return b ? b->len : 0;
}

void rle_buf_free(RleBuf *b) {
    if (!b) return;
    free(b->data);
    free(b);
}

RleBuf *rle_compress_buf(const uint8_t *src, size_t src_len) {
    if (src_len == 0) {
        uint8_t *empty = (uint8_t *)malloc(1);
        if (!empty) return NULL;
        return rle_buf_wrap(empty, 0);
    }
    if (!src) return NULL;

    size_t cap = src_len + (src_len / 128) + 8;
    uint8_t *out = (uint8_t *)malloc(cap);
    if (!out) return NULL;

    size_t i = 0;
    size_t o = 0;
    while (i < src_len) {
        size_t run = 1;
        while (i + run < src_len && run < 129 && src[i + run] == src[i]) {
            run++;
        }
        if (run >= 3) {
            out[o++] = (uint8_t)(257 - run);
            out[o++] = src[i];
            i += run;
        } else {
            size_t lit_start = i;
            size_t lit_len = 0;
            while (i < src_len && lit_len < 128) {
                size_t next_run = 1;
                while (i + next_run < src_len && next_run < 3 && src[i + next_run] == src[i]) {
                    next_run++;
                }
                if (next_run >= 3 && lit_len > 0) {
                    break;
                }
                i++;
                lit_len++;
            }
            out[o++] = (uint8_t)(lit_len - 1);
            memcpy(out + o, src + lit_start, lit_len);
            o += lit_len;
        }
    }

    return rle_buf_wrap(out, (int64_t)o);
}

RleBuf *rle_decompress_buf(const uint8_t *src, size_t src_len, int64_t max_out) {
    if (max_out < 0) return NULL;
    if (src_len == 0) {
        uint8_t *empty = (uint8_t *)malloc(1);
        if (!empty) return NULL;
        return rle_buf_wrap(empty, 0);
    }
    if (!src) return NULL;

    size_t cap = src_len * 2 + 16;
    if ((int64_t)cap > max_out && max_out > 0) {
        cap = (size_t)max_out;
    }
    if (cap == 0) cap = 1;
    uint8_t *out = (uint8_t *)malloc(cap);
    if (!out) return NULL;

    size_t i = 0;
    size_t o = 0;
    while (i < src_len) {
        uint8_t ctrl = src[i++];
        if (ctrl < 128) {
            size_t lit = (size_t)ctrl + 1;
            if (i + lit > src_len || (int64_t)(o + lit) > max_out) {
                free(out);
                return NULL;
            }
            if (o + lit > cap) {
                size_t new_cap = cap * 2;
                while (new_cap < o + lit) new_cap *= 2;
                if ((int64_t)new_cap > max_out) new_cap = (size_t)max_out;
                uint8_t *grown = (uint8_t *)realloc(out, new_cap);
                if (!grown) {
                    free(out);
                    return NULL;
                }
                out = grown;
                cap = new_cap;
            }
            memcpy(out + o, src + i, lit);
            i += lit;
            o += lit;
        } else {
            size_t run = 257 - (size_t)ctrl;
            if (i >= src_len || (int64_t)(o + run) > max_out) {
                free(out);
                return NULL;
            }
            uint8_t val = src[i++];
            if (o + run > cap) {
                size_t new_cap = cap * 2;
                while (new_cap < o + run) new_cap *= 2;
                if ((int64_t)new_cap > max_out) new_cap = (size_t)max_out;
                uint8_t *grown = (uint8_t *)realloc(out, new_cap);
                if (!grown) {
                    free(out);
                    return NULL;
                }
                out = grown;
                cap = new_cap;
            }
            memset(out + o, val, run);
            o += run;
        }
    }

    return rle_buf_wrap(out, (int64_t)o);
}
