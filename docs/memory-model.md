# How Noor Manages Memory (Visual Guide)

Most systems languages force a hard choice:
- **C / C++ / Zig:** Fast and direct, but manual `free` and pointer aliasing can cause use-after-free, double-free, or data races.
- **Go / Java / Python:** Safe and ergonomic, but a tracing Garbage Collector (GC) pauses your program and adds runtime memory overhead.
- **Rust:** Zero-GC and safe, *but* returning references (`-> &T`) forces `'a` lifetime annotations, `Pin`, and borrow-checker gymnastics across structs and async code.

Noor takes a different path: **Scoped Ownership**—zero-GC deterministic cleanup like Rust, **without `'a` lifetimes**, paired with memory layouts built for zero-clone systems code. Here is how all five pieces work under the hood and why Noor was designed this way.

---

## 1. Stack vs. Heap & 24-Byte SSO `String`

### What it is & why we need it
In a GC language, almost every string or object is heap-allocated and tracked by a garbage collector. In a zero-GC language, every `malloc` must have a deterministic `free`, and hitting the heap for tiny strings like `"ok"` or `"id"` wastes CPU cycles and fragments memory.

### Why Noor chose this way
Every owned value in Noor has **exactly one owner** on the stack (or inside a parent struct/container). When that owner leaves scope, Noor emits a deterministic C `drop()` call in reverse declaration (LIFO) order. For `String`, Noor uses **24-byte Small-String Optimization (SSO)**:
- Strings **$\le 23$ bytes** are stored **100% inline on the stack** (zero `malloc`, zero `free`).
- Strings **$> 23$ bytes** store a 24-byte header (`ptr`, `len`, `cap`) on the stack pointing to a heap buffer freed deterministically on `drop()`.

### How it helps
Short keys, labels, paths, and protocol tokens (`"GET"`, `"200 OK"`, `"alice"`) cost **zero heap allocations**, while long strings clean up immediately at scope exit with zero GC pauses.

```noor
fun greet() {
    let short = "noor";                                   // 4 bytes: lives 100% on stack
    let long = "hello_noor_long_heap_string_over_23!";    // > 23 bytes: heap-allocated
    println(short + " " + long);
} // `long` is freed deterministically here; `short` needs no free()
```

<figure class="noor-diagram">
  <svg viewBox="0 0 720 190" width="720" height="190" xmlns="http://www.w3.org/2000/svg">
    <text x="20" y="24" fill="currentColor" font-size="13" font-weight="700">Inline SSO String ("noor", 4 bytes) — 0 heap allocations</text>
    <rect x="20" y="38" width="440" height="44" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <line x1="360" y1="38" x2="360" y2="82" stroke="currentColor" stroke-width="1" stroke-dasharray="4 3"/>
    <text x="35" y="65" fill="currentColor" font-size="13">inline bytes: ['n','o','o','r', 0, ... 23 bytes]</text>
    <text x="372" y="65" fill="currentColor" font-size="12">flag/len = 4</text>

    <text x="20" y="114" fill="currentColor" font-size="13" font-weight="700">Heap String (&gt; 23 bytes) — freed deterministically on drop()</text>
    <rect x="20" y="128" width="320" height="44" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <line x1="125" y1="128" x2="125" y2="172" stroke="currentColor" stroke-width="1"/>
    <line x1="225" y1="128" x2="225" y2="172" stroke="currentColor" stroke-width="1"/>
    <text x="48" y="155" fill="currentColor" font-size="13">ptr</text>
    <text x="152" y="155" fill="currentColor" font-size="13">len: 38</text>
    <text x="248" y="155" fill="currentColor" font-size="13">cap: 64</text>

    <line x1="340" y1="150" x2="418" y2="150" stroke="currentColor" stroke-width="1.5"/>
    <polygon points="418,145 428,150 418,155" fill="currentColor"/>
    <rect x="430" y="128" width="265" height="44" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="448" y="155" fill="currentColor" font-size="13">Heap: "hello_noor_long_string..."</text>
  </svg>
  <figcaption>Both stack layouts are 24 bytes; short strings never touch the heap.</figcaption>
