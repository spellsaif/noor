#ifndef NOOR_RLE_CODEC_H
#define NOOR_RLE_CODEC_H

#include <stddef.h>
#include <stdint.h>

typedef struct RleStats RleStats;
typedef struct RleBuf RleBuf;

RleStats *rle_stats_new(void);
void rle_stats_record(RleStats *st, int64_t bytes_in, int64_t bytes_out, int compressed);
int64_t rle_stats_frames(const RleStats *st);
int64_t rle_stats_compressed_frames(const RleStats *st);
int64_t rle_stats_bytes_in(const RleStats *st);
int64_t rle_stats_bytes_out(const RleStats *st);
void rle_stats_free(RleStats *st);

RleBuf *rle_compress_buf(const uint8_t *src, size_t src_len);
RleBuf *rle_decompress_buf(const uint8_t *src, size_t src_len, int64_t max_out);
const uint8_t *rle_buf_data(const RleBuf *b);
int64_t rle_buf_len(const RleBuf *b);
void rle_buf_free(RleBuf *b);

#endif
