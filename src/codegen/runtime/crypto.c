#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if defined(_WIN32)
#include <windows.h>
#include <wincrypt.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

static void __noor_crypto_zero(void *p, size_t n) {
    volatile unsigned char *vp = (volatile unsigned char *)p;
    for (size_t i = 0; i < n; i++) vp[i] = 0;
}

static inline uint32_t __noor_rotr32(uint32_t x, unsigned int n) {
    return (x >> n) | (x << (32U - n));
}

static const uint32_t __noor_sha256_k[64] = {
    0x428a2f98U, 0x71374491U, 0xb5c0fbcfU, 0xe9b5dba5U, 0x3956c25bU, 0x59f111f1U, 0x923f82a4U, 0xab1c5ed5U,
    0xd807aa98U, 0x12835b01U, 0x243185beU, 0x550c7dc3U, 0x72be5d74U, 0x80deb1feU, 0x9bdc06a7U, 0xc19bf174U,
    0xe49b69c1U, 0xefbe4786U, 0x0fc19dc6U, 0x240ca1ccU, 0x2de92c6fU, 0x4a7484aaU, 0x5cb0a9dcU, 0x76f988daU,
    0x983e5152U, 0xa831c66dU, 0xb00327c8U, 0xbf597fc7U, 0xc6e00bf3U, 0xd5a79147U, 0x06ca6351U, 0x14292967U,
    0x27b70a85U, 0x2e1b2138U, 0x4d2c6dfcU, 0x53380d13U, 0x650a7354U, 0x766a0abbU, 0x81c2c92eU, 0x92722c85U,
    0xa2bfe8a1U, 0xa81a664bU, 0xc24b8b70U, 0xc76c51a3U, 0xd192e819U, 0xd6990624U, 0xf40e3585U, 0x106aa070U,
    0x19a4c116U, 0x1e376c08U, 0x2748774cU, 0x34b0bcb5U, 0x391c0cb3U, 0x4ed8aa4aU, 0x5b9cca4fU, 0x682e6ff3U,
    0x748f82eeU, 0x78a5636fU, 0x84c87814U, 0x8cc70208U, 0x90befffaU, 0xa4506cebU, 0xbef9a3f7U, 0xc67178f2U
};

typedef struct {
    uint32_t h[8];
    uint8_t buf[64];
    size_t buf_len;
    uint64_t total_bits;
} __NoorSha256Ctx;

static void __noor_sha256_compress(__NoorSha256Ctx *ctx, const uint8_t block[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)block[i * 4] << 24)
             | ((uint32_t)block[i * 4 + 1] << 16)
             | ((uint32_t)block[i * 4 + 2] << 8)
             | ((uint32_t)block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = __noor_rotr32(w[i - 15], 7) ^ __noor_rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = __noor_rotr32(w[i - 2], 17) ^ __noor_rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->h[0], b = ctx->h[1], c = ctx->h[2], d = ctx->h[3];
    uint32_t e = ctx->h[4], f = ctx->h[5], g = ctx->h[6], h = ctx->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = __noor_rotr32(e, 6) ^ __noor_rotr32(e, 11) ^ __noor_rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + S1 + ch + __noor_sha256_k[i] + w[i];
        uint32_t S0 = __noor_rotr32(a, 2) ^ __noor_rotr32(a, 13) ^ __noor_rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = S0 + maj;
        h = g; g = f; f = e; e = d + temp1;
        d = c; c = b; b = a; a = temp1 + temp2;
    }
    ctx->h[0] += a; ctx->h[1] += b; ctx->h[2] += c; ctx->h[3] += d;
    ctx->h[4] += e; ctx->h[5] += f; ctx->h[6] += g; ctx->h[7] += h;
}

static void __noor_sha256_init(__NoorSha256Ctx *ctx) {
    ctx->h[0] = 0x6a09e667U; ctx->h[1] = 0xbb67ae85U;
    ctx->h[2] = 0x3c6ef372U; ctx->h[3] = 0xa54ff53aU;
    ctx->h[4] = 0x510e527fU; ctx->h[5] = 0x9b05688cU;
    ctx->h[6] = 0x1f83d9abU; ctx->h[7] = 0x5be0cd19U;
    ctx->buf_len = 0;
    ctx->total_bits = 0;
}

