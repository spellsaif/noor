use std::fs;
use std::path::{Path, PathBuf};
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
pub fn exe_ext() -> &'static str {
    if cfg!(windows) {
        "exe"
    } else {
        "bin"
    }
}

#[allow(dead_code)]
pub fn compile_c_file(
    c_path: &Path,
    bin_path: &Path,
    c_code: &str,
    sanitizer_flag: Option<&str>,
    opt_override: Option<&str>,
) {
    let opt_flag = opt_override
        .map(str::to_string)
        .or_else(|| std::env::var("NOOR_TEST_OPT").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "-O0".to_string());

    if cfg!(windows) {
        let mut cmd = Command::new("gcc");
        cmd.args(["-Wall", "-Wextra", "-Werror", &opt_flag]);
        cmd.arg(c_path).arg("-o").arg(bin_path);
        if c_code.contains("<winsock2.h>") {
            cmd.arg("-lws2_32");
        }
        let cc_out = cmd.output().expect("invoke gcc");
        assert!(
            cc_out.status.success(),
            "gcc ({opt_flag}) build failed:\nstderr: {}\nC code:\n{}",
            String::from_utf8_lossy(&cc_out.stderr),
            c_code
        );
        return;
    }

    let mut last_err = None;
    let mut chosen_cc = "clang";
    let mut cc_out = None;
    for cc in ["clang", "gcc"] {
        let mut cmd = Command::new(cc);
        cmd.args(["-Wall", "-Wextra", "-Werror", &opt_flag]);
        if let Some(flag) = sanitizer_flag {
            cmd.args([flag, "-fno-omit-frame-pointer"]);
            if flag.contains("undefined") {
                cmd.arg("-fno-sanitize-recover=undefined");
            }
        }
        cmd.arg(c_path).arg("-o").arg(bin_path);
        if c_code.contains("<pthread.h>") {
            cmd.arg("-lpthread");
        }
        if c_code.contains("<dlfcn.h>") && cfg!(target_os = "linux") {
            cmd.arg("-ldl");
        }
        if c_code.contains("<math.h>") {
            cmd.arg("-lm");
        }
        match cmd.output() {
            Ok(out) => {
                chosen_cc = cc;
                cc_out = Some(out);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                last_err = Some(e);
                continue;
            }
            Err(e) => panic!("invoke {cc}: {e}"),
        }
    }
    let cc_out = cc_out.unwrap_or_else(|| panic!("invoke clang/gcc: {:?}", last_err));

    assert!(
        cc_out.status.success(),
        "{chosen_cc} ({opt_flag}, {:?}) build failed:\nstderr: {}\nC code:\n{}",
        sanitizer_flag,
        String::from_utf8_lossy(&cc_out.stderr),
        c_code
    );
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
    let bin_path = dir.join(format!("noor_safety_{pid}_{id}.{}", exe_ext()));
    let _guard = TempFiles {
        c_path: c_path.clone(),
        bin_path: bin_path.clone(),
    };

    fs::write(&c_path, &c_code).expect("write temp C");
    compile_c_file(&c_path, &bin_path, &c_code, Some(sanitizer_flag), None);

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
    String::from_utf8(out.stdout)
        .expect("utf8 stdout")
        .replace("\r\n", "\n")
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
    String::from_utf8(out.stdout)
        .expect("utf8 stdout")
        .replace("\r\n", "\n")
}
