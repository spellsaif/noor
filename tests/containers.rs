mod common;

use common::*;
use std::fs;
use std::process::Command;
use std::sync::atomic::Ordering;

#[test]
fn rejects_arena_escaping_and_non_trivial_drop_allocations() {
    assert_compile_fails(
        "bind Arena.new outside with",
        "fun main() { let a = Arena.new(); }",
        "`Arena.new()` can only be used inside `with arena = Arena.new() { ... }`",
    );
    assert_compile_fails(
        "store Arena in struct",
        "struct Bad { a: Arena, } fun main() {}",
        "scoped `Arena` cannot be stored",
    );
    assert_compile_fails(
        "store Arena in List",
        "fun main() { let xs = List<Arena>.new(); }",
        "cannot store scoped `Arena` inside `List`",
    );
    assert_compile_fails(
        "return Arena from fn",
        "fun bad(a: Arena) Arena { return a; } fun main() {}",
        "functions cannot return scoped `Arena`",
    );
    assert_compile_fails(
        "mut Arena param",
        "fun bad(mut a: Arena) {} fun main() {}",
        "can only use `in` mode",
    );
    assert_compile_fails(
        "clone Arena",
        "fun main() { with a = Arena.new() { let b = a.clone(); } }",
        "type 'Arena' has no method 'clone'",
    );
    assert_compile_fails(
        "alloc String in Arena (not TrivialDrop)",
        r#"
            fun main() {
                with a = Arena.new() {
                    let r = a.alloc("not trivial");
                }
            }
        "#,
        "TrivialDrop",
    );
    assert_compile_fails(
        "alloc struct with String in Arena",
        r#"
            struct HasStr { name: String, }
            fun main() {
                with a = Arena.new() {
                    let r = a.alloc(HasStr { name: "hi" });
                }
            }
        "#,
        "TrivialDrop",
    );
    assert_compile_fails(
        "alloc struct with custom drop in Arena",
        r#"
            struct Guarded { id: Int, }
            impl Guarded {
                fun drop(mut self) { println(self.id); }
            }
            fun main() {
                with a = Arena.new() {
                    let r = a.alloc(Guarded { id: 1 });
                }
            }
        "#,
        "TrivialDrop",
    );
    assert_compile_fails(
        "ArenaRef over non-TrivialDrop",
        "fun take(r: ArenaRef<List<Int>>) {} fun main() {}",
        "TrivialDrop",
    );
}

#[test]
fn asan_span_arena_bulk_teardown_and_early_return_cleanup() {
    let src = r#"
        struct Node { val: Int, tag: Span, }

        fun early_return_from_with(cond: Bool) String {
            with scratch = Arena.new() {
                let s1 = scratch.alloc_str("long-arena-string-payload-over-twenty-three-bytes!!");
                let s2 = scratch.alloc_str("second-entry-long-heap-payload-over-23-bytes!");
                if cond {
                    return scratch.slice(s1);
                }
                return scratch.slice(s2);
            }
            return "";
        }

        fun test_while_break_with() Int {
            mut sum = 0;
            mut step = 0;
            while step < 3 {
                with scratch = Arena.new() {
                    let r = scratch.alloc(Node { val: 10 + step, tag: Span.new(0, 1) });
                    sum += scratch.get(r).val;
                    if step == 1 {
                        break;
                    }
                }
                step += 1;
            }
            return sum;
        }

        fun main() {
            let text = "hello-noor-arena-and-span-world";
            let sp = Span.new(6, 4);
            println(text.slice(sp));
            println(sp.start);
            println(sp.len());

            println(early_return_from_with(true));
            println(early_return_from_with(false));
            println(test_while_break_with());

            with big = Arena.new() {
                mut refs = List<ArenaRef<Node>>.new();
                mut i = 0;
                while i < 400 {
                    let sp_i = big.alloc_str("item");
                    refs.push(big.alloc(Node { val: i, tag: sp_i }));
                    i += 1;
                }
                big.with_mut(refs[399], fun(mut n) {
                    n.val += 1000;
                });
                big.set(refs[0], Node { val: 777, tag: Span.new(0, 4) });
                println(big.get(refs[0]).val);
                println(big.get(refs[399]).val);
                println(big.slice(big.get(refs[0]).tag));
            }
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        "noor\n6\n4\nlong-arena-string-payload-over-twenty-three-bytes!!\nsecond-entry-long-heap-payload-over-23-bytes!\n21\n777\n1399\nitem\n"
    );
}

