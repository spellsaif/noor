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

    // 4. `noor test --asan` (or `noor test` on Windows where MinGW lacks ASan)
    let test_args: &[&str] = if cfg!(windows) { &["test"] } else { &["test", "--asan"] };
    let test_cmd = Command::new(noor_bin())
        .args(test_args)
        .current_dir(&app_dir)
        .output()
        .expect("run noor test");
    assert!(
        test_cmd.status.success(),
        "noor {:?} failed: {}",
        test_args,
        String::from_utf8_lossy(&test_cmd.stderr)
    );
    let test_out = String::from_utf8_lossy(&test_cmd.stdout);
    assert!(
        test_out.contains("test result: ok. 1 passed; 0 failed"),
        "unexpected test output: {test_out}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn git_dependency_and_lockfile_tamper_rejection() {
    let root = temp_dir("git_dep_lock");
    let pkg_cache = root.join("pkg_cache");
    let remote_repo = root.join("remote_lib");
    let app_dir = root.join("app");
    fs::create_dir_all(remote_repo.join("src")).expect("create remote_lib/src");
    fs::create_dir_all(app_dir.join("src")).expect("create app/src");

    fs::write(
        remote_repo.join("noor.toml"),
        "[package]\nname = \"remote_lib\"\nversion = \"0.1.0\"\nentry = \"src/lib.noor\"\n",
    )
    .expect("write remote noor.toml");
    fs::write(
        remote_repo.join("src/lib.noor"),
        "fun magic() Int {\n    return 99;\n}\n",
    )
    .expect("write remote lib.noor");

    let run_git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&remote_repo)
            .output()
            .expect("invoke git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run_git(&["init"]);
    run_git(&["config", "user.email", "test@noor.local"]);
    run_git(&["config", "user.name", "Noor Test"]);
    run_git(&["add", "."]);
    run_git(&["commit", "-m", "init"]);
    run_git(&["tag", "v0.1.0"]);

    let repo_url = format!("file://{}", remote_repo.display());
    fs::write(
        app_dir.join("noor.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.noor\"\n\n[dependencies]\nremote_lib = {{ git = \"{repo_url}\", tag = \"v0.1.0\" }}\n"
        ),
    )
    .expect("write app noor.toml");
    fs::write(
        app_dir.join("src/main.noor"),
        "import \"remote_lib\";\n\nfun main() {\n    println(remote_lib.magic());\n}\n",
    )
    .expect("write app main.noor");

    let run1 = Command::new(noor_bin())
        .arg("run")
        .env("NOOR_PKG_DIR", &pkg_cache)
        .current_dir(&app_dir)
        .output()
        .expect("run noor with git dep");
    assert!(
        run1.status.success(),
        "noor run failed: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run1.stdout).trim(), "99");

    let lock_text = fs::read_to_string(app_dir.join("noor.lock")).expect("read noor.lock");
    assert!(lock_text.contains("sha256 = "));
    assert!(lock_text.contains("rev = "));

    // Tamper with the cached package and verify `noor run` rejects the tampered hash.
    let cached_dir = fs::read_dir(&pkg_cache)
        .expect("read pkg_cache")
        .next()
        .expect("cached entry")
        .expect("dir entry")
        .path();
    fs::write(
        cached_dir.join("src/lib.noor"),
        "fun magic() Int {\n    return 666;\n}\n",
    )
    .expect("tamper cached lib.noor");

    let run2 = Command::new(noor_bin())
        .arg("run")
        .env("NOOR_PKG_DIR", &pkg_cache)
        .current_dir(&app_dir)
        .output()
        .expect("run tampered noor");
    assert!(!run2.status.success(), "tampered git dep should fail");
    let stderr2 = String::from_utf8_lossy(&run2.stderr);
    assert!(
        stderr2.contains("integrity check failed"),
        "expected integrity check error, got: {stderr2}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cli_build_custom_output_path() {
    let root = temp_dir("build_custom_out");
    let src_path = root.join("hello.noor");
    let out_bin = root.join("dist").join("nested").join(format!("my_app{}", std::env::consts::EXE_SUFFIX));
    fs::write(&src_path, "fun main() {\n    println(\"custom-out-ok\");\n}\n").expect("write hello.noor");

    let build = Command::new(noor_bin())
        .args(["build", src_path.to_str().unwrap(), "-o", out_bin.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor build -o");
    assert!(
        build.status.success(),
        "noor build -o failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(out_bin.exists(), "expected custom output binary at {}", out_bin.display());

    let run = Command::new(&out_bin).output().expect("run custom binary");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "custom-out-ok");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cli_fmt_and_check() {
    let root = temp_dir("cli_fmt");
    let file = root.join("messy.noor");
    fs::write(
        &file,
        "// header\nfun main(){\nlet x=1+2;\nprintln(\"{x}\");\n}\n",
    )
    .expect("write messy.noor");

    let check1 = Command::new(noor_bin())
        .args(["fmt", "--check", file.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor fmt --check");
    assert!(!check1.status.success(), "expected --check to fail on messy file");

    let fmt_run = Command::new(noor_bin())
        .args(["fmt", file.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor fmt");
    assert!(fmt_run.status.success(), "noor fmt failed: {}", String::from_utf8_lossy(&fmt_run.stderr));

    let check2 = Command::new(noor_bin())
        .args(["fmt", "--check", file.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor fmt --check after format");
    assert!(check2.status.success(), "expected --check to pass after formatting");

    let formatted = fs::read_to_string(&file).expect("read formatted");
    assert_eq!(
        formatted,
        "// header\nfun main() {\n    let x = 1 + 2;\n    println(\"{x}\");\n}\n"
    );

    let _ = fs::remove_dir_all(&root);
}


#[test]
fn cli_lsp_stdio_roundtrip() {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(env!("CARGO_BIN_EXE_noor"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn noor lsp");

    let frame = |body: &str| format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    let src = "import \"std/json\";\nstruct User { name: String }\nfun main() { let u = User { name: \"Noor\".clone() }; println(json.encode(u)); }\n";
    let escaped_src = src.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");

    let mut payload = String::new();
    payload.push_str(&frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#));
    payload.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///tmp/noor_lsp_e2e.noor","languageId":"noor","version":1,"text":"{escaped_src}"}}}}}}"#
    )));
    payload.push_str(&frame(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#));
    payload.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"noor-lsp\""), "stdout: {stdout}");
    assert!(stdout.contains("\"diagnostics\":[]"), "expected clean diagnostics for std/json file, got: {stdout}");
}

#[test]
fn cli_check_emit_c_and_json_diagnostics() {
    let root = temp_dir("cli_check_emit_c");
    let good = root.join("good.noor");
    let bad = root.join("bad.noor");
    fs::write(&good, "fun main() {\n    let x = 40 + 2;\n    println(x);\n}\n")
        .expect("write good.noor");
    fs::write(&bad, "fun main() {\n    let x: Int = \"oops\";\n    println(x);\n}\n")
        .expect("write bad.noor");

    // 1. `noor check` succeeds without creating `build/`
    let chk = Command::new(noor_bin())
        .args(["check", good.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor check");
    assert!(chk.status.success(), "stderr: {}", String::from_utf8_lossy(&chk.stderr));
    assert!(
        String::from_utf8_lossy(&chk.stdout).contains("(ok)"),
        "stdout: {}",
        String::from_utf8_lossy(&chk.stdout)
    );
    assert!(!root.join("build").exists(), "`noor check` must not create build/");

    // 2. `noor check --json` returns structured ok JSON
    let chk_json = Command::new(noor_bin())
        .args(["check", "--json", good.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor check --json");
    assert!(chk_json.status.success());
    let out_json = String::from_utf8_lossy(&chk_json.stdout);
    assert!(out_json.contains("\"ok\":true"), "stdout: {out_json}");
    assert!(out_json.contains("\"warnings\":0"), "stdout: {out_json}");

    // 3. `noor check --json` on invalid file returns JSON error diagnostic on stderr
    let bad_json = Command::new(noor_bin())
        .args(["check", "--json", bad.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor check --json on bad file");
    assert!(!bad_json.status.success());
    let err_json = String::from_utf8_lossy(&bad_json.stderr);
    assert!(err_json.contains("\"severity\":\"error\""), "stderr: {err_json}");
    assert!(err_json.contains("\"line\":2"), "stderr: {err_json}");
    assert!(err_json.contains("type mismatch"), "stderr: {err_json}");

    // 4. `noor build --emit-c -` emits C to stdout without creating `build/`
    let emit_stdout = Command::new(noor_bin())
        .args(["build", "--emit-c", "-", good.to_str().unwrap()])
        .current_dir(&root)
        .output()
        .expect("run noor build --emit-c -");
    assert!(emit_stdout.status.success(), "stderr: {}", String::from_utf8_lossy(&emit_stdout.stderr));
    let c_stdout = String::from_utf8_lossy(&emit_stdout.stdout);
    assert!(c_stdout.contains("int main("), "expected C main in stdout");
    assert!(!root.join("build").exists(), "`--emit-c -` must not create build/");

    // 5. `noor build --emit-c=<path> --json` writes C file and skips compiling
    let emitted_path = root.join("out_dir/generated.c");
    let emit_file = Command::new(noor_bin())
        .args([
            "build",
            &format!("--emit-c={}", emitted_path.display()),
            "--json",
            good.to_str().unwrap(),
        ])
        .current_dir(&root)
        .output()
        .expect("run noor build --emit-c=<path>");
    assert!(emit_file.status.success(), "stderr: {}", String::from_utf8_lossy(&emit_file.stderr));
    let emit_json = String::from_utf8_lossy(&emit_file.stdout);
    assert!(emit_json.contains("\"ok\":true"), "stdout: {emit_json}");
    assert!(emit_json.contains("\"emitted_c\":"), "stdout: {emit_json}");
    let written_c = fs::read_to_string(&emitted_path).expect("read emitted C");
    assert!(written_c.contains("int main("));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cli_help_flag_and_test_filter() {
    let bin = env!("CARGO_BIN_EXE_noor");

    // 1. `--help`, `-h`, and `help` exit 0 and advertise `lsp` and `--filter`
    for flag in ["--help", "-h", "help"] {
        let out = Command::new(bin)
            .arg(flag)
            .output()
            .expect("run noor --help");
        assert!(
            out.status.success(),
            "noor {flag} should exit 0, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("Usage:"), "missing Usage: in {stdout}");
        assert!(stdout.contains("lsp"), "missing lsp in {stdout}");
        assert!(stdout.contains("--filter"), "missing --filter in {stdout}");
    }

    // 2. `noor test --filter` runs only matching tests
    let dir = std::env::temp_dir().join(format!("noor_test_filter_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let test_file = dir.join("sample.noor");
    fs::write(
        &test_file,
        r#"
test "alpha_math" {
    assert(1 + 1 == 2);
}

test "beta_string" {
    assert("hi".len() == 2);
}

test "alpha_extra" {
    assert(2 * 3 == 6);
}
"#,
    )
    .expect("write sample.noor");

    let out = Command::new(bin)
        .current_dir(&dir)
        .args(["test", "--filter", "alpha", "sample.noor"])
        .output()
        .expect("run noor test --filter");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "noor test --filter failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(stdout.contains("test alpha_math ... ok"), "stdout: {stdout}");
    assert!(stdout.contains("test alpha_extra ... ok"), "stdout: {stdout}");
    assert!(!stdout.contains("beta_string"), "beta_string should be filtered out: {stdout}");
    assert!(stdout.contains("2 passed; 0 failed; 1 filtered out"), "stdout: {stdout}");

    let _ = fs::remove_dir_all(&dir);
}
