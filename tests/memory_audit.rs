mod common;

use common::{assert_compile_fails, run_asan_ok, run_tsan_ok};

#[test]
fn asan_tsan_audit_overwrite_drops_partial_moves_and_borrowed_mut_params() {
    let src = r#"
        struct DropTracker {
            id: Int,
            live: Shared<AtomicInt>,
        }

        impl DropTracker {
            fun new(id: Int, in live: Shared<AtomicInt>) DropTracker {
                live.with(fun(a) { a.fetch_add(1); });
                return DropTracker { id: id, live: live.clone() };
            }

            fun drop(mut self) {
                self.live.with(fun(a) { a.fetch_sub(1); });
            }
        }

        struct Holder {
            first: DropTracker,
            second: DropTracker,
        }

        fun live_count(in live: Shared<AtomicInt>) Int {
            mut n = 0;
            live.with(fun(a) { n = a.load(); });
            return n;
        }

        fun take_tracker(move t: DropTracker) Int {
            return t.id;
        }

        fun overwrite_mut_param(mut p: DropTracker, move next: DropTracker) {
            p = move next;
            let _ = p.id;
        }

        fun overwrite_conditional(in live: Shared<AtomicInt>, cond: Bool) {
            mut a = DropTracker.new(10, live);
            if cond {
                let _ = take_tracker(move a);
            }
            // Must drop old `a` iff cond == false, then re-initialize cleanly.
            a = DropTracker.new(11, live);
            let _ = a.id;
        }

        fun main() {
            let live = Shared.new(AtomicInt.new(0));

            // 1. Direct overwrite of live local + struct field overwrite.
            mut h = Holder {
                first: DropTracker.new(1, live),
                second: DropTracker.new(2, live),
            };
            h.first = DropTracker.new(3, live);
            let _ = h.first.id + h.second.id;

            // 2. Overwrite of mut parameter.
            mut p = DropTracker.new(4, live);
            overwrite_mut_param(mut p, DropTracker.new(5, live));
            let _ = p.id;

            // 3. Overwrite after unconditional move.
            mut m = DropTracker.new(6, live);
            let _ = take_tracker(move m);
            m = DropTracker.new(7, live);
            let _ = m.id;

            // 4. Conditional move + overwrite (both true and false paths).
            overwrite_conditional(live, true);
            overwrite_conditional(live, false);

            // 5. List[i] = ... and Pool[h] = ... overwrites.
            mut xs: List<DropTracker> = [];
            xs.push(DropTracker.new(8, live));
            xs[0] = DropTracker.new(9, live);
            let _ = xs[0].id;

            mut pool = Pool<DropTracker>.new();
            let ph = pool.insert(DropTracker.new(12, live));
            pool[ph] = DropTracker.new(13, live);
            let _ = pool[ph].id;

            println(live_count(live));
        }
    "#;
    // All locals are still live until main() returns? Wait: xs, pool, m, p, h are live at println!
    // Let's wrap the body in a helper function so all locals drop before println(live_count(live))!
    let wrapped = src.replace(
        "fun main() {\n            let live = Shared.new(AtomicInt.new(0));",
        "fun run_all(in live: Shared<AtomicInt>) {",
    )
    .replace(
        "            println(live_count(live));\n        }",
        "        }\n        fun main() {\n            let live = Shared.new(AtomicInt.new(0));\n            run_all(live);\n            println(live_count(live));\n        }",
    );

    assert_eq!(run_asan_ok(&wrapped), "0\n");
    assert_eq!(run_tsan_ok(&wrapped), "0\n");
}

