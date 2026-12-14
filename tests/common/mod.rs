use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use noor::compile_to_c;

pub static TEST_ID: AtomicUsize = AtomicUsize::new(0);

pub struct TempFiles {
    pub c_path: PathBuf,
    pub bin_path: PathBuf,
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.c_path);
        let _ = fs::remove_file(&self.bin_path);
    }
}

#[allow(dead_code)]
pub fn assert_compile_fails(name: &str, src: &str, expected_fragment: &str) {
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

#[allow(dead_code)]
pub fn compile_and_run_with_sanitizer(src: &str, sanitizer_flag: &str) -> Output {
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

#[allow(dead_code)]
pub fn compile_and_run_asan(src: &str) -> Output {
    compile_and_run_with_sanitizer(src, "-fsanitize=address,undefined")
}

#[allow(dead_code)]
pub fn run_tsan_ok(src: &str) -> String {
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

#[allow(dead_code)]
pub fn run_asan_ok(src: &str) -> String {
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

