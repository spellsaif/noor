# Noor

**Noor** is a statically typed systems programming language with **Scoped Ownership** that compiles to clean, minimal-header C (via bundled TinyCC `libtcc` for instant `noor run` on Linux, or `clang`/`gcc -O3` across **Linux, macOS, and Windows**).

[Language Specification](./docs/spec.md) · [Ownership Model](./docs/ownership.md) · [Standard Library](./docs/stdlib.md) · [Benchmarks](./benches/RESULTS.md) · [Examples](./examples)

Noor solves the systems-language triangle without compromises:
- **Zero tracing GC pauses** — deterministic reverse-order `drop()` cleanup (even across `?` error returns and branches via drop flags).
- **Zero `'a` lifetime annotations** — raw borrows (`in` / `mut`) are strictly scoped to a single function call and can never be stored or returned, making dangling pointers structurally impossible.
- **Full general-purpose ergonomics** — unlike pure stack/no-heap languages, Noor keeps closures, destructors (`drop`), heap `String`s (with 24-byte SSO), and safe C FFI (`extern fun` inside `unsafe { ... }`).

---

## How Noor Compares

| Design Choice | Tracing GC (`Go`) | Borrow Checker (`Rust`) | Stack-Only (`Goose`) | **Noor (Scoped Ownership)** |
| --- | :---: | :---: | :---: | :---: |
| **Garbage Collector** | Yes (runtime pauses) | No | No | **No** |
| **Lifetime Annotations (`'a`)** | Not needed | Required for graphs/borrows | Not needed | **Not needed** |
| **Closures & Destructors (`drop`)** | Closures yes, finalizers only | Yes | Banned | **Yes (scoped callbacks + RAII)** |
| **Dynamic Heap Types (`String`, `File`)** | GC heap | Yes | Banned | **Yes (single ownership + 24B SSO)** |
| **Graphs & Cyclic Trees** | GC pointers | `Rc<RefCell>` or third-party crates | Manual indices | **Built-in 3-array `Pool<T>`** |
| **Compiler Aliasing Hints** | N/A | `&mut` -> `noalias` | Manual | **Verified C `restrict` on `mut`** |

---

## What Makes Noor Unique

> **The Golden Rule:** Every value has a single owner. Functions borrow values downward (`in` for read-only, `mut` for exclusive write), never upward (`-> &T`). Because borrows cannot outlive the call frame, you get **Rust-level memory safety with Go-like readability**.

To avoid `.clone()` overhead without returning raw references, Noor builds four primitives straight into the language:

1. **Built-in 3-Array Dense `Pool<T>`** — Graphs, ASTs, and ECS entities live in packed `values[]` alongside generational `slots[]` and `dense_to_slot[]`. Linear `for mut node in graph` loops emit **zero generation checks**, `Option<Handle<T>>` packs into **8 bytes** (generation `0` reserved), and `with_pair_mut` mutates two distinct nodes without lifetimes.
2. **Field-Sensitive Aliasing & Verified `restrict`** — Rather than checking only variable roots, Noor checks place paths (`user.profile.age` vs `user.settings.level`). Disjoint `mut` paths compile cleanly and emit C `T* restrict` for `-O3` vectorization (`--no-restrict` disables for verification).
3. **Bump `Arena` + Offset-Only `Span`** — `with scratch = Arena.new() { ... }` gives $O(1)$ bulk slab teardown constrained statically to `TrivialDrop` types. `Span { start: u32, len: u32 }` holds integer offsets—never pointers—eliminating dangling slice UAFs structurally.
4. **Zero-Copy Concurrency & Audited FFI** — Owned values cross OS threads in $O(1)$ via `move` (`Send`-checked) over lock-free bounded **Vyukov MPMC `Channel<T>`** rings, while C libraries plug in through `extern fun` isolated inside explicit `unsafe { ... }` blocks.

---

## Quick Taste

