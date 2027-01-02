# Changelog

All notable changes to the Noor programming language are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.2] - 2027-01-02

### Added

- **Generalized Loop BCE & Constant Shift Folding (`PR #31`)**:
  - Extended `AffineAccess`/`AffineExpr` bounds-check elimination with `stride`, `shift_r`, `const_disp`, affine local aliases, coalesced checks, overflow-safe range helpers, zero-iteration guards, and mutation disqualification.
  - Lowered in-range constant shifts directly to native C `<<` / `>>` while retaining panic-checked helpers for dynamic shifts.
- **`List<T>` Capacity Control & Zero-Copy `with_split_mut` (`PR #32`)**:
  - Added `List<T>.with_capacity(cap)`, `.reserve(additional)`, `.clear()`, and `.truncate(new_len)` with reverse-order drops for non-trivial elements and `for`-loop borrow safety.
  - Added a zero-copy `with_split_mut` view fast path when callback slices are proven non-resizing.
- **Sized Numeric & Plain-Struct C FFI (`PR #33`)**:
  - Extended `extern fun` ABI types with `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32`, `UInt64`, `Float32`, and plain value structs (rejecting generic, owned-field, or custom-`drop` structs).
- **`Option<ArenaRef<T>>` Niche Packing & Slice Stdlib (`PR #34`)**:
  - Packed `Option<ArenaRef<T>>` into 16 bytes using `gen == 0ULL` as `None`.
  - Adopted SIMD `String.find_byte`/`String.find` in `std/http.noor` and `std/string.noor`, and added `StrView.find_byte_in_slice` and `StrView.trim_slice` in `std/bytes.noor`.
- **Capability Budgets, Counted-Loop BCE Upgrades, Exe Tree-Shaking, `x86-64-v3`, and `noor guide` (`PR #35`)**:
  - Added `Capability::Ffi`, method-call/extern inference, `noor check --deny-caps <Caps>`, and JSON `caps` output under `noor check --caps --json`.
  - Extended counted-loop BCE to inclusive `j <= limit` loops, positive invariant `j += step` strides, struct field accesses, and pure `std/math` calls.
  - Added reachable-function tree-shaking (including `AsyncScopeSpawn` and unreachable async frame/poll pruning) with internal `static` linkage for executable builds.
  - Enabled `-march=x86-64-v3` on x86_64 release builds (opt-out via `NOOR_CPU=generic`).
  - Added `skills/noor/SKILL.md` and the `noor guide` CLI command.

### Fixed

- Split `LowerCtx::lower_builtin_expr` into small helper methods (`src/ir/lower/builtins.rs`) to shrink its debug stack frame from ~83 KB to <1 KB and prevent debug test stack overflows (`PR #32`).

## [0.4.1] - 2026-12-25

### Added

- **Fast Safe `String` Scanning (`PR #30`)**:
  - Added SIMD-backed `String.find_byte(byte, start)` (`memchr`) and `String.find(needle, start)` (`memchr` + `memcmp`).
  - Added zero-copy scoped `String.with_bytes(fun(bytes) { ... })` yielding a read-only `in List<UInt8>` view without `unsafe`, heap allocation, or inner-loop SSO tag checks.
  - Added `while`-loop pointer/length hoisting for immutable `String` variables indexed with `String.byte_at` in `src/codegen/emit/opt.rs`.

## [0.4.0] - 2026-12-25

### Added

- **Cross-Target & Library Outputs (`--emit`, `--target`)**:
  - Added `--emit <exe|staticlib|cdylib|c>` with automatic `NOOR_EXPORT` C-ABI wrappers (omitting `int main(...)` for libraries).
  - Added `--target <host|wasm32|android-arm64|ios-arm64>` with `NOOR_TARGET_WASM32` guards for minimal WebAssembly builds, Android NDK clang, and iOS `xcrun` clang.
- **Zero-Refcount `StrSlice` / `BytesSlice` Views (`std/bytes`)**:
  - Added `Copy`, non-refcounted `StrSlice` and `BytesSlice` plus `borrow_slice`, `view`, `read_byte`, `slice_to_string`, `slice_to_byte_buf`, and `slice_eq_str`.
- **Compile-Time `@derive(Eq, Clone, Debug, Json)` (`src/derive.rs`)**:
  - Added `@derive(...)` syntax on `struct` and `enum` definitions expanding to `eq`, `clone`, `debug`, and `to_json` methods before type checking.
- **Signature-Hashed Early-Cutoff Incremental Cache (`src/cache.rs`)**:
  - Added FNV-1a build/check caching (disable via `NOOR_NO_CACHE=1`) and span-independent per-definition `(sig_hash, body_hash, deps)` early-cutoff invalidation without creating `build/` during `noor check`.
- **Inferred Capabilities, Contracts, Tape Shrinking & DST**:
  - Added `src/caps.rs` transitive ambient capability inference exposed via `noor check --caps`.
  - Added `std/caps` (`MemFs`, `FixedClock`, `FakeEnv`, `LoopbackHttp`), `std/prop` (`PropRng`, `for_all`, `shrink_int`, `Tape`, `shrink_tape`, `check_tape`), and `std/sim` (`SimWorld`, `SimEvent` deterministic scheduler & fault injection).
  - Added contextual `requires` / `ensures` contract statements desugared to `assert(...)`.
