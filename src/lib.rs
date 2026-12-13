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
    let typed = typecheck::check(&program)?;
    let ir = ir::lower_and_check(&typed)?;
    Ok((
        codegen::emit_program_with_options(&ir, codegen::CodegenOptions { emit_restrict }),
        typed.warnings,
    ))
}