</figure>

---

## 2. Why Noor Has No `'a` Lifetimes (The Golden Simplification)

### What it is & why we need it
In C/C++, returning a pointer to a local or container element (`return &vec[0]`) easily creates a **dangling pointer** once the vector resizes or the function returns. Rust prevents that with `'a` lifetime annotations (`fn pick<'a>(v: &'a [T]) -> &'a T`), which solves safety—but infects structs, traits, and async functions with `<'a>` and `Pin`.

### Why Noor chose this way
Noor makes one deliberate rule (**The Golden Simplification**): borrows (`in` and `mut`) **only flow downward** into a function call or a non-escaping callback (`fun(mut x) { ... }`). You can never return a raw borrow (`-> &T`) or store a borrow inside a `struct`.

### How it helps
- **Zero `'a` annotations anywhere in the language.**
- **Zero `Pin` headaches in `task fun` async code.**
- **Automatic C `restrict` optimization:** Because Noor verifies at compile time that `mut` arguments don't alias, it emits `T * restrict` in C for better compiler optimization.
- When you *do* want to mutate inside a container without cloning, containers lend elements **inward** to a scoped callback (`map.with_mut(...)`, `list.with_split_mut(...)`).

```noor
struct User { name: String, score: Int }

fun add_points(mut u: User, pts: Int) {
    u.score += pts; // safe exclusive mut borrow; cannot outlive caller
}

fun main() {
    mut u = User { name: "Saif", score: 10 };
    add_points(mut u, 5);
    println(u.score); // 15
}
```

<figure class="noor-diagram">
  <svg viewBox="0 0 720 200" width="720" height="200" xmlns="http://www.w3.org/2000/svg">
    <rect x="20" y="20" width="200" height="150" rx="8" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="36" y="46" fill="currentColor" font-size="13" font-weight="700">Caller Frame (main)</text>
    <text x="36" y="72" fill="currentColor" font-size="12">Owns: mut user: User</text>
    <text x="36" y="96" fill="currentColor" font-size="12">1. Lends mut downward</text>
    <text x="36" y="118" fill="currentColor" font-size="12">2. Callee finishes</text>
    <text x="36" y="140" fill="currentColor" font-size="12">3. Drops user at exit</text>

    <line x1="220" y1="84" x2="295" y2="84" stroke="currentColor" stroke-width="1.5"/>
    <polygon points="295,79 305,84 295,89" fill="currentColor"/>
    <text x="232" y="74" fill="currentColor" font-size="11">mut borrow</text>

    <rect x="308" y="34" width="180" height="96" rx="8" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="322" y="60" fill="currentColor" font-size="13" font-weight="700">Callee / Callback</text>
    <text x="322" y="84" fill="currentColor" font-size="12">T * restrict ptr</text>
    <text x="322" y="106" fill="currentColor" font-size="12">Cannot store/return</text>

    <rect x="520" y="34" width="180" height="96" rx="8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-dasharray="5 4"/>
    <text x="536" y="60" fill="currentColor" font-size="13" font-weight="700">Blocked by Compiler</text>
    <text x="536" y="84" fill="currentColor" font-size="12">X  return &amp;user</text>
    <text x="536" y="106" fill="currentColor" font-size="12">X  store ref in struct</text>
  </svg>
  <figcaption>Because borrows strictly nest inside the caller's lifetime, dangling references are structurally impossible.</figcaption>
</figure>

---

## 3. Flow-Sensitive Moves & Stack Drop Flags

### What it is & why we need it
In real code, ownership transfers aren't always straight-line—you might `move` a value inside an `if` branch, exit early with `?`, or `break` out of a loop. Without tracking that, a compiler would either **double-free** (crashing!) or **leak** memory on the skipped branch.