- **Flagship `[c_deps]` & Native Library Examples**:
  - Added `examples/noor_sqlite/`, `examples/noor_regex/`, and `examples/noor_native_lib/`.
- **Language Server (`noor lsp`) & VS Code Extension (`vscode/`)**:
  - Full LSP implementation with live diagnostics, hover types/signatures, go-to-definition, document symbols, completion (keywords, locals, functions, fields, methods, module exports), signature help, and formatting (`noor fmt`).
  - Zero-dependency VS Code extension with TextMate grammar, language configuration, and LSP client integration (`vscode/test/` suite).
- **Coded Multi-Error Diagnostics & Suggestions**:
  - Structured error/warning codes (`E0101`, `E0201`–`E0208`, `E0301`, `E0401`, `E0501`, `W0100`, `W0101`) with multi-error reporting.
  - Levenshtein `closest_match` "did you mean" hints across local variables, functions, imported module functions, types, struct fields, and methods.
- **Standard Library Additions**:
  - New modules: `std/csv` (RFC 4180 parsing/formatting), `std/log` (structured leveled logging), `std/string` (string helpers & `StringBuilder`), and `std/tls` (TLS/HTTPS client and server support).
  - Extended `std/http` (async `AsyncServer`, header deduplication, CRLF protection, body size caps, URL/query helpers, chunked transfer encoding), `std/net` (async networking, UDP, timeouts, `TCP_NODELAY`), `std/bytes` (`BytesView`/`StrView`, `BufReader`, binary codecs, CRC32), `std/fs`, `std/path`, `std/time` (ISO-8601), `std/io`, and `std/json` (RFC 8259 edge cases and struct serde).
  - `Map.get_cloned(key) -> Option<V>` for ergonomics when reading cloned values out of maps without fighting borrows.
- **Extensionless Relative Imports**:
  - `import "./helper";` now resolves `./helper.noor` automatically, matching `std/` imports and LSP resolution.
- **Codegen Optimization Pass**:
  - Added C-IR / emission optimization pass (`src/codegen/emit/opt.rs`) and `StrView` / JSON serde benchmarks (`benches/`).
- **Dogfooding Projects (`examples/`)**:
  - `examples/log_analyzer/`: CSV/HTTP log analytics CLI (`std/csv`, `std/cli`, `std/string`, `std/json`, `std/log`, `std/fs`, `Map.get_cloned`).
  - `examples/mini_noor/`: Noor-in-Noor compiler (`Pool<Expr>`/`Pool<Stmt>` lowering to C99 compiled with `gcc -O2 -Wall -Wextra -Werror`).
  - `examples/auth_api/`: Async HTTP + JSON + HMAC-SHA256 bearer-auth API (`http.AsyncServer`, `Shared<Mutex<T>>`, `std/crypto`).
  - `examples/binrpc/`: C99 FFI (`[c_deps]` PackBits RLE codec + RAII `Drop` handles) + `std/bytes` wire protocol + 3-worker `Channel` pool.
  - `examples/scheduler/`: Cross-module `trait Ranked`, generic `MinHeap<T>` with `impl<T: Ranked>`, and dual monomorphizations.
  - `examples/noor_doc/`: Noor-in-Noor Markdown API documentation generator that parses all 18 `std/*.noor` modules under ASan+UBSan.
  - `examples/c_kv_httpd/`: C-backed key-value HTTP daemon example.

### Changed

- **Human-Readable Parser Diagnostics**:
  - Added `TokenKind::display_name()` and `Display` so parser errors report readable tokens (e.g. `'}'`, `end of file`, identifier names) instead of raw Rust `Debug` enum variants (`RBrace`, `Eof`, `Ident(...)`).
- **`test "..."` Block Checking in `noor check` and LSP**:
  - Wired `typecheck::check_all_with_tests` into `noor check` and `noor lsp` so `test` blocks are typechecked and borrow-checked during editing/checking while remaining stripped from `noor build --release`; test-only files no longer emit spurious `E0501` missing-`main` errors.
- **Cross-Module Diagnostic File Attribution**:
  - Propagated `TypedProgram.module_files` into both typecheck and IR lowering (`attach_ir_module_file`) so errors inside imported modules point to the originating `.noor` file rather than the entrypoint.
- **CI & Release Workflows**:
  - Added all multi-file ASan-verified dogfooding examples to `.github/workflows/ci.yml` and updated `.github/workflows/release.yml`.

### Fixed

- **`-O2` TSan `-Werror=maybe-uninitialized`**:
  - Zero-initialized `__bout = {0}` in `src/codegen/emit/expr.rs` for `block_on` return slots so generated C99 compiles cleanly under `gcc -O2 -fsanitize=thread -Wall -Wextra -Werror`.
- **`-O2` GCC `-Werror=array-bounds` False Positive**:
  - Added `NOOR_NOINLINE` (guarded for GCC/Clang, no-op on TinyCC) on `noor_ptr_to_string` and `noor_ptr_to_string_len` in `src/codegen/runtime/ptr.c` to prevent GCC `-O2` from inlining `noor_str_from_bytes` onto small known-size buffers and emitting false out-of-bounds warnings on the heap branch.
- **Async Reactor & Runtime Hardening**:
  - Dynamic FD growth in `async_reactor.c`, nested `block_on` and worker-thread reactor fixes, and arena/concurrency runtime improvements.

## [0.2.0]

- Initial `0.2.0` release of the Noor compiler, C99 backend, bundled TinyCC support, standard library, and test suites.