#[test]
fn asan_tsan_audit_unawaited_task_and_async_scope_cancellation() {
    let src = r#"
        struct DropTracker {
            id: Int,
            live: Shared<AtomicInt>,
        }

        impl DropTracker {
            fun new(id: Int, in live: Shared<AtomicInt>) DropTracker {
                live.with(fun(a) { a.fetch_add(1); });
                return DropTracker { id: id, live: live.clone() };
            }

            fun drop(mut self) {
                self.live.with(fun(a) { a.fetch_sub(1); });
            }
        }

        fun live_count(in live: Shared<AtomicInt>) Int {
            mut n = 0;
            live.with(fun(a) { n = a.load(); });
            return n;
        }

        task fun hold_tracker(move t: DropTracker) Int {
            wait Task.yield_now();
            return t.id;
        }

        task fun scoped_sleeper(move t: DropTracker) {
            scope {
                spawn {
                    wait Task.sleep_ms(100);
                    let _ = t.id;
                };
            }
        }

        task fun fast_win() {
            wait Task.yield_now();
        }

        fun fail_with_unawaited_task(in live: Shared<AtomicInt>, move err: Result<Int, String>) Result<Int, String> {
            let unawaited = hold_tracker(DropTracker.new(1, live));
            let _ = err?;
            return Ok(Task.run(move unawaited));
        }

        fun drop_unawaited_in_scope(in live: Shared<AtomicInt>) {
            let _t = hold_tracker(DropTracker.new(2, live));
        }

        fun main() {
            let live = Shared.new(AtomicInt.new(0));

            // 1. Unawaited Task<Int> dropped at scope exit.
            drop_unawaited_in_scope(live);
            println(live_count(live));

            // 2. Unawaited Task<Int> dropped on `?` early return.
            let _ = fail_with_unawaited_task(live, Err("abort"));
            println(live_count(live));

            // 3. Async `scope { spawn { ... }; }` cancelled via Task.select.
            let w = Task.run(Task.select(fast_win(), scoped_sleeper(DropTracker.new(3, live))));
            println(w);
            println(live_count(live));
        }
    "#;
    let expected = "0\n0\n0\n0\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}

#[test]
fn rejects_generic_arena_send_and_iterator_invalidation() {
    assert_compile_fails(
        "generic_box_with_atomic_in_arena",
        r#"
            struct Box<T> { item: T }
            fun main() {
                with scratch = Arena.new() {
                    let _r = scratch.alloc(Box { item: AtomicInt.new(1) });
                }
            }
        "#,
        "TrivialDrop",
    );

    assert_compile_fails(
        "generic_box_with_ptr_in_spawn_thread",
        r#"
            struct Box<T> { item: T }
            fun main() {
                let b = Box { item: Ptr.null() };
                let th = spawn_thread(fun() {
                    let _ = b.item.is_null();
                });
                th.join();
            }
        "#,
        "Send",
    );

    assert_compile_fails(
        "generic_box_with_ptr_in_scope_spawn",
        r#"
            struct Box<T> { item: T }
            fun main() {
                let b = Box { item: Ptr.null() };
                scope {
                    spawn {
                        let _ = b.item.is_null();
                    };
                }
            }
        "#,
        "Send",
    );

    assert_compile_fails(
        "list_iterator_invalidation_via_push",
        r#"
            fun main() {
                mut xs = [1, 2, 3];
                for mut x in xs {
                    x += 1;
                    xs.push(4);
                }
            }
        "#,
        "borrowed by a `for` loop",
    );

    assert_compile_fails(
        "pool_iterator_invalidation_via_remove",
        r#"
            fun main() {
                mut pool = Pool<Int>.new();
                let h = pool.insert(1);
                for x in pool {
                    let _ = x;
                    let _ = pool.remove(h);
                }
            }
        "#,
        "borrowed by a `for` loop",
    );
}

#[test]
fn asan_for_list_and_pool_loop_local_drops() {
    let src = r#"
        struct Entry {
            name: String,
        }

        fun main() {
            let items = [
                "alpha-heap-allocated-string-0123456789".clone(),
                "beta-heap-allocated-string-0123456789".clone(),
                "gamma-heap-allocated-string-0123456789".clone(),
            ];
            mut total = 0;
            for s in items {
                let copy = s.clone() + "-suffix-heap-allocated-0123456789";
                if copy.len() == 0 {
                    continue;
                }
                total += copy.len();
            }

            mut pool = Pool<Entry>.new();
            let _h1 = pool.insert(Entry { name: "pool-entry-one-01234567890123456789".clone() });
            let _h2 = pool.insert(Entry { name: "pool-entry-two-01234567890123456789".clone() });
            for entry in pool {
                let buf = entry.name.clone() + "-packed-heap-allocated-0123456789";
                total += buf.len();
            }
            println(total);
        }
    "#;
    let out = run_asan_ok(src);
    assert!(out.trim().parse::<i64>().unwrap() > 0);
}
