# Noor Language Specification

This document specifies the implemented syntax, type system, ownership model, concurrency semantics, and safety guarantees of **Noor**.

---

## 1. Lexical Structure & Program Entry

### 1.1 Keywords
`fun`, `task`, `wait`, `struct`, `enum`, `trait`, `impl`, `let`, `mut`, `in`, `move`, `self`, `return`, `if`, `else`, `while`, `for`, `match`, `case`, `with`, `as`, `unsafe`, `extern`, `import`, `break`, `continue`, `true`, `false`.

### 1.2 Comments & Entrypoint
- Line comments: `// ...`
- Block comments: `/* ... */`
- Executable programs enter at `fun main()` (returning `Void` or `Int`).

### 1.3 Modules & Imports
- `import "std/http";` — binds namespace `http` (embedded stdlib fallback or `--stdlib <dir>` / `NOOR_STDLIB`).
- `import "mylib";` / `import "mylib/sub";` — resolves package dependencies declared in `noor.toml` (`mylib`'s `entry` or `src/sub.noor`).
- `import "path/file.noor" as alias;` — binds custom namespace `alias`.
- `import "std/http" { Request, Response };` — imports selected symbols into scope.
- Circular imports are rejected at compile time.

---

## 2. Syntax & Operator Precedence

### 2.1 Bindings, Statements & Blocks
- Immutable binding: `let x = expr;` or `let x: Type = expr;`
- Mutable binding: `mut x = expr;` or `mut x: Type = expr;` (single `mut` keyword; no `let mut`).
- Simple statements (`let`, `mut`, assignments, `return`, `break`, `continue`, expression statements) end with `;`.
- Block constructs (`fun`, `task fun`, `struct`, `enum`, `trait`, `impl`, `if`/`else`, `while`, `for`, `match`/`case`, `with`, `unsafe`) end with `{ ... }` and no trailing `;`.

### 2.2 Operator Precedence (Highest to Lowest)
1. Postfix: `.field`, `.method(...)`, `[index]`, `(args)`, `?`
2. Prefix: `wait expr`, `-`, `!`, `move place`
3. Cast: `expr as Type`
4. Multiplicative: `*`, `/`, `%`
5. Additive: `+`, `-`
6. Relational: `<`, `<=`, `>`, `>=`
7. Equality: `==`, `!=`
8. Logical AND: `&&` (short-circuiting)
9. Logical OR: `||` (short-circuiting)
10. Coalesce: `expr ?? fallback` (short-circuiting)

---

## 3. Type System

### 3.1 Primitive & Sized Numeric Types
All numeric types and `Bool` are `Copy`, `TrivialDrop`, `Send`, and `Eq`.

| Type | Alias | Semantics / C Representation |
| :--- | :--- | :--- |
| `Int64` | `Int` (default) | 64-bit signed integer (`long long`) |
| `Int32` | — | 32-bit signed integer (`int`) |
| `Int16` | — | 16-bit signed integer (`short`) |
| `Int8` | — | 8-bit signed integer (`signed char`) |
| `UInt64` | — | 64-bit unsigned integer (`unsigned long long`) |
| `UInt32` | — | 32-bit unsigned integer (`unsigned int`) |
| `UInt16` | — | 16-bit unsigned integer (`unsigned short`) |
| `UInt8` | — | 8-bit unsigned integer (`unsigned char`) |
| `Float64` | `Float` (default) | 64-bit IEEE-754 float (`double`) |
| `Float32` | — | 32-bit IEEE-754 float (`float`) |
| `Bool` | — | Boolean (`_Bool`: `true`, `false`) |
| `Void` | — | Unit return type |

- **Contextual literals:** Integer and float literals adopt an expected numeric type (e.g. `let port: UInt16 = 8080;`, `let min: Int8 = -128;`, `let f: Float32 = 1.5;`) and are range-checked at compile time. Unannotated literals default to `Int` and `Float`.
- **No implicit numeric mixing:** Arithmetic and comparisons require matching numeric types. Unary `-` is rejected on unsigned integer types.
- **Explicit `as` casts:** `expr as TargetType` converts between numeric types (`Int8`–`Int64`, `UInt8`–`UInt64`, `Float32`, `Float64`). Non-numeric casts (e.g. `"Saif" as Int`) are rejected at compile time.

### 3.2 Built-in Heap, Container & Handle Types
- **`String`:** Single-owned, 24-byte Small-String Optimized (SSO: $\le 23$ bytes inline, heap-allocated above 23 bytes). Supports `+` concatenation, `.len()`, `.is_empty()`, `.byte_at(i)`, `.slice(span)`, `.try_slice(span)`, `.compare(other)`, `.with_cstr(fun(p) { ... })`.
- **`List<T>`:** Monomorphized dynamic array (`len`, `is_empty`, `push`, `pop`, `try_get`, `swap`, `with_pair_mut`, `with_split_mut`, `[i]`, `for x in list`).
- **`Map<K, V>`:** Flat open-addressing Robin Hood hash map (`new`, `len`, `is_empty`, `contains`, `keys`, `try_get`, `insert`, `remove`, `with`, `with_mut`, `upsert`, plus lexical `with [mut] v = map[k] { ... }`). Hashable keys: all integer types, `Bool`, `String`, `Span`, `ArenaRef<T>`, `Handle<T>`.
- **`Pool<T>` & `Handle<T>`:** 3-array generational SlotMap (`slots[]`, `values[]`, `dense_to_slot[]`) with `try_get` and lexical `with [mut] v = pool[h] { ... }`. `Handle<T>` is an 8-byte `Copy` handle; generation `0` is reserved so `Option<Handle<T>>` packs into 8 bytes.
- **`Arena`, `ArenaRef<T>` & `Span`:** Lexical `with scratch = Arena.new() { ... }` bump allocator restricted to `TrivialDrop` types with $O(1)$ teardown. `Span { start: u32, len: u32 }` is an 8-byte `Copy` offset slice.
- **`File`:** RAII OS file handle (`!Copy`, `!TrivialDrop`, `Send`). Automatically closed via `drop` or `?` early return.
- **`Ptr`:** Raw untyped pointer (`Copy`, `!Send`). Dereferencing/FFI requires `unsafe { ... }`.

### 3.3 Composite Types & Built-in Enums
- **`struct Name { field: Type, ... }`** — Value type; recursive structs by value are rejected. Optional `fun drop(mut self)` destructor.
- **`enum Name { Variant, Variant(Type, ...), ... }`** — Tagged union; recursive value enums are rejected.
- **Prelude Enums & Optional Sugar:** `Option<T>` (`Some(T)`, `None`, shorthand `T?`) and `Result<T, E>` (`Ok(T)`, `Err(E)`). `expr ?? fallback` lazily unwraps `Option<T>` or `Result<T, E>` (dropping any unused `Err` payload deterministically).

---

## 4. Generics, Traits & Control Flow

- **Traits:** `trait Name { fun method(in self, ...) Ret; }` (optional default method bodies).
- **Implementations:** Inherent `impl Type { ... }` and trait `impl Type: Trait { ... }`, fully monomorphized (zero vtables).
- **Generic Bounds:** `<T: Trait1 + Trait2>`, including built-in structural constraints:
  - `Send` — safe to transfer across `spawn_thread` / `Channel<T>` (`Ptr`, `Arena`, `ArenaRef<T>` are `!Send`).
  - `Copy` — implicit copy without moving.
  - `TrivialDrop` — no destructor (`drop`) needed; allowed in `Arena`.
  - `Eq` — supports `==` / `!=`.
  - `Clone` — supports `.clone()`.
- **Pattern Matching (`match` & `if let`):** Exhaustiveness-checked `case Pattern { ... }` arms supporting enum variants, `Int*`/`UInt*` literals (range-checked), `Bool`, `String`, `_` wildcard, `|` OR-patterns, and `if` guards. `if let pat = expr { ... } else { ... }` unwraps `Option`/`Result` (a bare binding `if let x = expr` matches `Some(x)` / `Ok(x)`).
- **Iteration (`for`):** Supports `a..b` integer ranges, counted `List<T>` / `Pool<T>` loops (with mutation/move protection during iteration), and custom `.next(mut self) Option<T>` iterators.
- **Error Propagation (`?`):** Postfix `?` unwraps `Ok`/`Some` or returns `Err`/`None` early after running deterministic reverse-order `drop()` cleanup for live locals.

---

## 5. Scoped Ownership & Memory Safety

### 5.1 Parameter Modes & The Golden Simplification
- `in` *(default)*: Immutable borrow for the duration of the call.
- `mut`: Exclusive mutable borrow for the duration of the call (emitted as `T * restrict` when verified free of `Shared<T>` aliasing).
- `move`: Transfers ownership into the callee in $O(1)$.

**Golden Simplification:** Borrows (`in` / `mut`) exist only during a function call and cannot be stored in structs or returned from functions, eliminating dangling references without `'a` lifetime annotations.

### 5.2 Flow-Sensitive Move Checking & Drop Flags
- Assigning or passing a non-`Copy` variable with `move` invalidates the source binding (enforced across `if`/`else`, `match`, `while`, `for`, and loops).
- Structs without custom `drop` support **partial field moves** and re-initialization.
- Conditionally moved bindings receive stack/frame boolean **drop flags** so `drop()` runs if and only if the value is still live at scope exit or early return.

### 5.3 Field-Sensitive Aliasing & Non-Escaping Callbacks
- Calls with `mut` arguments check place paths (`a.b.c`): disjoint struct fields (`mut u.profile.age, mut u.level`) are allowed; overlapping prefixes or same-root indexed accesses (`mut data[0], mut data[1]`) are rejected (`list.swap`, `with_pair_mut`, and `with_split_mut` provide safe multi-element / disjoint-range mutation).
- **Scoped Callbacks (`fun(arg) { ... }` / `fun(arg) => expr`):** Non-escaping zero-allocation callbacks cannot be stored or returned. Outer variables captured by callbacks participate in aliasing and move checks.
- **Owned Escaping Closures (`move fun(arg) { ... }` / `move fun(arg) => expr` -> `Box<fun(...)>`):** Captures outer values by move/copy into an owned heap environment (zero heap allocation when 0 captures) with deterministic RAII cleanup. Captured values are immutable `in` bindings inside the body so the closure can be invoked repeatedly without moving out of captured state.
- **Dynamic Dispatch (`in/mut dyn Trait` & `Box<dyn Trait>`):** `in dyn Trait` and `mut dyn Trait` parameters pass non-escaping zero-allocation stack fat pointers with automatic coercion from concrete implementing types and `Box<dyn Trait>`. `Box<dyn Trait>` (`Box.new(move val)` / `Box<dyn Trait>.new(move val)`) owns a heap-allocated trait object with deterministic RAII drop via vtable `drop_fn`. Traits used with `dyn` must be object-safe (`in`/`mut self` methods only, no `move self` or callback parameters).
- **Scoped Borrow Projections (`with [mut] v = map[k]` / `pool[h]`):** Lexically borrows an entry in-place (`const T *` / `T * restrict`) without cloning; container mutation and overlapping borrows inside the block are rejected at compile time.

### 5.4 Thread Safety (`Shared`, `Mutex`, `RwLock`, `Channel`)
- **`spawn_thread(fun() { ... }) Thread<T>`:** Captures must be `Send`; non-`Copy` captures are moved into the thread.
- **Structured Concurrency (`scope { spawn { ... }; }`):**
  - `spawn` blocks may only appear inside a `scope` block and are guaranteed to join before `scope` exits (including early exits via `return`, `?`, `break`, or `continue`).
  - Sibling `spawn` blocks may concurrently read shared `in` places or mutate disjoint `mut` place paths (e.g., `stats.left` and `stats.right`); overlapping `mut` borrows are rejected at compile time.
  - Inside synchronous `fun`, `spawn` dispatches onto a persistent OS worker thread pool (captures must be `Send`); inside `task fun`, `spawn` runs cooperatively on the thread-local async reactor and may `wait` (and cancels deterministically if the parent task is dropped).
- **`Shared<T>` / `Weak<T>`:** Atomic reference-counted immutable sharing, with compile-time Tarjan SCC cycle warning heuristics.
- **`Mutex<T>` / `RwLock<T>`:** Synchronized interior mutation via scoped `.lock(fun(mut v) { ... })`, `.read(...)`, `.write(...)`.
- **`AtomicInt` / `AtomicBool`:** Lock-free atomic primitives (`new`, `load`, `store`, `swap`, `compare_exchange`, plus `fetch_add`/`fetch_sub` on `AtomicInt`). Both are `Send`, `!Copy`, `!TrivialDrop` with `in self` methods so they can be shared directly in `scope` or wrapped in `Shared<T>`.
- **`Channel<T>` / `Sender<T>` / `Receiver<T>`:** Lock-free bounded Vyukov MPMC / unbounded MPSC typed channels (`Send`-checked), with blocking `.recv()` and non-blocking `.try_recv()`.

---

## 6. Cooperative Concurrency (`task fun`, `wait`, `Task<T>`)

- **Declaration & Type:** `task fun name(...) Ret` compiles to a monomorphized stackless C state machine (`Task<Ret>`) with deterministic `noor_drop_*` cleanup on completion, early return, `?`, and cancellation.
- **Parameter Rules:** To preserve zero `'a` lifetimes and zero `Pin`, `task fun` parameters must be `Copy` (`in`) or `move` (borrowing `!Copy` `in` or `mut` across suspension points is rejected).
- **Suspension (`wait`) & Deadlock Guard:** `wait expr` is valid only inside `task fun` (outside synchronous callbacks). Blocking `Channel.recv()`, `Receiver.recv()`, and `Thread.join()` are rejected at compile time inside `task fun`—use `.try_recv()` with `wait Task.yield_now()` instead.
- **Executor & Combinators:**
  - `Task.run(task)` — blocks the current OS thread until `task` completes, driving a **thread-local** (`NOOR_TLS`) cooperative reactor with a dynamically grown FD watch table (`poll()` on POSIX, `WSAPoll()` on Windows).
  - `Task.spawn(task)` — queues a `Task<Void>` background task on the current thread's executor.
  - `Task.select(t1, t2)` — races two `Task<Void>` tasks, returning `0` or `1` (`Task<Int>`) and immediately dropping (`noor_drop_*`) the losing task.
  - `Task.join(t1, t2)` — awaits both `Task<Void>` tasks (`Task<Void>`).
  - `Task.yield_now()` / `Task.sleep_ms(ms)` — cooperative yield and timer suspension.

---

## 7. Foreign Function Interface & `unsafe`

- `extern fun name(arg: AbiType, ...) RetAbiType;`
- Supported ABI types: `Int`/`Int64`, `CInt`, `CUsize`, `Float`/`Float64`, `Bool`, `Ptr`, `CStr`, `Void`.
- Calling `extern fun` or `Ptr` operations (`Ptr.null`, `is_null`, `offset`, `read_byte`, `write_byte`, `read_int`, `write_int`, `to_string`, `to_string_len`) is allowed **only** inside `unsafe { ... }`.

---

## 8. Defined Runtime Panics & Compilation Model

- **Safe Runtime Panics:** Out-of-bounds `List` indexing/swaps, out-of-bounds `String`/`Span` slices, and stale `Handle<T>` / `ArenaRef<T>` accesses trigger a deterministic panic (`noor_panic` + `abort()`) rather than memory corruption.
- **Backends:** Minimal-header C codegen compiled via bundled TinyCC (`libtcc`) on Linux for dev iteration, or `clang` / `gcc` (`-O3`) across Linux, macOS, and Windows.

---

## 9. Project Manifest (`noor.toml`), `noor.lock` & Native Testing

### 9.1 `noor.toml` & Declarative Dependencies
- Single-file scripts (`noor run file.noor`) require **no** `noor.toml`.
- Project builds (`noor run`, `noor build`, `noor test` with no file argument) search upward for `noor.toml`:
  - `[package]`: `name`, `version`, `entry` (defaults to `src/main.noor` or `src/lib.noor`).
  - `[build]`: optional `cc`, `allocator`, `release`, `stdlib`, `link = [...]`.
  - `[c_deps]`: purely declarative C `sources = [...]`, `includes = [...]`, and `[c_deps.link]` (`linux`, `macos`, `windows`) collected transitively—no arbitrary build-script execution.
  - `[dependencies]`: `dep = { path = "..." }` or `dep = { git = "...", tag = "..." }` (cached in `~/.noor/pkg` / `NOOR_PKG_DIR`).
- **`noor.lock`:** Records each dependency's `source`, resolved git `rev`, and deterministic SHA-256 content hash (`sha256`) over `.noor`, `.c`, `.h`, and `noor.toml` files; git dependency hash mismatches fail the build.

### 9.2 `test "..." { ... }`, `assert` & `assert_eq`
- Top-level `test "description" { ... }` blocks are **stripped** during `noor run` / `noor build` (zero release overhead) and executed by `noor test [file.noor] [--asan]`.
- Built-in `assert(cond)` (`Bool`) and `assert_eq(a, b)` (any `Eq`-compatible primitive, `String`, `Span`, `Ptr`, `ArenaRef<T>`, or `Handle<T>`) panic with line/column diagnostics on failure.
- `noor init [dir]` scaffolds `noor.toml`, `src/main.noor`, and `tests/basic.noor`.
