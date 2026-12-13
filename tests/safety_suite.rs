use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use noor::compile_to_c;

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

struct TempFiles {
    c_path: PathBuf,
    bin_path: PathBuf,
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.c_path);
        let _ = fs::remove_file(&self.bin_path);
    }
}

fn assert_compile_fails(name: &str, src: &str, expected_fragment: &str) {
    match compile_to_c(src) {
        Ok(_) => panic!("adversarial test '{name}' unexpectedly compiled without error!\nSource:\n{src}"),
        Err(err) => {
            assert!(
                err.contains(expected_fragment),
                "adversarial test '{name}' failed with unexpected error.\nExpected fragment: {expected_fragment:?}\nActual error: {err}"
            );
        }
    }
}

fn compile_and_run_with_sanitizer(src: &str, sanitizer_flag: &str) -> Output {
    let c_code = compile_to_c(src).unwrap_or_else(|e| {
        panic!("expected program to compile, got error: {e}\nSource:\n{src}");
    });

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir();
    let c_path = dir.join(format!("noor_safety_{pid}_{id}.c"));
    let bin_path = dir.join(format!("noor_safety_{pid}_{id}.bin"));
    let _guard = TempFiles {
        c_path: c_path.clone(),
        bin_path: bin_path.clone(),
    };

    fs::write(&c_path, &c_code).expect("write temp C");

    let mut cmd = Command::new("clang");
    cmd.args([
        "-Wall",
        "-Wextra",
        "-Werror",
        sanitizer_flag,
        "-fno-omit-frame-pointer",
    ]);
    cmd.arg(&c_path).arg("-o").arg(&bin_path);
    if c_code.contains("<pthread.h>") {
        cmd.arg("-lpthread");
    }
    let cc_out = cmd.output().expect("invoke clang");

    assert!(
        cc_out.status.success(),
        "clang {sanitizer_flag} build failed:\nstderr: {}\nC code:\n{}",
        String::from_utf8_lossy(&cc_out.stderr),
        c_code
    );

    Command::new(&bin_path)
        .output()
        .expect("run compiled test binary")
}

fn compile_and_run_asan(src: &str) -> Output {
    compile_and_run_with_sanitizer(src, "-fsanitize=address,undefined")
}

fn run_tsan_ok(src: &str) -> String {
    let out = compile_and_run_with_sanitizer(src, "-fsanitize=thread");
    assert!(
        out.status.success(),
        "TSan runtime failed (status {:?}):\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf8 stdout")
}

fn run_asan_ok(src: &str) -> String {
    let out = compile_and_run_asan(src);
    assert!(
        out.status.success(),
        "ASan/UBSan runtime failed (status {:?}):\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf8 stdout")
}

// ============================================================================
// 1. Adversarial Compile-Fail Traps
// ============================================================================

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
        let bin_path = dir.join(format!("noor_diff_{pid}_{id}.bin"));
        let _guard = TempFiles {
            c_path: c_path.clone(),
            bin_path: bin_path.clone(),
        };
        fs::write(&c_path, &c_code).expect("write diff C");
        let cc = Command::new("clang")
            .args(["-O3", "-Wall", "-Wextra", "-Werror"])
            .arg(&c_path)
            .arg("-o")
            .arg(&bin_path)
            .arg("-lpthread")
            .output()
            .expect("invoke clang -O3");
        assert!(
            cc.status.success(),
            "clang -O3 failed:\n{}",
            String::from_utf8_lossy(&cc.stderr)
        );
        let run = Command::new(&bin_path).output().expect("run diff bin");
        assert!(run.status.success());
        String::from_utf8(run.stdout).expect("utf8 stdout")
    };

    let expected = "19\n39\n125\n14\n7\n0\n";
    let out_restrict = run_o3(true, true);
    let out_no_restrict = run_o3(false, false);
    assert_eq!(out_restrict, expected);
    assert_eq!(out_no_restrict, expected);
    assert_eq!(run_asan_ok(src), expected);
}

