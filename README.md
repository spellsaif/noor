<p align="center">
  <img src="./logo.png" alt="Noor logo" width="160" />
</p>

<h1 align="center">Noor</h1>

<p align="center">
  <strong>Noor</strong> is a statically typed systems programming language with <strong>Scoped Ownership</strong> that compiles to minimal-header C (via bundled TinyCC <code>libtcc</code> for instant dev iteration on Linux, or <code>clang</code>/<code>gcc -O3</code> across <strong>Linux, macOS, and Windows</strong>).
</p>

<p align="center">
  <a href="./docs/tour.md">10-Minute Tour</a> ·
  <a href="./docs/spec.md">Language Specification</a> ·
  <a href="./docs/ownership.md">Ownership Model</a> ·
  <a href="./docs/stdlib.md">Standard Library</a> ·
  <a href="./benches/RESULTS.md">Benchmarks</a> ·
  <a href="./examples">Examples</a>
</p>

---

## Contents

- [Why Noor?](#why-noor)
- [How Noor Compares](#how-noor-compares)
- [Quick Start](#quick-start)
- [Project Manifest (`noor.toml`), `noor.lock` & Dependencies](#project-manifest-noortoml-noorlock--dependencies)
- [Language Overview](#language-overview)
- [Standard Library (`std/net`, `std/http`, `std/json`)](#standard-library-stdnet-stdhttp-stdjson)
- [CLI Reference](#cli-reference)
- [Benchmarks & Repository Layout](#benchmarks--repository-layout)
- [License](#license)

---

## Why Noor?

Systems languages usually force a compromise between **manual memory safety**, **ergonomics**, and **predictable performance**. Noor resolves this with **Scoped Ownership**:

> **The Golden Rule:** Every value has a single owner. Functions borrow downward (`in` for read-only, `mut` for exclusive write), never upward (`-> &T`). Because raw borrows cannot be stored in structs or returned, dangling pointers are structurally impossible with **zero `'a` lifetime annotations**.

- **Deterministic cleanup, zero GC:** Reverse-order `drop()` calls and stack drop flags handle early returns, `?` propagation, and `Task<T>` cancellation deterministically.
- **Zero-lifetime performance primitives:** Built-in 3-array `Pool<T>`, flat Robin Hood `Map<K, V>`, lexical `Arena` + offset-only `Span`, and verified C `T * restrict` emission on `mut` parameters.
- **Declarative C interop & supply-chain safety:** `noor.toml` declares C sources, headers, and per-OS link libraries statically (no arbitrary `build.rs` / `postinstall` code execution), backed by SHA-256 integrity verification in `noor.lock`.

---

## How Noor Compares

| Dimension | C / C++ | Rust | Zig | Go | Goose | **Noor** |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Memory Safety** | Manual / UB-prone | Borrow checker | Manual + safety checks | Tracing GC | Stack-only | **Scoped Ownership (no GC)** |
| **Lifetime Annotations** | None | Required (`'a`) | None | None | None | **None** |
| **Closures & Destructors** | Manual / RAII | Yes | No closures | GC + `defer` | Banned | **Scoped callbacks, `Box<fun>` + RAII `drop`** |
| **Graphs & Cyclic State** | Raw pointers | `Rc<RefCell>` / crates | Manual indices | GC pointers | Manual indices | **Built-in 3-array `Pool<T>`** |
| **Compiler Aliasing Hints** | Manual `restrict` | `&mut` (`noalias`) | Manual | N/A | Manual | **Verified C `restrict` on `mut`** |
| **Async Model** | Libraries / C++20 | `Future` + `Pin` + external runtime | Removed / WIP | Goroutines (GC) | None | **Built-in `task fun` / `wait` / `Task<T>`** |
| **C Dependency Builds** | CMake / Make | `build.rs` (arbitrary code) | `build.zig` (arbitrary code) | `#cgo` comments | `.build` sidecars | **Declarative `[c_deps]` in `noor.toml`** |
| **Package Integrity** | Manual / vcpkg | `Cargo.lock` + central registry | `.zon` content hash | `go.sum` (MVS) | Git tags in source | **`noor.lock` SHA-256 (decentralized)** |

---

## Quick Start

### Prerequisites

- **Rust** (`cargo`)
- **C compiler:** Linux dev runs use the **bundled TinyCC (`libtcc`)** automatically; `clang` or `gcc` is used on macOS/Windows and for `--release` (`-O3`) builds or `--asan`.
- **Optional allocators:** `jemalloc`, `tcmalloc_minimal`, or `mimalloc`.

### 1. Single-File Script (Zero Config)

Noor does not require a `noor.toml` for standalone scripts:

```bash
cargo run -- run examples/hello.noor
cargo run -- run examples/async_net.noor
cargo run --release -- run --release examples/pool_graph.noor
```

### 2. Full Project Workflow (`noor init`, `noor run`, `noor test`)

```bash
noor init my_app
cd my_app
noor run            # reads noor.toml -> builds & runs src/main.noor
noor test           # compiles & runs all test "..." { ... } blocks
noor test --asan    # runs Noor + C dependency tests under ASan & UBSan
noor build --release
```

---

## Project Manifest (`noor.toml`), `noor.lock` & Dependencies

### `noor.toml` Reference

```toml
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.noor"          # defaults to src/main.noor or src/lib.noor

[build]
cc = "clang"                     # optional: "tcc" | "clang" | "gcc"
allocator = "system"             # optional: "system" | "jemalloc" | "tcmalloc" | "mimalloc"
release = false                  # optional: enable -O3
stdlib = "std"                   # optional: custom stdlib directory
link = ["m"]                     # optional: extra C libraries (-lm)

[c_deps]                         # declarative C FFI build inputs (no build.rs scripts)
sources = ["c/helper.c"]
includes = ["c"]

[c_deps.link]                    # OS-specific linker libraries
linux = ["pthread", "dl"]
macos = []
windows = []

[dependencies]
local_lib = { path = "../local_lib" }
net_pkg = { git = "https://github.com/user/net_pkg", tag = "v0.1.0" } # or rev = "..."
```

### Importing Dependencies & `noor.lock`

- **Imports:** Dependencies declared in `[dependencies]` are imported by package name:
  ```noor
  import "local_lib";       // resolves local_lib's entry (e.g. src/lib.noor)
  import "local_lib/utils"; // resolves local_lib/src/utils.noor (or local_lib/utils.noor)
  ```
- **Transitive C Dependencies:** Any `[c_deps]` (`sources`, `includes`, `[c_deps.link]`) and `[build].link` declared in a dependency's `noor.toml` are automatically compiled and linked into the root binary.
- **Content-Addressed Integrity (`noor.lock`):** Git dependencies are cached under `~/.noor/pkg` (overridable via `NOOR_PKG_DIR`). `noor` hashes all `.noor`, `.c`, `.h`, and `noor.toml` files in each dependency and records `source`, resolved `rev`, and `sha256` in `noor.lock`. If a cached or git dependency's contents change unexpectedly, the build fails immediately.

---

## Language Overview

### 1. Ownership, Borrowing & Field-Sensitive `restrict`

- Bindings are immutable (`let x = ...;`) or mutable (`mut x = ...;`).
- Parameters default to `in` (read-only borrow). `mut` is an exclusive mutable borrow (emitted as C `restrict` when verified free of `Shared<T>` aliasing). `move` transfers ownership in $O(1)$.
- Disjoint struct fields (`mut user.profile.age, mut user.level`) can be borrowed mutably at the same time; overlapping paths or same-root indexed accesses (`mut data[0], mut data[1]`) are rejected.

```noor
struct Profile { age: Int }
struct User { profile: Profile, level: Int }

fun level_up(mut age: Int, mut level: Int) {
    age += 1;
    level += 2;
}

fun main() {
    mut u = User { profile: Profile { age: 20 }, level: 1 };
    level_up(mut u.profile.age, mut u.level);
    println(u.profile.age + u.level); // 24
}
```

### 2. Numeric Types (`Int`, `UInt`, `Float`) & `as` Casts

`Int` (`Int64`) and `Float` (`Float64`) are the defaults for everyday code (`len()`, indexing, `0..n`). Sized types pack tightly in `struct`s, `List<T>`, `Map<K, V>`, and `Arena`s. All numeric types are `Copy`, `TrivialDrop`, `Send`, and `Eq`.

| Category | Types | Default / Alias | Range / Notes |
| :--- | :--- | :--- | :--- |
| **Signed Int** | `Int8`, `Int16`, `Int32`, `Int64` | `Int` (`Int64`) | `[-128..127]`, `[-32768..32767]`, `[-2^31..2^31-1]`, `[-2^63..2^63-1]` |
| **Unsigned Int** | `UInt8`, `UInt16`, `UInt32`, `UInt64` | — | `[0..255]`, `[0..65535]`, `[0..2^32-1]`, `[0..2^64-1]` (unary `-` rejected) |
| **Float** | `Float32`, `Float64` | `Float` (`Float64`) | IEEE-754 32-bit (`float`) & 64-bit (`double`) |

- **Contextual literals & bases:** `let port: UInt16 = 8080;`, `0xFF`, `0b1010_0101`, `0o755`, and `let delta: Int8 = -5;` typecheck directly (range-checked at compile time).
- **Bitwise operators:** `&`, `|`, `^`, `~`, `<<`, `>>` (plus `&=`, `|=`, `^=`, `<<=`, `>>=`), with bounds-checked shifts (no C UB).
- **Explicit `as` casts:** Implicit cross-width or signed/unsigned mixing is rejected; cast explicitly with `as` (`(b as Int) + 1`, `ratio as Float32`). `as` is numeric-only (`"Saif" as Int` is rejected at compile time).
- **Top-level `const`, `if` & `match` expressions:** Compile-time constants (`const MAX_RETRIES = 3;`, `math.PI`) and expression-form `if cond { a } else { b }` and `match val { case ... { expr } }` (with exhaustiveness, OR patterns, and guards) lower with zero runtime overhead.
- **Strings, interpolation & printing:** Plain strings support inline `{expr}` interpolation and `{{`/`}}` escaped braces, backtick raw strings (`` `{"ok": true}` ``) keep content verbatim across lines, and built-in `print(...)` / `println(...)` also accept positional `{}` format arguments (`println("name: {}", name)`).

### 3. Generics, Traits, Dynamic Dispatch (`dyn Trait`), Closures (`move fun`), `T?`, `??` & `?`

Structs, enums, `impl` blocks, and functions monomorphize cleanly by default (zero `void*` boxing). Traits use `trait Name { ... }` and `impl Type: Trait { ... }`, with `<T: Trait1 + Trait2>` bounds including built-in structural constraints (`Send`, `Copy`, `TrivialDrop`, `Eq`, `Clone`). `match` supports `|` OR-patterns and `if` guards; `?` propagates `Err`/`None` while dropping live locals in reverse order.

- **Dynamic dispatch (`dyn Trait` & `Box<dyn Trait>`):**
  - `in dyn Trait` / `mut dyn Trait` parameters pass a zero-allocation stack fat pointer `{ data, vtable }` with automatic coercion from concrete types and `Box<dyn Trait>`.
  - `Box<dyn Trait>` (`Box.new(move val)` or `Box<dyn Trait>.new(move val)`) stores heterogeneous trait objects in `List<Box<dyn Trait>>`, `Map`, structs, or `Option`, with deterministic RAII cleanup via the vtable's `drop_fn`.
- **Arrow shorthand & owned escaping closures (`Box<fun(...)>`):**
  - Single-expression shorthand `fun(x) => expr` and `move fun(x) => expr` works alongside `{ ... }` blocks for both value-returning and `Void` bodies.
  - `move fun(...)` produces an owned `Box<fun(params...) Ret>` closure that moves/copies captured values into a heap environment (zero heap allocation when 0 captures) and drops them deterministically when the closure goes out of scope.

```noor
trait Speaker {
    fun speak(in self) String;
}

fun announce(in s: dyn Speaker) { println(s.speak()); }

fun make_prefixer(move prefix: String) Box<fun(String) String> {
    return move fun(msg) => "{prefix}: {msg}";
}
```

- **Optional & Result ergonomics:**
  - `T?` is type sugar for `Option<T>` (including `Handle<T>?`, which niche-packs into 8 bytes).
  - `expr ?? fallback` short-circuits on `Option<T>` / `Result<T, E>` (right-associative `a ?? b ?? c`; deterministically drops any `Err(e)` payload before evaluating `fallback`).
  - `if let` unwraps `Some`/`Ok` via `if let x = expr { ... } else { ... }` (or explicit patterns like `if let Err(e) = res`, including `else if let` chains).

### 4. Built-in Containers (`Pool<T>`, `Map<K, V>`, `Arena`, `Span`, `String`)

- **`List<T>`:** Monomorphized dynamic array with `with_pair_mut(i, j, fun(mut a, mut b) { ... })` and `with_split_mut(mid, fun(mut left, mut right) { ... })` for zero-clone disjoint mutation (composable with `scope`/`spawn`).
- **`Pool<T>` & `Handle<T>`:** 3-array generational SlotMap (`for mut node in pool` emits zero generation checks; `Option<Handle<T>>` niche-packs into 8 bytes; `with_pair_mut` mutates two distinct nodes safely).
- **`Map<K, V>`:** Flat open-addressing Robin Hood map with single-probe `with` / `with_mut` / `upsert` callbacks, `.keys()`, and `.is_empty()`.
- **`Arena` & `Span`:** `with scratch = Arena.new() { ... }` gives $O(1)$ bulk teardown for `TrivialDrop` types; `Span { start: u32, len: u32 }` is an 8-byte `Copy` offset slice.
- **`String`:** 24-byte stack SSO ($\le 23$ bytes inline), `.len()`, `.byte_at(i)`, `.slice(span)`, `n.to_string()`, and `.with_cstr(fun(p) { ... })`.

### 5. Concurrency: OS Threads, Channels & Cooperative `task fun` / `wait`

- **OS Threads & Shared State:** `spawn_thread(fun() { ... })`, `Channel<T>` (lock-free bounded Vyukov MPMC / unbounded MPSC), `Shared<T>`, `Weak<T>` (with compile-time Tarjan SCC cycle warnings), `Mutex<T>`, `RwLock<T>`, `AtomicInt`, and `AtomicBool`.
- **Structured Concurrency (`scope` / `spawn`):** `scope { spawn { ... }; spawn { ... }; }` joins all child tasks before exiting `scope` (even on early `return` / `?` / `break`). Sibling `spawn` blocks can share `in` borrows or mutate disjoint `mut` field paths (`stats.left` vs `stats.right`) with zero `.clone()`, while overlapping `mut` borrows are rejected at compile time. Runs on a persistent OS worker thread pool in `fun` and cooperatively (supporting `wait`) in `task fun`.
- **Cooperative Tasks (`task fun` / `wait` / `Task<T>`):** Stackless C state machines with deterministic cancellation drops (`noor_drop_*`) and a thread-local (`NOOR_TLS`) dynamically-sized `poll()` / `WSAPoll()` reactor:
  - `Task.run(task)` — runs a task to completion on the current thread's reactor.
  - `Task.spawn(task)` — spawns a background `Task<Void>` on the current executor.
  - `Task.select(t1, t2)` — races two `Task<Void>` tasks, returning `0` or `1` (`Task<Int>`) and dropping the losing task.
  - `Task.join(t1, t2)`, `Task.yield_now()`, `Task.sleep_ms(ms)`.

```noor
task fun bg_ping(move tx: Sender<String>) {
    wait Task.yield_now();
    tx.send("async-pong");
}

task fun run_async(move tx: Sender<String>) Int {
    Task.spawn(bg_ping(move tx));
    let winner = wait Task.select(Task.yield_now(), Task.sleep_ms(100));
    wait Task.sleep_ms(5);
    return winner; // 0
}
```

### 6. `@derive`, Contracts (`requires`/`ensures`), Native Testing & C FFI

- **Compile-time `@derive(...)`:** Zero-reflection codegen for `struct` and `enum` supporting `Eq`, `Clone`, `Debug`, and `Json`:
  ```noor
  @derive(Eq, Clone, Debug, Json)
  struct Point { x: Int, y: Int }
  ```
- **Zero-refcount range slices:** `StrSlice` and `BytesSlice` in `std/bytes` (`view.borrow_slice(offset, count)`) slice `StrView`/`BytesView` with zero atomic refcount bumps and zero heap allocations.
- **Contracts (`requires` / `ensures`):** Lightweight precondition and postcondition assertions inside functions (`requires b != 0;`, `ensures res >= 0;`).
- **Native Tests, Property Shrinking & DST:** `test "name" { ... }` blocks are **stripped** during `noor run` / `noor build` and executed by `noor test` (with `assert(cond)` and `assert_eq(a, b)`). Pair with `std/prop` (seeded `PropRng`, replayable `Tape`, `shrink_tape`, `check_tape`) and `std/sim` (`SimWorld` virtual clock & deterministic fault injection):
  ```noor
  test "basic math and casts" {
      let b: UInt8 = 12;
      assert_eq(b as Int, 12);
      assert(10 > 3);
  }
  ```
- **C FFI:** `extern fun` accepts `Int`/`Int64`, `CInt`, `CUsize`, `Float`/`Float64`, `Bool`, `Ptr`, `CStr`, and `Void`, and can only be called inside `unsafe { ... }`.

---

## Standard Library (21 Bundled Modules)

Noor embeds 21 standard library modules directly into the compiler binary:
- **Core I/O, Strings & System:** [`std/io`](./std/io.noor), [`std/fs`](./std/fs.noor), [`std/path`](./std/path.noor), [`std/time`](./std/time.noor), [`std/env`](./std/env.noor), [`std/process`](./std/process.noor), [`std/cli`](./std/cli.noor), [`std/string`](./std/string.noor), [`std/log`](./std/log.noor)
- **Networking & Data:** [`std/net`](./std/net.noor), [`std/tls`](./std/tls.noor) (HTTPS/TLS via system OpenSSL), [`std/http`](./std/http.noor) (blocking & async HTTP/1.1 client & server), [`std/json`](./std/json.noor) (RFC-8259 parser + zero-reflection compile-time `json.encode(val)` / `json.decode<T>(text)`), [`std/csv`](./std/csv.noor), [`std/bytes`](./std/bytes.noor) (`ByteBuf`, `ByteReader`, `BytesView`/`StrView`, zero-refcount `BytesSlice`/`StrSlice`)
- **Math, Randomness & Crypto:** [`std/math`](./std/math.noor), [`std/rand`](./std/rand.noor), [`std/crypto`](./std/crypto.noor) (SHA-256, HMAC-SHA256, constant-time compare, random tokens)
- **Testing, Capabilities & Simulation:** [`std/prop`](./std/prop.noor) (seeded `PropRng`, `for_all`, `shrink_int`, replayable `Tape`, `shrink_tape`, `check_tape`), [`std/caps`](./std/caps.noor) (in-memory `MemFs`, `FixedClock`, `FakeEnv`, `LoopbackHttp` handlers), [`std/sim`](./std/sim.noor) (`SimWorld` deterministic simulation scheduler & fault injection)

See [`docs/stdlib.md`](./docs/stdlib.md) for the full API reference.

---

## CLI Reference

```text
noor --help | --version
noor init  [dir]
noor check [--caps] [--json] [--error-format <text|json>] [--stdlib <dir>] [<file.noor|dir>]
noor run   [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>]
           [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>]
           [--stdlib <dir>] [--link <lib>]... [<file.noor>] [-- <args>...]
noor build [--emit <exe|staticlib|cdylib|c>] [--target <host|wasm32|android-arm64|ios-arm64>]
           [--emit-c[=<path>|-]] [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>]
           [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>]
           [--stdlib <dir>] [--link <lib>]... [-o|--output <path>] [<file.noor>]
noor fmt   [--check] [<file.noor|dir>...]
noor lsp   [--stdlib <dir>]
noor test  [--filter|-k <pattern>] [--asan] [--release] [--no-restrict] [--error-format <text|json>]
           [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <clang|gcc|tcc>]
           [--stdlib <dir>] [--link <lib>]... [<file.noor>]
noor       [--tokens | --ast] [--stdlib <dir>] [--error-format <text|json>] <file.noor>
```

---

## Benchmarks & Repository Layout

Noor is benchmarked against C++ (`clang++ -O3`), Rust (`rustc -O`), and Go (`1.26`) across `Pool<T>`, `Map<K, V>`, `Arena`, `Channel<T>`, and allocators (`system`, `jemalloc`, `tcmalloc`, `mimalloc`). See [`benches/RESULTS.md`](./benches/RESULTS.md) or run `./benches/run.sh`.

```text
noor/
├── build.rs                   # Linux bundled TinyCC (libtcc) + 8MB Windows stack reserve
├── src/
│   ├── lexer.rs               # Tokenizer & source locations
│   ├── ast.rs                 # AST definitions (including TestBlock, Cast & derives)
│   ├── parser/                # Recursive-descent parser, @derive & requires/ensures
│   ├── derive.rs              # Compile-time @derive(Eq, Clone, Debug, Json) expansion
│   ├── caps.rs                # Transitive ambient capability inference (--caps)
│   ├── cache.rs               # Early-cutoff (sig_hash, body_hash) & build artifact cache
│   ├── manifest.rs            # noor.toml / noor.lock parser, SHA-256 & git/path/C deps
│   ├── module.rs              # Package, std/ & file import linker
│   ├── diag.rs                # Structured text/JSON diagnostics
│   ├── tcc.rs                 # Bundled TinyCC FFI wrapper
│   ├── lib.rs                 # Public compilation & test-harness APIs
│   ├── typecheck/             # Traits, bounds, monomorphization, aliasing & Tarjan SCC
│   ├── ir/                    # Ownership IR, partial moves, `?` cleanup & drop synthesis
│   ├── codegen/               # C codegen, library exports, wasm32 guards & async state machines
│   └── main.rs                # CLI (`init`, `check`, `run`, `build`, `test`, `fmt`, `lsp`)
├── std/                       # 21 bundled stdlib modules (incl. `prop`, `caps`, `sim`)
├── vscode/                    # Zero-dependency VS Code extension wired to `noor lsp`
├── docs/                      # mdBook documentation site (`spec.md`, `ownership.md`, `stdlib.md`, ...)
├── third_party/tinycc/        # Vendored TinyCC (LGPL-2.1) for Linux dev runs
├── tests/                     # Compiler unit, ASan/UBSan, TSan & CLI tooling tests
├── examples/                  # Runnable `.noor` examples (incl. `noor_sqlite`, `noor_regex`, `noor_native_lib`)
└── benches/                   # Cross-language benchmark suite
```

Run the full compiler test suite (unit + ASan/UBSan + TSan + CLI tooling):

```bash
cargo test
```

---

## License

Licensed under the [Apache License, Version 2.0](./LICENSE).
