#ifndef NOOR_FASTCODEC_H
#define NOOR_FASTCODEC_H

#include <stddef.h>
#include <stdint.h>

/* 64-bit FNV-1a hash over a C string (exposed to Noor via extern fun). */
long long fastcodec_fnv1a64(const char *s);

/* Simple reversible XOR-fold checksum for frame integrity verification. */
long long fastcodec_checksum(const char *s, long long len);

#endif
