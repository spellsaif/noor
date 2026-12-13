mod ast;
mod codegen;
mod lexer;
mod parser;

use std::env;
use std::fs;
use std::io;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("noorc error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();

    // Parse CLI flags: [--tokens | --ast] <file.noor>
    let (mode, input_path) = match args.as_slice() {
        [_, flag, path] if flag == "--tokens" => ("tokens", path.as_str()),
        [_, flag, path] if flag == "--ast" => ("ast", path.as_str()),
        [_, path] => ("compile", path.as_str()),
        _ => {
            return Err(format!("Usage: {} [--tokens | --ast] <file.noor>", args[0]));
        }
    };

    // Stage 0: Read source file
    let source = fs::read_to_string(input_path)
        .map_err(|e| format!("Could not read '{input_path}': {e}"))?;

    // Stage 1: Lexer (text -> tokens)
    let tokens = lexer::tokenize(&source)?;
    if mode == "tokens" {
        for token in &tokens {
            println!("{:>3}:{:<3} {:?}", token.line, token.col, token.kind);
        }
        return Ok(());
    }

    // Stage 2: Parser (tokens -> AST)
    let program = parser::parse(tokens)?;
    if mode == "ast" {
        println!("{program:#?}");
        return Ok(());
    }

    // Stage 3: Codegen (AST -> C)
    let c_code = codegen::emit_program(&program);

    fs::create_dir_all("build")
        .map_err(|e| format!("Could not create 'build' directory: {e}"))?;
    let c_path = "build/out.c";
    fs::write(c_path, c_code)
        .map_err(|e| format!("Could not write '{c_path}': {e}"))?;

    // Stage 4: C Compiler (C -> native executable)
    let bin_path = format!("build/out{}", env::consts::EXE_SUFFIX);
    compile_c(c_path, &bin_path)?;

    println!("Compiled '{input_path}' -> '{bin_path}'");
    Ok(())
}

fn compile_c(c_path: &str, bin_path: &str) -> Result<(), String> {
    let compilers = ["clang", "gcc"];

    for compiler in compilers {
        match Command::new(compiler).args([c_path, "-o", bin_path]).output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("{compiler} failed to compile '{c_path}':\n{stderr}"));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Failed to launch {compiler}: {e}")),
        }
    }

    Err("No C compiler found. Install 'clang' or 'gcc' and make sure it is on your PATH.".to_string())
}