### Why Noor chose this way
Noor's IR tracks every owned local across all control-flow paths as `Owned`, `Moved`, or `MaybeMoved`:
- If a variable is unconditionally moved, **no** `drop()` is emitted for it at scope exit (zero runtime cost).
- If a variable is moved on *only one* branch (`MaybeMoved`), Noor automatically emits a 1-byte stack `_Bool` **drop flag** (`__drop_msg = 1` initially, `0` when moved).

### How it helps
- **Use-after-move is caught at compile time** across `if`/`else`, `match`, `while`, and `for` loops.
- **Partial struct moves work cleanly:** Moving `user.token` out leaves `user.name` alive and drops only `user.name` at scope exit.
- **Re-assignment is always safe:** `s = s + "_v2";` evaluates the right-hand side into a temporary *before* dropping the old `s`.

```noor
fun process(send_it: Bool, move tx: Sender<String>) {
    let msg = "important_heap_payload_over_23_bytes!"; // __drop_msg = 1
    if send_it {
        tx.send(move msg); // __drop_msg = 0 (ownership moved to channel)
    }
    // Scope exit: calls drop(&msg) ONLY if __drop_msg == 1
}
```

<figure class="noor-diagram">
  <svg viewBox="0 0 720 155" width="720" height="155" xmlns="http://www.w3.org/2000/svg">
    <rect x="20" y="24" width="175" height="52" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="34" y="47" fill="currentColor" font-size="12" font-weight="700">let msg = ...</text>
    <text x="34" y="65" fill="currentColor" font-size="12">__drop_msg = 1</text>

    <line x1="195" y1="50" x2="245" y2="35" stroke="currentColor" stroke-width="1.5"/>
    <line x1="195" y1="50" x2="245" y2="98" stroke="currentColor" stroke-width="1.5"/>

    <rect x="248" y="12" width="210" height="48" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="262" y="34" fill="currentColor" font-size="12">if send_it: tx.send(move msg)</text>
    <text x="262" y="51" fill="currentColor" font-size="12">__drop_msg = 0  (moved)</text>

    <rect x="248" y="76" width="210" height="48" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="262" y="98" fill="currentColor" font-size="12">else: untouched</text>
    <text x="262" y="115" fill="currentColor" font-size="12">__drop_msg = 1  (still live)</text>

    <line x1="458" y1="36" x2="508" y2="64" stroke="currentColor" stroke-width="1.5"/>
    <line x1="458" y1="100" x2="508" y2="64" stroke="currentColor" stroke-width="1.5"/>

    <rect x="510" y="34" width="190" height="60" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="524" y="58" fill="currentColor" font-size="12" font-weight="700">Scope Exit / ? / break</text>
    <text x="524" y="78" fill="currentColor" font-size="12">if (__drop_msg) drop(&amp;msg)</text>
  </svg>
  <figcaption>Zero double-free and zero leaked heap buffers across branches, loops, and `?` early returns.</figcaption>
</figure>

---

## 4. Dense 3-Array `Pool<T>` & 8-Byte `Handle<T>?`

### What it is & why we need it
Graphs, ASTs, UI widget trees, and game entities all have nodes pointing to other nodes. Without GC, raw pointers dangle when nodes are deleted, and `Shared<Mutex<T>>` everywhere is slow and can leak cycles.

### Why Noor chose this way
Instead of forcing `'a` lifetimes or `Rc<RefCell<...>>`, Noor builds a **3-array generational SlotMap (`Pool<T>`)** into the language:
1. **`slots[]`:** Maps a `Handle`'s index to its current `gen` and `dense_idx` (or free-list link).
2. **`values[]`:** Stores live `T` values tightly packed side-by-side with **no dead holes** (swap-remove keeps it dense in $O(1)$).
3. **`dense_to_slot[]`:** Back-index so swap-remove updates the moved element's slot in $O(1)$.

