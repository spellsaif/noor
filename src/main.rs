use noor::{
    codegen, ir, lexer, load_program_from_file_with_options, module::LoadOptions, typecheck,
};

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Allocator {
    System,
    Jemalloc,
    Tcmalloc,
    Mimalloc,
}

enum Mode {
    Tokens,
    Ast,
    Build {
        release: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
    },
    Run {
        release: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
        prog_args: Vec<String>,
    },
}

fn main() -> ExitCode {
    match run_cli() {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("noorc error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn parse_cli(args: &[String]) -> Result<(Mode, Option<PathBuf>, String), String> {
    let usage = || {
        format!(
            "Usage:\n  {0} run [--release] [--no-restrict] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor> [-- <args>...]\n  {0} build [--release] [--no-restrict] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor>\n  {0} [--tokens | --ast] [--stdlib <dir>] <file.noor>",
            args[0]
        )
    };

    if args.len() < 2 {
        return Err(usage());
    }

    let mut idx = 1;
    let mut subcmd = "build";
    if matches!(args[idx].as_str(), "run" | "build") {
        subcmd = args[idx].as_str();
        idx += 1;
    }

    let mut inspect_mode: Option<&str> = None;
    let mut release = false;
    let mut no_restrict = false;
    let mut allocator = Allocator::System;
    let mut cc: Option<String> = None;
    let mut stdlib_dir: Option<PathBuf> = None;
    let mut links: Vec<String> = Vec::new();
    let mut prog_args: Vec<String> = Vec::new();
    let mut input_path: Option<String> = None;

    while idx < args.len() {
        match args[idx].as_str() {
            "--" => {
                prog_args.extend(args[idx + 1..].iter().cloned());
                break;
            }
            "--tokens" => inspect_mode = Some("tokens"),
            "--ast" => inspect_mode = Some("ast"),
            "--release" => release = true,
            "--no-restrict" => no_restrict = true,
            "--allocator" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected allocator name after '--allocator'".to_string());
                }
                allocator = match args[idx].as_str() {
                    "system" => Allocator::System,
                    "jemalloc" => Allocator::Jemalloc,
                    "tcmalloc" => Allocator::Tcmalloc,
                    "mimalloc" => Allocator::Mimalloc,
                    other => {
                        return Err(format!(
                            "unknown allocator '{other}' (expected 'system', 'jemalloc', 'tcmalloc', or 'mimalloc')"
                        ));
                    }
                };
            }
            "--cc" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected compiler name after '--cc'".to_string());
                }
                cc = Some(args[idx].clone());
            }
            "--stdlib" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected directory path after '--stdlib'".to_string());
                }
                stdlib_dir = Some(PathBuf::from(&args[idx]));
            }
            "--link" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected library name after '--link'".to_string());
                }
                links.push(args[idx].clone());
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{flag}'\n{}", usage()));
            }
            path => {
                if input_path.is_some() {
                    return Err(usage());
                }
                input_path = Some(path.to_string());
            }
        }
        idx += 1;
    }

    let path = input_path.ok_or_else(usage)?;
    let mode = match inspect_mode {
        Some("tokens") => Mode::Tokens,
        Some("ast") => Mode::Ast,
        _ if subcmd == "run" => Mode::Run {
            release,
            no_restrict,
            allocator,
            cc,
            links,
            prog_args,
        },
        _ => Mode::Build {
            release,
            no_restrict,
            allocator,
            cc,
            links,
        },
    };

    Ok((mode, stdlib_dir, path))
}

