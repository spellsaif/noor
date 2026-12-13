use noor::{codegen, ir, lexer, parser, typecheck};

use std::env;
use std::fs;
use std::io;
use std::process::{Command, ExitCode};

enum Mode {
    Tokens,
    Ast,
    Build {
        release: bool,
        no_restrict: bool,
        cc: Option<String>,
    },
    Run {
        release: bool,
        no_restrict: bool,
        cc: Option<String>,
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

fn parse_cli(args: &[String]) -> Result<(Mode, String), String> {
    let usage = || {
        format!(
            "Usage:\n  {0} run [--release] [--no-restrict] [--cc <tcc|clang|gcc>] <file.noor>\n  {0} build [--release] [--no-restrict] [--cc <tcc|clang|gcc>] <file.noor>\n  {0} [--tokens | --ast] <file.noor>",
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
    let mut cc: Option<String> = None;
    let mut input_path: Option<String> = None;

    while idx < args.len() {
        match args[idx].as_str() {
            "--tokens" => inspect_mode = Some("tokens"),
            "--ast" => inspect_mode = Some("ast"),
            "--release" => release = true,
            "--no-restrict" => no_restrict = true,
            "--cc" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected compiler name after '--cc'".to_string());
                }
                cc = Some(args[idx].clone());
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
            cc,
        },
        _ => Mode::Build {
            release,
            no_restrict,
            cc,
        },
    };

    Ok((mode, path))
}

fn run_cli() -> Result<u8, String> {
    let args: Vec<String> = env::args().collect();
    let (mode, input_path) = parse_cli(&args)?;

    // Stage 0: Read source file
    let source = fs::read_to_string(&input_path)
        .map_err(|e| format!("Could not read '{input_path}': {e}"))?;

    // Stage 1: Lexer (text -> tokens)
    let tokens = lexer::tokenize(&source)?;
    if matches!(mode, Mode::Tokens) {
        for token in &tokens {
            println!("{:>3}:{:<3} {:?}", token.line, token.col, token.kind);
        }
        return Ok(0);
    }

    // Stage 2: Parser (tokens -> AST)
    let program = parser::parse(tokens)?;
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

    let (release, no_restrict, cc_override, should_run) = match mode {
        Mode::Build {
            release,
            no_restrict,
            cc,
        } => (release, no_restrict, cc, false),
        Mode::Run {
            release,
            no_restrict,
            cc,
        } => (release, no_restrict, cc, true),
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

    compile_c(c_path, &bin_path, release, should_run, use_pthread, cc_override.as_deref())?;

    if should_run {
        let status = Command::new(&bin_path)
            .status()
            .map_err(|e| format!("Failed to run '{bin_path}': {e}"))?;
        let code = status.code().unwrap_or(1).clamp(0, 255) as u8;
        return Ok(code);
    }

    println!("Compiled '{input_path}' -> '{bin_path}'");
    Ok(0)
}

fn compile_c(
    c_path: &str,
    bin_path: &str,
    release: bool,
    prefer_tcc: bool,
    use_pthread: bool,
    cc_override: Option<&str>,
) -> Result<(), String> {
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
