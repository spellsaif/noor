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

fn compile_and_run_asan(src: &str) -> Output {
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

    let cc_out = Command::new("clang")
        .args([
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
        ])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("invoke clang");

    assert!(
        cc_out.status.success(),
        "clang ASan/UBSan build failed:\nstderr: {}\nC code:\n{}",
        String::from_utf8_lossy(&cc_out.stderr),
        c_code
    );

    Command::new(&bin_path)
        .output()
        .expect("run compiled test binary")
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
                Some(v) => consume(move s),
                None => {},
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
                Some(s) => println(s),
                None => {},
            }
            match opt {
                Some(s) => println(s),
                None => {},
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
            let mut i = 0;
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
                Some(s) => println(s),
                None => {},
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
            let mut data = [1, 2, 3];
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
            let mut words = ["a", "b"];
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
            let mut o = Outer { inner: Inner { v: 1 } };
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
            let mut nums = [1, 2, 3];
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
            let mut nums = [1, 2, 3];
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
            let mut b = Tracker.new(200, "b-longer-than-twenty-three-byte-heap-string");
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
            let mut i = 0;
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
                let mut xs = List<String>.new();
                xs.push("short");
                xs.push("this is a heap allocated string inside a list!");
                return Ok(move xs);
            }
            return Err("an error string that also exceeds twenty-three bytes!");
        }

        fun main() {
            // Wildcard arm must drop unmatched Err(String) without leaking.
            match make_res(false) {
                Ok(list) => println(list.len()),
                Err(_) => println("ignored-err"),
            }

            // Ok(list) moved into arm, cloned, mutated, and dropped.
            match make_res(true) {
                Ok(mut list) => {
                    let copy = list.clone();
                    list[1] = "another long heap string replacing previous entry!!";
                    println(copy.len());
                    println(list[1]);
                },
                _ => println("unreachable"),
            }

            // Temporary heap string concatenations in loops and conditions must not leak.
            let mut i = 0;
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
            let mut xs = [10, 20];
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
        "fun main() { let cb = || { println(1); }; }",
        "cannot escape",
    );
    assert_compile_fails(
        "store callback in struct",
        "struct Bad { f: |Int|, } fun main() {}",
        "callback types (`|...|`)",
    );
    assert_compile_fails(
        "store callback in List",
        "fun main() { let xs = List<|Int|>.new(); }",
        "callback types (`|...|`)",
    );
    assert_compile_fails(
        "return callback type",
        "fun bad() |Int| {} fun main() {}",
        "callback types (`|...|`)",
    );
    assert_compile_fails(
        "escape callback param via let",
        "fun bad(cb: |Int|) { let x = cb; } fun main() {}",
        "cannot escape",
    );
    assert_compile_fails(
        "capture aliasing with List.with_pair_mut receiver",
        r#"
            fun main() {
                let mut xs = [10, 20, 30];
                xs.with_pair_mut(0, 1, |mut a, mut b| {
                    a += xs.len();
                });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "capture aliasing with mut sibling arg",
        r#"
            fun update(mut x: Int, cb: |mut Int|) { cb(mut x); }
            fun main() {
                let mut x = 1;
                update(mut x, |mut a| { x += 1; a += 1; });
            }
        "#,
        "aliasing violation",
    );
    assert_compile_fails(
        "move captured non-Copy outer variable",
        r#"
            fun call_once(cb: ||) { cb(); }
            fun eat(move s: String) {}
            fun main() {
                let s = "heap-string-over-twenty-three-bytes!".clone();
                call_once(|| {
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

        fun apply_int(mut x: Int, cb: |mut Int|) {
            cb(mut x);
        }

        fun forward_apply(mut x: Int, cb: |mut Int|) {
            apply_int(mut x, cb);
        }

        fun map_sum(in xs: List<Int>, f: |Int| Int) Int {
            let mut sum = 0;
            for item in xs {
                sum += f(item);
            }
            return sum;
        }

        fun for_each<T>(in xs: List<T>, cb: |in T|) {
            for item in xs {
                cb(item);
            }
        }

        fun mutate_str(mut s: String, cb: |mut String|) {
            cb(mut s);
        }

        fun main() {
            let mut c = Counter { total: 10, label: "start-label-over-twenty-three-bytes" };
            let factor = 3;
            forward_apply(mut c.total, |mut v| {
                v += factor * 2;
            });
            println(c.total);

            let nums = [1, 2, 3, 4];
            let weighted = map_sum(nums, |n| {
                return n * factor;
            });
            println(weighted);

            let mut acc = 0;
            for_each<Int>(nums, |n| {
                acc += n;
            });
            println(acc);

            let mut msg = "initial-heap-string-over-twenty-three-bytes".clone();
            mutate_str(mut msg, |mut s| {
                s = "replaced-inside-callback-over-twenty-three-bytes";
            });
            println(msg);

            let mut words = [
                "alpha-heap-string-over-twenty-three-bytes!",
                "beta-heap-string-over-twenty-three-bytes!!",
                "gamma-heap-string-over-twenty-three-bytes!"
            ];
            let mut ops = 0;
            words.with_pair_mut(0, 2, |mut a, mut b| {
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
            let mut xs = [10, 20, 30];
            xs.with_pair_mut(1, 1, |mut a, mut b| {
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
            let mut xs = [10, 20];
            xs.with_pair_mut(0, 5, |mut a, mut b| {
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