#[test]
fn rejects_unsafe_ffi_file_arena_and_try_misuse() {
    assert_compile_fails(
        "extern call outside unsafe",
        r#"
            extern fun puts(s: CStr) CInt;
            fun main() {
                "hi".with_cstr(fun(p) {
                    puts(p);
                });
            }
        "#,
        "requires an `unsafe { ... }` block",
    );
    assert_compile_fails(
        "Ptr dereference outside unsafe",
        r#"
            fun main() {
                let p = Ptr.null();
                println(p.read_byte());
            }
        "#,
        "requires an `unsafe { ... }` block",
    );
    assert_compile_fails(
        "Ptr is not Send across threads",
        r#"
            fun main() {
                let p = Ptr.null();
                let t = spawn_thread(fun() {
                    return p.is_null();
                });
                println(t.join());
            }
        "#,
        "non-Send",
    );
    assert_compile_fails(
        "File rejected inside Arena (not TrivialDrop)",
        r#"
            struct Holder {
                f: File,
            }
            fun main() {
                with scratch = Arena.new() {
                    let _r: ArenaRef<Holder> = scratch.alloc(Holder { f: File.open("x", "r")? });
                }
            }
        "#,
        "TrivialDrop",
    );
    assert_compile_fails(
        "File.close on immutable binding rejected",
        r#"
            fun test() Result<Int, String> {
                let f = File.open("x", "r")?;
                f.close();
                return Ok(1);
            }
            fun main() {}
        "#,
        "immutable binding",
    );
    assert_compile_fails(
        "cloning File rejected",
        r#"
            fun bad(in f: File) {
                let _c = f.clone();
            }
            fun main() {}
        "#,
        "cannot clone `File`",
    );
    assert_compile_fails(
        "? on mismatched Result error type",
        r#"
            fun inner() Result<Int, Int> {
                return Err(7);
            }
            fun outer() Result<Int, String> {
                let v = inner()?;
                return Ok(v);
            }
            fun main() {}
        "#,
        "error type mismatch",
    );
}

#[test]
fn asan_string_byte_at_cstr_and_extern_ffi() {
    let src = r#"
        extern fun atoi(s: CStr) CInt;
        extern fun malloc(n: CUsize) Ptr;
        extern fun free(p: Ptr);

        fun main() {
            let sso = "ABC";
            println(sso.byte_at(0));
            println(sso.byte_at(2));

            let heap = "012345678901234567890123Z";
            println(heap.byte_at(24));

            unsafe {
                let num_str = "42";
                num_str.with_cstr(fun(p) {
                    println(atoi(p));
                });

                let big_num = "                         12345";
                big_num.with_cstr(fun(p) {
                    println(atoi(p));
                });

                let buf = malloc(16);
                let p1 = buf.offset(0);
                p1.write_byte(78);
                buf.offset(1).write_byte(111);
                buf.offset(2).write_byte(111);
                buf.offset(3).write_byte(114);
                buf.offset(4).write_byte(0);
                println(buf.to_string());

                let int_slot = buf.offset(8);
                int_slot.write_int(987654321);
                println(int_slot.read_int());
                free(buf);
            }
            println(Ptr.null().is_null());
        }
    "#;
    let stdout = run_asan_ok(src);
    assert_eq!(stdout, "65\n67\n90\n42\n12345\nNoor\n987654321\ntrue\n");

    let out1 = compile_and_run_asan(
        r#"
            fun main() {
                let s = "abc";
                println(s.byte_at(3));
            }
        "#,
    );
    assert!(!out1.status.success());
    assert!(String::from_utf8_lossy(&out1.stdout).contains("noor panic: String.byte_at index out of bounds"));

    let out2 = compile_and_run_asan(
        r#"
            fun main() {
                let p = Ptr.null();
                unsafe {
                    println(p.read_byte());
                }
            }
        "#,
    );
    assert!(!out2.status.success());
    assert!(String::from_utf8_lossy(&out2.stdout).contains("noor panic: null pointer dereference"));
}

