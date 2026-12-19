# Cooperative Async (`task fun` & `wait`)

`task fun` compiles to a monomorphized stackless C state machine (`Task<Ret>`) with deterministic `drop()` cleanup on completion, `?` early return, and cancellation.

---

## Rules & Combinators

- **Parameters:** Preserving Noor's zero-`'a`-lifetime model, `task fun` parameters must be `Copy` (`in`) or `move` (borrowing `!Copy` values across `wait` points is rejected).
- **Suspension (`wait`):** `wait expr` is valid only inside `task fun` (outside synchronous callbacks).
- **Async Deadlock Guard:** Blocking `Channel.recv()`, `Receiver.recv()`, and `Thread.join()` are rejected at compile time inside `task fun` so they cannot stall the cooperative reactor—use non-blocking `.try_recv()` with `wait Task.yield_now()` instead.
- **Executor (`Task.*`):**
  - `Task.run(task)` — drives a thread-local (`NOOR_TLS`) cooperative reactor (`poll()` on POSIX, `WSAPoll()` on Windows) with a dynamically grown FD table until `task` completes.
  - `Task.spawn(task)` — queues a background `Task<Void>` on the current thread's executor.
  - `Task.select(t1, t2)` — races two `Task<Void>` tasks, returning `0` or `1` (`Task<Int>`) and immediately dropping the losing task.
  - `Task.join(t1, t2)` — awaits both `Task<Void>` tasks.
  - `Task.yield_now()` / `Task.sleep_ms(ms)` — cooperative yield and timer suspension.

```noor
import "std/net";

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
    let ch: Channel<String> = Channel.new();
    let tx = ch.sender();
    let rx = ch.receiver();

    println(Task.run(run_async(move tx))); // 0
    if let Some(msg) = rx.recv() {
        println(msg); // async-pong
    }
}
```

---

## Structured `scope` Inside `task fun`

Inside `task fun`, `scope { spawn { ... }; }` runs child blocks cooperatively on the same thread-local reactor (allowing `wait` inside `spawn` and deterministic cancellation drops if the parent task is dropped).

```noor
task fun parallel_waits() Int {
    mut a = 0;
    mut b = 0;
    scope {
        spawn {
            wait Task.sleep_ms(5);
            a = 20;
        };
        spawn {
            wait Task.yield_now();
            b = 22;
        };
    }
    return a + b; // 42
}
```
