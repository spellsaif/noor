use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run_ok(cmd: &mut Command, label: &str) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("failed to invoke {label}: {e}"));
    assert!(status.success(), "{label} failed with status {status}");
}

fn find_crt_prefix() -> &'static str {
    for candidate in [
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib",
    ] {
        if Path::new(candidate).join("crt1.o").exists() {
            return candidate;
        }
    }
    "/usr/lib64"
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(noor_bundled_tcc)");

    let tcc_dir = Path::new("third_party/tinycc");
    if !tcc_dir.join("libtcc.c").exists() {
        return;
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let mut extra_tcc_defs: Vec<&'static str> = Vec::new();
    match target_os.as_str() {
        "linux" => {}
        "macos" => extra_tcc_defs.push("-DTCC_TARGET_MACHO"),
        "windows" if target_env == "gnu" => extra_tcc_defs.push("-DTCC_TARGET_PE"),
        _ => return,
    }

    let arch_define = match target_arch.as_str() {
        "x86_64" => "TCC_TARGET_X86_64",
        "aarch64" => "TCC_TARGET_ARM64",
        "x86" => "TCC_TARGET_I386",
        _ => return,
    };

    for watched in [
        "third_party/tinycc/libtcc.c",
        "third_party/tinycc/libtcc.h",
        "third_party/tinycc/tcc.h",
        "third_party/tinycc/lib/libtcc1.c",
        "third_party/tinycc/lib/stdatomic.c",
        "third_party/tinycc/lib/atomic.S",
        "third_party/tinycc/lib/builtin.c",
        "third_party/tinycc/lib/alloca.S",
        "third_party/tinycc/lib/dsohandle.c",
    ] {
        println!("cargo:rerun-if-changed={watched}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let cfg_dir = out_dir.join("tcc_cfg");
    fs::create_dir_all(&cfg_dir).expect("create tcc_cfg");

    let crt_prefix = find_crt_prefix();
    let config_h = format!(
        "#define TCC_VERSION \"0.9.28rc\"\n\
         #define CONFIG_TCCDIR \"/usr/local/lib/tcc\"\n\
         #define CONFIG_TCC_CRTPREFIX \"{crt_prefix}\"\n\
         #define GCC_MAJOR 13\n\
         #define GCC_MINOR 0\n"
    );
    fs::write(cfg_dir.join("config.h"), config_h).expect("write config.h");

    let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let ar = env::var("AR").unwrap_or_else(|_| "ar".to_string());

    // 1. Build libtcc.a (single translation unit via ONE_SOURCE=1)
    let libtcc_o = out_dir.join("libtcc.o");
    let mut libtcc_cmd = Command::new(&cc);
    libtcc_cmd
        .args(["-c", "-O2", "-fPIC", "-DONE_SOURCE=1"])
        .arg(format!("-D{arch_define}"));
    for d in &extra_tcc_defs {
        libtcc_cmd.arg(d);
    }
    libtcc_cmd
        .arg(format!("-I{}", cfg_dir.display()))
        .arg(format!("-I{}", tcc_dir.display()))
        .arg(tcc_dir.join("libtcc.c"))
        .arg("-o")
        .arg(&libtcc_o);
    run_ok(&mut libtcc_cmd, "compile libtcc.c");

    let libtcc_a = out_dir.join("libtcc.a");
    if libtcc_a.exists() {
        let _ = fs::remove_file(&libtcc_a);
    }
    run_ok(
        Command::new(&ar).args(["rcs"]).arg(&libtcc_a).arg(&libtcc_o),
        "archive libtcc.a",
    );

    // 2. Build libtcc1.a (TinyCC runtime helpers + atomics)
    let mut tcc1_objs = Vec::new();
    let mut sources: Vec<(&str, &str)> = vec![
        ("stdatomic.c", "stdatomic.o"),
        ("atomic.S", "atomic.o"),
        ("builtin.c", "builtin.o"),
        ("alloca.S", "alloca.o"),
    ];
    if target_os == "linux" {
        sources.push(("dsohandle.c", "dsohandle.o"));
    }
    if target_arch == "aarch64" {
        sources.push(("lib-arm64.c", "lib-arm64.o"));
    } else {
        sources.push(("libtcc1.c", "libtcc1.o"));
    }

    for (src, obj_name) in sources {
        let obj = out_dir.join(obj_name);
        run_ok(
            Command::new(&cc)
                .args(["-c", "-O2"])
                .arg(format!("-I{}", tcc_dir.display()))
                .arg(format!("-I{}", tcc_dir.join("include").display()))
                .arg(tcc_dir.join("lib").join(src))
                .arg("-o")
                .arg(&obj),
            src,
        );
        tcc1_objs.push(obj);
    }

    let libtcc1_a = out_dir.join("libtcc1.a");
    if libtcc1_a.exists() {
        let _ = fs::remove_file(&libtcc1_a);
    }
    let mut ar_cmd = Command::new(&ar);
    ar_cmd.arg("rcs").arg(&libtcc1_a);
    for obj in &tcc1_objs {
        ar_cmd.arg(obj);
    }
    run_ok(&mut ar_cmd, "archive libtcc1.a");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=tcc");
    if target_os == "linux" {
        println!("cargo:rustc-link-lib=dl");
        println!("cargo:rustc-link-lib=pthread");
        println!("cargo:rustc-link-lib=m");
    }
    println!("cargo:rustc-cfg=noor_bundled_tcc");
}