static void __noor_sha256_update(__NoorSha256Ctx *ctx, const uint8_t *data, size_t len) {
    ctx->total_bits += (uint64_t)len * 8ULL;
    size_t off = 0;
    if (ctx->buf_len > 0) {
        size_t take = 64 - ctx->buf_len;
        if (take > len) take = len;
        memcpy(ctx->buf + ctx->buf_len, data, take);
        ctx->buf_len += take;
        off += take;
        if (ctx->buf_len == 64) {
            __noor_sha256_compress(ctx, ctx->buf);
            ctx->buf_len = 0;
        }
    }
    while (off + 64 <= len) {
        __noor_sha256_compress(ctx, data + off);
        off += 64;
    }
    if (off < len) {
        ctx->buf_len = len - off;
        memcpy(ctx->buf, data + off, ctx->buf_len);
    }
}

static void __noor_sha256_final(__NoorSha256Ctx *ctx, uint8_t out[32]) {
    ctx->buf[ctx->buf_len++] = 0x80U;
    if (ctx->buf_len > 56) {
        while (ctx->buf_len < 64) ctx->buf[ctx->buf_len++] = 0;
        __noor_sha256_compress(ctx, ctx->buf);
        ctx->buf_len = 0;
    }
    while (ctx->buf_len < 56) ctx->buf[ctx->buf_len++] = 0;
    for (int i = 0; i < 8; i++) {
        ctx->buf[56 + i] = (uint8_t)((ctx->total_bits >> (56 - i * 8)) & 0xFFU);
    }
    __noor_sha256_compress(ctx, ctx->buf);
    for (int i = 0; i < 8; i++) {
        out[i * 4]     = (uint8_t)((ctx->h[i] >> 24) & 0xFFU);
        out[i * 4 + 1] = (uint8_t)((ctx->h[i] >> 16) & 0xFFU);
        out[i * 4 + 2] = (uint8_t)((ctx->h[i] >> 8) & 0xFFU);
        out[i * 4 + 3] = (uint8_t)(ctx->h[i] & 0xFFU);
    }
    __noor_crypto_zero(ctx, sizeof(*ctx));
}

static void __noor_sha256_oneshot(const uint8_t *data, size_t len, uint8_t out[32]) {
    __NoorSha256Ctx ctx;
    __noor_sha256_init(&ctx);
    if (len > 0 && data) __noor_sha256_update(&ctx, data, len);
    __noor_sha256_final(&ctx, out);
}

static void __noor_hmac_sha256_oneshot(
    const uint8_t *key, size_t key_len,
    const uint8_t *data, size_t data_len,
    uint8_t out[32]
) {
    uint8_t k_block[64];
    memset(k_block, 0, 64);
    if (key_len > 64) {
        __noor_sha256_oneshot(key, key_len, k_block);
    } else if (key_len > 0 && key) {
        memcpy(k_block, key, key_len);
    }
    uint8_t ipad[64], opad[64];
    for (int i = 0; i < 64; i++) {
        ipad[i] = (uint8_t)(k_block[i] ^ 0x36U);
        opad[i] = (uint8_t)(k_block[i] ^ 0x5cU);
    }
    uint8_t inner[32];
    __NoorSha256Ctx ctx;
    __noor_sha256_init(&ctx);
    __noor_sha256_update(&ctx, ipad, 64);
    if (data_len > 0 && data) __noor_sha256_update(&ctx, data, data_len);
    __noor_sha256_final(&ctx, inner);

    __noor_sha256_init(&ctx);
    __noor_sha256_update(&ctx, opad, 64);
    __noor_sha256_update(&ctx, inner, 32);
    __noor_sha256_final(&ctx, out);

    __noor_crypto_zero(k_block, 64);
    __noor_crypto_zero(ipad, 64);
    __noor_crypto_zero(opad, 64);
    __noor_crypto_zero(inner, 32);
}

