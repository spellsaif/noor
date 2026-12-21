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
        "move out of borrowed payload from `match` on `in` param",
        r#"
        fun inspect(in opt: Option<String>) {
            match opt {
                case Some(s) {
                    let stolen = s;
                    println(stolen);
                }
                case None {}
            }
        }
        fun main() {}
        "#,
        "cannot move out of borrowed",
    );

    assert_compile_fails(
        "move out of `match` on borrowed `mut` param",
        r#"
        fun inspect(mut opt: Option<String>) {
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





#[test]
fn asan_async_cancellation_after_full_and_partial_move() {
    let out = compile_and_run_with_sanitizer(
        r#"
            struct Pair {
                a: String,
                b: String,
            }

            fun sink(move s: String) Int {
                return s.len();
            }

            task fun slow_after_moves() {
                let s = "heap-string-moved-before-cancel-1234567890".clone();
                let p = Pair {
                    a: "pair-field-a-moved-before-cancel-1234567890".clone(),
                    b: "pair-field-b-still-live-at-cancel-1234567890".clone(),
                };
                let n1 = sink(move s);
                let n2 = sink(move p.a);
                wait Task.sleep_ms(500);
                println(n1 + n2 + p.b.len());
            }

            task fun fast() {
                wait Task.yield_now();
            }

            task fun run_select() Int {
                return wait Task.select(slow_after_moves(), fast());
            }

            fun main() {
                let r = Task.run(run_select());
                println(r);
            }
        "#,
        "-fsanitize=address,undefined",
    );
    assert!(
        out.status.success(),
        "async_cancel_after_move failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "1\n");
}

#[test]
fn asan_async_tail_task_spawn_not_leaked() {
    let out = compile_and_run_with_sanitizer(
        r#"
            task fun child(move ch: Channel<Int>) {
                let msg = "child-heap-string-must-run-and-drop-cleanly".clone();
                wait Task.yield_now();
                ch.send(msg.len());
            }

            task fun parent(move ch: Channel<Int>) {
                Task.spawn(child(ch.clone()));
            }

            task fun driver() Int {
                let ch: Channel<Int> = Channel.new();
                Task.spawn(parent(ch.clone()));
                wait Task.yield_now();
                wait Task.yield_now();
                wait Task.yield_now();
                match ch.try_recv() {
                    case Some(v) { return v; }
                    case None { return -1; }
                }
            }

            fun main() {
                println(Task.run(driver()));
            }
        "#,
        "-fsanitize=address,undefined",
    );
    assert!(
        out.status.success(),
        "async_tail_task_spawn failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "43\n");
}

#[test]
fn asan_ubsan_wrapping_int_overflow_and_saturating_float_casts() {
    let out = compile_and_run_with_sanitizer(
        r#"
            fun main() {
                let max_i = 9223372036854775807;
                let min_i = -9223372036854775807 - 1;
                let wrap_add = max_i + 1;
                let wrap_sub = min_i - 1;
                let wrap_neg = -min_i;
                mut acc = max_i;
                acc += 1;

                println(wrap_add == min_i);
                println(wrap_sub == max_i);
                println(wrap_neg == min_i);
                println(acc == min_i);

                let big = 1e30;
                let neg_big = -1e30;
                let nan = 0.0 / 0.0;
                let tiny = 1.5e-3;
                let sci = 2E+4;

                println((big as Int) == max_i);
                println((neg_big as Int) == min_i);
                println((nan as Int) == 0);
                println((big as Int32) == (2147483647 as Int32));
                println((neg_big as Int32) == ((-2147483647 - 1) as Int32));
                println((-5.0 as UInt64) == (0 as UInt64));
                println((big as UInt8) == (255 as UInt8));
                println(tiny > 0.001 && tiny < 0.002);
                println((sci as Int) == 20000);
            }
        "#,
        "-fsanitize=address,undefined",
    );
    assert!(
        out.status.success(),
        "ubsan_wrapping_and_saturating failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn runtime_panics_safely_on_div_by_zero_and_int_min_div_neg1() {
    for (name, body, expected_msg) in [
        (
            "div_by_zero",
            "let a = 10; let b = 0; println(a / b);",
            "integer division by zero",
        ),
        (
            "mod_by_zero",
            "let a = 10; let b = 0; println(a % b);",
            "integer modulo by zero",
        ),
        (
            "int_min_div_neg1",
            "let a = -9223372036854775807 - 1; let b = -1; println(a / b);",
            "integer division overflow",
        ),
        (
            "int_min_mod_neg1",
            "let a = -9223372036854775807 - 1; let b = -1; println(a % b);",
            "integer modulo overflow",
        ),
    ] {
        let src = format!("fun main() {{\n    {body}\n}}\n");
        let out = compile_and_run_with_sanitizer(&src, "-fsanitize=address,undefined");
        assert!(!out.status.success(), "{name} should have panicked");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            combined.contains(expected_msg),
            "{name} expected '{expected_msg}', got:\n{combined}"
        );
    }
}

#[test]
fn asan_ubsan_hex_binary_literals_and_bitwise_ops() {
    let src = r#"
        fun main() {
            // Hex, binary, octal, and underscore literals
            println(0xFF);
            println(0xDEAD_BEEF);
            println(0b1010_0101);
            println(0o755);

            // Bitwise ops & precedence (binds tighter than == / !=)
            let flags = 0b1101;
            println(flags & 0b0100 != 0);
            println(flags & 0b0010 == 0);
            println((0x0F | 0xF0) == 0xFF);
            println((0b1010 ^ 0b1100) == 0b0110);
            println((~0) == -1);
            println((1 << 10) == 1024);
            println((1024 >> 3) == 128);

            // UB-safe signed shifts (negative arithmetic right shift & shift into sign bit)
            println((-16 >> 2) == -4);
            println((-1 >> 5) == -1);
            let sign_bit = 1 << 63;
            println(sign_bit < 0);

            // Sized unsigned/signed integers
            let byte: UInt8 = 0b1010_0101;
            println(((~byte) as Int) == 0b0101_1010);
            println((((byte >> 4) & 0x0F) as Int) == 0b1010);
            println((((byte << 4) >> 4) as Int) == 0b0101);

            // Compound bitwise assignments
            mut v = 0b0011;
            v |= 0b1100;
            v &= 0b1010;
            v ^= 0b0011;
            v <<= 2;
            v >>= 1;
            println(v == 0b10010);

            // Nested generics (`>>`) still parse cleanly alongside `>>` shift!
            let nested: Option<List<Int>> = Some([16, 32]);
            match nested {
                case Some(xs) {
                    println((xs[1] >> 2) == 8);
                }
                case None {
                    println(false);
                }
            }
        }
    "#;
    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        concat!(
            "255\n",
            "3735928559\n",
            "165\n",
            "493\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
        )
    );

    // Out-of-range shift panics safely instead of C UB
    let out_oob = compile_and_run_asan(
        r#"
            fun main() {
                let s = 64;
                println(1 << s);
            }
        "#,
    );
    assert!(!out_oob.status.success());
    assert!(
        String::from_utf8_lossy(&out_oob.stdout).contains("noor panic: shift amount out of range"),
        "unexpected stdout: {}",
        String::from_utf8_lossy(&out_oob.stdout)
    );

    // Bitwise operators reject non-integer types cleanly
    assert_compile_fails(
        "bitwise AND on Float rejected",
        "fun main() { let _x = 1.5 & 2.5; }",
        "bitwise operator requires integer type",
    );
    assert_compile_fails(
        "bitwise NOT on Bool rejected",
        "fun main() { let _x = ~true; }",
        "unary '~' requires integer type",
    );
}

#[test]
fn asan_string_interpolation_format_and_print() {
    let src = r#"
        struct Point { x: Int, y: Int, }

        fun greet(name: String) String {
            return "hi {name}";
        }

        fun main() {
            // 1. Plain string interpolation (no prefix needed)
            let name = "Noor";
            let version = 1;
            let pi = 3.5;
            let ready = true;
            let done = false;
            println("Hello {name} v{version} ({pi}, {ready}, {done})");

            // 2. Heap string (>23 bytes) is borrowed, not moved — usable afterwards
            let long_str = "this is definitely a heap-allocated string in Noor!";
            let solo = "{long_str}";
            let wrapped = "prefix: {long_str} | len={long_str.len()}";
            println(solo);
            println(wrapped);
            println(long_str);

            // 3. Sized signed/unsigned integers and Float32
            let neg: Int = -42;
            let i32v: Int32 = -7 as Int32;
            let u8v: UInt8 = 255 as UInt8;
            let u64_big: UInt64 = (1 as UInt64) << 63;
            let f32v: Float32 = 2.5 as Float32;
            println("{neg},{i32v},{u8v},{u64_big},{f32v}");

            // 4. Arbitrary expressions + nested interpolated strings
            let p = Point { x: 10, y: 20 };
            println("sum={p.x + p.y * 2} call={greet(name)} nested={"[{name}:{p.x}]"}");

            // 5. Escaped braces and standard escapes
            println("{{json: {version}}}\t\"ok\"");

            // 6. Positional format placeholders in println and print
            println("name: {}, v: {}, ok: {}", name, version, ready);
            println("mixed: user={name}, score={}, next={version + 1}", 99);

            // 7. Backtick raw strings (JSON, backslashes, multi-line, empty)
            let raw_json = `{"lang": "noor", "v": {version}}`;
            let raw_path = `C:\Users\noor\file.txt`;
            let raw_multi = `row1
row2`;
            let raw_empty = ``;
            println(raw_json);
            println(raw_path);
            println(raw_multi);
            println("raw_empty={}", raw_empty.len());

            // 8. print() without newline + empty println()
            print("A");
            print("-");
            print(123);
            print(" {} {}", "B", true);
            println();
            println("done");
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        concat!(
            "Hello Noor v1 (3.5, true, false)\n",
            "this is definitely a heap-allocated string in Noor!\n",
            "prefix: this is definitely a heap-allocated string in Noor! | len=51\n",
            "this is definitely a heap-allocated string in Noor!\n",
            "-42,-7,255,9223372036854775808,2.5\n",
            "sum=50 call=hi Noor nested=[Noor:10]\n",
            "{json: 1}\t\"ok\"\n",
            "name: Noor, v: 1, ok: true\n",
            "mixed: user=Noor, score=99, next=2\n",
            "{\"lang\": \"noor\", \"v\": {version}}\n",
            "C:\\Users\\noor\\file.txt\n",
            "row1\nrow2\n",
            "raw_empty=0\n",
            "A-123 B true\n",
            "done\n",
        )
    );

    // Compile-time error cases
    assert_compile_fails(
        "standalone empty {} rejected outside print/println",
        r#"fun main() { let _s = "bad {}"; }"#,
        "only valid in `print` or `println`",
    );
    assert_compile_fails(
        "print with 0 args rejected",
        r#"fun main() { print(); }"#,
        "at least 1 argument",
    );
    assert_compile_fails(
        "placeholder count mismatch (too many args)",
        r#"fun main() { println("{}", 1, 2); }"#,
        "1 '{}' placeholder(s), but 2 argument(s)",
    );
    assert_compile_fails(
        "placeholder count mismatch (too few args)",
        r#"fun main() { println("{} {}", 1); }"#,
        "2 '{}' placeholder(s), but 1 argument(s)",
    );
    assert_compile_fails(
        "unclosed brace in string rejected",
        r#"fun main() { let x = 1; let _s = "bad {x"; }"#,
        "unclosed",
    );
    assert_compile_fails(
        "unmatched closing brace in string rejected",
        r#"fun main() { let _s = "bad }"; }"#,
        "unmatched",
    );
    assert_compile_fails(
        "unformattable struct in string interpolation rejected",
        r#"struct S { a: Int, } fun main() { let v = S { a: 1 }; let _s = "{v}"; }"#,
        "cannot interpolate type",
    );
    assert_compile_fails(
        "unformattable struct in positional println rejected",
        r#"struct S { a: Int, } fun main() { let v = S { a: 1 }; println("{}", v); }"#,
        "cannot interpolate type",
    );
    assert_compile_fails(
        "unterminated backtick raw string rejected",
        r#"fun main() { let _s = `no closing tick; }"#,
        "unterminated raw string",
    );
}

#[test]
fn asan_top_level_consts_and_if_expressions() {
    let src = r#"
        const MAX_RETRIES = 3;
        const DOUBLE_MAX = MAX_RETRIES * 2 + 1;
        const PORT: UInt16 = 8080;
        const MASK: UInt32 = (1 as UInt32 << 8 as UInt32) - (1 as UInt32);
        const BIG_U64: UInt64 = (1 as UInt64) << (63 as UInt64);
        const RATE: Float = 2.5;
        const DEBUG = true;
        const APP_NAME = "noor" + "-lang";

        struct Res { id: Int, text: String, }
        impl Res {
            fun drop(mut self) {
                println("drop:{}", self.id);
            }
        }

        fun classify(n: Int) String {
            return if n < 0 { "neg" } else if n == 0 { "zero" } else { "pos" };
        }

        fun main() {
            // 1. Top-level consts
            println("{MAX_RETRIES},{DOUBLE_MAX},{PORT},{MASK},{BIG_U64},{RATE},{DEBUG},{APP_NAME}");

            // Local variable can shadow a const cleanly
            let MAX_RETRIES = 99;
            println("shadow={MAX_RETRIES}");

            // 2. if / else if / else as expressions
            let s1 = classify(-5);
            let s2 = classify(0);
            let s3 = classify(7);
            println("{s1},{s2},{s3}");

            // 3. Heap String (>23 bytes) returned from if expression (both owned & temporary)
            let ok = true;
            let picked = if ok {
                "a long heap-allocated string from the then branch!"
            } else {
                "a long heap-allocated string from the else branch!"
            };
            println(picked);

            // Temporary if-expression passed directly to println must not leak
            println(if !ok {
                "unused branch long heap string over 23 bytes!!"
            } else {
                "temp else branch long heap string over 23 bytes!!"
            });

            // 4. Custom drop struct inside if expression (only winning branch constructed & dropped)
            let r = if ok {
                Res { id: 10, text: "heap-string-owned-by-resource-ten-over-23-bytes!" }
            } else {
                Res { id: 20, text: "heap-string-owned-by-resource-twenty-over-23-bytes!" }
            };
            println("res_id={}", r.id);

            // 5. Nested if expression & inline inside string interpolation
            let score = 85;
            println("grade={if score >= 90 { "A" } else if score >= 80 { "B" } else { "C" }}");
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        concat!(
            "3,7,8080,255,9223372036854775808,2.5,true,noor-lang\n",
            "shadow=99\n",
            "neg,zero,pos\n",
            "a long heap-allocated string from the then branch!\n",
            "temp else branch long heap string over 23 bytes!!\n",
            "res_id=10\n",
            "grade=B\n",
            "drop:10\n",
        )
    );

    // Compile-time error checks for const
    assert_compile_fails(
        "cyclic const rejected",
        "const A = B + 1; const B = A + 1; fun main() {}",
        "cyclic constant definition",
    );
    assert_compile_fails(
        "non-const function call in const rejected",
        "fun f() Int { return 1; } const X = f(); fun main() {}",
        "compile-time constant",
    );
    assert_compile_fails(
        "duplicate const rejected",
        "const X = 1; const X = 2; fun main() {}",
        "duplicate constant",
    );
    assert_compile_fails(
        "out-of-range sized const rejected",
        "const B: UInt8 = 300; fun main() {}",
        "out of range",
    );
    assert_compile_fails(
        "const division by zero rejected",
        "const X = 10 / 0; fun main() {}",
        "division by zero",
    );

    // Compile-time error checks for if expressions
    assert_compile_fails(
        "if expression non-Bool condition rejected",
        "fun main() { let _x = if 1 { 2 } else { 3 }; }",
        "condition must be Bool",
    );
    assert_compile_fails(
        "if expression mismatched branch types rejected",
        r#"fun main() { let _x = if true { 1 } else { "two" }; }"#,
        "incompatible types",
    );
}

#[test]
fn asan_match_expressions_and_exhaustiveness() {
    let src = r#"
        enum Status {
            Ok(String),
            Redirect(Int),
            Fail(Int, String),
        }

        struct Resource { id: Int, note: String, }
        impl Resource {
            fun drop(mut self) {
                println("drop:{}", self.id);
            }
        }

        fun http_label(code: Int) String {
            return match code {
                case 200 { "ok" }
                case 404 | 410 { "missing" }
                case n if n >= 500 { "server-err:{n}" }
                case _ { "other:{code}" }
            };
        }

        fun make_res_ok(flag: Bool) Result<String, String> {
            return if flag {
                Ok("a long heap-allocated success payload over 23 bytes!")
            } else {
                Err("a long heap-allocated failure payload over 23 bytes!")
            };
        }

        fun main() {
            // 1. Int match expression with OR patterns & guards
            println("{},{},{},{}", http_label(200), http_label(404), http_label(410), http_label(503));
            println(http_label(418));

            // 2. Exhaustive Bool match expression (no wildcard required)
            let b = true;
            let b_str = match b {
                case true { "yes" }
                case false { "no" }
            };
            println("bool={b_str}");

            // 3. String match expression (including heap string > 23 bytes)
            let cmd = "a-very-long-command-name-that-exceeds-23-bytes";
            let cmd_id = match cmd {
                case "start" { 1 }
                case "a-very-long-command-name-that-exceeds-23-bytes" { 2 }
                case _ { 0 }
            };
            println("cmd={cmd_id}");

            // 4. Moving heap String payload out of owned Result & temporary Option
            let r1 = make_res_ok(true);
            let msg1 = match r1 {
                case Ok(s) { "OK:" + s }
                case Err(e) { "ERR:" + e }
            };
            println(msg1);

            // Temporary rvalue scrutinee + temporary match expression passed directly to println
            println(match make_res_ok(false) {
                case Ok(s) { "OK:" + s }
                case Err(e) { "ERR:" + e }
            });

            let opt: Option<String> = Some("option-heap-string-that-is-well-over-23-bytes!!");
            let unwrapped = match opt {
                case Some(v) { v }
                case None { "default-value" }
            };
            println(unwrapped);

            // 5. Custom enum + custom drop() struct constructed only in winning arm
            let st = Status.Fail(502, "upstream-gateway-timeout-heap-string-over-23-bytes");
            let summary = match st {
                case Status.Ok(body) { "ok:" + body }
                case Status.Redirect(to) { "redir:{to}" }
                case Status.Fail(code, reason) { "fail:{code}:{reason}" }
            };
            println(summary);

            let res = match 2 {
                case 1 { Resource { id: 101, note: "resource-one-heap-string-over-23-bytes!!" } }
                case 2 { Resource { id: 202, note: "resource-two-heap-string-over-23-bytes!!" } }
                case _ { Resource { id: 303, note: "resource-three-heap-string-over-23-bytes!!" } }
            };
            println("res_id={}", res.id);

            // 6. Nested match expression inside string interpolation
            let tier = 2;
            println("tier={match tier { case 1 { "gold" } case 2 | 3 { "silver" } case _ { "bronze" } }}");
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        concat!(
            "ok,missing,missing,server-err:503\n",
            "other:418\n",
            "bool=yes\n",
            "cmd=2\n",
            "OK:a long heap-allocated success payload over 23 bytes!\n",
            "ERR:a long heap-allocated failure payload over 23 bytes!\n",
            "option-heap-string-that-is-well-over-23-bytes!!\n",
            "fail:502:upstream-gateway-timeout-heap-string-over-23-bytes\n",
            "res_id=202\n",
            "tier=silver\n",
            "drop:202\n",
        )
    );

    // Compile-time error checks for match expressions
    assert_compile_fails(
        "empty match expression rejected",
        "fun main() { let x = 1; let _y = match x {}; }",
        "at least one",
    );
    assert_compile_fails(
        "non-exhaustive Int match expression rejected",
        "fun main() { let x = 1; let _y = match x { case 1 { 10 } }; }",
        "non-exhaustive",
    );
    assert_compile_fails(
        "non-exhaustive Bool match expression rejected",
        "fun main() { let b = true; let _y = match b { case true { 1 } }; }",
        "non-exhaustive",
    );
    assert_compile_fails(
        "non-exhaustive enum match expression rejected",
        r#"
            enum Color { Red, Green, Blue }
            fun main() {
                let c = Color.Red;
                let _n = match c {
                    case Color.Red { 1 }
                    case Color.Green { 2 }
                };
            }
        "#,
        "non-exhaustive",
    );
    assert_compile_fails(
        "unreachable arm in match expression rejected",
        "fun main() { let x = 1; let _y = match x { case _ { 1 } case 2 { 2 } }; }",
        "unreachable",
    );
    assert_compile_fails(
        "non-Bool guard in match expression rejected",
        "fun main() { let x = 1; let _y = match x { case n if n { 1 } case _ { 2 } }; }",
        "Bool",
    );
    assert_compile_fails(
        "mismatched arm types in match expression rejected",
        r#"fun main() { let x = 1; let _y = match x { case 1 { 10 } case _ { "ten" } }; }"#,
        "incompatible types",
    );
}

#[test]
fn asan_nested_enum_exhaustiveness_and_block_match_expr() {
    let src = r#"
        enum Pair {
            Both(Bool, Option<Int>),
            Empty,
        }

        struct Guard { id: Int, tag: String, }
        impl Guard {
            fun drop(mut self) {
                println("drop:{}", self.id);
            }
        }

        fun unwrap_port(move r: Result<Option<Int>, String>) Int {
            let outer = Guard { id: 1, tag: "outer-heap-string-over-23-bytes!!" };
            let port = match r {
                case Ok(Some(p)) {
                    let bonus = "temp-heap-string-inside-arm-over-23-bytes!!";
                    p + bonus.len() - bonus.len()
                }
                case Ok(None) { 8080 }
                case Err(e) {
                    println("early-err:{e}");
                    return -1;
                }
            };
            println("kept-guard:{}", outer.id);
            return port;
        }

        fun check_nested_bool(r: Result<Option<Bool>, Int>) String {
            return match r {
                case Ok(Some(true)) { "yes" }
                case Ok(Some(false)) { "no" }
                case Ok(None) { "none" }
                case Err(code) { "err:{code}" }
            };
        }

        fun check_pair(p: Pair) Int {
            return match p {
                case Pair.Both(true, Some(n)) { n }
                case Pair.Both(true, None) { 0 }
                case Pair.Both(false, _) { -1 }
                case Pair.Empty { -2 }
            };
        }

        fun main() {
            println("p1={}", unwrap_port(Ok(Some(9000))));
            println("p2={}", unwrap_port(Ok(None)));
            println("p3={}", unwrap_port(Err("bad-port-heap-string-over-23-bytes!!")));

            println(check_nested_bool(Ok(Some(true))));
            println(check_nested_bool(Ok(Some(false))));
            println(check_nested_bool(Ok(None)));
            println(check_nested_bool(Err(42)));

            println("pair={},{},{}", check_pair(Pair.Both(true, Some(7))), check_pair(Pair.Both(false, None)), check_pair(Pair.Empty));

            // Diverging `continue` and `break` inside match expression arms in a loop
            mut sum = 0;
            for i in 0..5 {
                let v = match i {
                    case 1 { continue; }
                    case 4 { break; }
                    case n { n * 10 }
                };
                sum += v;
            }
            println("loop_sum={sum}");
        }
    "#;

    let stdout = run_asan_ok(src);
    assert_eq!(
        stdout,
        concat!(
            "kept-guard:1\n",
            "drop:1\n",
            "p1=9000\n",
            "kept-guard:1\n",
            "drop:1\n",
            "p2=8080\n",
            "early-err:bad-port-heap-string-over-23-bytes!!\n",
            "drop:1\n",
            "p3=-1\n",
            "yes\n",
            "no\n",
            "none\n",
            "err:42\n",
            "pair=7,-1,-2\n",
            "loop_sum=50\n",
        )
    );

    // Compile-time checks: incomplete nested enum must still be rejected
    assert_compile_fails(
        "incomplete nested enum match rejected",
        r#"
            fun f(r: Result<Option<Int>, String>) Int {
                return match r {
                    case Ok(Some(p)) { p }
                    case Err(_) { -1 }
                };
            }
            fun main() {}
        "#,
        "non-exhaustive",
    );

    assert_compile_fails(
        "non-diverging match expression arm without value rejected",
        r#"
            fun main() {
                let x = 1;
                let _y = match x {
                    case 1 { 10 }
                    case _ { println("missing value"); }
                };
            }
        "#,
        "must end with a value expression or diverge",
    );
}


#[test]
fn asan_arrow_callback_shorthand() {
    let out = compile_and_run_asan(
        r#"
        fun apply_int(x: Int, f: fun(Int) Int) Int {
            return f(x);
        }

        fun run_void(f: fun(Int)) {
            f(7);
        }

        fun main() {
            let doubled = apply_int(21, fun(n) => n * 2);
            println(doubled);

            mut m: Map<String, Int> = Map.new();
            m.insert("a", 10);
            m.with_mut("a", fun(mut v) => println(v + 5));

            mut m2: Map<String, String> = Map.new();
            m2.insert("k", "hi");
            m2.with_mut("k", fun(mut s) => println(s.len() + 1));

            run_void(fun(n) => println(n * 3));
        }
        "#,
    );
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "42\n15\n3\n21\n");
}

#[test]
fn asan_dyn_trait_stack_and_boxed_heterogeneous_list() {
    let out = compile_and_run_asan(
        r#"
        trait Speaker {
            fun speak(in self) String;
            fun boost(mut self, n: Int);
        }

        struct Dog {
            name: String,
            barks: Int,
        }

        impl Dog: Speaker {
            fun speak(in self) String {
                return "woof:{self.name}:{self.barks}";
            }
            fun boost(mut self, n: Int) {
                self.barks += n;
            }
        }

        struct Robot {
            model: String,
            tags: List<String>,
            level: Int,
        }

        impl Robot: Speaker {
            fun speak(in self) String {
                return "beep:{self.model}:{self.level}:{self.tags.len()}";
            }
            fun boost(mut self, n: Int) {
                self.level += n * 2;
                self.tags.push("boosted-heap-tag-exceeding-23-bytes!");
            }
        }

        fun announce(in s: dyn Speaker) {
            println(s.speak());
        }

        fun power_up(mut s: dyn Speaker, amount: Int) {
            s.boost(amount);
        }

        fun main() {
            // 1. Zero-allocation stack coercion to `in dyn Speaker` and `mut dyn Speaker`
            mut dog = Dog { name: "Rex-the-very-good-dog-over-23-bytes", barks: 1 };
            announce(dog);
            power_up(mut dog, 3);
            announce(dog);

            // 2. Heterogeneous List<Box<dyn Speaker>> with owned heap fields (ASan leak check)
            mut speakers: List<Box<dyn Speaker>> = [];
            speakers.push(Box.new(move dog));

            mut tags: List<String> = [];
            tags.push("initial-robot-tag-exceeding-23-bytes!");
            let bot = Robot {
                model: "NoorBot-9000-heap-allocated-name",
                tags: move tags,
                level: 5,
            };
            speakers.push(Box<dyn Speaker>.new(move bot));

            speakers.with_pair_mut(0, 1, fun(mut a, mut b) {
                power_up(mut a, 2);
                power_up(mut b, 2);
            });

            for item in speakers {
                announce(item);
            }
        }
        "#,
    );
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        concat!(
            "woof:Rex-the-very-good-dog-over-23-bytes:1\n",
            "woof:Rex-the-very-good-dog-over-23-bytes:4\n",
            "woof:Rex-the-very-good-dog-over-23-bytes:6\n",
            "beep:NoorBot-9000-heap-allocated-name:9:2\n",
        )
    );
}

#[test]
fn asan_owned_escaping_closures_and_captures() {
    let out = compile_and_run_asan(
        r#"
        fun make_formatter(move prefix: String, scale: Int) Box<fun(Int) String> {
            return move fun(x: Int) String {
                let v = x * scale;
                return "{prefix}:{v}";
            };
        }

        fun main() {
            // 1. Zero-capture closure (arrow shorthand, zero heap allocation)
            let triple: Box<fun(Int) Int> = move fun(x) => x * 3;
            println(triple(4));
            println(triple(10));

            // 2. Returning owned closure capturing heap String, calling multiple times
            let fmt = make_formatter("heap-allocated-prefix-over-23-bytes", 2);
            println(fmt(5));
            println(fmt(9));

            // 3. Storing heterogeneous escaping closures in List<Box<fun(Int) String>>
            mut handlers: List<Box<fun(Int) String>> = [];
            handlers.push(move fmt);
            let tag = "second-heap-allocated-closure-tag-over-23-bytes";
            handlers.push(move fun(x) => "{tag}={x}");

            for h in handlers {
                println(h(7));
            }
        }
        "#,
    );
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        concat!(
            "12\n",
            "30\n",
            "heap-allocated-prefix-over-23-bytes:10\n",
            "heap-allocated-prefix-over-23-bytes:18\n",
            "heap-allocated-prefix-over-23-bytes:14\n",
            "second-heap-allocated-closure-tag-over-23-bytes=7\n",
        )
    );
}

