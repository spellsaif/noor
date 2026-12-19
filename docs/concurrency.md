# Threads, Scope, Channels & Atomics

Noor enforces data-race freedom at compile time. Owned values transfer across threads in $O(1)$ via `move` (`Send`-checked), while shared state uses explicit synchronization primitives.

---

## Structured Concurrency (`scope` & `spawn`)

`scope { spawn { ... }; }` guarantees every spawned child block finishes before `scope` exits—even on early `return`, `?`, `break`, or `continue`.

- Inside synchronous `fun`, `spawn` runs on a persistent OS worker thread pool (captures must be `Send`).
- Sibling `spawn` blocks may concurrently read shared `in` bindings or mutate **disjoint** `mut` place paths (e.g., `stats.left` and `stats.right`); overlapping `mut` borrows are rejected at compile time.

```noor
struct Totals {
    left: Int,
    right: Int,
}

fun main() {
    mut totals = Totals { left: 0, right: 0 };
    mut data = [1, 2, 3, 4, 5, 6];

    data.with_split_mut(3, fun(mut l, mut r) {
        scope {
            spawn {
                for x in l { totals.left += x; }
            };
            spawn {
                for x in r { totals.right += x; }
            };
        }
    });

    println(totals.left + totals.right); // 21
}
```

---

## OS Threads & Channels (`spawn_thread`, `Channel<T>`)

- `spawn_thread(fun() { ... }) Thread<T>` spawns an OS thread (captures must be `Send`; non-`Copy` captures are moved in). Call `.join()` to await the result.
- `Channel<T>.new()` (unbounded MPSC) and `Channel<T>.bounded(cap)` (lock-free Vyukov MPMC) provide `.sender()` / `.receiver()` handles with `.send(val)`, blocking `.recv()` (`Option<T>`), and non-blocking `.try_recv()` (`Option<T>`, safe inside `task fun`).

```noor
fun main() {
    let ch: Channel<Int> = Channel.bounded(8);
    let tx = ch.sender();
    let rx = ch.receiver();

    let worker = spawn_thread(fun() {
        tx.send(42);
    });

    if let Some(v) = rx.recv() {
        println(v); // 42
    }
    worker.join();
}
```

---

## `Shared<T>`, `Weak<T>`, `Mutex<T>` & `RwLock<T>`

- **`Shared<T>`:** Atomic reference-counted immutable sharing (`Shared.new(val)`, `.clone()`, `.with(fun(v) { ... })`, `.downgrade()`).
- **`Weak<T>`:** Non-owning weak handle (`.upgrade()` -> `Option<Shared<T>>`) for breaking cycles, backed by compile-time Tarjan SCC cycle warnings.
- **`Mutex<T>` / `RwLock<T>`:** Scoped interior mutation via `.lock(fun(mut v) { ... })`, `.read(fun(v) { ... })`, and `.write(fun(mut v) { ... })`.

```noor
fun main() {
    let counter = Shared.new(Mutex.new(0));
    let c1 = counter.clone();
    let t = spawn_thread(fun() {
        c1.with(fun(m) {
            m.lock(fun(mut v) { v += 10; });
        });
    });
    t.join();
    counter.with(fun(m) { println(m.get()); }); // 10
}
```

---

## Lock-Free Atomics (`AtomicInt`, `AtomicBool`)

`AtomicInt` and `AtomicBool` are `Send`, `!Copy`, `!TrivialDrop` primitives with `in self` methods—so they can be borrowed directly inside `scope` or shared across `spawn_thread` via `Shared<T>`.

- **`AtomicInt`:** `AtomicInt.new(val)`, `.load()`, `.store(val)`, `.swap(val)`, `.compare_exchange(expected, desired)`, `.fetch_add(delta)`, `.fetch_sub(delta)`.
- **`AtomicBool`:** `AtomicBool.new(val)`, `.load()`, `.store(val)`, `.swap(val)`, `.compare_exchange(expected, desired)`.

```noor
fun main() {
    let hits = AtomicInt.new(0);
    let ready = AtomicBool.new(false);

    scope {
        for _ in 0..4 {
            spawn {
                hits.fetch_add(1);
            };
        }
    }

    let ok = ready.compare_exchange(false, true);
    println(ok);          // true
    println(hits.load()); // 4
}
```
