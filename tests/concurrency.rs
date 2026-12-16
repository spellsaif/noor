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


