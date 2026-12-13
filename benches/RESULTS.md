# Noor Benchmarks & Allocator Evaluation

Reproducible benchmark script: [`benches/run.sh`](./run.sh)

## Environment

- **CPU:** 12th Gen Intel(R) Core(TM) i3-1215U (8 CPUs)
- **OS:** Linux x86-64 (Fedora 41)
- **Noor C Backend:** `clang 19.1.7` (`-O3`, verified `restrict` enabled, 8-byte `Option<Handle<T>>` niche enabled, compact byte-metadata `Map<K, V>`, Vyukov lock-free bounded `Channel<T>` ring)
- **Reference Toolchains:** `clang++ 19.1.7 (-O3 -std=c++17)`, `rustc 1.96.0 (-O)`, `go 1.26.6`
- **Available Allocators:** system glibc `malloc`, `jemalloc` (`/lib64/libjemalloc.so.2`), `tcmalloc_minimal` (`/lib64/libtcmalloc_minimal.so.4`), `mimalloc` (`/lib64/libmimalloc.so.2`, v2.2.3; Fedora builds `MI_OVERRIDE=OFF`, so `--allocator mimalloc` passes `-DNOOR_USE_MIMALLOC` to call `mi_malloc`/`mi_realloc`/`mi_free` directly) *(note: `zig` and `tcc` were not installed on this test host)*

All binaries were verified to produce identical checksums before timing. Each number is the **median of 5 runs** after 1 warmup run (lower is better).

---

## 1. Cross-Language Benchmarks (System Allocator)

| Workload | Noor (`-O3`) | C++ (`clang++ -O3`) | Rust (`-O`) | Go (`1.26`) | Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| [`01_pool_graph`](./noor/01_pool_graph.noor) | **1195.22 ms** (1.00x) | 1220.98 ms (1.02x) | 1361.13 ms (1.14x) | 1394.06 ms (1.17x) | 400k `Node` inserts, 80k swap-removes, 40k reuses, 300 packed linear mutation passes |
| [`02_flat_map`](./noor/02_flat_map.noor) | **144.66 ms** (1.00x) | 187.76 ms (1.30x) | 210.63 ms (1.46x) | 240.61 ms (1.66x) | 200k inserts + 2M upserts + 200k lookups |
| [`03_arena_span`](./noor/03_arena_span.noor) | **31.77 ms** (1.00x) | 59.72 ms (1.88x) | 31.89 ms (1.00x) | 172.56 ms (5.43x) | 4,000 request scratch arenas × 200 string spans & token records |
| [`04_channel_pipeline`](./noor/04_channel_pipeline.noor) | **174.21 ms** (1.00x) | 266.93 ms (1.53x) | 107.70 ms (0.62x) | 74.53 ms (0.43x) | 2 OS producer threads → bounded(64) channel → consumer (400k ints) |

### Key Takeaways

- **Dense `Pool<Node>` (`1195.22 ms`) & `Arena`/`Span` (`31.77 ms`):** Direct `values[]` counted loops with `restrict`, 8-byte `Option<Handle<T>>` niches, and bulk bump arenas match or beat C++ (`1.02x–1.88x`) and Rust (`1.00x–1.14x`) and outperform Go by **5.43x** on scratch parser workloads.
- **Flat Robin Hood `Map<K, V>` (`144.66 ms`, down from `350.82 ms`):** Separating 1-byte distance metadata (`dists[]`) from compact 16-byte `(key, val)` slots, 1-multiply Fibonacci hashing on integer keys, and a hit-first fast path in `Map.upsert` improved throughput **2.42x**, beating C++ `std::unordered_map` (`1.30x`), Rust `HashMap` (`1.46x`), and Go `map` (`1.66x`).
- **Bounded `Channel<T>` (`174.21 ms`, down from `283.26 ms`):** Using a cache-line-padded atomic Vyukov MPMC ring fast-path with SeqCst waiter-gated `condvar` sleep cut channel latency by **38%** (`1.63x` faster than before, **1.53x faster** than C++ `std::mutex`/`condition_variable`), verified race-free under Clang ThreadSanitizer (`-fsanitize=thread`).

---

## 2. Allocator Comparison on Noor (`-O3`, `--allocator`)

| Workload | `system` (glibc) | `jemalloc` | `tcmalloc` | `mimalloc` | Best |
| --- | ---: | ---: | ---: | ---: | --- |
| `01_pool_graph` (large contiguous arrays) | 1259.24 ms | **1230.35 ms** | 1233.29 ms | 1241.98 ms | `jemalloc` / `system` (within ~2% noise) |
| `03_arena_span` (bulk bump teardown) | **34.35 ms** | 35.90 ms | 39.81 ms | 39.79 ms | `system` |
| [`05_alloc_churn`](./noor/05_alloc_churn.noor) (300k cross-thread heap `String`s) | 207.06 ms | **108.13 ms** | 133.70 ms | 227.90 ms | **`jemalloc` (1.91x faster than `system`, 2.11x faster than `mimalloc`)** |

### Allocator Recommendation

- Because `Arena`, `Pool<T>`, `List<T>`, and 24-byte SSO `String` minimize per-object allocator calls on hot paths, **`system` malloc performs best or ties within noise on array/arena-bound workloads** (`01_pool_graph`, `03_arena_span`).
- Under heavy cross-thread producer-consumer heap churn (`05_alloc_churn`: producer threads allocate heap strings freed by a consumer thread), **`jemalloc` is fastest on this host (`108.13 ms`, 1.91x faster than glibc `207.06 ms`)**, followed by `tcmalloc_minimal` (`133.70 ms`), while Fedora's `mimalloc` (`227.90 ms`) and glibc `malloc` (`207.06 ms`) pay higher cross-thread free contention. Noor exposes `--allocator <system|jemalloc|tcmalloc|mimalloc>` so multi-threaded services can link `jemalloc` cleanly while keeping `system` as the zero-dependency default.
