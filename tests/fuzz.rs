mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        (self.next() as usize) % upper
    }
}

const SEEDS: &[&str] = &[
    r#"
        struct Pair { a: Int, b: Int }
        fun main() {
            mut p = Pair { a: 1, b: 2 };
            scope {
                spawn { p.a += 10; };
                spawn { p.b += 20; };
            }
            println(p.a + p.b);
        }
    "#,
    r#"
        enum Msg { Ping, Val(Int), Text(String) }
        fun check(in m: Msg) Int {
            match m {
                case Msg.Ping { return 0; }
                case Msg.Val(x) if x > 0 { return x; }
                case Msg.Val(_) | Msg.Text(_) { return -1; }
            }
        }
        fun main() { println(check(Msg.Val(7))); }
    "#,
    r#"
        fun main() {
            mut xs = [1, 2, 3, 4];
            xs.with_split_mut(2, fun(mut l, mut r) {
                l.push(9);
                r[0] = 8;
            });
            let a = AtomicInt.new(0);
            a.fetch_add(1);
            println(xs.len() + a.load());
        }
    "#,
    r#"
        task fun worker(move tx: Sender<Int>) {
            wait Task.yield_now();
            tx.send(42);
        }
        fun main() {
            let ch: Channel<Int> = Channel.new();
            let tx = ch.sender();
            let rx = ch.receiver();
            Task.run(worker(move tx));
            if let Some(v) = rx.recv() { println(v); }
        }
    "#,
    r#"
        fun main() {
            mut p = Pool<Int>.new();
            let h = p.insert(10);
            let opt: Handle<Int>? = Some(h);
            let v = opt ?? h;
            println(p[v]);
        }
    "#,
];

const TOKENS: &[&str] = &[
    "fun", "task", "let", "mut", "in", "move", "struct", "enum", "trait", "impl",
    "if", "else", "match", "case", "while", "for", "break", "continue", "return",
    "import", "extern", "unsafe", "with", "scope", "spawn", "wait", "as", "test",
    "Int", "UInt8", "Float64", "Bool", "String", "Void", "List", "Map", "Pool",
    "Handle", "Arena", "Span", "Shared", "Weak", "Mutex", "Channel", "AtomicInt",
    "AtomicBool", "Option", "Result", "Some", "None", "Ok", "Err", "true", "false",
    "{", "}", "(", ")", "[", "]", "<", ">", ";", ":", ",", ".", "=", "==", "!=",
    "+", "-", "*", "/", "?", "??", "=>", "->", "0", "42", "-1", "\"abc\"", "x", "y",
];

#[test]
fn fuzz_frontend_never_panics() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);

    // 1. Mutate valid seed programs (truncations, splices, character replacements).
    for i in 0..300 {
        let base = SEEDS[i % SEEDS.len()].as_bytes().to_vec();
        let mut mutated = base.clone();

        match rng.gen_range(4) {
            0 => {
                // Truncate at random boundary (stay on valid UTF-8 chars since seeds are ASCII).
                let cut = rng.gen_range(mutated.len().max(1));
                mutated.truncate(cut);
            }
            1 => {
                // Splice two seeds together.
                let other = SEEDS[rng.gen_range(SEEDS.len())].as_bytes();
                let a = rng.gen_range(mutated.len().max(1));
                let b = rng.gen_range(other.len().max(1));
                mutated.truncate(a);
                mutated.extend_from_slice(&other[b..]);
            }
            2 => {
                // Replace 1..4 ASCII bytes with random tokens/delimiters.
                let count = 1 + rng.gen_range(4);
                for _ in 0..count {
                    if !mutated.is_empty() {
                        let pos = rng.gen_range(mutated.len());
                        mutated[pos] = b"{}()[];:,.+-*/<>?!@#$%^&*~"[rng.gen_range(26)];
                    }
                }
            }
            _ => {
                // Insert a random keyword/token into a random position.
                let tok = TOKENS[rng.gen_range(TOKENS.len())];
                let pos = rng.gen_range(mutated.len().max(1));
                let mut out = String::from_utf8_lossy(&mutated[..pos]).into_owned();
                out.push(' ');
                out.push_str(tok);
                out.push(' ');
                out.push_str(&String::from_utf8_lossy(&mutated[pos..]));
                mutated = out.into_bytes();
            }
        }

        let src = String::from_utf8_lossy(&mutated).into_owned();
        let res = catch_unwind(AssertUnwindSafe(|| noor::compile_to_c(&src)));
        assert!(
            res.is_ok(),
            "compiler panicked on mutated input #{i}:\n{src}"
        );
    }

    // 2. Pure random token streams (including pathological nesting).
    for i in 0..300 {
        let len = 5 + rng.gen_range(45);
        let mut src = String::new();
        for _ in 0..len {
            src.push_str(TOKENS[rng.gen_range(TOKENS.len())]);
            src.push(' ');
        }
        let res = catch_unwind(AssertUnwindSafe(|| noor::compile_to_c(&src)));
        assert!(
            res.is_ok(),
            "compiler panicked on random token stream #{i}:\n{src}"
        );
    }
}

