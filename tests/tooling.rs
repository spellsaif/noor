use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_{prefix}_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn noor_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_noor"))
}

#[test]
fn test_blocks_stripped_from_release_and_assert_eq_works() {
    let src = r#"
        fun add(a: Int, b: Int) Int {
            return a + b;
        }

        test "stripped in normal build" {
            assert(add(2, 3) == 5);
            assert_eq("noor", "noor");
            assert_eq(10, 10);
        }

        fun main() {
            println("main-only");
        }
    "#;
    let normal_c = noor::compile_to_c(src).expect("compile normal");
    assert!(!normal_c.contains("__noor_test_0"));

    let tokens = noor::lexer::tokenize(src).expect("lex");
    let prog = noor::parser::parse(tokens).expect("parse");
    let (test_c, count) = noor::compile_tests_to_c(&prog, true).expect("compile tests");
    assert_eq!(count, 1);
    assert!(test_c.contains("__noor_test_0"));
}

#[test]
fn cli_init_run_and_test_with_path_c_dep_and_lockfile() {
    let root = temp_dir("cli_tooling");
    let app_dir = root.join("my_app");
    let dep_dir = root.join("c_helper");
    let dep_src = dep_dir.join("src");
    let dep_c = dep_dir.join("c");
    fs::create_dir_all(&dep_src).expect("create dep src");
    fs::create_dir_all(&dep_c).expect("create dep c");

    // Create a declarative C-wrapping dependency (`c_helper`) with no build.rs!
    fs::write(
        dep_dir.join("noor.toml"),
        r#"
[package]
name = "c_helper"
version = "0.1.0"
entry = "src/lib.noor"

[c_deps]
sources = ["c/helper.c"]
includes = ["c"]
"#,
    )
    .expect("write dep noor.toml");

    fs::write(
        dep_c.join("helper.h"),
        "long long c_helper_mul(long long a, long long b);\n",
    )
    .expect("write helper.h");

    fs::write(
        dep_c.join("helper.c"),
        "#include \"helper.h\"\nlong long c_helper_mul(long long a, long long b) { return a * b; }\n",
    )
    .expect("write helper.c");

    fs::write(
        dep_src.join("lib.noor"),
        r#"
extern fun c_helper_mul(a: Int, b: Int) Int;

fun mul(a: Int, b: Int) Int {
    unsafe {
        return c_helper_mul(a, b);
    }
}
"#,
    )
    .expect("write dep lib.noor");

    // 1. Run `noor init`
    let init = Command::new(noor_bin())
        .args(["init", app_dir.to_str().unwrap()])
        .output()
        .expect("run noor init");
    assert!(
        init.status.success(),
        "noor init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    assert!(app_dir.join("noor.toml").is_file());
    assert!(app_dir.join("src/main.noor").is_file());
    assert!(app_dir.join("tests/basic.noor").is_file());

    // 2. Add `c_helper` path dependency to `my_app/noor.toml` and use it in `src/main.noor` & `tests/basic.noor`
    fs::write(
        app_dir.join("noor.toml"),
        r#"
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.noor"

[dependencies]
c_helper = { path = "../c_helper" }
"#,
    )
    .expect("write app noor.toml");

    fs::write(
        app_dir.join("src/main.noor"),
        r#"
import "c_helper";

fun main() {
    println(c_helper.mul(6, 7));
}
"#,
    )
    .expect("write app main.noor");

    fs::write(
        app_dir.join("tests/basic.noor"),
        r#"
import "c_helper";

test "c_helper multiplies via declarative c_deps" {
    assert_eq(c_helper.mul(3, 9), 27);
    let b: UInt8 = 12;
    assert_eq(b as Int, 12);
    assert(true);
}
"#,
    )
    .expect("write app test");

    // 3. `noor run` (with no file arg — reads noor.toml, resolves dep, compiles C source, writes noor.lock)
    let run = Command::new(noor_bin())
        .arg("run")
        .current_dir(&app_dir)
        .output()
        .expect("run noor run");
    assert!(
        run.status.success(),
        "noor run failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");
    assert!(app_dir.join("noor.lock").is_file());

    // 4. `noor test --asan`
    let test_cmd = Command::new(noor_bin())
        .args(["test", "--asan"])
        .current_dir(&app_dir)
        .output()
        .expect("run noor test --asan");
    assert!(
        test_cmd.status.success(),
        "noor test --asan failed: {}",
        String::from_utf8_lossy(&test_cmd.stderr)
    );
    let test_out = String::from_utf8_lossy(&test_cmd.stdout);
    assert!(
        test_out.contains("test result: ok. 1 passed; 0 failed"),
        "unexpected test output: {test_out}"
    );

    let _ = fs::remove_dir_all(&root);
}