#[test]
fn runtime_panics_safely_on_span_oob_and_stale_arena_ref() {
    let bad_slice = r#"
        fun main() {
            let s = "abc";
            println(s.slice(Span.new(1, 5)));
        }
    "#;
    let out1 = compile_and_run_asan(bad_slice);
    assert!(!out1.status.success());
    assert!(String::from_utf8_lossy(&out1.stdout).contains("noor panic: span out of bounds"));

    let bad_span = r#"
        fun main() {
            let sp = Span.new(-1, 2);
            println(sp.start);
        }
    "#;
    let out2 = compile_and_run_asan(bad_span);
    assert!(!out2.status.success());
    assert!(String::from_utf8_lossy(&out2.stdout).contains("noor panic: invalid span"));

    let stale_ref = r#"
        struct Point { x: Int, y: Int, }
        fun make_ref() ArenaRef<Point> {
            with a1 = Arena.new() {
                return a1.alloc(Point { x: 1, y: 2 });
            }
            return ArenaRef_dummy();
        }
        fun ArenaRef_dummy() ArenaRef<Point> {
            with a = Arena.new() {
                return a.alloc(Point { x: 0, y: 0 });
            }
            with b = Arena.new() {
                return b.alloc(Point { x: 0, y: 0 });
            }
        }
        fun main() {
            let r = make_ref();
            with a2 = Arena.new() {
                let p = a2.get(r);
                println(p.x);
            }
        }
    "#;
    let out3 = compile_and_run_asan(stale_ref);
    assert!(!out3.status.success());
    assert!(
        String::from_utf8_lossy(&out3.stdout).contains("noor panic: stale or invalid ArenaRef")
    );
}

