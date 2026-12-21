# A 10-Minute Tour of Noor

Noor is a systems language designed for **Rust-level memory and thread safety without lifetime annotations**, compiling to minimal-header C for instant dev builds (TinyCC) and `-O3` native binaries (Clang/GCC).

---

## 1. Basics, Constants & Strings

```noor
const MAX_RETRIES: Int = 3;
const MAGIC: Int = 0x4E4F4F52;

fun main() {
    let name = "Noor";
    mut count = 1;
    count += MAX_RETRIES;

    // Plain string interpolation and raw backtick strings
    println("Hello, {name}! count={count}, magic={MAGIC}");
    let pattern = `C:\users\noor\{raw}`;
    println(pattern);
}
```

- `let` binds immutably; `mut` binds mutably.
- `Int` (`Int64`) and `Float` (`Float64`) are the defaults; sized types (`Int8`..`Int32`, `UInt8`..`UInt64`, `Float32`) pack tightly in structs and containers.
- Hex (`0xFF`), binary (`0b1010`), octal (`0o755`), and UB-safe bitwise operators (`&`, `|`, `^`, `~`, `<<`, `>>`) work out of the box.

---

## 2. Ownership Without Lifetimes (`in`, `mut`, `move`)

Every parameter has an explicit, zero-magic mode:

- **`in`** (default): immutable borrow — cheap read access, cannot mutate or move out.
- **`mut`**: exclusive mutable borrow — checked at compile time for disjoint aliasing (emits C `restrict` pointers).
- **`move`**: explicit ownership transfer — caller must pass `move x` for non-`Copy` values, preventing accidental use-after-move.

```noor
struct User {
    name: String,
    score: Int,
}

fun greet(in u: User) {
    println("Hi {u.name} (score={u.score})");
}

fun boost(mut u: User, delta: Int) {
    u.score += delta;
}

fun consume(move u: User) String {
    return u.name;
}

fun main() {
    mut u = User { name: "Ada".clone(), score: 10 };
    greet(u);
    boost(mut u, 5);
    let name = consume(move u);
    // `u` is now moved — using it here is a compile-time error.
    println(name);
}
```

When you intentionally want a copy of an owned value (`String`, `List`, `Map`, struct), call `.clone()` explicitly.

---

## 3. Enums, Expressions & Exhaustive `match`

`if` and `match` are expressions, nested enum patterns are checked exhaustively, and matching an immutable `in` enum borrows its payload with zero clones:

```noor
enum Event {
    Message(String),
    Score(Int),
    Closed,
}

fun describe(in ev: Event) String {
    return match ev {
        case Event.Message(text) { "msg: {text}" }
        case Event.Score(n) { if n >= 100 { "high: {n}" } else { "low: {n}" } }
        case Event.Closed { "closed" }
    };
}
```

Optional and error handling stay lightweight with `?`, `??`, and `if let`:

```noor
fun load_port(in raw: Option<Int>) Int {
    return raw ?? 8080;
}
```

---

## 4. Containers: `List`, `Map`, `Pool` & `Arena`

Noor ships built-in containers tuned for predictable performance and zero lifetime annotations:

- **`List<T>`**: growable contiguous array (`.push`, `.pop`, `.len`, `.is_empty`, `.swap`, `.with_pair_mut`).
- **`Map<K, V>`**: flat Robin Hood open-addressing hash map (`.insert`, `.contains`, `.remove`, `.with`, `.with_mut`, `.upsert`, `.keys`, `.is_empty`).
- **`Pool<T>` & `Handle<T>`**: generational SlotMap for graphs, entities, and caches—O(1) insert/remove with stale-handle safety.
- **`Arena` & `Span`**: lexical bump allocator (`with arena = Arena.new() { ... }`) freed in one shot at scope exit.

```noor
struct Node { label: String }

fun main() {
    mut pool = Pool<Node>.new();
    mut by_name = Map<String, Handle<Node>>.new();

    let h = pool.insert(Node { label: "root".clone() });
    by_name.insert("root".clone(), h);

    by_name.with("root", fun(handle) {
        println(pool[handle].label);
    });
}
```

---

## 5. Compile-Time JSON Serde (`std/json`)

No runtime reflection or macro crates needed—the compiler monomorphizes `json.encode(val)` and `json.decode<T>(text)` directly for your structs and enums:

```noor
import "std/json";

struct Config {
    host: String,
    port: Int,
    debug: Bool,
}

fun main() {
    let cfg = Config { host: "127.0.0.1".clone(), port: 8080, debug: true };
    let text = json.encode(cfg);
    println(text);

    match json.decode<Config>(text) {
        case Ok(parsed) { println("port={parsed.port}"); }
        case Err(e) { println("parse error: {e}"); }
    }
}
```

---

## 5b. Dynamic Dispatch (`dyn Trait`) & Escaping Closures (`move fun`)

Generics are monomorphized by default, and when you need heterogeneous collections or storable callbacks, Noor provides opt-in dynamic dispatch and owned escaping closures with deterministic RAII cleanup:

```noor
trait Plugin {
    fun run(in self, input: String) String;
}

fun exec_one(in p: dyn Plugin, text: String) {
    println(p.run(text)); // zero-allocation stack fat pointer
}

fun make_handler(move prefix: String) Box<fun(Int) String> {
    return move fun(id) => "{prefix}#{id}"; // owned escaping closure
}
```

Use `Box.new(move plugin)` to store heterogeneous `Box<dyn Plugin>` values in a `List<Box<dyn Plugin>>`, and `fun(x) => expr` / `move fun(x) => expr` for concise single-expression callbacks and closures.

---

## 6. Concurrency: Threads vs. Cooperative Async

Noor separates **OS threads** (CPU parallelism) from **cooperative async tasks** (I/O concurrency):

- **OS threads**: `spawn_thread`, structured `scope { spawn { ... }; }`, `Shared<Mutex<T>>`, `Shared<RwLock<T>>`, `AtomicInt`/`AtomicBool`, and MPMC `Channel<T>`.
- **Async tasks**: `task fun`, `wait`, `Task.run`, `Task.spawn`, `Task.join`, `Task.select`, `Task.sleep_ms`, `Task.yield_now`, and non-blocking `std/net` async sockets.
- **Compile-time deadlock guard**: Calling blocking `Channel.recv()`, `Receiver.recv()`, or `Thread.join()` inside a `task fun` is rejected at compile time—use non-blocking `.try_recv()` with `wait Task.yield_now()` instead.

---

## 7. Everyday Workflow

```bash
noor init my_app               # scaffold noor.toml + src/main.noor
noor run                       # fast TinyCC build & run
noor fmt                       # zero-config formatter (use --check in CI)
noor test --asan               # run test "..." blocks under ASan + UBSan
noor build --release -o my_app # Clang/GCC -O3 native binary
noor lsp                       # built-in Language Server for VS Code / Neovim / Helix
```

For real end-to-end programs, see `examples/todo_api.noor` (HTTP JSON REST API), `examples/kvdb.noor` (binary WAL key-value store + multi-threaded bench), and `examples/async_load_test.noor` (async JSON-RPC + `Task.select` cancellation + `Arena`).
