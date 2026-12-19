mod common;

use common::*;

#[test]
fn rejects_shared_invalid_mutations_non_copy_get_and_weak_direct_new() {
    assert_compile_fails(
        "with_mut on immutable Shared",
        "fun main() { let s = Shared.new(10); s.with_mut(fun(mut v) { v += 1; }); }",
        "has no method 'with_mut'",
    );
    assert_compile_fails(
        "non-Copy move required for Shared.new",
        r#"
            fun main() {
                let txt = "owned-heap-string-over-twenty-three-bytes!".clone();
                let s = Shared.new(txt);
            }
        "#,
        "pass it as `move <place>`",
    );
    assert_compile_fails(
        "Shared.get on non-Copy element",
        r#"
            fun main() {
                let s = Shared.new("long-shared-heap-string-over-23-bytes!!".clone());
                let x = s.get();
                println(x);
            }
        "#,
        "cannot copy non-Copy",
    );
    assert_compile_fails(
        "direct Weak.new disallowed",
        "fun main() { let w = Weak<Int>.new(); }",
        "`Weak` cannot be constructed directly",
    );
    assert_compile_fails(
        "Shared<Arena> disallowed",
        "fun main() { with a = Arena.new() { let s = Shared<Arena>.new(a); } }",
        "cannot store scoped `Arena` inside `Shared`",
    );
}

#[test]
fn asan_shared_weak_refcounts_upgrade_downgrade_and_self_weak_drop() {
    let src = r#"
        struct Config {
            title: String,
            items: List<Int>,
            self_weak: Option<Weak<Config>>,
        }

        fun make_expired_weak() Weak<Config> {
            let tmp = Shared.new(Config {
                title: "temporary-shared-config-over-twenty-three-bytes!".clone(),
                items: [10, 20, 30],
                self_weak: None,
            });
            println(tmp.strong_count());
            return tmp.downgrade();
        }

        fun main() {
            // 1. Copyable Shared<Int>.get()
            let count = Shared.new(99);
            let count2 = count.clone();
            println(count.strong_count());
            println(count2.get());

            // 2. Weak.upgrade() fails cleanly after strong owners drop (and frees control block).
            let expired = make_expired_weak();
            println(expired.strong_count());
            match expired.upgrade() {
                case Some(alive) {
                    alive.with(fun(c) { println(c.title); });
                }
                case None { println(-1); }
            }

            // 3. Live Shared<Config> with zero-clone .with(|c| ...), clone, downgrade & upgrade.
            let cfg = Shared.new(Config {
                title: "live-shared-config-heap-string-over-twenty-three-bytes!".clone(),
                items: [1, 2, 3, 4],
                self_weak: None,
            });
            let weak_cfg = cfg.downgrade();
            println(cfg.strong_count());
            println(cfg.weak_count());

            match weak_cfg.upgrade() {
                case Some(upgraded) {
                    println(cfg.strong_count());
                    upgraded.with(fun(c) {
                        println(c.title);
                        println(c.items.len());
                    });
                }
                case None { println(-2); }
            }
            println(cfg.strong_count());
            println(weak_cfg.weak_count());

            // 4. Child holding Weak<Parent> inside another Shared<Child> (weak-broken hierarchy).
            let nested = Shared.new(Config {
                title: "child-holding-weak-backref-over-twenty-three-bytes!".clone(),
                items: [7, 8],
                self_weak: Some(weak_cfg.clone()),
            });
            println(weak_cfg.weak_count());
            nested.with(fun(n) {
                println(n.items.len());
            });
        }
    "#;

    let (_c_code, warnings) = noor::compile_to_c_with_warnings(src).expect("should compile");
    assert!(warnings.is_empty(), "unexpected cycle warnings: {warnings:?}");

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        "2\n99\n1\n0\n-1\n1\n1\n2\nlive-shared-config-heap-string-over-twenty-three-bytes!\n4\n1\n1\n2\n2\n"
    );

    // Verify Tarjan SCC cycle warning heuristic still produces runnable warning-emitting code.
    let cyclic_src = r#"
        struct Cycle {
            val: Int,
            next: Option<Shared<Cycle>>,
        }
        fun main() {
            let c = Shared.new(Cycle { val: 42, next: None });
            c.with(fun(node) { println(node.val); });
        }
    "#;
    let (_cyclic_c, cyclic_warnings) =
        noor::compile_to_c_with_warnings(cyclic_src).expect("cyclic type compiles with warning");
    assert_eq!(cyclic_warnings.len(), 1);
    assert!(cyclic_warnings[0].contains("potential strong reference cycle"));
    assert_eq!(run_asan_ok(cyclic_src), "42\n");
}