#[test]
fn asan_file_io_raii_drop_and_question_mark_cleanup() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let tmp_file = std::env::temp_dir().join(format!("noor_io_test_{}_{id}.txt", std::process::id()));
    let path_lit = tmp_file.to_string_lossy().replace('\\', "/");

    let src = format!(
        r#"
        struct Node {{
            val: Int,
        }}

        struct DropTrace {{
            code: Int,
        }}

        impl DropTrace {{
            fun drop(mut self) {{
                println(self.code);
            }}
        }}

        fun fail_open() Result<Int, String> {{
            return Err("boom-missing-resource-over-23-bytes".clone());
        }}

        fun take_and_fail(move s: String, _x: Int) Result<Int, String> {{
            return Err("unused-err".clone());
        }}

        fun try_cleanup_test(in ok_path: String) Result<Int, String> {{
            let _t1 = DropTrace {{ code: 777 }};
            let _f = File.open(ok_path, "r")?;
            let owned_arg = "in-flight-owned-heap-string-over-23-bytes".clone();
            let _unused = take_and_fail(move owned_arg, fail_open()?);
            return Ok(1);
        }}

        fun roundtrip(in path: String) Result<Int, String> {{
            let _written = write_file(path, "line-one\nline-two-longer-than-twenty-three-bytes!\n")?;
            mut f = File.open(path, "r")?;
            match f.read_line() {{
                case Some(l1) {{ println(l1); }}
                case None {{ println("eof1"); }}
            }}
            match f.read_line() {{
                case Some(l2) {{ println(l2); }}
                case None {{ println("eof2"); }}
            }}
            f.close();

            mut f2 = File.open(path, "a")?;
            let _n = f2.write_str("appended\n")?;
            f2.flush();
            // f2 closed deterministically via RAII drop on scope exit!
            return Ok(99);
        }}

        fun option_try_test(h: Option<Handle<Node>>, mut p: Pool<Node>) Option<Int> {{
            let handle = h?;
            return Some(p[handle].val);
        }}

        fun main() {{
            let path = "{path_lit}";
            match roundtrip(path) {{
                case Ok(n) {{ println(n); }}
                case Err(e) {{ println(e); }}
            }}
            match read_file(path) {{
                case Ok(all) {{ println(all.len()); }}
                case Err(e) {{ println(e); }}
            }}
            match try_cleanup_test(path) {{
                case Ok(v) {{ println(v); }}
                case Err(e) {{ println(e); }}
            }}

            mut pool = Pool<Node>.new();
            let hn = pool.insert(Node {{ val: 55 }});
            match option_try_test(Some(hn), mut pool) {{
                case Some(v) {{ println(v); }}
                case None {{ println(-1); }}
            }}
            match option_try_test(None, mut pool) {{
                case Some(v) {{ println(v); }}
                case None {{ println(-2); }}
            }}
        }}
        "#
    );

    let stdout = run_asan_ok(&src);
    let _ = fs::remove_file(&tmp_file);
    assert_eq!(
        stdout,
        "line-one\nline-two-longer-than-twenty-three-bytes!\n99\n59\n777\nboom-missing-resource-over-23-bytes\n55\n-2\n"
    );
}