And `Handle<T>` is just an **8-byte `Copy` struct** (`{ idx: u32, gen: u32 }`). Generation `0` is reserved as invalid, so `Option<Handle<T>>` (`Handle<T>?`) fits in the **exact same 8 bytes** with zero tag overhead.

### How it helps
- **Safe against use-after-free:** Removing a node bumps its slot's `gen`. Any stale `Handle<T>` triggers a deterministic panic (`noor panic`) instead of silent memory corruption.
- **CPU cache-friendly iteration:** `for mut node in pool` walks `values[]` linearly with **zero generation checks** and zero empty-slot branches.

```noor
struct Node { val: Int, next: Handle<Node>? } // 8-byte optional handle!

fun main() {
    mut pool = Pool<Node>.new();
    let a = pool.insert(Node { val: 10, next: None });
    let b = pool.insert(Node { val: 20, next: Some(a) });
    for mut n in pool { n.val += 1; }
    println(pool[b].val); // 21
}
```

<figure class="noor-diagram">
  <svg viewBox="0 0 720 220" width="720" height="220" xmlns="http://www.w3.org/2000/svg">
    <text x="20" y="24" fill="currentColor" font-size="12" font-weight="700">Handle&lt;T&gt; (8 bytes) &amp; Handle&lt;T&gt;? (also 8 bytes!)</text>
    <rect x="20" y="34" width="230" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <line x1="135" y1="34" x2="135" y2="68" stroke="currentColor" stroke-width="1"/>
    <text x="38" y="56" fill="currentColor" font-size="12">idx: u32 = 1</text>
    <text x="148" y="56" fill="currentColor" font-size="12">gen: u32 = 2</text>
    <text x="266" y="56" fill="currentColor" font-size="12">(gen == 0 is reserved for None)</text>

    <text x="20" y="96" fill="currentColor" font-size="12" font-weight="700">1. slots[] (sparse indirection + generation check)</text>
    <rect x="20" y="106" width="210" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <rect x="230" y="106" width="210" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <rect x="440" y="106" width="210" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="32" y="128" fill="currentColor" font-size="11">[0] gen:1 -&gt; dense:0</text>
    <text x="242" y="128" fill="currentColor" font-size="11">[1] gen:2 -&gt; dense:1</text>
    <text x="452" y="128" fill="currentColor" font-size="11">[2] FREE (next: -1)</text>

    <text x="20" y="166" fill="currentColor" font-size="12" font-weight="700">2. values[] (tightly packed, zero holes) &amp; 3. dense_to_slot[]</text>
    <rect x="20" y="176" width="210" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <rect x="230" y="176" width="210" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="32" y="198" fill="currentColor" font-size="12">values[0]: Node A</text>
    <text x="242" y="198" fill="currentColor" font-size="12">values[1]: Node B</text>
    <text x="462" y="198" fill="currentColor" font-size="12">dense_to_slot: [0, 1]</text>
  </svg>
  <figcaption>Random access via Handle&lt;T&gt; is O(1) and generation-checked; `for mut x in pool` walks `values[]` with zero holes or generation checks.</figcaption>
</figure>

---

## 5. `Arena` Bump Allocator & Offset-Only `Span`

### What it is & why we need it
Parsers, compilers, and per-frame UI/request handlers create thousands of short-lived objects and string slices. Calling `malloc` and `free` for every single token or AST node is slow—and storing `&str` slices in tokens normally requires `'a` lifetimes.

### Why Noor chose this way
- **`Arena`:** A lexically scoped bump allocator (`with scratch = Arena.new() { ... }`). Allocations just advance a pointer (`ptr += size`), and exiting the `with` block frees the entire slab in **$O(1)$**. To prevent leaked OS handles or skipped destructors, `Arena` is statically restricted to `TrivialDrop` types and is `!Send`.
- **`Span`:** An 8-byte `Copy` struct `{ start: u32, len: u32 }` holding **byte offsets only—never raw pointers**.