#[test]
fn rejects_unsafe_concurrency_send_boundaries_clones_and_double_join() {
    assert_compile_fails(
        "non-Send ArenaRef capture in spawn_thread",
        r#"
            fun main() {
                with a = Arena.new() {
                    let r = a.alloc(10);
                    let t = spawn_thread(fun() {
                        println(1);
                        let _ = r;
                    });
                    t.join();
                }
            }
        "#,
        "cannot capture non-Send value",
    );
    assert_compile_fails(
        "non-Send Channel<ArenaRef<Int>>",
        "fun main() { let ch = Channel<ArenaRef<Int>>.new(); }",
        "must be `Send`",
    );
    assert_compile_fails(
        "use-after-move of variable captured into spawn_thread",
        r#"
            fun main() {
                let msg = "moved-to-thread-over-twenty-three-bytes!!".clone();
                let t = spawn_thread(fun() {
                    println(msg);
                });
                println(msg);
                t.join();
            }
        "#,
        "use of moved",
    );
    assert_compile_fails(
        "double join on Thread",
        r#"
            fun main() {
                let t = spawn_thread(fun() { return 1; });
                println(t.join());
                println(t.join());
            }
        "#,
        "use of moved",
    );
    assert_compile_fails(
        "nested aliasing lock on same Mutex",
        r#"
            fun main() {
                let m = Mutex.new(1);
                m.lock(fun(mut a) {
                    m.lock(fun(mut b) { a += b; });
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "cannot clone Mutex directly",
        "fun main() { let m = Mutex.new(1); let m2 = m.clone(); }",
        "cannot clone `Mutex`",
    );
    assert_compile_fails(
        "cannot copy non-Copy String via RwLock.get()",
        "fun main() { let rw = RwLock.new(\"hello-world-over-twenty-three-bytes!\".clone()); println(rw.get()); }",
        "cannot copy non-Copy",
    );
}

#[test]
fn asan_and_tsan_mutex_rwlock_threads_and_channels() {
    let locks_and_threads = r#"
        fun spawn_worker(in shared_cnt: Shared<Mutex<Int>>, in shared_rw: Shared<RwLock<Int>>, id: Int) Thread<Int> {
            let cnt = shared_cnt.clone();
            let rw = shared_rw.clone();
            return spawn_thread(fun() {
                mut i = 0;
                while i < 500 {
                    cnt.with(fun(m) {
                        m.lock(fun(mut v) { v += 1; });
                    });
                    i += 1;
                }
                mut j = 0;
                while j < 50 {
                    rw.with(fun(r) {
                        r.write(fun(mut v) { v += 1; });
                    });
                    j += 1;
                }
                return id * 10;
            });
        }

        fun main() {
            let counter = Shared.new(Mutex.new(0));
            let rw = Shared.new(RwLock.new(0));

            let t1 = spawn_worker(counter, rw, 1);
            let t2 = spawn_worker(counter, rw, 2);
            let t3 = spawn_worker(counter, rw, 3);
            let t4 = spawn_worker(counter, rw, 4);

            // Also verify unjoined Thread<String> cleans up safely without leaking.
            let _unjoined = spawn_thread(fun() {
                return "unjoined-thread-result-over-twenty-three-bytes!".clone();
            });

            let s1 = t1.join();
            let s2 = t2.join();
            let s3 = t3.join();
            let s4 = t4.join();
            println(s1 + s2 + s3 + s4);

            counter.with(fun(m) { println(m.get()); });
            rw.with(fun(r) {
                r.read(fun(v) { println(v); });
            });
        }
    "#;

    let expected_locks = "100\n2000\n200\n";
    assert_eq!(run_asan_ok(locks_and_threads), expected_locks);
    assert_eq!(run_tsan_ok(locks_and_threads), expected_locks);

    let channels_src = r#"
        fun main() {
            // 1. Bounded Channel with producer thread and consumer thread (FIFO exact sum).
            let bch = Channel<Int>.bounded(2);
            let btx = bch.sender();
            let brx = bch.receiver();

            let prod = spawn_thread(fun() {
                mut k = 1;
                while k <= 10 {
                    btx.send(k);
                    k += 1;
                }
            });

            let cons = spawn_thread(fun() {
                mut total = 0;
                mut running = true;
                while running {
                    match brx.recv() {
                        case Some(v) { total += v; }
                        case None { running = false; }
                    }
                }
                return total;
            });

            prod.join();
            println(cons.join());

            // 2. Unbounded MPSC Channel carrying owned heap Strings (2 producers, auto-close on Sender drop).
            let sch = Channel<String>.new();
            let tx1 = sch.sender();
            let tx2 = tx1.clone();
            let rx = sch.receiver();

            let p1 = spawn_thread(fun() {
                tx1.send("msg-from-producer-1-heap-over-twenty-three-bytes!".clone());
                tx1.send("msg-two-from-producer-1-over-twenty-three-bytes!!".clone());
            });
            let p2 = spawn_thread(fun() {
                tx2.send("msg-from-producer-2-heap-over-twenty-three-bytes!".clone());
                tx2.send("msg-two-from-producer-2-over-twenty-three-bytes!!".clone());
            });

            mut count = 0;
            mut active = true;
            while active {
                match rx.recv() {
                    case Some(msg) {
                        if msg.len() > 23 {
                            count += 1;
                        }
                    }
                    case None { active = false; }
                }
            }
            p1.join();
            p2.join();
            println(count);

            // 3. Ensure unread queued heap Strings drop cleanly when Channel drops.
            let undelivered = Channel<String>.new();
            undelivered.send("queued-but-never-received-over-twenty-three-bytes!".clone());
            undelivered.close();
        }
    "#;

    let expected_chan = "55\n4\n";
    assert_eq!(run_asan_ok(channels_src), expected_chan);
    assert_eq!(run_tsan_ok(channels_src), expected_chan);
}

#[test]
fn asan_and_tsan_multi_hop_thread_ownership_transfer() {
    let src = r#"
        struct Packet {
            id: Int,
            payload: String,
        }

        fun main() {
            let p0 = Packet {
                id: 7,
                payload: "multi-hop-owned-packet-over-twenty-three-bytes!",
            };
            let ch = Channel<Packet>.bounded(2);
            let tx = ch.sender();
            let rx = ch.receiver();

            // Hop 1: main moves `p0` into thread A, which mutates and forwards over Channel.
            let t_a = spawn_thread(fun() {
                mut pkt = move p0;
                pkt.id += 35;
                tx.send(move pkt);
            });

            // Hop 2: thread B receives from Channel and returns owned Packet via join().
            let t_b = spawn_thread(fun() {
                match rx.recv() {
                    case Some(pkt) { return pkt; }
                    case None { return Packet { id: 0, payload: "empty" }; }
                }
            });

            t_a.join();
            let final_pkt = t_b.join();
            println(final_pkt.id);
            println(final_pkt.payload.len());
        }
    "#;
    assert_eq!(run_asan_ok(src), "42\n47\n");
    assert_eq!(run_tsan_ok(src), "42\n47\n");
}

#[test]
fn asan_and_tsan_parallel_thread_task_run() {
    let src = r#"
        task fun bg_inc(move tx: Sender<Int>, val: Int) {
            wait Task.yield_now();
            tx.send(val);
        }

        task fun fast_branch() {
            wait Task.yield_now();
        }

        task fun slow_branch() {
            wait Task.sleep_ms(100);
        }

        task fun worker_root(base: Int, move tx: Sender<Int>) Int {
            let tx2 = tx.clone();
            Task.spawn(bg_inc(move tx, base + 1));
            Task.spawn(bg_inc(move tx2, base + 2));
            let w = wait Task.select(fast_branch(), slow_branch());
            wait Task.sleep_ms(10);
            return base + w;
        }

        fun run_on_thread(base: Int) Int {
            let ch: Channel<Int> = Channel.new();
            let tx = ch.sender();
            let rx = ch.receiver();
            let r = Task.run(worker_root(base, move tx));
            mut sum = r;
            for _ in 0..2 {
                match rx.recv() {
                    case Some(v) { sum += v; }
                    case None {}
                }
            }
            return sum;
        }

        fun main() {
            let t1 = spawn_thread(fun() { return run_on_thread(10); });
            let t2 = spawn_thread(fun() { return run_on_thread(20); });
            println(t1.join());
            println(t2.join());
        }
    "#;
    // t1: 10 + 11 + 12 = 33, t2: 20 + 21 + 22 = 63
    assert_eq!(run_asan_ok(src), "33\n63\n");
    assert_eq!(run_tsan_ok(src), "33\n63\n");
}

#[test]
fn asan_and_tsan_structured_scope_sync_and_async() {
    let src = r#"
        struct PairStats {
            left: Int,
            right: Int,
            note: String,
        }

        fun sum_range(in items: List<Int>, start: Int, end: Int) Int {
            mut total = 0;
            for i in start..end {
                total += items[i];
            }
            return total;
        }

        fun sync_early_exit(flag: Bool) Int {
            mut res = 0;
            let heap = "scope-early-exit-heap-string-over-23-bytes!".clone();
            scope {
                spawn {
                    res = heap.len();
                };
                if flag {
                    return 999;
                }
            }
            return res;
        }

        task fun async_scope_work() Int {
            let nums = [1, 2, 3, 4, 5, 6];
            mut stats = PairStats { left: 0, right: 0, note: "init".clone() };
            scope {
                spawn {
                    wait Task.yield_now();
                    stats.left = sum_range(nums, 0, 3);
                };
                spawn {
                    wait Task.sleep_ms(2);
                    stats.right = sum_range(nums, 3, 6);
                };
                spawn {
                    wait Task.yield_now();
                    stats.note = "async-scope-heap-note-over-23-bytes!".clone();
                };
            }
            return stats.left + stats.right + stats.note.len();
        }

        task fun slow_cancellable_scope() {
            let msg = "cancelled-async-scope-heap-string-over-23!".clone();
            scope {
                spawn {
                    let local_s = msg.clone();
                    wait Task.sleep_ms(200);
                    println(local_s);
                };
            }
        }

        fun fail_if(bad: Bool) Result<Int, String> {
            if bad {
                return Err("async-scope-try-err-heap-string-over-23!".clone());
            }
            return Ok(11);
        }

        task fun async_scope_try(bad: Bool) Result<Int, String> {
            mut acc = 0;
            scope {
                spawn {
                    wait Task.yield_now();
                    acc = 5;
                };
                let v = fail_if(bad)?;
                acc += v;
            }
            return Ok(acc);
        }

        fun loop_break_scope() Int {
            mut total = 0;
            for i in 0..3 {
                scope {
                    spawn {
                        total += 10;
                    };
                    if i == 1 {
                        break;
                    }
                }
            }
            return total;
        }

        fun main() {
            // 1. Sync `scope`: shared `in` List + disjoint `mut` fields across OS threads.
            let data = [10, 20, 30, 40];
            let tag = "sync-scope-shared-heap-tag-over-23-bytes!".clone();
            mut stats = PairStats { left: 0, right: 0, note: "" };
            scope {
                spawn {
                    stats.left = sum_range(data, 0, 2) + tag.len();
                };
                spawn {
                    stats.right = sum_range(data, 2, 4);
                };
                spawn {
                    stats.note = "sync-disjoint-heap-note-over-23-bytes!".clone();
                };
            }
            println(stats.left);
            println(stats.right);
            println(stats.note.len());

            // 2. Early return inside sync `scope` joins spawned threads before unwinding.
            println(sync_early_exit(true));
            println(sync_early_exit(false));

            // 3. Async `scope` inside `task fun` with `wait` + disjoint `mut` fields.
            println(Task.run(async_scope_work()));

            // 4. Parent cancellation via `Task.select` drops unfinished child tasks cleanly.
            let winner = Task.run(Task.select(Task.yield_now(), slow_cancellable_scope()));
            println(winner);

            // 5. Edge cases: zero-capture `spawn`, nested `scope`, loop+`break`, async `scope`+`?`.
            scope {
                spawn {
                    let z = "zero-cap-heap-string-over-23-bytes!".clone();
                    println(z.len());
                };
            }
            mut nested_v = 0;
            scope {
                spawn {
                    scope {
                        spawn {
                            nested_v = 88;
                        };
                    }
                };
            }
            println(nested_v);
            println(loop_break_scope());
            if let Err(e) = Task.run(async_scope_try(true)) {
                println(e.len());
            }

            // 6. Tight loop (200 scopes) exercising persistent worker pool reuse.
            mut pool_sum = 0;
            for iter_idx in 0..200 {
                mut pair = PairStats { left: 0, right: 0, note: "" };
                scope {
                    spawn {
                        pair.left = iter_idx + 1;
                    };
                    spawn {
                        pair.right = 1;
                    };
                }
                pool_sum += pair.left + pair.right;
            }
            println(pool_sum);

            // 7. Edge cases: empty `scope`, multi-thread concurrent `scope`s, and >64-task queue growth.
            scope {}
            let th_a = spawn_thread(fun() {
                mut s = PairStats { left: 0, right: 0, note: "" };
                scope {
                    spawn { s.left = 15; };
                    spawn { s.right = 27; };
                }
                return s.left + s.right;
            });
            let th_b = spawn_thread(fun() {
                let acc = Shared.new(Mutex.new(0));
                scope {
                    for _ in 0..80 {
                        spawn {
                            acc.with(fun(m) { m.lock(fun(mut n) { n += 1; }); });
                        };
                    }
                }
                mut res = 0;
                acc.with(fun(m) { res = m.get(); });
                return res;
            });
            println(th_a.join() + th_b.join());
        }
    "#;
    let expected = "71\n70\n38\n999\n43\n57\n0\n35\n88\n20\n40\n20300\n122\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}

#[test]
fn rejects_invalid_scope_and_spawn() {
    assert_compile_fails(
        "spawn_outside_scope",
        r#"
            fun main() {
                spawn {
                    println(1);
                };
            }
        "#,
        "`spawn` can only be used inside a `scope` block",
    );

    assert_compile_fails(
        "spawn_overlapping_mut_borrows",
        r#"
            struct Stats { a: Int, b: Int }
            fun main() {
                mut s = Stats { a: 1, b: 2 };
                scope {
                    spawn { s.a = 10; };
                    spawn { s.a = 20; };
                }
            }
        "#,
        "conflicts with sibling `spawn`",
    );

    assert_compile_fails(
        "spawn_mut_vs_in_field_conflict",
        r#"
            struct Stats { a: Int, b: Int }
            fun main() {
                mut s = Stats { a: 1, b: 2 };
                scope {
                    spawn { s = Stats { a: 10, b: 20 }; };
                    spawn { println(s.a); };
                }
            }
        "#,
        "conflicts with sibling `spawn`",
    );

    assert_compile_fails(
        "sync_spawn_rejects_non_send",
        r#"
            fun main() {
                let p = Ptr.null();
                scope {
                    spawn {
                        println(p.is_null());
                    };
                }
            }
        "#,
        "cannot capture non-Send value",
    );

    assert_compile_fails(
        "sync_spawn_rejects_wait",
        r#"
            fun main() {
                scope {
                    spawn {
                        wait Task.yield_now();
                    };
                }
            }
        "#,
        "`wait` can only be used inside a `task fun`",
    );

    assert_compile_fails(
        "spawn_rejects_break_from_outer_loop",
        r#"
            fun main() {
                while true {
                    scope {
                        spawn {
                            break;
                        };
                    }
                }
            }
        "#,
        "`break` can only be used inside a loop",
    );

    assert_compile_fails(
        "spawn_rejects_local_declared_inside_scope",
        r#"
            fun main() {
                scope {
                    for i in 0..2 {
                        spawn {
                            println(i);
                        };
                    }
                }
            }
        "#,
        "cannot capture local 'i' declared inside `scope`",
    );

    assert_compile_fails(
        "spawn_rejects_mut_borrow_inside_loop",
        r#"
            fun main() {
                mut x = 0;
                scope {
                    for _ in 0..2 {
                        spawn {
                            x += 1;
                        };
                    }
                }
            }
        "#,
        "cannot mutably borrow 'x' in `spawn` inside a loop",
    );
}

#[test]
fn asan_tsan_atomic_int_and_atomic_bool() {
    let src = r#"
        fun main() {
            let ai = AtomicInt.new(10);
            println(ai.load());
            ai.store(20);
            println(ai.fetch_add(5));
            println(ai.fetch_sub(3));
            println(ai.swap(100));
            println(ai.compare_exchange(100, 200));
            println(ai.compare_exchange(100, 300));
            println(ai.load());

            let ab = AtomicBool.new(false);
            println(ab.load());
            ab.store(true);
            println(ab.swap(false));
            println(ab.compare_exchange(false, true));
            println(ab.compare_exchange(false, false));
            println(ab.load());

            let counter = AtomicInt.new(0);
            let done = AtomicBool.new(false);
            scope {
                for _ in 0..100 {
                    spawn {
                        counter.fetch_add(1);
                    };
                }
            }
            done.store(true);
            println(counter.load());
            println(done.load());

            let shared_sum = Shared.new(AtomicInt.new(0));
            let s1 = shared_sum.clone();
            let s2 = shared_sum.clone();
            let t1 = spawn_thread(fun() {
                s1.with(fun(a) {
                    for _ in 0..50 {
                        a.fetch_add(2);
                    }
                });
            });
            let t2 = spawn_thread(fun() {
                s2.with(fun(a) {
                    for _ in 0..50 {
                        a.fetch_add(3);
                    }
                });
            });
            t1.join();
            t2.join();
            shared_sum.with(fun(a) {
                println(a.load());
            });
        }
    "#;
    let expected = "10\n20\n25\n22\ntrue\nfalse\n200\nfalse\ntrue\ntrue\nfalse\ntrue\n100\ntrue\n250\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}

#[test]
fn rejects_atomic_clone_and_double_move() {
    assert_compile_fails(
        "atomic_int_not_clone",
        r#"
            fun main() {
                let a = AtomicInt.new(1);
                let b = a.clone();
            }
        "#,
        "cannot clone `AtomicInt`",
    );
    assert_compile_fails(
        "atomic_bool_move_twice",
        r#"
            fun take(move b: AtomicBool) {}
            fun main() {
                let b = AtomicBool.new(false);
                take(move b);
                take(move b);
            }
        "#,
        "moved",
    );
}

#[test]
fn asan_tsan_list_with_split_mut_in_scope() {
    let src = r#"
        fun main() {
            mut xs = [1, 2, 3, 4, 5, 6];
            xs.with_split_mut(3, fun(mut left, mut right) {
                scope {
                    spawn {
                        for mut v in left {
                            v = v * 10;
                        }
                    };
                    spawn {
                        for mut v in right {
                            v = v * 100;
                        }
                    };
                }
            });
            for x in xs {
                println(x);
            }
        }
    "#;
    let expected = "10\n20\n30\n400\n500\n600\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}

#[test]
fn asan_tsan_atomic_edge_cases_cas_loop_structs_and_async_drop() {
    let src = r#"
        struct Metrics {
            hits: AtomicInt,
            ready: AtomicBool,
        }

        fun fail_early(flag: Bool) Result<Int, String> {
            let m = Metrics {
                hits: AtomicInt.new(42),
                ready: AtomicBool.new(true),
            };
            mut items: List<AtomicInt> = [];
            items.push(AtomicInt.new(10));
            items.push(AtomicInt.new(20));
            if flag {
                return Err("boom_long_heap_error_message_to_test_cleanup");
            }
            return Ok(m.hits.load() + items[0].load());
        }

        task fun hold_atomic(move a: AtomicInt) {
            wait Task.sleep_ms(100);
            println(a.load());
        }

        task fun fast_win() {
            wait Task.yield_now();
        }

        fun main() {
            // 1. Negative, zero, and large Int64 values + failed CAS leaves value unchanged.
            let ai = AtomicInt.new(-100);
            println(ai.fetch_add(-50));
            println(ai.fetch_sub(-25));
            println(ai.load());
            println(ai.compare_exchange(-124, 999));
            println(ai.load());
            println(ai.compare_exchange(-125, 1000000000000));
            println(ai.load());

            // 2. Contended CAS spin-loop across 4 threads (4 * 500 = 2000).
            let shared_val = Shared.new(AtomicInt.new(0));
            scope {
                for _ in 0..4 {
                    spawn {
                        shared_val.with(fun(a) {
                            for _ in 0..500 {
                                mut done = false;
                                while !done {
                                    let cur = a.load();
                                    if a.compare_exchange(cur, cur + 1) {
                                        done = true;
                                    }
                                }
                            }
                        });
                    };
                }
            }
            shared_val.with(fun(a) { println(a.load()); });

            // 3. Struct + List<AtomicInt> deterministic drop on early Err return and Ok return.
            if let Err(e) = fail_early(true) {
                println(e.len());
            }
            if let Ok(v) = fail_early(false) {
                println(v);
            }

            // 4. AtomicInt moved into task fun and cancelled via Task.select (no leak).
            let moved_a = AtomicInt.new(777);
            let winner = Task.run(Task.select(fast_win(), hold_atomic(move moved_a)));
            println(winner);
        }
    "#;
    let expected = "-100\n-150\n-125\nfalse\n-125\ntrue\n1000000000000\n2000\n44\n52\n0\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}

#[test]
fn asan_tsan_drop_tracker_exact_drop_invariants() {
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

        struct WeakNode {
            tracker: DropTracker,
            peer: Option<Weak<WeakNode>>,
        }

        fun live_count(in live: Shared<AtomicInt>) Int {
            mut n = 0;
            live.with(fun(a) { n = a.load(); });
            return n;
        }

        fun maybe_fail(flag: Bool) Result<Int, String> {
            if flag {
                return Err("fail");
            }
            return Ok(10);
        }

        fun test_try_early_return(in live: Shared<AtomicInt>, flag: Bool) Result<Int, String> {
            let t1 = DropTracker.new(1, live);
            let t2 = DropTracker.new(2, live);
            let v = maybe_fail(flag)?;
            return Ok(v + t1.id + t2.id);
        }

        task fun loser_with_tracker(move t: DropTracker) {
            wait Task.sleep_ms(100);
            let _ = t.id;
        }

        task fun fast_winner() {
            wait Task.yield_now();
        }

        fun test_containers_and_cycles(in live: Shared<AtomicInt>) {
            // Map overwrite + remove
            mut m = Map<Int, DropTracker>.new();
            m.insert(1, DropTracker.new(10, live));
            m.insert(1, DropTracker.new(11, live));
            m.insert(2, DropTracker.new(12, live));
            let _ = m.remove(1);

            // Pool insert + remove + slot reuse
            mut p = Pool<DropTracker>.new();
            let h1 = p.insert(DropTracker.new(20, live));
            let h2 = p.insert(DropTracker.new(21, live));
            let _ = p.remove(h1);
            let _ = p.insert(DropTracker.new(22, live));
            let _ = p.remove(h2);

            // Shared/Weak cycle-free drop
            let s1 = Shared.new(WeakNode { tracker: DropTracker.new(30, live), peer: None });
            let w1 = s1.downgrade();
            let s2 = Shared.new(WeakNode { tracker: DropTracker.new(31, live), peer: Some(move w1) });
            s2.with(fun(n) { let _ = n.tracker.id; });
        }

        fun main() {
            let live = Shared.new(AtomicInt.new(0));

            // 1. ? early return vs Ok return
            let _ = test_try_early_return(live, true);
            println(live_count(live));
            let _ = test_try_early_return(live, false);
            println(live_count(live));

            // 2. break/continue inside scope + loop
            for i in 0..4 {
                let outer_t = DropTracker.new(i, live);
                scope {
                    spawn {
                        let inner_t = DropTracker.new(i + 100, live);
                        let _ = inner_t.id;
                    };
                }
                if i == 1 {
                    let _ = outer_t.id;
                    continue;
                }
                if i == 2 {
                    let _ = outer_t.id;
                    break;
                }
                let _ = outer_t.id;
            }
            println(live_count(live));

            // 3. Task.select cancellation
            let winner = Task.run(Task.select(fast_winner(), loser_with_tracker(DropTracker.new(99, live))));
            println(winner);
            println(live_count(live));

            // 4. Map overwrites, Pool reuse, and Shared/Weak
            test_containers_and_cycles(live);
            println(live_count(live));
        }
    "#;
    let expected = "0\n0\n0\n0\n0\n0\n";
    assert_eq!(run_asan_ok(src), expected);
    assert_eq!(run_tsan_ok(src), expected);
}








#[test]
fn asan_tsan_channel_try_recv_sync_and_async() {
    let src = r#"
        task fun async_producer(move tx: Sender<String>) {
            wait Task.yield_now();
            tx.send("hello-from-async-task-0123456789".clone());
            tx.send("second-from-async-task-0123456789".clone());
        }

        task fun async_consumer(move rx: Receiver<String>) Int {
            mut got = 0;
            while got < 2 {
                match rx.try_recv() {
                    case Some(msg) {
                        println(msg);
                        got += 1;
                    }
                    case None {
                        wait Task.yield_now();
                    }
                }
            }
            return got;
        }

        fun main() {
            // Unbounded Channel.try_recv()
            let ch = Channel<String>.new();
            match ch.try_recv() {
                case Some(_) { println("unexpected"); }
                case None { println("empty-unbounded"); }
            }
            ch.send("sync-unbounded-payload-0123456789".clone());
            match ch.try_recv() {
                case Some(v) { println(v); }
                case None { println("missed"); }
            }

            // Bounded Receiver.try_recv() inside async task fun
            let bch = Channel<String>.bounded(4);
            let tx = bch.sender();
            let rx = bch.receiver();
            match rx.try_recv() {
                case Some(_) { println("unexpected"); }
                case None { println("empty-bounded"); }
            }
            let total = Task.run(async_consumer(move rx));
            // Wait — spawn producer before consumer!
            println(total);
        }
    "#;
    // Fix main so producer is spawned inside a driver task!
    let src = src.replace(
        "            let total = Task.run(async_consumer(move rx));\n            // Wait — spawn producer before consumer!\n            println(total);",
        "            let total = Task.run(async_driver(move tx, move rx));\n            println(total);",
    ).replace(
        "        fun main() {",
        "        task fun async_driver(move tx: Sender<String>, move rx: Receiver<String>) Int {\n            Task.spawn(async_producer(move tx));\n            return wait async_consumer(move rx);\n        }\n\n        fun main() {",
    );
    let out = run_asan_ok(&src);
    assert_eq!(
        out.trim(),
        "empty-unbounded\nsync-unbounded-payload-0123456789\nempty-bounded\nhello-from-async-task-0123456789\nsecond-from-async-task-0123456789\n2"
    );
    let tsan_out = run_tsan_ok(&src);
    assert_eq!(tsan_out.trim(), out.trim());
}

#[test]
fn rejects_blocking_recv_and_join_inside_task_fun() {
    assert_compile_fails(
        "blocking Channel.recv inside task fun",
        r#"
        task fun bad(move ch: Channel<Int>) {
            let _ = ch.recv();
        }
        fun main() {}
        "#,
        "cannot call blocking `Channel.recv()` inside `task fun`",
    );

    assert_compile_fails(
        "blocking Receiver.recv inside task fun",
        r#"
        task fun bad(move rx: Receiver<Int>) {
            let _ = rx.recv();
        }
        fun main() {}
        "#,
        "cannot call blocking `Receiver.recv()` inside `task fun`",
    );

    assert_compile_fails(
        "blocking Thread.join inside task fun",
        r#"
        task fun bad(move th: Thread<Int>) {
            let _ = th.join();
        }
        fun main() {}
        "#,
        "cannot call blocking `Thread.join()` inside `task fun`",
    );
}