#[test]
fn rejects_invalid_map_keys_immutability_aliasing_and_moves() {
    assert_compile_fails(
        "float key in Map",
        "fun main() { let m = Map<Float, Int>.new(); }",
        "`Map` key type must be",
    );
    assert_compile_fails(
        "insert on immutable Map",
        "fun main() { let m = Map<Int, Int>.new(); m.insert(1, 2); }",
        "immutable binding",
    );
    assert_compile_fails(
        "with_mut on immutable Map",
        "fun main() { let m = Map<Int, Int>.new(); m.with_mut(1, fun(mut v) { v += 1; }); }",
        "immutable binding",
    );
    assert_compile_fails(
        "aliasing inside Map.with callback",
        r#"
            fun main() {
                mut m = Map<Int, Int>.new();
                m.with(1, fun(v) {
                    m.insert(2, v);
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "aliasing inside Map.with_mut callback",
        r#"
            fun main() {
                mut m = Map<Int, Int>.new();
                m.with_mut(1, fun(mut v) {
                    if m.contains(2) { v += 1; }
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "use-after-move of key passed to Map.insert",
        r#"
            fun main() {
                mut m = Map<String, Int>.new();
                let k = "long-heap-key-string-over-twenty-three-bytes".clone();
                m.insert(move k, 7);
                println(k);
            }
        "#,
        "use of moved",
    );
}

#[test]
fn asan_flat_map_robin_hood_upsert_remove_and_clone() {
    let src = r#"
        fun make_key(i: Int) String {
            if i % 2 == 0 {
                return "even-long-map-key-over-twenty-three-bytes-" + "aaaa";
            }
            return "odd-long-map-key-over-twenty-three-bytes-" + "bbbb";
        }

        fun main() {
            mut m = Map<String, String>.new();
            let k1 = "alpha-heap-map-key-over-twenty-three-bytes!".clone();
            let k2 = "beta-heap-map-key-over-twenty-three-bytes!!".clone();
            let k3 = "gamma-heap-map-key-over-twenty-three-bytes!".clone();

            m.insert(k1.clone(), "initial-alpha-value-over-twenty-three-bytes".clone());
            // Overwrite k1 checks old key/val drops cleanly.
            m.insert(k1.clone(), "updated-alpha-value-over-twenty-three-bytes".clone());

            m.upsert(k2.clone(), "default-beta-over-twenty-three-bytes!!".clone(), fun(mut v) {
                v = "should-not-run-on-insert".clone();
            });
            m.upsert(k2.clone(), "unused-default-over-twenty-three-bytes!!".clone(), fun(mut v) {
                v = v + "-appended";
            });

            m.with(k1, fun(v) { println(v); });
            m.with(k2, fun(v) { println(v); });

            // Numeric Robin Hood stress with growths + backward-shift remove.
            mut nums = Map<Int, String>.new();
            mut i = 0;
            while i < 64 {
                nums.insert(i * 17, "value-over-twenty-three-bytes-for-heap-drop".clone());
                i += 1;
            }
            mut j = 0;
            while j < 64 {
                if j % 2 == 0 {
                    match nums.remove(j * 17) {
                        case Some(_) {}
                        case None { println(-999); }
                    }
                }
                j += 1;
            }
            println(nums.len());
            println(nums.contains(17));
            println(nums.contains(34));

            mut cloned = nums.clone();
            cloned.with_mut(17, fun(mut s) {
                s = "cloned-only-heap-mutation-over-twenty-three-bytes".clone();
            });
            nums.with(17, fun(s) { println(s); });
            cloned.with(17, fun(s) { println(s); });

            // Also test Span keys and List<String> values.
            mut spans = Map<Span, List<String>>.new();
            let sp = Span.new(1, 3);
            spans.insert(sp, ["one-heap-elem-over-23-bytes!!", "two-heap-elem-over-23-bytes!!"]);
            println(spans.contains(Span.new(1, 3)));
            println(m.contains(k3));
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        "updated-alpha-value-over-twenty-three-bytes\ndefault-beta-over-twenty-three-bytes!!-appended\n32\ntrue\nfalse\nvalue-over-twenty-three-bytes-for-heap-drop\ncloned-only-heap-mutation-over-twenty-three-bytes\ntrue\nfalse\n"
    );
}

#[test]
fn rejects_pool_aliasing_for_borrows_and_moves() {
    assert_compile_fails(
        "remove on Pool inside for loop",
        r#"
            fun main() {
                mut p = Pool<Int>.new();
                let h = p.insert(1);
                for x in p {
                    p.remove(h);
                }
            }
        "#,
        "borrowed by a `for` loop",
    );
    assert_compile_fails(
        "aliasing inside Pool.with callback",
        r#"
            fun main() {
                mut p = Pool<Int>.new();
                let h = p.insert(1);
                p.with(h, fun(v) {
                    p.insert(v);
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "move non-Copy element out of Pool[h]",
        r#"
            fun eat(move s: String) {}
            fun main() {
                mut p = Pool<String>.new();
                let h = p.insert("long-heap-pool-entry-over-twenty-three-bytes!".clone());
                eat(move p[h]);
            }
        "#,
        "cannot move out of Pool element",
    );
    assert_compile_fails(
        "insert on immutable Pool",
        "fun main() { let p = Pool<Int>.new(); p.insert(1); }",
        "immutable binding",
    );
}

#[test]
fn asan_dense_pool_graph_for_mut_remove_and_clone() {
    let src = r#"
        struct Node {
            value: Int,
            tag: String,
            next: Option<Handle<Node>>,
        }

        fun main() {
            mut pool = Pool<Node>.new();
            let a = pool.insert(Node {
                value: 1,
                tag: "node-a-heap-string-over-twenty-three-bytes!".clone(),
                next: None,
            });
            let b = pool.insert(Node {
                value: 2,
                tag: "node-b-heap-string-over-twenty-three-bytes!".clone(),
                next: Some(a),
            });
            let c = pool.insert(Node {
                value: 3,
                tag: "node-c-heap-string-over-twenty-three-bytes!".clone(),
                next: Some(b),
            });

            for mut n in pool {
                n.value *= 10;
            }

            pool.with_pair_mut(a, c, fun(mut na, mut nc) {
                na.value += 5;
                nc.value += na.value;
            });

            // Map<Handle<Node>, Int> hashing + equality check.
            mut weights = Map<Handle<Node>, Int>.new();
            weights.insert(a, 100);
            weights.insert(c, 300);
            weights.with(c, fun(w) { println(w); });

            // O(1) swap-remove `b` and drop its removed Node payload cleanly.
            match pool.remove(b) {
                case Some(removed) {
                    println(removed.value);
                    println(removed.tag);
                }
                case None { println(-1); }
            }
            println(pool.contains(b));

            // Reuse free slot with higher generation; old `b` remains stale, `a` & `c` remain valid.
            let d = pool.insert(Node {
                value: 40,
                tag: "node-d-reused-slot-over-twenty-three-bytes".clone(),
                next: Some(c),
            });
            println(pool.contains(b));
            println(pool.contains(d));
            println(b == d);

            let cloned = pool.clone();
            pool.with_mut(c, fun(mut nc) {
                nc.tag = "mutated-original-c-over-twenty-three-bytes!!".clone();
            });
            pool.with(c, fun(nc) { println(nc.value); println(nc.tag); });
            cloned.with(c, fun(nc) { println(nc.tag); });
            println(pool[a].value);
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        "300\n20\nnode-b-heap-string-over-twenty-three-bytes!\nfalse\nfalse\ntrue\nfalse\n45\nmutated-original-c-over-twenty-three-bytes!!\nnode-c-heap-string-over-twenty-three-bytes!\n15\n"
    );
}

#[test]
fn runtime_panics_safely_on_stale_pool_handle_and_pair_mut() {
    let stale = r#"
        fun main() {
            mut p = Pool<Int>.new();
            let h1 = p.insert(10);
            match p.remove(h1) {
                case Some(_) {}
                case None {}
            }
            let h2 = p.insert(20);
            // Slot reused with bumped generation; `h1` must still panic safely!
            println(p[h1]);
            println(p[h2]);
        }
    "#;
    let out1 = compile_and_run_asan(stale);
    assert!(!out1.status.success());
    assert!(String::from_utf8_lossy(&out1.stdout).contains("noor panic: stale or invalid Handle"));

    let same = r#"
        fun main() {
            mut p = Pool<Int>.new();
            let h = p.insert(5);
            p.with_pair_mut(h, h, fun(mut a, mut b) {
                a += b;
            });
        }
    "#;
    let out2 = compile_and_run_asan(same);
    assert!(!out2.status.success());
    assert!(
        String::from_utf8_lossy(&out2.stdout).contains("noor panic: with_pair_mut handles must be distinct")
    );
}


#[test]
fn differential_o3_restrict_vs_no_restrict_and_niche_handle_layout() {
    let src = r#"
        struct Node {
            val: Int,
            next: Option<Handle<Node>>,
        }

        struct Pair {
            a: Int,
            b: Int,
        }

        fun accumulate(in step: Int, mut p: Pair, mut items: List<Int>) {
            p.a += step;
            p.b += p.a;
            for mut x in items {
                x += p.b;
            }
        }

        fun update_shared_counter(mut s: Shared<Mutex<Int>>, delta: Int) {
            s.with(fun(m) { m.lock(fun(mut v) { v += delta; }); });
        }

        fun main() {
            mut p = Pair { a: 2, b: 3 };
            mut items = [10, 20, 30];
            accumulate(4, mut p, mut items);
            println(items[0]);
            println(items[2]);

            mut s = Shared.new(Mutex.new(100));
            update_shared_counter(mut s, 25);
            s.with(fun(m) { println(m.get()); });

            // Exercise Option<Handle<Node>> across literal Some/None, Map.remove, and Pool.with.
            mut pool = Pool<Node>.new();
            let h1 = pool.insert(Node { val: 7, next: None });
            let h2 = pool.insert(Node { val: 14, next: Some(h1) });

            mut lookup = Map<Int, Handle<Node>>.new();
            lookup.insert(1, h1);
            lookup.insert(2, h2);

            match lookup.remove(2) {
                case Some(h) {
                    pool.with(h, fun(node) {
                        println(node.val);
                        match node.next {
                            case Some(prev) { println(pool[prev].val); }
                            case None { println(-1); }
                        }
                    });
                }
                case None { println(-2); }
            }
            match lookup.remove(99) {
                case Some(_) { println(-3); }
                case None { println(0); }
            }
        }
    "#;

    let run_o3 = |emit_restrict: bool, static_assert_niche: bool| -> String {
        let (mut c_code, _) =
            noor::compile_to_c_with_options(src, emit_restrict).expect("compile differential");
        if static_assert_niche {
            c_code.push_str(
                "\n_Static_assert(sizeof(noor_Option__Handle__Node) == 8 && sizeof(noor_Handle__Node) == 8, \"Option<Handle<T>> niche must be 8 bytes\");\n",
            );
        }
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir();
        let c_path = dir.join(format!("noor_diff_{pid}_{id}.c"));
        let bin_path = dir.join(format!("noor_diff_{pid}_{id}.{}", common::exe_ext()));
        let _guard = TempFiles {
            c_path: c_path.clone(),
            bin_path: bin_path.clone(),
        };
        fs::write(&c_path, &c_code).expect("write diff C");
        common::compile_c_file(&c_path, &bin_path, &c_code, None, Some("-O3"));
        let run = Command::new(&bin_path).output().expect("run diff bin");
        assert!(run.status.success());
        String::from_utf8(run.stdout)
            .expect("utf8 stdout")
            .replace("\r\n", "\n")
    };

    let expected = "19\n39\n125\n14\n7\n0\n";
    let out_restrict = run_o3(true, true);
    let out_no_restrict = run_o3(false, false);
    assert_eq!(out_restrict, expected);
    assert_eq!(out_no_restrict, expected);
    assert_eq!(run_asan_ok(src), expected);
}

#[test]
fn asan_layout_deduplication_shares_handle_and_list_codegen() {
    let src = r#"
        struct Alpha { a: Int }
        struct Beta { b: String }

        fun main() {
            mut pa: Pool<Alpha> = Pool.new();
            mut pb: Pool<Beta> = Pool.new();
            let ha = pa.insert(Alpha { a: 42 });
            let hb = pb.insert(Beta { b: "ok" });

            mut la: List<Handle<Alpha>> = List.new();
            mut lb: List<Handle<Beta>> = List.new();
            la.push(ha);
            lb.push(hb);

            let la_clone = la.clone();
            println(pa[la_clone[0]].a);
            println(pb[lb[0]].b);
        }
    "#;
    let c_code = noor::compile_to_c(src).expect("compile layout dedup test");
    assert!(c_code.contains("noor_Handle_raw"));
    assert!(c_code.contains("typedef noor_Handle_raw noor_Handle__Alpha;"));
    assert!(c_code.contains("typedef noor_Handle_raw noor_Handle__Beta;"));
    assert!(c_code.contains("#define noor_list_push_List__Handle__Beta noor_list_push_List__Handle__Alpha")
        || c_code.contains("#define noor_list_push_List__Handle__Alpha noor_list_push_List__Handle__Beta"));
    assert_eq!(run_asan_ok(src), "42\nok\n");
}

#[test]
fn asan_map_slot_handles_recursive_value_types() {
    let src = r#"
        struct PyFunc {
            name: String,
            env: Map<String, PyFunc>,
        }

        fun main() {
            mut inner: Map<String, PyFunc> = Map.new();
            inner.insert("x", PyFunc { name: "leaf", env: Map.new() });
            let f = PyFunc { name: "root", env: move inner };
            println(f.name);
            f.env.with("x", fun(v) {
                println(v.name);
            });
        }
    "#;
    assert_eq!(run_asan_ok(src), "root\nleaf\n");
}

#[test]
fn asan_list_with_split_mut_and_bounds() {
    let src = r#"
        fun main() {
            mut words = [
                "zero",
                "one_long_heap_allocated_string_payload",
                "two_long_heap_allocated_string_payload",
                "three"
            ];
            words.with_split_mut(2, fun(mut left, mut right) {
                left.push("inserted_left_long_heap_string_payload");
                right[0] = "mutated_right";
            });
            println(words.len());
            println(words[2]);
            println(words[3]);

            // Boundary splits: mid == 0 and mid == len
            words.with_split_mut(0, fun(mut left, mut right) {
                println(left.len());
                println(right.len());
            });
            let n = words.len();
            words.with_split_mut(n, fun(mut left, mut right) {
                println(left.len());
                println(right.len());
            });
        }
    "#;
    assert_eq!(
        run_asan_ok(src),
        "5\ninserted_left_long_heap_string_payload\nmutated_right\n0\n5\n5\n0\n"
    );

    let oob = r#"
        fun main() {
            mut xs = [1, 2, 3];
            xs.with_split_mut(4, fun(mut l, mut r) {
                println(l.len() + r.len());
            });
        }
    "#;
    let out = compile_and_run_asan(oob);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("noor panic: with_split_mut")
    );

    let neg = r#"
        fun main() {
            mut xs = [1, 2, 3];
            xs.with_split_mut(-1, fun(mut l, mut r) {
                println(l.len() + r.len());
            });
        }
    "#;
    let out_neg = compile_and_run_asan(neg);
    assert!(!out_neg.status.success());
    assert!(
        String::from_utf8_lossy(&out_neg.stdout).contains("noor panic: with_split_mut")
    );
}

#[test]
fn asan_list_with_split_mut_edge_cases_shrink_grow_nested_and_async() {
    let src = r#"
        task fun async_split() Int {
            mut nums = [1, 2, 3, 4];
            wait Task.yield_now();
            nums.with_split_mut(2, fun(mut left, mut right) {
                left.push(99);
                let _ = right.pop();
            });
            wait Task.yield_now();
            return nums.len();
        }

        fun main() {
            // 1. Empty list split at 0, growing both halves.
            mut empty: List<Int> = [];
            empty.with_split_mut(0, fun(mut l, mut r) {
                l.push(10);
                r.push(20);
            });
            println(empty.len());
            println(empty[0]);
            println(empty[1]);

            // 2. Non-trivial String elements: pop from left (drops heap string), grow right past cap.
            mut strs = [
                "keep_0_long_heap_string_payload_alpha",
                "drop_1_long_heap_string_payload_bravo",
                "keep_2_long_heap_string_payload_charlie"
            ];
            strs.with_split_mut(2, fun(mut left, mut right) {
                let _ = left.pop();
                for i in 0..10 {
                    right.push("extra_" + i.to_string() + "_long_heap_payload_suffix");
                }
            });
            println(strs.len());
            println(strs[0]);
            println(strs[1]);
            println(strs[11]);

            // 3. Nested with_split_mut.
            mut nested = [1, 2, 3, 4, 5];
            nested.with_split_mut(2, fun(mut l, mut r) {
                r.with_split_mut(1, fun(mut rl, mut rr) {
                    rl[0] = 300;
                    rr.push(600);
                    let _ = l.len();
                });
            });
            println(nested.len());
            println(nested[2]);
            println(nested[5]);

            // 4. Inside task fun across wait points.
            println(Task.run(async_split()));
        }
    "#;
    assert_eq!(
        run_asan_ok(src),
        "2\n10\n20\n12\nkeep_0_long_heap_string_payload_alpha\nkeep_2_long_heap_string_payload_charlie\nextra_9_long_heap_payload_suffix\n6\n300\n600\n4\n"
    );

    assert_compile_fails(
        "with_split_mut_rejects_capturing_outer_list",
        r#"
            fun main() {
                mut xs = [1, 2, 3];
                xs.with_split_mut(1, fun(mut l, mut r) {
                    println(xs.len() + l.len() + r.len());
                });
            }
        "#,
        "aliasing violation",
    );
}




#[test]
fn asan_map_keys_is_empty_and_primitive_to_string() {
    let src = r#"
        fun main() {
            let empty_s = "";
            let nonempty_s = "hi";
            println("str_empty={},{}", empty_s.is_empty(), nonempty_s.is_empty());

            mut nums: List<Int> = List<Int>.new();
            println("list_empty1={}", nums.is_empty());
            nums.push(10);
            println("list_empty2={}", nums.is_empty());

            mut m: Map<String, Int> = Map<String, Int>.new();
            println("map_empty1={}", m.is_empty());
            m.insert("alpha-heap-key-longer-than-23-bytes!!", 10);
            m.insert("beta-heap-key-longer-than-23-bytes!!", 20);
            println("map_empty2={}", m.is_empty());

            let ks = m.keys();
            mut total = 0;
            for k in ks {
                m.with(k, fun(in v) {
                    total += v;
                });
            }
            println("keys_len={} sum={}", ks.len(), total);

            mut p: Pool<Int> = Pool<Int>.new();
            println("pool_empty1={}", p.is_empty());
            let _h = p.insert(99);
            println("pool_empty2={}", p.is_empty());

            let u16v: UInt16 = 8080 as UInt16;
            let i8v: Int8 = -12 as Int8;
            let f32v: Float32 = 2.5 as Float32;
            let b: Bool = true;
            println("{},{},{},{}", u16v.to_string(), i8v.to_string(), f32v.to_string(), b.to_string());
        }
    "#;
    let out = run_asan_ok(src);
    assert_eq!(
        out,
        concat!(
            "str_empty=true,false\n",
            "list_empty1=true\n",
            "list_empty2=false\n",
            "map_empty1=true\n",
            "map_empty2=false\n",
            "keys_len=2 sum=30\n",
            "pool_empty1=true\n",
            "pool_empty2=false\n",
            "8080,-12,2.5,true\n",
        )
    );
}

#[test]
fn asan_try_get_try_slice_and_scoped_with_projections() {
    let src = r#"
        struct Counter {
            name: String,
            hits: Int,
        }

        fun main() {
            // 1. String.try_slice (valid + out-of-bounds)
            let text = "hello_noor_world_long_string_buffer";
            match text.try_slice(Span.new(6, 4)) {
                case Some(sub) { println(sub); }
                case None { println("bad"); }
            }
            match text.try_slice(Span.new(50, 4)) {
                case Some(_) { println("bad"); }
                case None { println("oob-none"); }
            }

            // 2. List.try_get, Map.try_get, Pool.try_get (Copy values)
            let xs = [10, 20, 30];
            println(xs.try_get(1) ?? -1);
            println(xs.try_get(9) ?? -1);
            println(xs.try_get(-1) ?? -1);

            mut scores = Map<String, Int>.new();
            scores.insert("ada", 99);
            println(scores.try_get("ada") ?? -1);
            println(scores.try_get("missing") ?? -1);

            mut nums = Pool<Int>.new();
            let h1 = nums.insert(77);
            let h2 = nums.insert(88);
            let _ = nums.remove(h2);
            println(nums.try_get(h1) ?? -1);
            println(nums.try_get(h2) ?? -1);

            // 3. Scoped `with` borrow projections (zero-clone read & mut on Map and Pool)
            mut counters = Map<String, Counter>.new();
            counters.insert("req", Counter { name: "requests_total_heap_name", hits: 1 });

            with mut c = counters["req"] {
                c.hits += 41;
            }
            with c = counters["req"] {
                println(c.name + ":" + c.hits.to_string());
            }
            // Missing key safely skips block without panicking
            mut touched = false;
            with c = counters["nope"] {
                let _ = c.hits;
                touched = true;
            }
            println(touched);

            mut nodes = Pool<Counter>.new();
            let nh = nodes.insert(Counter { name: "pool_node_heap_name_long", hits: 5 });
            with mut n = nodes[nh] {
                n.hits *= 2;
            }
            with n = nodes[nh] {
                println(n.name + ":" + n.hits.to_string());
            }
            let _ = nodes.remove(nh);
            println(nodes.contains(nh));
        }
    "#;
    let out = run_asan_ok(src);
    assert_eq!(
        out,
        "noor\noob-none\n20\n-1\n-1\n99\n-1\n77\n-1\nrequests_total_heap_name:42\nfalse\npool_node_heap_name_long:10\nfalse\n"
    );
}

#[test]
fn rejects_non_copy_try_get_and_aliased_with_projection() {
    assert_compile_fails(
        "non_copy_map_try_get",
        r#"
        fun main() {
            mut m = Map<String, String>.new();
            m.insert("k", "val");
            let _ = m.try_get("k");
        }
        "#,
        "Copy",
    );

    assert_compile_fails(
        "aliased_with_projection",
        r#"
        fun main() {
            mut m = Map<String, String>.new();
            m.insert("k", "val");
            with mut v = m["k"] {
                m.insert("other", "boom");
                let _ = v.len();
            }
        }
        "#,
        "aliasing violation",
    );
}

#[test]
fn asan_option_arenaref_niche_layout_and_matching() {
    let src = r#"
        struct Item {
            val: Int,
            next: Option<ArenaRef<Item>>,
        }

        fun main() {
            with a = Arena.new() {
                let first = a.alloc(Item { val: 10, next: None });
                let second = a.alloc(Item { val: 20, next: Some(first) });
                let empty: ArenaRef<Item>? = None;
                let picked = empty ?? second;
                if let r = Some(picked) {
                    println(a.get(r).val);
                }
                match a.get(second).next {
                    case Some(prev) {
                        println(a.get(prev).val);
                    }
                    case None {
                        println(-1);
                    }
                }
                match a.get(first).next {
                    case Some(_) {
                        println(999);
                    }
                    case None {
                        println(0);
                    }
                }
                match empty {
                    case Some(_) {
                        println(888);
                    }
                    case None {
                        println(1);
                    }
                }
            }
        }
    "#;
    let c_code = noor::compile_to_c(src).expect("compile Option<ArenaRef<Item>>");
    assert!(
        c_code.contains("struct noor_Option__ArenaRef__Item {\n    unsigned long long gen;\n    unsigned int chunk;\n    unsigned int off;\n};"),
        "expected niche-packed 16-byte Option<ArenaRef<Item>> struct:\n{c_code}"
    );
    let checked = format!(
        "{c_code}\n_Static_assert(sizeof(noor_Option__ArenaRef__Item) == 16 && sizeof(noor_ArenaRef__Item) == 16, \"Option<ArenaRef<T>> niche must be 16 bytes\");\n"
    );
    let id = common::TEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir();
    let c_path = dir.join(format!("noor_arenaref_niche_{pid}_{id}.c"));
    let bin_path = dir.join(format!("noor_arenaref_niche_{pid}_{id}.{}", exe_ext()));
    let _guard = common::TempFiles {
        c_path: c_path.clone(),
        bin_path: bin_path.clone(),
    };
    std::fs::write(&c_path, &checked).expect("write niche C");
    compile_c_file(
        &c_path,
        &bin_path,
        &checked,
        Some("-fsanitize=address,undefined"),
        None,
    );
    let out = std::process::Command::new(&bin_path)
        .output()
        .expect("run niche binary");
    assert!(
        out.status.success(),
        "niche binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "20\n10\n0\n1\n"
    );
}

#[test]
fn asan_list_with_capacity_reserve_clear_truncate() {
    let src = r#"
        fun main() {
            mut nums: List<Int> = List<Int>.with_capacity(8);
            println(nums.len());
            nums.reserve(32);
            nums.reserve(0);
            for i in 0..10 {
                nums.push(i * 10);
            }
            println(nums.len());
            nums.truncate(100);
            println(nums.len());
            nums.truncate(4);
            println(nums.len());
            println(nums[3]);
            nums.clear();
            println(nums.len());
            nums.push(777);
            println(nums[0]);

            // Zero capacity works cleanly without allocation.
            mut empty: List<Int> = List<Int>.with_capacity(0);
            empty.push(42);
            println(empty[0]);

            // Non-trivial heap String elements must drop deterministically on truncate/clear.
            mut strs = List<String>.with_capacity(4);
            strs.push("alpha_long_heap_allocated_string_payload_0");
            strs.push("bravo_long_heap_allocated_string_payload_1");
            strs.push("charlie_long_heap_allocated_string_payload_2");
            strs.push("delta_long_heap_allocated_string_payload_3");
            strs.truncate(2);
            println(strs.len());
            println(strs[1]);
            strs.clear();
            println(strs.len());
            strs.push("reused_long_heap_allocated_string_payload_4");
            println(strs[0]);
        }
    "#;
    assert_eq!(
        run_asan_ok(src),
        concat!(
            "0\n10\n10\n4\n30\n0\n777\n42\n2\n",
            "bravo_long_heap_allocated_string_payload_1\n0\n",
            "reused_long_heap_allocated_string_payload_4\n"
        )
    );

    for (name, bad_src, expected) in [
        (
            "with_capacity_negative",
            "fun main() { let _x = List<Int>.with_capacity(-1); }",
            "non-negative capacity",
        ),
        (
            "reserve_negative",
            "fun main() { mut x: List<Int> = [1]; x.reserve(-5); }",
            "non-negative count",
        ),
        (
            "truncate_negative",
            "fun main() { mut x: List<Int> = [1]; x.truncate(-1); }",
            "non-negative length",
        ),
    ] {
        let out = compile_and_run_asan(bad_src);
        assert!(!out.status.success(), "{name} should panic");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(combined.contains(expected), "{name}: got:\n{combined}");
    }

    assert_compile_fails(
        "list_clear_immutable",
        "fun main() { let xs = [1, 2]; xs.clear(); }",
        "immutable",
    );
    assert_compile_fails(
        "list_clear_in_for",
        "fun main() { mut xs = [1, 2]; for x in xs { xs.clear(); println(x); } }",
        "borrowed by a `for` loop",
    );
    assert_compile_fails(
        "list_reserve_in_for",
        "fun main() { mut xs = [1, 2]; for x in xs { xs.reserve(4); println(x); } }",
        "borrowed by a `for` loop",
    );
    assert_compile_fails(
        "list_truncate_in_for",
        "fun main() { mut xs = [1, 2]; for x in xs { xs.truncate(0); println(x); } }",
        "borrowed by a `for` loop",
    );
}

#[test]
fn asan_list_with_split_mut_zero_copy_fast_path() {
    let src_view = r#"
        fun add_one(mut xs: List<Int>) {
            for i in 0..xs.len() {
                xs[i] += 1;
            }
        }

        fun main() {
            mut nums = [10, 20, 30, 40, 50];
            nums.with_split_mut(2, fun(mut left, mut right) {
                left.swap(0, 1);
                add_one(mut right);
            });
            println("{},{},{},{},{}", nums[0], nums[1], nums[2], nums[3], nums[4]);

            // Boundary splits on empty and non-empty lists (zero UB on NULL/end pointers).
            mut empty: List<Int> = [];
            empty.with_split_mut(0, fun(mut l, mut r) {
                println("{},{}", l.len(), r.len());
            });
            nums.with_split_mut(0, fun(mut l, mut r) {
                r[0] = 99;
                println("{},{}", l.len(), r.len());
            });
            nums.with_split_mut(5, fun(mut l, mut r) {
                l[4] = 88;
                println("{},{}", l.len(), r.len());
            });
            println("{},{}", nums[0], nums[4]);

            // Non-trivial String overwrite inside zero-copy split.
            mut words = [
                "left_old_long_heap_string_payload_alpha",
                "right_old_long_heap_string_payload_bravo"
            ];
            words.with_split_mut(1, fun(mut l, mut r) {
                l[0] = "left_new_long_heap_string_payload_gamma";
                r[0] = "right_new_long_heap_string_payload_delta";
            });
            println(words[0]);
            println(words[1]);
        }
    "#;
    let c_code = noor::compile_to_c(src_view).expect("compile");
    let main_body = c_code
        .split("void noor_main(void) {")
        .nth(1)
        .expect("noor_main definition");
    assert!(
        main_body.contains("noor_list_with_split_mut_view_List__Int("),
        "expected non-resizing with_split_mut to use zero-copy view helper:\n{main_body}"
    );
    assert!(
        !main_body.contains("noor_list_with_split_mut_List__Int("),
        "expected no allocating with_split_mut calls in noor_main:\n{main_body}"
    );
    assert_eq!(
        run_asan_ok(src_view),
        concat!(
            "20,10,31,41,51\n",
            "0,0\n",
            "0,5\n",
            "5,0\n",
            "99,88\n",
            "left_new_long_heap_string_payload_gamma\n",
            "right_new_long_heap_string_payload_delta\n"
        )
    );

    // Resizing callbacks (push/clear/truncate) must still use the allocating path.
    let src_resize = r#"
        fun main() {
            mut xs = [1, 2, 3, 4];
            xs.with_split_mut(2, fun(mut l, mut r) {
                l.clear();
                r.push(99);
            });
            println("{},{},{}", xs.len(), xs[0], xs[2]);
        }
    "#;
    let c_resize = noor::compile_to_c(src_resize).expect("compile");
    let resize_main = c_resize
        .split("void noor_main(void) {")
        .nth(1)
        .expect("noor_main definition");
    assert!(
        resize_main.contains("noor_list_with_split_mut_List__Int("),
        "expected resizing with_split_mut to keep allocating path:\n{resize_main}"
    );
    assert_eq!(run_asan_ok(src_resize), "3,3,99\n");
}