#[test]
fn rejects_invalid_dyn_trait_and_escaping_closure_usage() {
    // 1. Concrete type not implementing trait rejected
    assert_compile_fails(
        "dyn trait non-implementing type rejected",
        r#"
        trait Greeter {
            fun greet(in self) String;
        }
        struct Rock { weight: Int, }
        fun say(in g: dyn Greeter) { println(g.greet()); }
        fun main() {
            let r = Rock { weight: 5 };
            say(r);
        }
        "#,
        "does not implement trait",
    );

    // 2. Bare `dyn Trait` in struct field rejected
    assert_compile_fails(
        "bare dyn Trait in struct field rejected",
        r#"
        trait Greeter {
            fun greet(in self) String;
        }
        struct Holder {
            g: dyn Greeter,
        }
        fun main() {}
        "#,
        "wrap it in `Box<dyn Trait>`",
    );

    // 3. Non-object-safe trait (`move self`) rejected for `dyn Trait`
    assert_compile_fails(
        "non-object-safe move self trait rejected",
        r#"
        trait Consumer {
            fun finish(move self);
        }
        fun run(in c: dyn Consumer) {}
        fun main() {}
        "#,
        "not object-safe",
    );

    // 4. Calling `mut self` method on immutable `in dyn Trait` rejected
    assert_compile_fails(
        "mut method on immutable dyn Trait rejected",
        r#"
        trait Counter {
            fun inc(mut self);
        }
        fun bad(in c: dyn Counter) {
            c.inc();
        }
        fun main() {}
        "#,
        "immutable binding",
    );

    // 5. Use-after-move of variable captured by `move fun` rejected
    assert_compile_fails(
        "use after move of captured string in move fun",
        r#"
        fun main() {
            let s = "heap-allocated-string-captured-by-move-fun!";
            let f: Box<fun() Int> = move fun() => s.len();
            println(s);
            println(f());
        }
        "#,
        "use of moved",
    );

    // 6. Moving out of captured owned value inside multi-call `move fun` rejected
    assert_compile_fails(
        "moving out of captured value inside move fun rejected",
        r#"
        fun consume(move s: String) {}
        fun main() {
            let s = "heap-allocated-string-captured-by-move-fun!";
            let f: Box<fun()> = move fun() {
                consume(move s);
            };
            f();
        }
        "#,
        "cannot move out of borrowed",
    );

    // 7. Non-escaping `fun(...)` cannot escape without `move`
    assert_compile_fails(
        "non-escaping callback cannot be stored in Box<fun>",
        r#"
        fun main() {
            let f: Box<fun(Int) Int> = fun(x) => x + 1;
            println(f(1));
        }
        "#,
        "cannot escape",
    );
}