```noor
struct Node {
    value: Int,
    next: Option<Handle<Node>>, // 8-byte niche-packed (gen 0 = None)
}

fun main() {
    // Cyclic graphs without 'a lifetimes or GC
    mut graph: Pool<Node> = Pool.new();
    let a = graph.insert(Node { value: 10, next: None });
    let b = graph.insert(Node { value: 20, next: Some(a) });
    let c = graph.insert(Node { value: 30, next: Some(b) });

    for mut node in graph {
        node.value *= 2; // packed values[] scan — zero generation checks
    }

    graph.with_pair_mut(a, c, fun(mut na, mut nc) {
        na.value += 5;
        nc.value += na.value;
    });

    graph.remove(b); // O(1) swap-remove + generation bump
    println(graph.contains(b)); // false
    println(graph[c].value);    // 85
}
```

---

## Language Guide (Basics to Advanced)

### 1. Functions, Mutability, and Field-Disjoint Borrowing

- Bindings are immutable (`let x = ...;`) or mutable (`mut x = ...;`). Statements end with `;`.
- Parameters default to `in` (read-only borrow). Use `mut` for exclusive mutable borrows (emitted as `restrict`) and `move` for ownership transfer.
- Struct fields separate with `,`. Passing disjoint fields of the same struct (`mut user.profile.age, mut user.settings.level`) compiles; overlapping paths are rejected.

#### Numeric Types (Signed, Unsigned, Float) & `as` Casts

`Int` (`Int64`) and `Float` (`Float64`) are the defaults for everyday code (`len()`, indexing, `0..n`), while sized types give compact layouts in `struct`s, `List<T>`, `Map<K, V>`, and `Arena`s. All numeric types are `Copy`, `TrivialDrop`, `Send`, and `Eq`.

| Category | Types | Default / Alias | Range / Notes |
| :--- | :--- | :--- | :--- |
| **Signed Int** | `Int8`, `Int16`, `Int32`, `Int64` | `Int` (`Int64`) | `[-128..127]`, `[-32768..32767]`, `[-2^31..2^31-1]`, `[-2^63..2^63-1]` |
| **Unsigned Int** | `UInt8`, `UInt16`, `UInt32`, `UInt64` | — | `[0..255]`, `[0..65535]`, `[0..2^32-1]`, `[0..2^64-1]` (unary `-` rejected) |
| **Float** | `Float32`, `Float64` | `Float` (`Float64`) | IEEE-754 32-bit (`float`) & 64-bit (`double`) |

- **Contextual literals:** `let port: UInt16 = 8080;` and `let delta: Int8 = -5;` typecheck directly (range-checked at compile time).
- **Explicit `as` casts:** Implicit cross-width or signed/unsigned mixing is rejected; convert explicitly with `as` (`(b as Int) + 1`, `ratio as Float32`). `as` is numeric-only (`"Saif" as Int` is rejected at compile time).

```noor
struct Profile {
    age: Int,
}

struct User {
    profile: Profile,
    level: Int,
}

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

---

### 2. Generics, Traits (`impl Type: Trait`), Enums, `Result`/`Option`, and `?`

Structs, enums, `impl` blocks, and functions monomorphize cleanly with zero `void*` boxing. Define interfaces with `trait`, implement them with `impl Type: Trait`, and constrain generics with `<T: Trait1 + Trait2>` (including built-in bounds `Send`, `Copy`, `TrivialDrop`, `Eq`, `Clone`). Postfix `?` propagates `Err` / `None` early while deterministically running reverse-order `drop()` calls for every live local.

`match` supports `|` OR-patterns (`case 1 | 2 | 3`) and `if` guards (`case Some(v) if v >= 100`), and `for` supports `a..b` ranges as well as custom `.next(mut self) Option<T>` iterators.

```noor
trait Describable {
    fun describe(in self) String;
}

enum Shape {
    Circle(Float),
    Rect(Float, Float),
}

impl Shape: Describable {
    fun describe(in self) String {
        match self {
            case Shape.Circle(_) { return "circle"; }
            case Shape.Rect(_, _) { return "rect"; }
        }
    }
}

fun render<T: Describable + Send>(in item: T) {
    println(item.describe());
}

fun classify(n: Int) String {
    match n {
        case 1 | 2 | 3 { return "small"; }
        case x if x > 100 { return "huge"; }
        case _ { return "other"; }
    }
}

fun half_even(n: Int) Result<Int, String> {
    if n % 2 != 0 {
        return Err("expected an even number");
    }
    return Ok(n / 2);
}

