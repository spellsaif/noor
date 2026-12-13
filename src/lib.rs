pub mod ast;
pub mod codegen;
pub mod ir;
pub mod lexer;
pub mod parser;
pub mod typecheck;

pub fn compile_to_c(source: &str) -> Result<String, String> {
    let tokens = lexer::tokenize(source)?;
    let program = parser::parse(tokens)?;
    let typed = typecheck::check(&program)?;
    let ir = ir::lower_and_check(&typed)?;
    Ok(codegen::emit_program(&ir))
}