### How it helps
- **Ultra-fast scratch allocation** with zero per-object `free()` overhead.
- **Zero-lifetime slicing:** Because `Span` holds no pointer, it can never dangle even if the source buffer moves; calling `src.slice(span)` bounds-checks `start + len <= src.len()`.

```noor
struct Token { kind: Int, text: Span }

fun main() {
    let src = "let noor = 1;";
    with scratch = Arena.new() {
        let tok = scratch.alloc(Token { kind: 1, text: Span.new(4, 4) });
        println(src.slice(scratch.get(tok).text)); // "noor"
    } // Entire arena freed in O(1) here
}
```

<figure class="noor-diagram">
  <svg viewBox="0 0 720 140" width="720" height="140" xmlns="http://www.w3.org/2000/svg">
    <text x="20" y="24" fill="currentColor" font-size="12" font-weight="700">Arena Slab (O(1) bump alloc + O(1) bulk free at `with` exit)</text>
    <rect x="20" y="34" width="660" height="34" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <line x1="160" y1="34" x2="160" y2="68" stroke="currentColor" stroke-width="1"/>
    <line x1="330" y1="34" x2="330" y2="68" stroke="currentColor" stroke-width="1"/>
    <text x="46" y="56" fill="currentColor" font-size="12">Token #1</text>
    <text x="200" y="56" fill="currentColor" font-size="12">Token #2</text>
    <text x="360" y="56" fill="currentColor" font-size="12">free space ---&gt; (bump ptr)</text>

    <text x="20" y="96" fill="currentColor" font-size="12" font-weight="700">Span { start: 4, len: 4 } into String "let noor = 1;"</text>
    <rect x="20" y="104" width="190" height="30" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="32" y="124" fill="currentColor" font-size="12">start: 4 | len: 4</text>
    <line x1="210" y1="119" x2="280" y2="119" stroke="currentColor" stroke-width="1.5"/>
    <polygon points="280,114 290,119 280,124" fill="currentColor"/>
    <rect x="292" y="104" width="240" height="30" rx="5" fill="none" stroke="currentColor" stroke-width="1.5"/>
    <text x="308" y="124" fill="currentColor" font-size="12">"let [noor] = 1;" (checked)</text>
  </svg>
  <figcaption>Offsets never dangle; `Arena` eliminates per-node `free()` calls in parsers and compilers.</figcaption>
</figure>

---

## 6. Honest Trade-Offs (And Whether They Hurt in Practice)

Noor deliberately accepts four trade-offs to keep the language fast, safe, and lifetime-free:

| Trade-Off | Why Noor Chose It | Is It a Problem in Practice? |
| :--- | :--- | :--- |
| **No returned borrows (`-> &T`)** | Eliminates `'a` lifetimes and dangling references structurally. | **Rarely.** Use `in`/`mut` callbacks (`with_mut`, `with_split_mut`), `Span`, `Handle<T>`, `Shared<T>`, or `move`. |
| **Explicit `.clone()` for heap data** | Makes heap allocations visible instead of silent. | **Mitigated.** `in` borrows are zero-copy by default, and 24-byte SSO makes short `String`s cheap. |
| **Manual `Weak<T>` for `Shared<T>` cycles** | Avoids a tracing GC / runtime cycle collector. | **Mitigated.** Compile-time Tarjan SCC warnings flag cyclic `Shared<T>` types, and `Pool<T>` handles graphs cleanly without RC. |
| **No `!Copy` borrows across `wait`** | Eliminates `Pin` and self-referential async frame lifetimes. | **Manageable.** Pass `Copy` IDs/handles or `move` owned values (`Shared<T>`, `AtomicInt`, `Sender<T>`) into `task fun`. |

---

Next: dive into the formal rules in [Ownership & Borrowing](ownership.md) or explore [Pools, Arenas & Spans](pools-and-arenas.md).
