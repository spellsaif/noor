# Noor Ownership & Borrowing Specification

Noor uses **Scoped Ownership**: every value has a single owner, borrows (`in` / `mut`) are strictly scoped to a single call frame and cannot be stored or returned, and non-`Copy` values are dropped deterministically in reverse declaration (LIFO) order—with zero tracing GC and zero `'a` lifetime annotations.

---

## 1. Bindings, Mutability, and Value Categories

- Every binding requires an initializer:
  - `let x = expr;` — immutable binding.
  - `mut x = expr;` — mutable binding.
- **Copy types:** `Int`, `Float`, `Bool`, `Span`, `Ptr`, `Handle<T>`, and user `struct`/`enum` types whose fields are all `Copy` and have no custom `fun drop(mut self)`.
- **Owned (`Drop`) types:** `String`, `List<T>`, `Map<K, V>`, `Pool<T>`, `Arena`, `File`, `Shared<T>`, `Weak<T>`, `Mutex<T>`, `RwLock<T>`, `Thread<T>`, `Channel<T>`, `Sender<T>`, `Receiver<T>`, `Box<dyn Trait>`, `Box<fun(...)>`, any `struct`/`enum` containing a `Drop` field, and any `struct` with a custom `fun drop(mut self)`.

---

## 2. Parameter Modes (`in`, `mut`, `move`)

- **`in` (default):** Read-only borrow for the duration of the call. Cannot be mutated or moved out of.
- **`mut`:** Exclusive mutable borrow for the duration of the call. Emitted as C `T * restrict` (unless the type contains `Shared<T>`).
- **`move`:** Transfers ownership out of the caller's place into the callee.
  - Moving out of an `in` or `mut` borrowed parameter is rejected (use `.clone()` explicitly if a copy is needed).
  - Moving out of a `for` loop's borrowed collection or an indexed element (`list[i]`) is rejected.

---

## 3. Place-Path Aliasing & `restrict`

Noor checks aliasing at **place-path granularity** (`root.field_a[i].field_b`), not just variable roots:

- Multiple `in` borrows of the same place are allowed.
- Disjoint `mut` borrows on the same root struct (`level_up(mut u.profile.age, mut u.level)`) are allowed.
- Overlapping `mut` borrows in the same call (`mut u.a, mut u.a`, or `mut u, mut u.a`, or `mut` + `in` on overlapping paths) are rejected at compile time.
- Dynamic slice/container element pairs and scoped projections:
  - `with v = map[k] { ... }` / `with mut v = map[k] { ... }` and `with v = pool[h] { ... }` / `with mut v = pool[h] { ... }` borrow a container entry in-place as `const T *` / `T * restrict` without cloning, while prohibiting container mutation or overlapping borrows inside the block.
  - `list.with_pair_mut(i, j, fun(mut a, mut b) { ... })`
  - `pool.with_pair_mut(h1, h2, fun(mut a, mut b) { ... })`
  These panic safely if `i == j` / `h1 == h2` or on out-of-bounds / stale handles.

---

## 4. Moves, Drop Flags, Loops, and Re-Assignment

Every owned local has an initialization state tracked per control-flow path: `Owned`, `Moved`, or `MaybeMoved`.

- **Deterministic LIFO Drops:** Live locals drop in reverse declaration order on block exit, `return`, `?` early return, `break`, and `continue`.
- **Conditional Moves & Drop Flags:** Moving a value on one arm of `if`, `match`, or the RHS of short-circuit `&&` / `||` transitions the binding to `MaybeMoved` and attaches a stack `_Bool` drop flag so cleanup runs if and only if the value is still live.
- **Re-Assignment:** Assigning `x = rhs;` evaluates `rhs` into a staging temporary **before** dropping the old live value at `x` (making self-referential reassignments like `s = s + suffix;` safe), then restores `x` to `Owned`.
- **Re-Initialization After Move:** Using a moved or `MaybeMoved` binding is rejected unless all control-flow paths re-assign it before use.
- **Loops (`while` / `for`):** Loop bodies are checked across a 2-pass back-edge fixed point; moving an outer variable without unconditionally re-initializing it before the next iteration is rejected.
- **Partial Struct Moves:** Individual fields of a `struct` (without a custom `fun drop(mut self)`) may be moved out independently; scope exit drops only the remaining `Owned` / `MaybeMoved` fields. Moving a field out of a `struct` with custom `drop` is rejected.

