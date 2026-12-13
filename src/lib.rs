use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub mod ast;
pub mod codegen;
pub mod ir;
pub mod lexer;
pub mod parser;
pub mod typecheck;

pub fn compile_to_c(source: &str) -> Result<String, String> {
    let (c_code, _warnings) = compile_to_c_with_warnings(source)?;
    Ok(c_code)
}

pub fn compile_to_c_with_warnings(source: &str) -> Result<(String, Vec<String>), String> {
    compile_to_c_with_options(source, true)
}

pub fn compile_to_c_with_options(
    source: &str,
    emit_restrict: bool,
) -> Result<(String, Vec<String>), String> {
    let tokens = lexer::tokenize(source)?;
    let program = parser::parse(tokens)?;
    compile_program_to_c_with_options(&program, emit_restrict)
}

pub fn compile_program_to_c_with_options(
    program: &ast::Program,
    emit_restrict: bool,
) -> Result<(String, Vec<String>), String> {
    let typed = typecheck::check(program)?;
    let ir = ir::lower_and_check(&typed)?;
    Ok((
        codegen::emit_program_with_options(&ir, codegen::CodegenOptions { emit_restrict }),
        typed.warnings,
    ))
}

pub fn compile_file_to_c(path: &Path) -> Result<String, String> {
    let program = load_program_from_file(path)?;
    let (c_code, _warnings) = compile_program_to_c_with_options(&program, true)?;
    Ok(c_code)
}

pub fn load_program_from_file(entry_path: &Path) -> Result<ast::Program, String> {
    let mut visited = HashSet::new();
    let mut stack = Vec::new();
    let mut merged = ast::Program {
        imports: Vec::new(),
        externs: Vec::new(),
        structs: Vec::new(),
        enums: Vec::new(),
        impls: Vec::new(),
        functions: Vec::new(),
    };
    load_module_recursive(entry_path, &mut visited, &mut stack, &mut merged)?;
    Ok(merged)
}

fn load_module_recursive(
    path: &Path,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
    out: &mut ast::Program,
) -> Result<(), String> {
    let canonical = fs::canonicalize(path)
        .map_err(|e| format!("Could not resolve module '{}': {e}", path.display()))?;
    if stack.contains(&canonical) {
        return Err(format!("import cycle detected involving '{}'", canonical.display()));
    }
    if visited.contains(&canonical) {
        return Ok(());
    }
    stack.push(canonical.clone());

    let source = fs::read_to_string(&canonical)
        .map_err(|e| format!("Could not read '{}': {e}", canonical.display()))?;
    let tokens = lexer::tokenize(&source)
        .map_err(|e| format!("{}: {e}", canonical.display()))?;
    let prog = parser::parse(tokens)
        .map_err(|e| format!("{}: {e}", canonical.display()))?;

    let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));
    for imp in &prog.imports {
        let dep_path = base_dir.join(&imp.path);
        load_module_recursive(&dep_path, visited, stack, out).map_err(|e| {
            format!(
                "{}:{}:{}: failed to import '{}': {e}",
                canonical.display(),
                imp.span.line,
                imp.span.col,
                imp.path
            )
        })?;
    }

    stack.pop();
    visited.insert(canonical);

    out.externs.extend(prog.externs);
    out.structs.extend(prog.structs);
    out.enums.extend(prog.enums);
    out.impls.extend(prog.impls);
    out.functions.extend(prog.functions);
    Ok(())
}