fun double_half(n: Int) Result<Int, String> {
    let h = half_even(n)?; // returns Err early if odd
    return Ok(h * 3);
}

fun main() {
    render<Shape>(Shape.Rect(4.0, 5.5)); // rect
    println(classify(2));                // small
    for i in 0..3 { println(i); }        // 0, 1, 2
    match double_half(10) {
        case Ok(v) { println(v); }        // 15
        case Err(e) { println(e); }
    }
}
```

---

### 3. Deterministic `drop`, Drop Flags, and Partial Moves

Non-`Copy` types drop in LIFO order. Conditional moves insert stack drop flags automatically, and individual struct fields can be moved out and re-initialized before the struct drops.

```noor
struct Guard {
    id: Int,
}

impl Guard {
    fun drop(mut self) {
        println(-self.id);
    }
}

fun take(move g: Guard) {
    println(g.id);
}

fun main() {
    let a = Guard { id: 10 };
    if true {
        take(move a); // drops inside `take`
    } // drop flag skips `a` here
    let b = Guard { id: 20 };
    println(b.id);
} // drops `b` (-20) cleanly
```

---

### 4. Strings, Flat Maps, and Non-Escaping Callbacks

- **`String`:** 24-byte stack SSO ($\le 23$ bytes inline), bounds-checked `byte_at(i)`, offset `slice(Span)`, `n.to_string()` on `Int`, `Ptr.to_string_len(len)`, `match` string patterns, and scoped C-string conversion `with_cstr(fun(p) { ... })`.
- **`Map<K, V>`:** Flat Robin Hood hash map with 1-byte distance metadata (`dists[]`) and single-probe `with` / `with_mut` / `upsert` callbacks.
- **Scoped Callbacks (`fun(...) { ... }`):** Non-escaping callbacks capture outer variables without `'a` lifetimes and power `with_pair_mut` on slices.

```noor
fun main() {
    mut counts: Map<String, Int> = Map.new();
    for w in ["apple", "banana", "apple"] {
        counts.upsert(w.clone(), 1, fun(mut c) { c += 1; });
    }
    counts.with("apple", fun(c) { println(c); }); // 2

    mut items = ["first", "mid", "last"];
    items.with_pair_mut(0, 2, fun(mut a, mut b) {
        let tmp = a.clone();
        a = b.clone();
        b = move tmp;
    });
    println(items[0]); // last
}
```

---

### 5. Bump `Arena` + `Span` (`O(1)` Parser & Scratch Memory)

`with scratch = Arena.new() { ... }` restricts stored values to `TrivialDrop` types and blocks `ArenaRef<T>` from escaping—freeing entire slabs in $O(1)$ at block exit.

```noor
struct TokenSpan {
    kind: Int,
    span: Span,
}

fun main() {
    let raw = "let answer = 42;";
    with scratch = Arena.new() {
        mut toks = List<ArenaRef<TokenSpan>>.new();
        let word = scratch.alloc_str(raw.slice(Span.new(4, 6)));
        toks.push(scratch.alloc(TokenSpan { kind: 1, span: word }));

        let t = scratch.get(toks[0]);
        println(raw.byte_at(4));          // 97 ('a')
        println(scratch.slice(t.span));   // answer
    }
}
```

---

### 6. RAII File I/O, CLI Args, Modules, and C FFI (`extern` / `unsafe`)

- **`File` & OS I/O:** `File.open`, `read_line`, `read_all`, `write_str`, `flush`, `close`, plus `read_file`, `write_file`, `read_line()` (`stdin`), and `args()`. `File` is `!Copy`, `!TrivialDrop` (rejected in `Arena`), and closes via `fclose` automatically on `drop` or `?` early return.
- **C FFI:** `extern fun` declarations accept `Int`/`Int64`, `CInt`, `CUsize`, `Float`/`Float64`, `Bool`, `Ptr`, and `CStr` (with optional `Void` return), and can only be invoked inside `unsafe { ... }` (link libraries with `--link <lib>`).
- **Multi-file & `std/` modules:** `import "std/http";` binds namespace `http`, `import "file.noor" as alias;` renames, and `import "std/http" { Request, Response };` selectively imports symbols into scope (with cycle detection and embedded + `--stdlib` / `NOOR_STDLIB` resolution).