---

## 5. Callbacks (`fun(...)`), Arrow Shorthand (`=>`), Escaping Closures (`move fun`) & `dyn Trait`

- **Single-Expression Arrow Shorthand:** Both scoped callbacks and escaping closures accept `=> expr` in place of `{ ... }` for value-returning and `Void` expressions (e.g. `fun(x) => x * 2`, `move fun(x) => "{prefix}:{x}"`).
- **Scoped Callbacks (`fun(...) { ... }` / `fun(...) => expr`):**
  - Bare `fun(...)` types are allowed **only as function parameters** — they cannot be stored in variables, structs, enums, or containers, or returned from functions.
  - Zero heap allocation; may capture outer variables by `in` or `mut` borrow, **cannot move** captured outer non-`Copy` variables, and participate in call-site aliasing checks across sibling and nested callbacks.
- **Owned Escaping Closures (`move fun(...)` / `Box<fun(...)>`):**
  - `move fun(...)` produces an owned `Box<fun(params...) Ret>` that can be stored in structs, `List`, `Map`, or returned from functions.
  - Captures outer values by **move** (for non-`Copy` types) or **copy** (for `Copy` types); using a moved outer variable afterward is rejected at compile time.
  - Zero-capture closures allocate **no heap memory** (`env = 0, drop_fn = 0`). Capturing closures allocate a typed environment whose owned fields are dropped deterministically when the `Box<fun(...)>` drops.
  - Captured values are exposed as borrowed `in` bindings inside the closure body so the closure can be called any number of times safely (moving out of a captured variable inside the closure body is rejected; use `Shared<Mutex<T>>` or `Shared<AtomicInt>` for shared interior mutability).
  - Non-escaping types (`Arena`, `dyn Trait`, callback parameters) cannot be captured in `move fun`.
- **Trait Objects (`in/mut dyn Trait` vs `Box<dyn Trait>`):**
  - `in dyn Trait` and `mut dyn Trait` are non-escaping stack fat pointers allowed only as parameters (zero allocation).
  - `Box<dyn Trait>` is an owned heap trait object (`Box.new(move val)`) with deterministic RAII cleanup via its vtable `drop_fn`.
- **Storable Zero-Copy Views (`BytesView`, `StrView`):** When you need to store or return slices across functions or `task fun` boundaries without `'a` lifetimes, `std/bytes` provides `BytesView` (`Shared<ByteBuf>` + `{ start, len }`) and `StrView` (`Shared<String>` + `{ start, len }`) with bounds-checked `.subview(...)` and `.to_string()`.

---

## 6. Concurrency (`Send`) & Panics

- Values moved into `spawn_thread(fun() { ... })` or `Channel<T>` must satisfy `Send`:
  - `Ptr` and `ArenaRef<T>` are `!Send` and rejected at compile time.
  - `Arena` is lexically scoped (`with a = Arena.new() { ... }`) and cannot escape.
  - `Shared<T>`, `Mutex<T>`, `RwLock<T>`, `Channel<T>`, `Sender<T>`, and `Receiver<T>` are `Send` when their inner type is `Send`.
  - Owned values (`String`, `List`, `Pool`, `Map`, structs) move across threads in $O(1)$ without copying; unreceived items in a closed `Channel<T>` are dropped when the channel drops.
- **Panics:** Runtime bounds/null/aliasing panics call `noor_panic()` -> `abort()` immediately (no stack unwinding).