#[test]
fn asan_multi_file_imports_and_program_args() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_mod_test_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp module dir");
    let lib_path = dir.join("math_lib.noor");
    let entry_path = dir.join("main.noor");
    let cyc_a = dir.join("cyc_a.noor");
    let cyc_b = dir.join("cyc_b.noor");

    let sub_dir = dir.join("extra");
    fs::create_dir_all(&sub_dir).expect("create extra dir");
    let extra_path = sub_dir.join("vec.noor");
    let bad_bare_path = dir.join("bad_bare.noor");
    let bad_sym_path = dir.join("bad_sym.noor");
    let bad_val_path = dir.join("bad_val.noor");

    fs::write(
        &lib_path,
        r#"
        struct Vec2 {
            x: Int,
            y: Int,
        }
        impl Vec2 {
            fun sum(in self) Int {
                return self.x + self.y;
            }
        }
        fun helper() Int {
            return 100;
        }
        "#,
    )
    .expect("write lib module");
    fs::write(
        &extra_path,
        r#"
        fun helper() Int {
            return 7;
        }
        "#,
    )
    .expect("write extra module");
    fs::write(
        &entry_path,
        r#"
        import "math_lib.noor";
        import "math_lib.noor" { Vec2 };
        import "extra/vec.noor" as ev;

        fun main() {
            let v1 = math_lib.Vec2 { x: 11, y: 31 };
            let v2 = Vec2 { x: 1, y: 2 };
            println(v1.sum());
            println(v2.sum() + math_lib.helper() + ev.helper());
            let argv = args();
            println(argv.len());
            if argv.len() >= 3 {
                println(argv[1]);
                println(argv[2]);
            }
        }
        "#,
    )
    .expect("write entry module");

    fs::write(
        &bad_bare_path,
        "import \"math_lib.noor\";\nfun main() { let v = Vec2 { x: 1, y: 2 }; }\n",
    )
    .expect("write bad_bare");
    fs::write(
        &bad_sym_path,
        "import \"math_lib.noor\" { Missing };\nfun main() {}\n",
    )
    .expect("write bad_sym");
    fs::write(
        &bad_val_path,
        "import \"math_lib.noor\";\nfun main() { let x = math_lib; }\n",
    )
    .expect("write bad_val");

    fs::write(&cyc_a, "import \"cyc_b.noor\";\nfun main() {}\n").expect("write cyc_a");
    fs::write(&cyc_b, "import \"cyc_a.noor\";\n").expect("write cyc_b");

    let cyc_err = noor::compile_file_to_c(&cyc_a).expect_err("must detect import cycle");
    assert!(
        cyc_err.contains("import cycle"),
        "unexpected cycle error: {cyc_err}"
    );
    assert!(
        noor::compile_file_to_c(&bad_bare_path)
            .expect_err("namespace must isolate unimported Vec2")
            .contains("unknown struct 'Vec2'")
    );
    assert!(
        noor::compile_file_to_c(&bad_sym_path)
            .expect_err("must reject missing imported symbol")
            .contains("has no symbol 'Missing'")
    );
    assert!(
        noor::compile_file_to_c(&bad_val_path)
            .expect_err("must reject module namespace as value")
            .contains("module namespace 'math_lib' cannot be used as a value")
    );

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile multi-file program");
    let c_path = dir.join("out.c");
    let bin_path = dir.join("out.bin");
    fs::write(&c_path, &c_code).expect("write out.c");
    let cc = Command::new("clang")
        .args(["-fsanitize=address,undefined", "-fno-omit-frame-pointer", "-O1"])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("clang compile");
    assert!(
        cc.status.success(),
        "clang failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&bin_path)
        .args(["alpha-cli-arg-over-twenty-three-bytes!", "beta"])
        .output()
        .expect("run multi-file binary");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).expect("utf8 stdout");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout,
        "42\n110\n3\nalpha-cli-arg-over-twenty-three-bytes!\nbeta\n"
    );
}

#[test]
fn asan_int_to_string_and_ptr_to_string_len() {
    let src = r#"
        extern fun malloc(size: CUsize) Ptr;
        extern fun free(ptr: Ptr) Void;

        fun main() {
            println((0).to_string());
            println((-42).to_string());
            println((123456789).to_string());
            let min_i = -9223372036854775807 - 1;
            println(min_i.to_string());

            unsafe {
                let p = malloc(8);
                p.offset(0).write_byte(65);
                p.offset(1).write_byte(0);
                p.offset(2).write_byte(66);
                p.offset(3).write_byte(67);
                let s = p.to_string_len(4);
                println(s.len());
                println(s.byte_at(2));
                let empty = p.to_string_len(0);
                println(empty.len());
                free(p);
            }
        }
    "#;
    let stdout = run_asan_ok(src);
    assert_eq!(stdout, "0\n-42\n123456789\n-9223372036854775808\n4\n66\n0\n");
}

