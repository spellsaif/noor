# Pools, Arenas & Spans

When building graphs, ASTs, compilers, or game entities without `'a` lifetimes or GC, Noor gives you generational `Pool<T>`, bump-allocated `Arena`, and offset-based `Span`.

---

## `Pool<T>` & `Handle<T>`

`Pool<T>` is a 3-array generational SlotMap (`slots[]`, `values[]`, `dense_to_slot[]`):

- `Handle<T>` is an 8-byte `Copy` handle with a generation tag. Stale handle access triggers a deterministic runtime panic rather than use-after-free.
- Generation `0` is reserved, so `Option<Handle<T>>` (`Handle<T>?`) niche-packs into the exact same 8 bytes.
- Linear iteration (`for mut node in pool`) walks the dense `values[]` array directly with zero generation checks.
- **API:** `Pool<T>.new()`, `.len()`, `.is_empty()`, `.insert(val)`, `.remove(h)`, `.get(h)` / `.try_get(h)` (`Option<T>` for `Copy` `T`), `pool[h]`, `with [mut] v = pool[h] { ... }`, `.with(h, fun(v) { ... })`, `.with_mut(h, fun(mut v) { ... })`, `.with_pair_mut(h1, h2, fun(mut a, mut b) { ... })`.

```noor
struct Node {
    value: Int,
    next: Handle<Node>?,
}

fun main() {
    mut pool = Pool<Node>.new();
    let h1 = pool.insert(Node { value: 10, next: None });
    let h2 = pool.insert(Node { value: 20, next: Some(h1) });

    pool.with_pair_mut(h1, h2, fun(mut a, mut b) {
        b.value += a.value;
    });

    for mut n in pool {
        n.value += 1;
    }

    println(pool[h2].value); // 31
    let _ = pool.remove(h1);
}
```

---

## `Arena` & `ArenaRef<T>`

`Arena` is a lexical bump allocator with $O(1)$ bulk teardown at the end of a `with` block. To prevent leaked OS handles or skipped destructors, `Arena` is statically restricted to `TrivialDrop` types and is `!Send`.

```noor
struct Token {
    kind: Int,
    pos: Int,
}

fun main() {
    with scratch = Arena.new() {
        let t1 = scratch.alloc(Token { kind: 1, pos: 0 });
        let t2 = scratch.alloc(Token { kind: 2, pos: 12 });
        println(scratch.get(t1).pos + scratch.get(t2).pos); // 12
    } // Entire arena freed in O(1) here
}
```

---

## `Span`

`Span { start: UInt32, len: UInt32 }` is an 8-byte `Copy` offset slice. Because a `Span` stores offsets rather than raw pointers, it can never dangle—passing it back to `buf.slice(span)` bounds-checks `start + len <= buf.len()`.

```noor
fun main() {
    let source = "let x = 42;";
    let ident = Span { start: 4, len: 1 };
    println(source.slice(ident)); // "x"
}
```

For slices that need to be stored in structs or returned from `task fun`, use `BytesView` and `StrView` from `std/bytes` (backed by `Shared<ByteBuf>` / `Shared<String>` + `{ start, len }`).
