use std::path::Path;

pub mod ast;
pub mod codegen;
pub mod diag;
pub mod ir;
pub mod lexer;
pub mod module;
pub mod parser;
pub mod tcc;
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
        codegen::emit_program_with_options(
            &ir,
            codegen::CodegenOptions {
                emit_restrict,
                debug_info: false,
            },
        ),
        typed.warnings,
    ))
}

pub fn compile_file_to_c(path: &Path) -> Result<String, String> {
    let program = load_program_from_file(path)?;
    let (c_code, _warnings) = compile_program_to_c_with_options(&program, true)?;
    Ok(c_code)
}

pub fn load_program_from_file(entry_path: &Path) -> Result<ast::Program, String> {
    module::load_program_from_file_with_options(entry_path, &module::LoadOptions::default())
}

pub fn load_program_from_file_with_options(
    entry_path: &Path,
    opts: &module::LoadOptions,
) -> Result<ast::Program, String> {
    module::load_program_from_file_with_options(entry_path, opts)
}
