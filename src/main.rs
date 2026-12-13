mod codegen;
mod lexer;

use std::env;
use std::fs;
use std::io;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("noorc error: {msg}");
            ExitCode::FAILURE
        }
    }
}


fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();

    if args.len() == 3 && args[1] == "--tokens" {
        let input_path = &args[2];
        let source = fs::read_to_string(input_path)
            .map_err(|e| format!("Could not read '{input_path}': {e}"))?;

        let tokens = lexer::tokenize(&source)?;

        for token in &tokens {
            println!("{:>3}:{:<3} {:?}", token.line, token.col, token.kind);
        }

        return Ok(());
    }

    if args.len() != 2 {
        return Err(format!("Usage: {} [--tokens] <file.noor>", args[0]));
    }

    let input_path = &args[1];

    let source = fs::read_to_string(input_path)
        .map_err(|e| format!("Could not read '{input_path}: {e}'"))?;

    let value = source.trim().parse::<i64>()
        .map_err(|_| format!("Expected a 64 bit integer in {input_path}, found '{}'", source.trim()))?;

    let c_code = codegen::emit_int_program(value);

    fs::create_dir_all("build")
        .map_err(|e| format!("Could not create 'build' director: {e}"))?;

    let c_path = "build/out.c";

    fs::write(c_path, c_code)
        .map_err(|e| format!("Could not write '{c_path}': {e}"))?;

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