```noor
extern fun strlen(s: CStr) CUsize;

fun read_first_line(in path: String) Result<String, String> {
    write_file(path, "hello-from-noor\n")?;
    mut f = File.open(path, "r")?;
    match f.read_line() {
        case Some(line) { return Ok(line); } // `f` closes here via drop
        case None { return Ok("empty"); }
    }
}

fun main() {
    let argv = args();
    println(argv.len());

    unsafe {
        "noor-ffi".with_cstr(fun(p) {
            println(strlen(p)); // 8
        });
    }

    match read_first_line("/tmp/noor_readme_demo.txt") {
        case Ok(line) { println(line); }
        case Err(e) { println(e); }
    }
}
```

---

### 7. Concurrency (`spawn_thread`, `Channel`, and `task fun` / `wait`)

- **OS Threads & Channels:** Single-owned values move across threads in $O(1)$ (`Send`-checked; raw `Ptr` is `!Send`). Shared state uses atomic `Shared<T>` / `Shared<Mutex<T>>` / `Shared<RwLock<T>>`, `Weak<T>`, and compile-time **Tarjan SCC cycle warnings**. `Channel<T>` uses a cache-line-separated lock-free Vyukov MPMC ring.
- **Cooperative Tasks (`task fun` / `wait` / `Task<T>`):** Stackless C state machines with deterministic cancellation drops (`noor_drop_*`) and a thread-local `poll()`/`WSAPoll` reactor (`Task.run`, `Task.spawn`, `Task.select`, `Task.join`, `Task.yield_now`, `Task.sleep_ms`).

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

fun main() {
    let hits = Shared.new(Mutex.new(0));
    let h = hits.clone();
    let jobs = Channel<String>.bounded(4);
    let tx = jobs.sender();
    let rx = jobs.receiver();

    let t = spawn_thread(fun() {
        h.with(fun(m) { m.lock(fun(mut n) { n += 1; }); });
        tx.send("zero-copy-owned-message");
    });

    match rx.recv() {
        case Some(msg) { println(msg); }
        case None {}
    }
    t.join();
    hits.with(fun(m) { println(m.get()); }); // 1

    let ach = Channel<String>.new();
    let atx = ach.sender();
    let arx = ach.receiver();
    println(Task.run(run_async(move atx))); // 0
    match arx.recv() {
        case Some(s) { println(s); } // async-pong
        case None {}
    }
}
```

---

### 8. Standard Library (`std/net`, `std/http`, `std/json`)

Noor's [`std/net`](./std/net.noor) (blocking `TcpListener`/`TcpStream` and non-blocking `AsyncTcpListener`/`AsyncTcpStream` with `async_accept`/`async_read`/`async_write`), [`std/http`](./std/http.noor) (including `Request.has_header`, `Response.no_content()`, and `Response.redirect()`), and [`std/json`](./std/json.noor) (`json.parse`, `json.stringify`) work across Linux, macOS, and Windows, with a built-in fallback compiled into `noor` so `import "std/...";` works from any directory. See [`docs/stdlib.md`](./docs/stdlib.md) for the full standard library reference.

```noor
import "std/http";
import "std/http" { Request, Response };

fun handle(in req: Request) Response {
    match req.path {
        case "/" {
            return Response.html(200, "<h1>Hello from Noor</h1>\n<p>Method: " + req.method.clone() + "</p>");
        }
        case "/health" {
            return Response.json(200, "{\"ok\": true}");
        }
        case _ {
            return Response.text(404, "Not found: " + req.path.clone());
        }
    }
}

