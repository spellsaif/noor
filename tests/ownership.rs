mod common;

use common::*;

#[test]
fn rejects_use_after_move_direct_let_return_and_struct_lit() {
    assert_compile_fails(
        "use after move in let",
        r#"
        fun main() {
            let s = "hello world that exceeds twenty three bytes";
            let t = s;
            println(s);
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "double move in same call",
        r#"
        fun take_two(move a: String, move b: String) {}
        fun main() {
            let s = "hello";
            take_two(move s, move s);
        }
        "#,
        "aliasing violation",
    );

    assert_compile_fails(
        "move then borrow in same struct literal",
        r#"
        struct Pair { first: String, second: String, }
        fun main() {
            let s = "hello";
            let p = Pair { first: move s, second: s.clone() };
            println(p.first);
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "return move after conditional move",
        r#"
        fun consume(move s: String) {}
        fun make_and_fail(cond: Bool) String {
            let s = "abc";
            if cond {
                consume(move s);
            }
            return move s;
        }
        fun main() {}
        "#,
        "use of moved",
    );
}

#[test]
fn rejects_conditional_use_after_move_in_if_and_match() {
    assert_compile_fails(
        "use after conditional if move",
        r#"
        fun consume(move s: String) {}
        fun main() {
            let s = "conditional";
            if true {
                consume(move s);
            }
            println(s);
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "use after match arm move",
        r#"
        fun consume(move s: String) {}
        fun main() {
            let s = "match_target";
            let opt = Some(1);
            match opt {
                case Some(v) { consume(move s); }
                case None {}
            }
            println(s);
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "double match moving out of Option<String>",
        r#"
        fun main() {
            let opt = Some("a heap allocated string longer than 23 bytes!");
            match opt {
                case Some(s) { println(s); }
                case None {}
            }
            match opt {
                case Some(s) { println(s); }
                case None {}
            }
        }
        "#,
        "use of moved",
    );
}

#[test]
fn rejects_loop_moves_and_moving_borrowed_bindings() {
    assert_compile_fails(
        "move outer string in while loop",
        r#"
        fun consume(move s: String) {}
        fun main() {
            let s = "loop";
            mut i = 0;
            while i < 2 {
                consume(move s);
                i += 1;
            }
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "move outer string in for loop",
        r#"
        fun consume(move s: String) {}
        fun main() {
            let s = "outer";
            let nums = [1, 2];
            for n in nums {
                consume(move s);
            }
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "move out of `in` borrowed parameter",
        r#"
        fun steal(in s: String) String {
            return move s;
        }
        fun main() {}
        "#,
        "cannot move out of borrowed parameter",
    );

    assert_compile_fails(
        "move out of `mut` borrowed parameter",
        r#"
        fun steal_mut(mut s: String) String {
            return move s;
        }
        fun main() {}
        "#,
        "cannot move out of borrowed parameter",
    );

    assert_compile_fails(
        "move out of `for` loop element",
        r#"
        fun main() {
            let words = ["one", "two"];
            for w in words {
                let stolen = w;
                println(stolen);
            }
        }
        "#,
        "cannot move out of borrowed parameter",
    );

    assert_compile_fails(
        "move out of `match` on borrowed `in` param",
        r#"
        fun inspect(in opt: Option<String>) {
            match opt {
                case Some(s) { println(s); }
                case None {}
            }
        }
        fun main() {}
        "#,
        "cannot move out of borrowed",
    );
}

#[test]
fn rejects_indexed_moves_partial_drop_moves_and_aliasing_traps() {
    assert_compile_fails(
        "implicit move out of List<String> index",
        r#"
        fun main() {
            let words = ["a", "b"];
            let s = words[0];
            println(s);
        }
        "#,
        "cannot move out of indexed List element",
    );

    assert_compile_fails(
        "explicit move out of List<String> index",
        r#"
        fun main() {
            let words = ["a", "b"];
            let s = move words[0];
            println(s);
        }
        "#,
        "cannot move out of indexed List element",
    );

    assert_compile_fails(
        "partial move out of custom drop struct",
        r#"
        struct Guarded { a: String, b: String, }
        impl Guarded {
            fun drop(mut self) { println(self.b); }
        }
        fun main() {
            let g = Guarded { a: "a", b: "b" };
            let x = move g.a;
            println(x);
        }
        "#,
        "custom `drop`",
    );

    assert_compile_fails(
        "use whole struct after partial move",
        r#"
        struct Pair { a: String, b: String, }
        fun consume(move p: Pair) {}
        fun main() {
            let p = Pair { a: "x", b: "y" };
            let x = move p.a;
            consume(move p);
        }
        "#,
        "use of moved",
    );

    assert_compile_fails(
        "same-root indexed mut aliasing",
        r#"
        fun swap_ints(mut a: Int, mut b: Int) {}
        fun main() {
            mut data = [1, 2, 3];
            let i = 1;
            swap_ints(mut data[0], mut data[i]);
        }
        "#,
        "aliasing violation",
    );

    assert_compile_fails(
        "passing borrowed element while mutating same list",
        r#"
        fun inspect_and_push(s: String, mut list: List<String>) {
            println(s);
            list.push("x");
        }
        fun main() {
            mut words = ["a", "b"];
            inspect_and_push(words[0], mut words);
        }
        "#,
        "aliasing violation",
    );

    assert_compile_fails(
        "mutating and borrowing parent/child struct places",
        r#"
        struct Inner { v: Int, }
        struct Outer { inner: Inner, }
        fun f(mut o: Outer, i: Inner) {}
        fun main() {
            mut o = Outer { inner: Inner { v: 1 } };
            f(mut o, o.inner);
        }
        "#,
        "aliasing violation",
    );
}

#[test]
fn rejects_iterator_invalidation_and_immutability_violations() {
    assert_compile_fails(
        "push during for loop",
        r#"
        fun main() {
            mut nums = [1, 2, 3];
            for x in nums {
                nums.push(x);
            }
        }
        "#,
        "borrowed by a `for` loop",
    );

    assert_compile_fails(
        "pop during for loop",
        r#"
        fun main() {
            mut nums = [1, 2, 3];
            for x in nums {
                nums.pop();
            }
        }
        "#,
        "borrowed by a `for` loop",
    );

    assert_compile_fails(
        "move list during for loop",
        r#"
        fun take(move l: List<Int>) {}
        fun main() {
            let nums = [1, 2, 3];
            for x in nums {
                take(move nums);
            }
        }
        "#,
        "borrowed by a `for` loop",
    );

    assert_compile_fails(
        "for mut on immutable list",
        r#"
        fun main() {
            let nums = [1, 2, 3];
            for mut x in nums {
                x += 1;
            }
        }
        "#,
        "immutable binding",
    );

    assert_compile_fails(
        "mutate immutable for loop element",
        r#"
        fun main() {
            let nums = [1, 2, 3];
            for x in nums {
                x += 1;
            }
        }
        "#,
        "immutable binding",
    );
}

// ============================================================================
// 2. Runtime ASan / LeakSanitizer / UBSan Safety & Panic Verification
// ============================================================================

#[test]
fn asan_drop_flags_branches_loops_and_early_returns() {
    let src = r#"
        struct Tracker { id: Int, tag: String, }
        impl Tracker {
            fun new(id: Int, move tag: String) Tracker {
                return Tracker { id: id, tag: move tag };
            }
            fun drop(mut self) {
                println(self.id);
            }
        }

        fun consume(move t: Tracker) {
            println(t.tag);
        }

        fun branch_and_early_return(cond: Bool, early: Bool) Int {
            let a = Tracker.new(100, "a-longer-than-twenty-three-byte-heap-string");
            mut b = Tracker.new(200, "b-longer-than-twenty-three-byte-heap-string");
            if early {
                return a.id + b.id;
            }
            if cond {
                consume(move a);
            } else {
                b = Tracker.new(300, "c-longer-than-twenty-three-byte-heap-string");
            }
            return b.id;
        }

        fun loop_break_move(stop_at: Int) {
            let held = Tracker.new(400, "held-longer-than-twenty-three-byte-heap-string");
            mut i = 0;
            while i < 4 {
                let iter_item = Tracker.new(500 + i, "iter-longer-than-twenty-three-byte-heap-string");
                if i == stop_at {
                    consume(move held);
                    break;
                }
                i += 1;
            }
        }

        fun main() {
            println(branch_and_early_return(false, true));
            println(branch_and_early_return(true, false));
            println(branch_and_early_return(false, false));
            loop_break_move(2);
            loop_break_move(99);
        }
    "#;

    let stdout = run_asan_ok(src);
    let expected = [
        // branch_and_early_return(false, true): drops b (200), a (100), prints 300
        "200",
        "100",
        "300",
        // branch_and_early_return(true, false): consumes a (drops 100 inside consume), drops b (200), prints 200
        "a-longer-than-twenty-three-byte-heap-string",
        "100",
        "200",
        "200",
        // branch_and_early_return(false, false): overwrites b (drops 200), drops b (300), drops a (100), prints 300
        "200",
        "300",
        "100",
        "300",
        // loop_break_move(2): iter 0 (drops 500), iter 1 (drops 501), iter 2 consumes held (400), breaks (drops 502)
        "500",
        "501",
        "held-longer-than-twenty-three-byte-heap-string",
        "400",
        "502",
        // loop_break_move(99): iters 0..3 drop 500..503, then held drops (400)
        "500",
        "501",
        "502",
        "503",
        "400",
        "",
    ]
    .join("\n");
    assert_eq!(stdout, expected);
}

#[test]
fn asan_nested_collections_temporaries_and_wildcard_match_drops() {
    let src = r#"
        fun make_res(ok: Bool) Result<List<String>, String> {
            if ok {
                mut xs = List<String>.new();
                xs.push("short");
                xs.push("this is a heap allocated string inside a list!");
                return Ok(move xs);
            }
            return Err("an error string that also exceeds twenty-three bytes!");
        }

        fun main() {
            // Wildcard arm must drop unmatched Err(String) without leaking.
            match make_res(false) {
                case Ok(list) { println(list.len()); }
                case Err(_) { println("ignored-err"); }
            }

            // Ok(list) moved into arm, cloned, mutated, and dropped.
            match make_res(true) {
                case Ok(mut list) {
                    let copy = list.clone();
                    list[1] = "another long heap string replacing previous entry!!";
                    println(copy.len());
                    println(list[1]);
                }
                case _ { println("unreachable"); }
            }

            // Temporary heap string concatenations in loops and conditions must not leak.
            mut i = 0;
            while (i < 3) && (("prefix-" + "suffix-over-23-bytes-long!").len() > 10) {
                println("temp-" + "concatenation-over-twenty-three-bytes!");
                i += 1;
            }
        }
    "#;

    let stdout = run_asan_ok(src);
    assert!(stdout.contains("ignored-err\n"));
    assert!(stdout.contains("2\nanother long heap string replacing previous entry!!\n"));
    assert_eq!(
        stdout
            .lines()
            .filter(|l| *l == "temp-concatenation-over-twenty-three-bytes!")
            .count(),
        3
    );
}

#[test]
fn asan_conditional_partial_struct_moves_and_field_drop_flags() {
    let src = r#"
        struct Res { id: Int, text: String, }
        impl Res {
            fun drop(mut self) { println(self.id); }
        }
        struct Pair { first: Res, second: Res, }

        fun take(move r: Res) {}

        fun test_partial(cond: Bool) {
            let p = Pair {
                first: Res { id: 11, text: "first-heap-string-over-twenty-three-bytes" },
                second: Res { id: 22, text: "second-heap-string-over-twenty-three-bytes" },
            };
            if cond {
                take(move p.first);
            }
        }

        fun main() {
            test_partial(true);
            test_partial(false);
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(stdout, "11\n22\n22\n11\n");
}

#[test]
fn runtime_panics_safely_on_out_of_bounds_index_and_swap() {
    let oob_high = r#"
        fun main() {
            let xs = [10, 20, 30];
            println(xs[3]);
        }
    "#;
    let out1 = compile_and_run_asan(oob_high);
    assert!(!out1.status.success());
    assert!(String::from_utf8_lossy(&out1.stdout).contains("noor panic: list index out of bounds"));

    let oob_neg = r#"
        fun main() {
            mut xs = [10, 20];
            xs.swap(-1, 0);
        }
    "#;
    let out2 = compile_and_run_asan(oob_neg);
    assert!(!out2.status.success());
    assert!(String::from_utf8_lossy(&out2.stdout).contains("noor panic: list index out of bounds"));
}

#[test]
fn rejects_callback_escaping_capture_aliasing_and_capture_moves() {
    assert_compile_fails(
        "store callback literal in let",
        "fun main() { let cb = fun() { println(1); }; }",
        "cannot escape",
    );
    assert_compile_fails(
        "store callback in struct",
        "struct Bad { f: fun(Int), } fun main() {}",
        "callback types (`fun(...)`)",
    );
    assert_compile_fails(
        "store callback in List",
        "fun main() { let xs = List<fun(Int)>.new(); }",
        "callback types (`fun(...)`)",
    );
    assert_compile_fails(
        "return callback type",
        "fun bad() fun(Int) {} fun main() {}",
        "callback types (`fun(...)`)",
    );
    assert_compile_fails(
        "escape callback param via let",
        "fun bad(cb: fun(Int)) { let x = cb; } fun main() {}",
        "cannot escape",
    );
    assert_compile_fails(
        "capture aliasing with List.with_pair_mut receiver",
        r#"
            fun main() {
                mut xs = [10, 20, 30];
                xs.with_pair_mut(0, 1, fun(mut a, mut b) {
                    a += xs.len();
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "capture aliasing with mut sibling arg",
        r#"
            fun update(mut x: Int, cb: fun(mut Int)) { cb(mut x); }
            fun main() {
                mut x = 1;
                update(mut x, fun(mut a) { x += 1; a += 1; });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "move captured non-Copy outer variable",
        r#"
            fun call_once(cb: fun()) { cb(); }
            fun eat(move s: String) {}
            fun main() {
                let s = "heap-string-over-twenty-three-bytes!".clone();
                call_once(fun() {
                    eat(move s);
                });
            }
        "#,
        "cannot move out of borrowed parameter or captured variable",
    );
}

#[test]
fn asan_scoped_callbacks_captures_forwarding_and_with_pair_mut() {
    let src = r#"
        struct Counter { total: Int, label: String, }

        fun apply_int(mut x: Int, cb: fun(mut Int)) {
            cb(mut x);
        }

        fun forward_apply(mut x: Int, cb: fun(mut Int)) {
            apply_int(mut x, cb);
        }

        fun map_sum(in xs: List<Int>, f: fun(Int) Int) Int {
            mut sum = 0;
            for item in xs {
                sum += f(item);
            }
            return sum;
        }

        fun for_each<T>(in xs: List<T>, cb: fun(in T)) {
            for item in xs {
                cb(item);
            }
        }

        fun mutate_str(mut s: String, cb: fun(mut String)) {
            cb(mut s);
        }

        fun main() {
            mut c = Counter { total: 10, label: "start-label-over-twenty-three-bytes" };
            let factor = 3;
            forward_apply(mut c.total, fun(mut v) {
                v += factor * 2;
            });
            println(c.total);

            let nums = [1, 2, 3, 4];
            let weighted = map_sum(nums, fun(n) {
                return n * factor;
            });
            println(weighted);

            mut acc = 0;
            for_each<Int>(nums, fun(n) {
                acc += n;
            });
            println(acc);

            mut msg = "initial-heap-string-over-twenty-three-bytes".clone();
            mutate_str(mut msg, fun(mut s) {
                s = "replaced-inside-callback-over-twenty-three-bytes";
            });
            println(msg);

            mut words = [
                "alpha-heap-string-over-twenty-three-bytes!",
                "beta-heap-string-over-twenty-three-bytes!!",
                "gamma-heap-string-over-twenty-three-bytes!"
            ];
            mut ops = 0;
            words.with_pair_mut(0, 2, fun(mut a, mut b) {
                let tmp = a.clone();
                a = b.clone();
                b = move tmp;
                ops += 1;
            });
            println(words[0]);
            println(words[2]);
            println(ops);
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        "16\n30\n10\nreplaced-inside-callback-over-twenty-three-bytes\ngamma-heap-string-over-twenty-three-bytes!\nalpha-heap-string-over-twenty-three-bytes!\n1\n"
    );
}

#[test]
fn runtime_panics_safely_on_with_pair_mut_same_index_and_oob() {
    let same_idx = r#"
        fun main() {
            mut xs = [10, 20, 30];
            xs.with_pair_mut(1, 1, fun(mut a, mut b) {
                a += 1;
                b += 1;
            });
        }
    "#;
    let out1 = compile_and_run_asan(same_idx);
    assert!(!out1.status.success());
    assert!(
        String::from_utf8_lossy(&out1.stdout)
            .contains("noor panic: with_pair_mut indices must be distinct")
    );

    let oob_idx = r#"
        fun main() {
            mut xs = [10, 20];
            xs.with_pair_mut(0, 5, fun(mut a, mut b) {
                a += b;
            });
        }
    "#;
    let out2 = compile_and_run_asan(oob_idx);
    assert!(!out2.status.success());
    assert!(
        String::from_utf8_lossy(&out2.stdout).contains("noor panic: list index out of bounds")
    );
}

#[test]
fn asan_short_circuit_and_conditional_reinit_drops() {
    let src = r#"
        fun consume_ok(move s: String) Bool {
            println(s.len());
            return true;
        }

        fun main() {
            // 1. Short-circuit `&&`: false skips RHS move (s must still drop at scope exit).
            let s1 = "short-circuit-skipped-over-twenty-three-bytes!";
            if false && consume_ok(move s1) {
                println(999);
            }

            // 2. Short-circuit `&&`: true executes RHS move (s2 must NOT double-drop).
            let s2 = "short-circuit-taken-over-twenty-three-bytes!!";
            if true && consume_ok(move s2) {
                println(1);
            }

            // 3. Short-circuit `||`: true skips RHS move; false takes RHS move.
            let s3 = "short-circuit-or-skipped-over-twenty-three!";
            if true || consume_ok(move s3) {
                println(2);
            }
            let s4 = "short-circuit-or-taken-over-twenty-three!!";
            if false || consume_ok(move s4) {
                println(3);
            }

            // 4. Re-initialization after conditional move (must cover all paths before reuse).
            mut m = "initial-reinit-heap-string-over-twenty-three!";
            let flag = true;
            if flag {
                let _ = consume_ok(move m);
            }
            m = "reinitialized-heap-string-over-twenty-three!!";
            // Self-referential SSO->Heap reassignment on live binding:
            mut acc = "prefix:";
            acc = acc + m;
            println(acc.len());
        }
    "#;
    assert_eq!(run_asan_ok(src), "45\n1\n2\n42\n3\n45\n52\n");

    assert_compile_fails(
        "rejects_use_after_conditional_reinit_only_on_one_branch",
        r#"
            fun consume(move s: String) {}
            fun main() {
                mut m = "heap-string-over-twenty-three-bytes-for-test!";
                let flag = true;
                if flag {
                    consume(move m);
                }
                if flag {
                    m = "only-reinitialized-on-one-branch-string!";
                }
                println(m);
            }
        "#,
        "use of moved or partially moved value 'm'",
    );
}

#[test]
fn asan_nested_callbacks_and_loop_break_continue_cleanup() {
    let src = r#"
        fun invoke(cb: fun()) {
            cb();
        }

        fun main() {
            // 3-level nested callbacks capturing and mutating outer bindings.
            mut total = 0;
            mut label = "start";
            invoke(fun() {
                total += 10;
                invoke(fun() {
                    total += 20;
                    invoke(fun() {
                        total += 12;
                        label = label + "-deep-nested-callback-over-twenty-three!";
                    });
                });
            });
            println(total);
            println(label.len());

            // `continue` and `break` inside loop with heap locals and `with` Arena.
            mut i = 0;
            mut kept = 0;
            while i < 6 {
                i += 1;
                let iter_heap = "per-iteration-heap-string-over-twenty-three-bytes!";
                with scratch = Arena.new() {
                    let sp = scratch.alloc_str(iter_heap.clone());
                    if i % 2 == 0 {
                        continue;
                    }
                    kept += scratch.slice(sp).len();
                    if i == 5 {
                        break;
                    }
                }
            }
            println(kept);
        }
    "#;
    assert_eq!(run_asan_ok(src), "42\n45\n150\n");
}

#[test]
fn rejects_nested_callback_capture_aliasing() {
    assert_compile_fails(
        "nested_callback_aliases_same_mut_root",
        r#"
            fun call_two(a: fun(), b: fun()) { a(); b(); }
            fun main() {
                mut x = 1;
                call_two(
                    fun() {
                        call_two(fun() { x += 1; }, fun() { x += 2; });
                    },
                    fun() {},
                );
            }
        "#,
        "aliasing violation",
    );
}

#[test]
fn asan_traits_and_generic_constraints() {
    let out = run_asan_ok(
        r#"
            trait Describable {
                fun describe(in self) String;
            }

            struct Item {
                id: Int,
                tag: String,
            }

            impl Item: Describable {
                fun describe(in self) String {
                    return self.tag + ":" + self.id.to_string();
                }
            }

            fun render<T: Describable + Send + Clone>(in val: T) String {
                let cloned = val.clone();
                return cloned.describe();
            }

            fun main() {
                let item = Item { id: 7, tag: "noor" };
                println(render<Item>(item));
            }
        "#,
    );
    assert_eq!(out.trim(), "noor:7");
}

#[test]
fn rejects_missing_trait_or_constraint_impl() {
    assert_compile_fails(
        "missing_trait_method",
        r#"
            trait Named {
                fun name(in self) String;
            }
            struct Blank { x: Int }
            impl Blank: Named {}
            fun main() {}
        "#,
        "missing method",
    );

    assert_compile_fails(
        "unsatisfied_copy_bound",
        r#"
            fun dup_copy<T: Copy>(x: T) Int {
                let _a = x;
                let _b = x;
                return 0;
            }
            fun main() {
                let s = "heap";
                let _ = dup_copy<String>(s);
            }
        "#,
        "Copy",
    );

    assert_compile_fails(
        "unsatisfied_user_trait_bound",
        r#"
            trait Show {
                fun show(in self) String;
            }
            struct Plain { v: Int }
            fun print_show<T: Show>(in x: T) {
                println(x.show());
            }
            fun main() {
                let p = Plain { v: 1 };
                print_show<Plain>(p);
            }
        "#,
        "Show",
    );
}

#[test]
fn asan_range_and_custom_next_iterators() {
    let out = run_asan_ok(
        r#"
            struct Counter {
                cur: Int,
                max: Int,
                prefix: String,
            }

            impl Counter {
                fun next(mut self) Option<String> {
                    if self.cur >= self.max {
                        return None;
                    }
                    let out = self.prefix + self.cur.to_string();
                    self.cur += 1;
                    return Some(out);
                }
            }

            fun main() {
                mut sum = 0;
                for i in 0..6 {
                    if i == 2 {
                        continue;
                    }
                    if i == 5 {
                        break;
                    }
                    sum += i;
                }
                println(sum);

                mut total_len = 0;
                let c = Counter { cur: 1, max: 4, prefix: "item-" };
                for s in c {
                    total_len += s.len();
                    println(s);
                }
                println(total_len);
            }
        "#,
    );
    assert_eq!(out.trim(), "8\nitem-1\nitem-2\nitem-3\n18");
}

#[test]
fn asan_or_patterns_and_match_guards() {
    let out = run_asan_ok(
        r#"
            fun classify(n: Int) String {
                match n {
                    case 1 | 2 | 3 { return "small"; }
                    case x if x > 10 { return "big:" + x.to_string(); }
                    case _ { return "other"; }
                }
            }

            fun check_opt(o: Option<Int>) String {
                match o {
                    case Some(v) if v >= 100 { return "high"; }
                    case Some(v) { return "low:" + v.to_string(); }
                    case None { return "none"; }
                }
            }

            fun main() {
                println(classify(2));
                println(classify(15));
                println(classify(7));
                println(check_opt(Some(150)));
                println(check_opt(Some(5)));
                println(check_opt(None));
            }
        "#,
    );
    assert_eq!(out.trim(), "small\nbig:15\nother\nhigh\nlow:5\nnone");

    assert_compile_fails(
        "or_pattern_mismatched_bindings",
        r#"
            fun main() {
                let o = Some(1);
                match o {
                    case Some(a) | None { println(a); }
                    case _ {}
                }
            }
        "#,
        "same variables",
    );
}

#[test]
fn asan_async_await_and_cancellation_drops() {
    let out = run_asan_ok(
        r#"
            task fun add_ten(x: Int) Int {
                return x + 10;
            }

            task fun checked_step(n: Int) Result<Int, String> {
                if n < 0 {
                    return Err("neg");
                }
                let v = wait add_ten(n);
                return Ok(v * 2);
            }

            task fun pipeline(move prefix: String, n: Int) Result<String, String> {
                let first = wait checked_step(n)?;
                mut sum = 0;
                for i in 0..3 {
                    sum += i;
                }
                return Ok(prefix + ":" + (first + sum).to_string());
            }

            task fun cancel_me(move payload: String) Int {
                let extra = payload + "-extra";
                let v = wait add_ten(extra.len());
                return v;
            }

            fun main() {
                match Task.run(pipeline("res", 5)) {
                    case Ok(s) { println(s); }
                    case Err(e) { println("ERR:" + e); }
                }
                match Task.run(pipeline("bad", -1)) {
                    case Ok(s) { println(s); }
                    case Err(e) { println("ERR:" + e); }
                }
                // Drop unawaited future with owned String param to verify cancellation cleanup.
                let _unused = cancel_me("heap-owned-data");
                println("done");
            }
        "#,
    );
    assert_eq!(out.trim(), "res:33\nERR:neg\ndone");
}

#[test]
fn rejects_invalid_async_await() {
    assert_compile_fails(
        "await_outside_async_fun",
        r#"
            task fun f() Int { return 1; }
            fun main() {
                let _ = wait f();
            }
        "#,
        "task fun",
    );

    assert_compile_fails(
        "await_non_future",
        r#"
            task fun main_async() Int {
                return wait 42;
            }
            fun main() {}
        "#,
        "Task",
    );

    assert_compile_fails(
        "async_fun_borrowed_non_copy_param",
        r#"
            task fun bad(in s: String) Int {
                return s.len();
            }
            fun main() {}
        "#,
        "cannot be borrowed across `wait`",
    );
}

#[test]
fn asan_async_yield_sleep_join_for_and_methods() {
    let out = run_asan_ok(
        r#"
            struct Pair { a: Int, b: Int }
            struct Worker { id: Int }

            impl Worker {
                task fun step(move self, delta: Int) Int {
                    wait Task.yield_now();
                    return self.id + delta;
                }
            }

            task fun task_one(move tx: Sender<String>) {
                tx.send("a1");
                wait Task.yield_now();
                tx.send("a2");
            }

            task fun task_two(move tx: Sender<String>) {
                tx.send("b1");
                wait Task.sleep_ms(5);
                tx.send("b2");
            }

            task fun sum_list(move nums: List<Int>, move w: Worker) Int {
                mut total = 0;
                for n in nums {
                    let s = wait w.clone().step(n);
                    total += s;
                }
                let p = Pair { a: wait w.clone().step(1), b: total };
                return p.a + p.b;
            }

            task fun orchestrate(move tx: Sender<String>) {
                let t1 = tx.clone();
                let t2 = move tx;
                wait Task.join(task_one(move t1), task_two(move t2));
            }

            fun main() {
                let ch = Channel<String>.bounded(8);
                let tx = ch.sender();
                let rx = ch.receiver();
                Task.run(orchestrate(move tx));

                mut got = "";
                for _ in 0..4 {
                    match rx.recv() {
                        case Some(s) {
                            if got.len() > 0 {
                                got = got + ",";
                            }
                            got = got + s;
                        }
                        case None {}
                    }
                }
                println(got);

                let w = Worker { id: 10 };
                let res = Task.run(sum_list([1, 2, 3], move w));
                println(res);
            }
        "#,
    );
    // task_one sends a1, yields -> task_two sends b1, sleeps 5ms -> task_one resumes & sends a2 -> task_two wakes & sends b2
    // sum_list: (10+1) + (10+2) + (10+3) + (10+1) = 11 + 12 + 13 + 11 = 47
    assert_eq!(out.trim(), "a1,b1,a2,b2\n47");
}

#[test]
fn asan_task_spawn_and_select() {
    let out = compile_and_run_asan(
        r#"
            task fun bg_worker(move tx: Sender<String>, move label: String) {
                wait Task.yield_now();
                tx.send(label + ":done");
            }

            task fun fast_task() {
                wait Task.yield_now();
            }

            task fun slow_task_owned(move payload: String) {
                let kept = payload + "-kept";
                wait Task.sleep_ms(200);
                if kept.len() < 0 {
                    println(kept);
                }
            }

            task fun run_all(move tx: Sender<String>) Int {
                let tx2 = tx.clone();
                Task.spawn(bg_worker(move tx, "w1"));
                Task.spawn(bg_worker(move tx2, "w2"));

                let win1 = wait Task.select(fast_task(), slow_task_owned("drop-second"));
                let win2 = wait Task.select(slow_task_owned("drop-first"), fast_task());

                wait Task.sleep_ms(10);
                return win1 * 10 + win2;
            }

            fun main() {
                let ch: Channel<String> = Channel.new();
                let tx = ch.sender();
                let rx = ch.receiver();

                let sel = Task.run(run_all(move tx));
                println(sel);

                mut count = 0;
                for _ in 0..2 {
                    match rx.recv() {
                        case Some(s) {
                            if s == "w1:done" || s == "w2:done" {
                                count += 1;
                            }
                        }
                        case None {}
                    }
                }
                println(count);
            }
        "#,
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim(), "1\n2");
}

#[test]
fn asan_sized_numerics_and_as_casts() {
    let out = compile_and_run_asan(
        r#"
            struct Header {
                ver: UInt8,
                port: UInt16,
                seq: UInt32,
                delta: Int8,
                ratio: Float32,
            }

            fun take_i64(x: Int64) Int {
                return x + 1;
            }

            fun take_f64(x: Float64) Float {
                return x * 2.0;
            }

            fun main() {
                let min_i8: Int8 = -128;
                mut b: UInt8 = 200;
                b += 50;
                let s16: Int16 = -32000;
                let i32_v: Int32 = 1000000;
                let u64_v: UInt64 = 9000000000;
                let f32_v: Float32 = 1.5;

                let hdr = Header {
                    ver: 4,
                    port: 8080,
                    seq: 42,
                    delta: -5,
                    ratio: f32_v + 0.5,
                };

                let bytes: List<UInt8> = [1, 2, 255];
                mut byte_sum: Int = 0;
                for x in bytes {
                    byte_sum += x as Int;
                }

                mut m: Map<UInt32, String> = Map.new();
                m.insert(hdr.seq, "ok");

                with scratch = Arena.new() {
                    let r = scratch.alloc(i32_v);
                    println(scratch.get(r));
                }

                println(min_i8);
                println(b);
                println(s16);
                println(take_i64(10));
                println(take_f64(2.5));
                println((u64_v as Int) + (hdr.delta as Int));
                println(hdr.ratio as Float);
                println(byte_sum);
                println(m.contains(42));
            }
        "#,
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim(),
        "1000000\n-128\n250\n-32000\n11\n5\n8999999995\n2\n258\ntrue"
    );
}

#[test]
fn rejects_invalid_sized_numerics() {
    assert_compile_fails(
        "int8_overflow_lit",
        r#"
            fun main() {
                let x: Int8 = 128;
            }
        "#,
        "out of range for Int8",
    );

    assert_compile_fails(
        "int8_underflow_lit",
        r#"
            fun main() {
                let x: Int8 = -129;
            }
        "#,
        "out of range for Int8",
    );

    assert_compile_fails(
        "uint8_overflow_lit",
        r#"
            fun main() {
                let x: UInt8 = 256;
            }
        "#,
        "out of range for UInt8",
    );

    assert_compile_fails(
        "unary_neg_unsigned",
        r#"
            fun main() {
                let x: UInt32 = 5;
                let y = -x;
            }
        "#,
        "unary '-' requires signed Int or Float",
    );

    assert_compile_fails(
        "no_implicit_sized_mix",
        r#"
            fun main() {
                let a: Int32 = 1;
                let b: Int = 2;
                let c = a + b;
            }
        "#,
        "binary operator type mismatch",
    );

    assert_compile_fails(
        "non_numeric_cast",
        r#"
            fun main() {
                let x = "hi" as Int;
            }
        "#,
        "cannot cast",
    );
}

#[test]
fn asan_audit_async_try_match_and_sized_containers() {
    let out = compile_and_run_asan(
        r#"
            task fun step_result(tag: UInt8, fail: Bool) Result<Int16, String> {
                let owned = "async-step-owned-payload-over-twenty-three-bytes!";
                wait Task.yield_now();
                if fail {
                    return Err("failed-with:" + owned.len().to_string());
                }
                return Ok((tag as Int16) + 10);
            }

            task fun run_pipeline(tag: UInt8, fail: Bool) Result<Int16, String> {
                let buf = ["keep-alive-heap-string-over-twenty-three-bytes!"];
                let val = wait step_result(tag, fail)?;
                match val {
                    case 15 {
                        wait Task.sleep_ms(5);
                        return Ok(val + (buf.len() as Int16));
                    }
                    case _ {
                        return Ok(val);
                    }
                }
            }

            fun main() {
                match Task.run(run_pipeline(5, false)) {
                    case Ok(v) { println(v); }
                    case Err(e) { println(e); }
                }
                match Task.run(run_pipeline(5, true)) {
                    case Ok(v) { println(v); }
                    case Err(e) { println(e); }
                }

                let ch: Channel<UInt8> = Channel.new();
                ch.send(200);
                match ch.recv() {
                    case Some(b) { println(b); }
                    case None {}
                }

                let sh: Shared<Int32> = Shared.new(77);
                sh.with(fun(v) { println(v); });

                mut pool: Pool<Float32> = Pool.new();
                let h = pool.insert(1.25);
                for mut x in pool {
                    x += 0.75;
                }
                println(pool[h] as Float);
            }
        "#,
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim(),
        "16\nfailed-with:49\n200\n77\n2"
    );
}

#[test]
fn asan_optional_sugar_if_let_and_null_coalesce() {
    let out = compile_and_run_asan(
        r#"
            struct Node {
                val: Int,
                next: Handle<Node>?,
            }

            fun opt_str(some: Bool) String? {
                if some {
                    return Some("hello-optional-heap-string-over-23-bytes!".clone());
                }
                return None;
            }

            fun res_val(ok: Bool) Result<Int32, String> {
                if ok {
                    return Ok(42);
                }
                return Err("error-heap-string-over-twenty-three-bytes!".clone());
            }

            task fun async_coalesce(flag: Bool) Int32 {
                wait Task.yield_now();
                return res_val(flag) ?? 99;
            }

            fun bump_opt(in x: Int32?) Int32? {
                if let v = x {
                    return Some(v + 1);
                }
                return None;
            }

            fun try_fallback(ok: Bool) Result<String, String> {
                if ok {
                    return Ok("try-fallback-heap-string-over-23-bytes!".clone());
                }
                return Err("try-err-heap-string-over-twenty-3-bytes!".clone());
            }

            fun coalesce_with_try(move opt: String?, ok: Bool) Result<String, String> {
                let s = opt ?? try_fallback(ok)?;
                return Ok(s);
            }

            fun main() {
                // 1. `T?` preserves 8-byte Handle niche & works in Pool<T>.
                mut pool: Pool<Node> = Pool.new();
                let a = pool.insert(Node { val: 10, next: None });
                let b = pool.insert(Node { val: 20, next: Some(a) });
                if let h = pool[b].next {
                    println(pool[h].val);
                }

                // 2. `??` on Option<String> and Result<Int32, String> (including Err drop + lazy fallback).
                let s1 = opt_str(true) ?? "fallback-unused";
                let s2 = opt_str(false) ?? "fallback-used-heap-string-over-23-bytes!".clone();
                println(s1.len());
                println(s2.len());

                let r1 = res_val(true) ?? 7;
                let r2 = res_val(false) ?? 7;
                println(r1);
                println(r2);

                // 3. `if let` on Option<String>, Result<Int32, String>, and explicit Some(x).
                if let v = res_val(true) {
                    println(v);
                } else {
                    println("unexpected");
                }
                if let v = res_val(false) {
                    println(v);
                } else {
                    println("res-err-branch");
                }
                if let Some(s) = opt_str(true) {
                    println(s.len());
                }

                // 4. `??` inside `task fun`.
                println(Task.run(async_coalesce(false)));

                // 5. Edge cases: chained `??`, unconsumed `(opt ?? fb).len()`,
                // conditional fallback move + drop flag, `else if let`, `if let Err(e)`, `List<T?>`.
                mut items: List<Int32?> = List.new();
                items.push(bump_opt(None));
                items.push(bump_opt(Some(4)));
                let chained = items[0] ?? items[1] ?? 99;
                println(chained);

                println((opt_str(true) ?? "unused").len());
                println((opt_str(false) ?? "temp-heap-fallback-string-over-23-bytes!".clone()).len());

                let fb_unused = "unused-heap-fallback-string-over-23-bytes!".clone();
                let picked_some = opt_str(true) ?? fb_unused;
                println(picked_some.len());

                let fb_used = "used-heap-fallback-string-over-23-bytes!".clone();
                let picked_none = opt_str(false) ?? fb_used;
                println(picked_none.len());

                if let x = items[0] {
                    println(x);
                } else if let y = items[1] {
                    println(y);
                } else {
                    println(0);
                }

                if let Err(e) = res_val(false) {
                    println(e.len());
                }

                // 6. `??` with `?` inside fallback, plus nested `T??`.
                if let s = coalesce_with_try(opt_str(true), false) {
                    println(s.len());
                }
                if let Err(e) = coalesce_with_try(opt_str(false), false) {
                    println(e.len());
                }
                let nested: Int32?? = Some(Some(77));
                let unwrapped_opt = nested ?? None;
                println(unwrapped_opt ?? 0);
            }
        "#,
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim(),
        "10\n41\n40\n42\n7\n42\nres-err-branch\n41\n99\n5\n41\n40\n41\n40\n5\n42\n41\n40\n77"
    );
}

#[test]
fn rejects_invalid_optional_sugar() {
    assert_compile_fails(
        "coalesce_requires_option_or_result",
        r#"
            fun main() {
                let x = 10 ?? 20;
            }
        "#,
        "`??` requires Option<T> or Result<T, E>",
    );

    assert_compile_fails(
        "coalesce_fallback_type_mismatch",
        r#"
            fun main() {
                let x: Int? = None;
                let y = x ?? "bad";
            }
        "#,
        "`??` fallback type mismatch",
    );

    assert_compile_fails(
        "if_let_non_enum_simple_binding",
        r#"
            fun main() {
                if let x = 123 {
                    println(x);
                }
            }
        "#,
        "`if let` simple binding requires Option or Result",
    );

    assert_compile_fails(
        "coalesce_conditional_move_rejects_later_use",
        r#"
            fun opt_str() String? {
                return Some("hello-optional-heap-string-over-23-bytes!".clone());
            }
            fun main() {
                let fb = "fallback-heap-string-over-23-bytes!".clone();
                let s = opt_str() ?? fb;
                println(s);
                println(fb);
            }
        "#,
        "use of moved",
    );
}