fn run_cli() -> Result<u8, String> {
    let args: Vec<String> = env::args().collect();
    let (mode, stdlib_dir, input_path) = parse_cli(&args)?;

    // Stage 1: Token inspection if requested
    if matches!(mode, Mode::Tokens) {
        let source = fs::read_to_string(&input_path)
            .map_err(|e| format!("Could not read '{input_path}': {e}"))?;
        let tokens = lexer::tokenize(&source)?;
        for token in &tokens {
            println!("{:>3}:{:<3} {:?}", token.line, token.col, token.kind);
        }
        return Ok(0);
    }

    // Stage 2: Load & parse entry module plus recursive `import` dependencies
    let program = load_program_from_file_with_options(
        Path::new(&input_path),
        &LoadOptions { stdlib_dir },
    )?;
    if matches!(mode, Mode::Ast) {
        println!("{program:#?}");
        return Ok(0);
    }

    // Stage 3: Type Checker (AST -> TypedProgram)
    let typed = typecheck::check(&program)?;
    for warning in &typed.warnings {
        eprintln!("noorc warning: {warning}");
    }

    // Stage 4: Lowered Ownership IR & Drop Insertion
    let ir = ir::lower_and_check(&typed)?;

    let (release, no_restrict, allocator, cc_override, links, prog_args, should_run) = match mode {
        Mode::Build {
            release,
            no_restrict,
            allocator,
            cc,
            links,
        } => (release, no_restrict, allocator, cc, links, Vec::new(), false),
        Mode::Run {
            release,
            no_restrict,
            allocator,
            cc,
            links,
            prog_args,
        } => (release, no_restrict, allocator, cc, links, prog_args, true),
        _ => unreachable!(),
    };

    // Stage 5: Codegen (IrProgram -> minimal C)
    let c_code = codegen::emit_program_with_options(
        &ir,
        codegen::CodegenOptions {
            emit_restrict: !no_restrict,
        },
    );

    fs::create_dir_all("build")
        .map_err(|e| format!("Could not create 'build' directory: {e}"))?;
    let c_path = "build/out.c";
    let use_pthread = c_code.contains("<pthread.h>");
    fs::write(c_path, c_code).map_err(|e| format!("Could not write '{c_path}': {e}"))?;

    // Stage 5: C Compiler (C -> native executable)
    let bin_path = format!("build/out{}", env::consts::EXE_SUFFIX);

    compile_c(
        c_path,
        &bin_path,
        release,
        should_run,
        use_pthread,
        allocator,
        cc_override.as_deref(),
        &links,
    )?;

    if should_run {
        let status = Command::new(&bin_path)
            .args(&prog_args)
            .status()
            .map_err(|e| format!("Failed to run '{bin_path}': {e}"))?;
        let code = status.code().unwrap_or(1).clamp(0, 255) as u8;
        return Ok(code);
    }

    println!("Compiled '{input_path}' -> '{bin_path}'");
    Ok(0)
}

fn allocator_link_args(allocator: Allocator) -> Vec<String> {
    let candidates: &[&str] = match allocator {
        Allocator::System => return Vec::new(),
        Allocator::Jemalloc => &[
            "/lib64/libjemalloc.so.2",
            "/usr/lib64/libjemalloc.so.2",
            "/usr/lib/x86_64-linux-gnu/libjemalloc.so.2",
            "/usr/lib/libjemalloc.so",
        ],
        Allocator::Tcmalloc => &[
            "/lib64/libtcmalloc_minimal.so.4",
            "/usr/lib64/libtcmalloc_minimal.so.4",
            "/usr/lib/x86_64-linux-gnu/libtcmalloc_minimal.so.4",
            "/usr/lib/libtcmalloc_minimal.so",
        ],
        Allocator::Mimalloc => &[
            "/lib64/libmimalloc.so.2",
            "/usr/lib64/libmimalloc.so.2",
            "/usr/lib/x86_64-linux-gnu/libmimalloc.so.2",
            "/usr/lib/libmimalloc.so",
        ],
    };
    for path in candidates {
        if std::path::Path::new(path).exists() {
            return vec!["-Wl,--no-as-needed".to_string(), (*path).to_string()];
        }
    }
    match allocator {
        Allocator::Jemalloc => vec!["-Wl,--no-as-needed".to_string(), "-ljemalloc".to_string()],
        Allocator::Tcmalloc => vec![
            "-Wl,--no-as-needed".to_string(),
            "-ltcmalloc_minimal".to_string(),
        ],
        Allocator::Mimalloc => vec!["-Wl,--no-as-needed".to_string(), "-lmimalloc".to_string()],
        Allocator::System => Vec::new(),
    }
}

fn compile_c(
    c_path: &str,
    bin_path: &str,
    release: bool,
    prefer_tcc: bool,
    use_pthread: bool,
    allocator: Allocator,
    cc_override: Option<&str>,
    links: &[String],
) -> Result<(), String> {
    let alloc_args = allocator_link_args(allocator);
    let candidates: Vec<&str> = if let Some(cc) = cc_override {
        vec![cc]
    } else if prefer_tcc && !release {
        vec!["tcc", "clang", "gcc"]
    } else {
        vec!["clang", "gcc", "tcc"]
    };

    for compiler in candidates {
        let mut cmd = Command::new(compiler);
        cmd.arg(c_path).args(["-o", bin_path]);
        if use_pthread {
            cmd.arg("-lpthread");
        }
        if allocator == Allocator::Mimalloc {
            cmd.arg("-DNOOR_USE_MIMALLOC");
        }
        cmd.args(&alloc_args);
        for lib in links {
            if lib.starts_with('-') {
                cmd.arg(lib);
            } else {
                cmd.arg(format!("-l{lib}"));
            }
        }
        if release && compiler != "tcc" {
            cmd.arg("-O3");
        }

        match cmd.output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("{compiler} failed to compile '{c_path}':\n{stderr}"));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Failed to launch {compiler}: {e}")),
        }
    }

    Err("No C compiler found. Install 'tcc', 'clang', or 'gcc' and make sure it is on your PATH.".to_string())
}