fun main() {
    println("Listening on http://127.0.0.1:8080");
    match http.listen("127.0.0.1", 8080, fun(in req) {
        return handle(req);
    }) {
        case Ok(_) {}
        case Err(msg) { println("Server error: " + msg); }
    }
}
```

Browse all runnable examples in [`examples/`](./examples) (including [`examples/async_net.noor`](./examples/async_net.noor), [`examples/ffi_and_io.noor`](./examples/ffi_and_io.noor), and [`examples/http_server.noor`](./examples/http_server.noor)).

---

## Performance Benchmarks

Noor is benchmarked against equivalent C++ (`clang++ -O3`), Rust (`rustc -O`), and Go (`1.26`) implementations across `Pool<T>` graph traversals, flat `Map<K, V>`, bump `Arena`s, bounded lock-free `Channel<T>` pipelines, and allocators (`system`, `jemalloc`, `tcmalloc`, `mimalloc`).

See [`benches/RESULTS.md`](./benches/RESULTS.md) for all measurements and analysis, or run locally:

```bash
./benches/run.sh
```

---

## Quick Start & CLI

### Prerequisites

- **Rust** (`cargo`)
- **C compiler:** Bundled TinyCC (`libtcc`) works out of the box for Linux `noor run`; `clang` or `gcc` is used for `--release` (`-O3`) builds (and on macOS/Windows).
- **Optional allocators:** `jemalloc`, `tcmalloc_minimal`, or `mimalloc` (supports `MI_OVERRIDE=OFF` via `mi_malloc`/`mi_realloc`/`mi_free`)

### Usage

```bash
# Dev run (prefers tcc for instant iteration)
cargo run -- run examples/hello.noor

# Release build & run (-O3 via clang/gcc)
cargo run --release -- run --release examples/pool_graph.noor

# Run the built-in HTTP/1.1 server example
cargo run -- run examples/http_server.noor

# Link C libraries, select allocator, and forward CLI args
cargo run --release -- run --release --allocator jemalloc --link m examples/ffi_and_io.noor -- arg1 arg2
```

```text
noor run   [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor> [-- <args>...]
noor build [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor>
noor [--tokens | --ast] [--stdlib <dir>] [--error-format <text|json>] <file.noor>
```

---

## Compiler Layout & Tests

```text
noor/
├── build.rs                   # Compiles bundled TinyCC on Linux (libtcc.a + libtcc1.a) & 8MB Windows stack
├── src/
│   ├── lexer.rs               # Tokenizer & locations
│   ├── ast.rs                 # AST definitions
│   ├── parser.rs              # Recursive-descent parser & generic disambiguation
│   ├── module.rs              # Namespaced `import` linker & `--stdlib`/embedded `std/` loader
│   ├── diag.rs                # Structured text/JSON diagnostics
│   ├── tcc.rs                 # Bundled TinyCC FFI wrapper
│   ├── lib.rs                 # Public compilation & module loading APIs
│   ├── typecheck/             # Traits, bounds, monomorphization, aliasing & Tarjan SCC
│   ├── ir/                    # Ownership IR, partial moves, `?` cleanup & drop synthesis
│   ├── codegen/               # C codegen, async state machines, Win32/POSIX shims & verified restrict
│   └── main.rs                # CLI, allocator, `--stdlib` & linker driver
├── std/
│   ├── net.noor               # Cross-platform blocking & async TCP (`TcpListener`, `AsyncTcpListener`, ...)
│   ├── http.noor              # HTTP/1.1 server (`Server`, `Request`, `Response`, `http.listen`)
│   └── json.noor              # JSON parser & serializer (`json.parse`, `json.stringify`)
├── docs/
│   ├── spec.md                # Language specification
│   ├── ownership.md           # Scoped Ownership design & rules
│   └── stdlib.md              # Standard library & built-in API reference
├── third_party/
│   └── tinycc/                # Vendored TinyCC (LGPL-2.1) for zero-setup dev runs
├── tests/
│   ├── common/mod.rs          # Shared ASan/UBSan/TSan compile-and-run helpers
│   ├── ownership.rs           # Moves, traits, iterators, match guards & aliasing
│   ├── containers.rs          # Pool, Map, Arena/Span & `-O3 restrict` differential tests
│   ├── concurrency.rs         # Shared/Weak, Mutex, RwLock, threads & Channel (TSan)
│   └── stdlib_and_ffi.rs      # File I/O, FFI, modules, bundled TinyCC & `std/http` loopback
├── examples/                  # Runnable .noor examples
└── benches/                   # Cross-language benchmark suite (run.sh & RESULTS.md)
```

Run all compiler unit tests and ASan/UBSan/TSan safety checks:

```bash
cargo test
```

---

## License

Licensed under the [Apache License, Version 2.0](./LICENSE).
