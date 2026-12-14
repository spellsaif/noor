use noor::{
    codegen,
    diag::{Diagnostic, ErrorFormat},
    ir, lexer, load_program_from_file_with_options,
    module::LoadOptions,
    typecheck,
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
        debug: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
    },
    Run {
        release: bool,
        debug: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
        prog_args: Vec<String>,
    },
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let error_format = args
        .windows(2)
        .find_map(|w| (w[0] == "--error-format").then_some(w[1].as_str()))
        .and_then(|v| match v {
            "json" => Some(ErrorFormat::Json),
            "text" => Some(ErrorFormat::Text),
            _ => None,
        })
        .unwrap_or(ErrorFormat::Text);

    match run_cli(&args, error_format) {
        Ok(code) => ExitCode::from(code),
        Err(diag) => {
            if error_format == ErrorFormat::Json {
                eprintln!("{}", diag.render_json());
            } else {
                let src = diag
                    .file
                    .as_deref()
                    .and_then(|p| fs::read_to_string(p).ok());
                eprintln!("{}", diag.render(src.as_deref()));
            }
            ExitCode::FAILURE
        }
    }
}

fn parse_cli(args: &[String]) -> Result<(Mode, Option<PathBuf>, ErrorFormat, String), String> {
    let usage = || {
        format!(
            "Usage:\n  {0} run [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor> [-- <args>...]\n  {0} build [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... <file.noor>\n  {0} [--tokens | --ast] [--stdlib <dir>] [--error-format <text|json>] <file.noor>",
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
    let mut debug = false;
    let mut no_restrict = false;
    let mut error_format = ErrorFormat::Text;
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
            "--debug" | "-g" => debug = true,
            "--no-restrict" => no_restrict = true,
            "--error-format" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected 'text' or 'json' after '--error-format'".to_string());
                }
                error_format = match args[idx].as_str() {
                    "text" => ErrorFormat::Text,
                    "json" => ErrorFormat::Json,
                    other => {
                        return Err(format!(
                            "unknown error format '{other}' (expected 'text' or 'json')"
                        ));
                    }
                };
            }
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
            debug,
            no_restrict,
            allocator,
            cc,
            links,
            prog_args,
        },
        _ => Mode::Build {
            release,
            debug,
            no_restrict,
            allocator,
            cc,
            links,
        },
    };

    Ok((mode, stdlib_dir, error_format, path))
}

fn run_cli(args: &[String], _error_format: ErrorFormat) -> Result<u8, Diagnostic> {
    let (mode, stdlib_dir, error_format, input_path) =
        parse_cli(args).map_err(Diagnostic::error)?;
    let wrap_err = |e: String| Diagnostic::from_compiler_message(&e, Some(&input_path));

    // Stage 1: Token inspection if requested
    if matches!(mode, Mode::Tokens) {
        let source = fs::read_to_string(&input_path)
            .map_err(|e| Diagnostic::error(format!("Could not read '{input_path}': {e}")))?;
        let tokens = lexer::tokenize(&source).map_err(wrap_err)?;
        for token in &tokens {
            println!("{:>3}:{:<3} {:?}", token.line, token.col, token.kind);
        }
        return Ok(0);
    }

    // Stage 2: Load & parse entry module plus recursive `import` dependencies
    let program = load_program_from_file_with_options(
        Path::new(&input_path),
        &LoadOptions { stdlib_dir },
    )
    .map_err(wrap_err)?;
    if matches!(mode, Mode::Ast) {
        println!("{program:#?}");
        return Ok(0);
    }

    // Stage 3: Type Checker (AST -> TypedProgram)
    let typed = typecheck::check(&program).map_err(wrap_err)?;
    let entry_src = fs::read_to_string(&input_path).ok();
    for warning in &typed.warnings {
        let diag = Diagnostic::warning_from_message(warning, Some(&input_path));
        if error_format == ErrorFormat::Json {
            eprintln!("{}", diag.render_json());
        } else {
            eprintln!("{}", diag.render(entry_src.as_deref()));
        }
    }

    // Stage 4: Lowered Ownership IR & Drop Insertion
    let mut ir = ir::lower_and_check(&typed).map_err(wrap_err)?;
    ir.source_file = Some(input_path.clone());

    let (release, debug, no_restrict, allocator, cc_override, links, prog_args, should_run) =
        match mode {
            Mode::Build {
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
            } => (
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
                Vec::new(),
                false,
            ),
            Mode::Run {
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
                prog_args,
            } => (
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
                prog_args,
                true,
            ),
            _ => unreachable!(),
        };

    // Stage 5: Codegen (IrProgram -> minimal C)
    let c_code = codegen::emit_program_with_options(
        &ir,
        codegen::CodegenOptions {
            emit_restrict: !no_restrict,
            debug_info: debug,
        },
    );

    fs::create_dir_all("build")
        .map_err(|e| Diagnostic::error(format!("Could not create 'build' directory: {e}")))?;
    let c_path = "build/out.c";
    let use_pthread = c_code.contains("<pthread.h>");
    let use_winsock = c_code.contains("<winsock2.h>");
    fs::write(c_path, &c_code)
        .map_err(|e| Diagnostic::error(format!("Could not write '{c_path}': {e}")))?;

    // Stage 5: C Compiler (C -> native executable)
    let bin_path = format!("build/out{}", env::consts::EXE_SUFFIX);

    compile_c(
        &c_code,
        c_path,
        &bin_path,
        release,
        debug,
        should_run,
        use_pthread,
        use_winsock,
        allocator,
        cc_override.as_deref(),
        &links,
    )
    .map_err(Diagnostic::error)?;

    if should_run {
        let status = Command::new(&bin_path)
            .args(&prog_args)
            .status()
            .map_err(|e| Diagnostic::error(format!("Failed to run '{bin_path}': {e}")))?;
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
    let no_as_needed = !cfg!(any(target_os = "macos", target_os = "windows"));
    let push_lib = |flag: &str| -> Vec<String> {
        if no_as_needed {
            vec!["-Wl,--no-as-needed".to_string(), flag.to_string()]
        } else {
            vec![flag.to_string()]
        }
    };
    for path in candidates {
        if std::path::Path::new(path).exists() {
            return push_lib(path);
        }
    }
    match allocator {
        Allocator::Jemalloc => push_lib("-ljemalloc"),
        Allocator::Tcmalloc => push_lib("-ltcmalloc_minimal"),
        Allocator::Mimalloc => push_lib("-lmimalloc"),
        Allocator::System => Vec::new(),
    }
}

fn compile_c(
    c_source: &str,
    c_path: &str,
    bin_path: &str,
    release: bool,
    debug: bool,
    prefer_tcc: bool,
    use_pthread: bool,
    use_winsock: bool,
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
        if compiler == "tcc" && noor::tcc::is_available() {
            return noor::tcc::compile_c_to_exe(
                c_source,
                Path::new(bin_path),
                use_pthread,
                use_winsock,
                allocator == Allocator::Mimalloc,
                debug,
                links,
                &alloc_args,
            );
        }

        let mut cmd = Command::new(compiler);
        cmd.arg(c_path).args(["-o", bin_path]);
        if use_pthread && !cfg!(target_os = "windows") {
            cmd.arg("-lpthread");
        }
        if use_winsock && cfg!(target_os = "windows") {
            cmd.arg("-lws2_32");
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
        if debug {
            cmd.arg("-g");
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