#[test]
fn asan_std_http_server_and_net_client_loopback() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_http_test_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp http dir");
    let entry_path = dir.join("http_loopback.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/http";
        import "std/http" { Request, Response };
        import "std/net";

        fun route_req(in req: Request) Response {
            match req.path {
                case "/hello" {
                    mut hdr = "none";
                    match req.header("x-custom") {
                        case Some(v) { hdr = v; }
                        case None {}
                    }
                    return Response.html(200, "<h1>" + req.query.clone() + ":" + hdr + "</h1>")
                        .with_header("X-Powered-By", "Noor");
                }
                case "/echo" {
                    return Response.json(200, req.body.clone());
                }
                case _ {
                    return Response.text(404, "missing");
                }
            }
        }

        fun send_raw_http(port: Int, in raw_req: String) String {
            match net.TcpStream.connect("127.0.0.1", port) {
                case Ok(mut stream) {
                    let _wr = stream.write_all(raw_req);
                    mut out = "";
                    while true {
                        match stream.read_bytes(1024) {
                            case Ok(chunk) {
                                if chunk.len() == 0 {
                                    break;
                                }
                                out = out + chunk;
                            }
                            case Err(_) {
                                break;
                            }
                        }
                    }
                    stream.close();
                    return out;
                }
                case Err(e) {
                    return "CONNECT_ERR:" + e;
                }
            }
        }

        fun main() {
            match http.Server.bind("127.0.0.1", 0) {
                case Ok(mut srv) {
                    match srv.local_port() {
                        case Ok(port) {
                            let client = spawn_thread(fun() {
                                let r1 = send_raw_http(
                                    port,
                                    "GET /hello?lang=noor HTTP/1.1\r\nHost: localhost\r\nX-Custom: ok\r\n\r\n",
                                );
                                let r2 = send_raw_http(
                                    port,
                                    "POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9\r\n\r\nnoor-body",
                                );
                                return r1 + "\n---\n" + r2;
                            });

                            let _a1 = srv.accept_once(fun(in req) { return route_req(req); });
                            let _a2 = srv.accept_once(fun(in req) { return route_req(req); });
                            srv.close();

                            let combined = client.join();
                            println(combined);
                        }
                        case Err(e) {
                            println("port failed: " + e);
                            srv.close();
                        }
                    }
                }
                case Err(e) {
                    println("bind failed: " + e);
                }
            }
        }
        "#,
    )
    .expect("write http loopback test");

    // Verify embedded stdlib resolution works from temp directory outside repo std/.
    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/http loopback");
    // Also verify `--stdlib` / LoadOptions disk loading resolves the repo `std/` cleanly.
    let disk_prog = noor::load_program_from_file_with_options(
        &entry_path,
        &noor::module::LoadOptions {
            stdlib_dir: Some(std::path::PathBuf::from("std")),
        },
    )
    .expect("load std/http via explicit stdlib_dir");
    assert!(disk_prog.functions.iter().any(|f| f.name == "main"));

    let c_path = dir.join("out.c");
    let bin_path = dir.join("out.bin");
    fs::write(&c_path, &c_code).expect("write out.c");
    let cc = Command::new("clang")
        .args([
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            "-O1",
            "-lpthread",
        ])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("clang compile http loopback");
    assert!(
        cc.status.success(),
        "clang failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run http loopback");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).expect("utf8 stdout");
    let _ = fs::remove_dir_all(&dir);

    assert!(stdout.contains("HTTP/1.1 200 OK\r\n"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("Content-Type: text/html; charset=utf-8\r\n"),
        "stdout:\n{stdout}"
    );
    assert!(stdout.contains("X-Powered-By: Noor\r\n"), "stdout:\n{stdout}");
    assert!(stdout.contains("<h1>lang=noor:ok</h1>"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("Content-Type: application/json; charset=utf-8\r\n"),
        "stdout:\n{stdout}"
    );
    assert!(stdout.contains("Content-Length: 9\r\n"), "stdout:\n{stdout}");
    assert!(stdout.contains("\r\n\r\nnoor-body"), "stdout:\n{stdout}");
}