static void *__noor_bytes_to_hex_alloc(const uint8_t *bytes, size_t n) {
    static const char hex[] = "0123456789abcdef";
    char *out = (char *)malloc(n * 2 + 1);
    if (!out) return 0;
    for (size_t i = 0; i < n; i++) {
        out[i * 2]     = hex[(bytes[i] >> 4) & 0x0FU];
        out[i * 2 + 1] = hex[bytes[i] & 0x0FU];
    }
    out[n * 2] = '\0';
    return (void *)out;
}

void *noor_crypto_sha256_hex(const char *data, long long len) {
    uint8_t digest[32];
    size_t n = (len > 0) ? (size_t)len : 0;
    __noor_sha256_oneshot((const uint8_t *)data, n, digest);
    void *hex = __noor_bytes_to_hex_alloc(digest, 32);
    __noor_crypto_zero(digest, 32);
    return hex;
}

void *noor_crypto_sha256_raw(const char *data, long long len) {
    uint8_t *digest = (uint8_t *)malloc(32);
    if (!digest) return 0;
    size_t n = (len > 0) ? (size_t)len : 0;
    __noor_sha256_oneshot((const uint8_t *)data, n, digest);
    return (void *)digest;
}

void *noor_crypto_hmac_sha256_hex(const char *key, long long key_len, const char *data, long long data_len) {
    uint8_t digest[32];
    size_t kn = (key_len > 0) ? (size_t)key_len : 0;
    size_t dn = (data_len > 0) ? (size_t)data_len : 0;
    __noor_hmac_sha256_oneshot((const uint8_t *)key, kn, (const uint8_t *)data, dn, digest);
    void *hex = __noor_bytes_to_hex_alloc(digest, 32);
    __noor_crypto_zero(digest, 32);
    return hex;
}

void *noor_crypto_hmac_sha256_raw(const char *key, long long key_len, const char *data, long long data_len) {
    uint8_t *digest = (uint8_t *)malloc(32);
    if (!digest) return 0;
    size_t kn = (key_len > 0) ? (size_t)key_len : 0;
    size_t dn = (data_len > 0) ? (size_t)data_len : 0;
    __noor_hmac_sha256_oneshot((const uint8_t *)key, kn, (const uint8_t *)data, dn, digest);
    return (void *)digest;
}

int noor_crypto_ct_eq(const char *a, long long a_len, const char *b, long long b_len) {
    if (a_len < 0 || b_len < 0 || a_len != b_len) return 0;
    unsigned char diff = 0;
    for (long long i = 0; i < a_len; i++) {
        diff |= (unsigned char)((unsigned char)a[i] ^ (unsigned char)b[i]);
    }
    return (diff == 0) ? 1 : 0;
}

void *noor_crypto_random_hex(long long num_bytes) {
    if (num_bytes <= 0 || num_bytes > 1024) return 0;
    size_t n = (size_t)num_bytes;
    uint8_t *raw = (uint8_t *)malloc(n);
    if (!raw) return 0;
    int ok = 0;
#if defined(_WIN32)
    HCRYPTPROV prov = 0;
    if (CryptAcquireContextA(&prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT)) {
        if (CryptGenRandom(prov, (DWORD)n, raw)) ok = 1;
        CryptReleaseContext(prov, 0);
    }
#else
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd >= 0) {
        size_t got = 0;
        while (got < n) {
            ssize_t r = read(fd, raw + got, n - got);
            if (r <= 0) break;
            got += (size_t)r;
        }
        close(fd);
        if (got == n) ok = 1;
    }
#endif
    void *hex = ok ? __noor_bytes_to_hex_alloc(raw, n) : 0;
    __noor_crypto_zero(raw, n);
    free(raw);
    return hex;
}

void noor_crypto_free(void *p, long long len) {
    if (!p) return;
    if (len > 0) __noor_crypto_zero(p, (size_t)len);
    free(p);
}
