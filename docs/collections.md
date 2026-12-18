# Strings, Lists & Maps

---

## `String`

`String` is single-owned with 24-byte Small-String Optimization (SSO: up to 23 bytes inline on the stack, heap-allocated above 23 bytes).

```noor
fun main() {
    let greeting = "Hello, " + "Noor!";
    println(greeting.len());       // 12
    println(greeting.byte_at(0));  // 72 ('H')

    // Zero-copy slice via Span
    let s = Span { start: 7, len: 4 };
    println(greeting.slice(s));    // "Noor"

    // Search, prefix/suffix, trim, and split
    println(greeting.contains("Noor"));      // true
    println(greeting.starts_with("Hello"));  // true
    println(greeting.ends_with("!"));        // true
    println("  hi  ".trim());                // "hi"
    let parts = "a,b,c".split(",");
    println(parts.len());                    // 3

    // Convert numbers to String
    println(42.to_string());

    // Pass null-terminated C string safely to FFI
    greeting.with_cstr(fun(ptr) {
        let _ = ptr;
    });
}
```

---

## `List<T>`

`List<T>` is a monomorphized dynamic array with deterministic element cleanup.

- **Core API:** `List<T>.new()` (or `[1, 2, 3]`), `.len()`, `.push(val)`, `.pop()` (`Option<T>`), `.swap(i, j)`, `list[i]`, `for x in list`, `for mut x in list`.
- **Safe Multi-Element Mutation:**
  - `list.with_pair_mut(i, j, fun(mut a, mut b) { ... })` — mutates two distinct indices without cloning (panics if `i == j` or out of bounds).
  - `list.with_split_mut(mid, fun(mut left, mut right) { ... })` — splits `[0..mid)` and `[mid..len)` into two disjoint mutable `List<T>` halves for the duration of the callback (composable with parallel `scope`/`spawn`).

```noor
fun main() {
    mut xs = [10, 20, 30, 40];
    xs.swap(0, 3);

    xs.with_pair_mut(1, 2, fun(mut a, mut b) {
        a += 5;
        b += 10;
    });

    xs.with_split_mut(2, fun(mut left, mut right) {
        left.push(99);
        right[0] += 1;
    });

    println(xs.len()); // 5
}
```

---

## `Map<K, V>`

`Map<K, V>` is a flat open-addressing Robin Hood hash map. Hashable keys include all integer types, `Bool`, `String`, `Span`, `ArenaRef<T>`, and `Handle<T>`.

- **Core API:** `Map<K, V>.new()`, `.len()`, `.contains(key)`, `.insert(key, val)`, `.remove(key)` (`Option<V>`).
- **Single-Probe Scoped Entry API:** `.with(key, fun(v) { ... })`, `.with_mut(key, fun(mut v) { ... })`, and `.upsert(key, default_val, fun(mut v) { ... })`.

```noor
fun main() {
    mut scores = Map<String, Int>.new();
    scores.insert("alice", 10);
    scores.upsert("alice", 0, fun(mut v) { v += 5; });
    scores.upsert("bob", 1, fun(mut v) { v += 1; });

    scores.with("alice", fun(v) {
        println(v); // 15
    });
}
```