fn gen_valid_program(rng: &mut Rng) -> String {
    let split_mid = 1 + rng.gen_range(4);
    let list_len = 5 + rng.gen_range(5);
    let add_val = 1 + rng.gen_range(20);
    let use_map = rng.gen_range(2) == 0;
    let use_pool = rng.gen_range(2) == 0;
    let use_task = rng.gen_range(2) == 0;

    let mut body = String::new();
    body.push_str("struct Pair { left: Int, right: Int }\n");
    if use_task {
        body.push_str("task fun bg_step(move a: AtomicInt) Int {\n");
        body.push_str("    wait Task.yield_now();\n");
        body.push_str(&format!("    return a.fetch_add({add_val});\n"));
        body.push_str("}\n");
    }
    body.push_str("fun main() {\n");
    body.push_str("    mut xs: List<Int> = [];\n");
    body.push_str(&format!("    for i in 0..{list_len} {{ xs.push(i); }}\n"));
    body.push_str("    let ops = AtomicInt.new(0);\n");
    body.push_str(&format!(
        "    xs.with_split_mut({split_mid}, fun(mut l, mut r) {{\n"
    ));
    body.push_str("        scope {\n");
    body.push_str("            spawn { for mut v in l { v += 1; ops.fetch_add(1); } };\n");
    body.push_str("            spawn { for mut v in r { v += 2; ops.fetch_add(1); } };\n");
    body.push_str("        }\n");
    body.push_str("    });\n");
    body.push_str("    mut p = Pair { left: 0, right: 0 };\n");
    body.push_str("    scope {\n");
    body.push_str(&format!("        spawn {{ p.left = {add_val}; }};\n"));
    body.push_str("        spawn { p.right = ops.load(); };\n");
    body.push_str("    }\n");

    if use_map {
        body.push_str("    mut m = Map<Int, String>.new();\n");
        body.push_str("    m.insert(1, \"fuzz_long_heap_string_over_23_bytes!\");\n");
        body.push_str("    m.upsert(1, \"fallback\", fun(mut s) { s = \"updated_long_heap_string_over_23!\"; });\n");
        body.push_str("    let _ = m.remove(1);\n");
    }
    if use_pool {
        body.push_str("    mut pool = Pool<Int>.new();\n");
        body.push_str("    let h1 = pool.insert(10);\n");
        body.push_str("    let h2 = pool.insert(20);\n");
        body.push_str("    pool.with_pair_mut(h1, h2, fun(mut a, mut b) { a += b; });\n");
        body.push_str("    let _ = pool.remove(h1);\n");
    }
    if use_task {
        body.push_str("    let t_res = Task.run(bg_step(AtomicInt.new(5)));\n");
        body.push_str("    let _ = t_res;\n");
    }
    body.push_str("    println(p.left + p.right);\n");
    body.push_str("}\n");
    body
}

#[test]
fn fuzz_codegen_mini_asan() {
    let mut rng = Rng(0x1234_5678_9abc_def0);
    for _ in 0..8 {
        let src = gen_valid_program(&mut rng);
        let out = common::compile_and_run_asan(&src);
        assert!(
            out.status.success(),
            "generated program failed ASan/UBSan:\nstderr: {}\nsrc:\n{}",
            String::from_utf8_lossy(&out.stderr),
            src
        );
    }
}

#[test]
#[ignore]
fn fuzz_codegen_deep_asan() {
    let mut rng = Rng(0xdead_beef_cafe_babe);
    for _ in 0..50 {
        let src = gen_valid_program(&mut rng);
        let out = common::compile_and_run_asan(&src);
        assert!(
            out.status.success(),
            "generated program failed ASan/UBSan:\nstderr: {}\nsrc:\n{}",
            String::from_utf8_lossy(&out.stderr),
            src
        );
    }
}
