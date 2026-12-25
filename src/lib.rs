use std::path::Path;

pub mod ast;
pub mod cache;
pub mod caps;
pub mod codegen;
pub mod derive;
pub mod diag;
pub mod fmt;
pub mod ir;
pub mod lexer;
pub mod lsp;
pub mod manifest;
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
                ..Default::default()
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

/// Compiles all `test "name" { ... }` blocks in `program` into an executable test runner.
pub fn compile_tests_to_c(
    program: &ast::Program,
    emit_restrict: bool,
) -> Result<(String, usize), String> {
    let (c, matched, _) = compile_tests_to_c_filtered(program, emit_restrict, None)?;
    Ok((c, matched))
}

/// Compiles `test "name" { ... }` blocks matching `filter` (substring) into an executable test runner.
/// Returns `(c_code, matched_count, filtered_out_count)`.
pub fn compile_tests_to_c_filtered(
    program: &ast::Program,
    emit_restrict: bool,
    filter: Option<&str>,
) -> Result<(String, usize, usize), String> {
    let mut test_prog = program.clone();
    test_prog.functions.retain(|f| f.name != "main");
    let total = test_prog.tests.len();
    if let Some(pat) = filter {
        test_prog.tests.retain(|tb| tb.name.contains(pat));
    }
    let count = test_prog.tests.len();
    let filtered_out = total.saturating_sub(count);
    let mut main_stmts = Vec::new();
    let sp = ast::Span { line: 0, col: 0 };

    for (i, tb) in test_prog.tests.iter().enumerate() {
        let fn_name = format!("__noor_test_{i}");
        test_prog.functions.push(ast::Function {
            name: fn_name.clone(),
            is_async: false,
            generic_params: Vec::new(),
            params: Vec::new(),
            return_type: None,
            body: tb.body.clone(),
            span: tb.span,
        });
        main_stmts.push(ast::Stmt::Expr {
            expr: ast::Expr {
                kind: ast::ExprKind::Call {
                    callee: fn_name,
                    type_args: Vec::new(),
                    args: Vec::new(),
                },
                span: sp,
            },
            span: sp,
        });
        main_stmts.push(ast::Stmt::Expr {
            expr: ast::Expr {
                kind: ast::ExprKind::Call {
                    callee: "println".to_string(),
                    type_args: Vec::new(),
                    args: vec![ast::CallArg {
                        mode: ast::ArgMode::In,
                        expr: ast::Expr {
                            kind: ast::ExprKind::String(format!("test {} ... ok", tb.name)),
                            span: sp,
                        },
                        span: sp,
                    }],
                },
                span: sp,
            },
            span: sp,
        });
    }

    main_stmts.push(ast::Stmt::Expr {
        expr: ast::Expr {
            kind: ast::ExprKind::Call {
                callee: "println".to_string(),
                type_args: Vec::new(),
                args: vec![ast::CallArg {
                    mode: ast::ArgMode::In,
                    expr: ast::Expr {
                        kind: ast::ExprKind::String(if filtered_out > 0 {
                            format!(
                                "test result: ok. {count} passed; 0 failed; {filtered_out} filtered out"
                            )
                        } else {
                            format!("test result: ok. {count} passed; 0 failed")
                        }),
                        span: sp,
                    },
                    span: sp,
                }],
            },
            span: sp,
        },
        span: sp,
    });

    test_prog.functions.push(ast::Function {
        name: "main".to_string(),
        is_async: false,
        generic_params: Vec::new(),
        params: Vec::new(),
        return_type: None,
        body: ast::Block {
            statements: main_stmts,
        },
        span: sp,
    });

    let (c_code, _) = compile_program_to_c_with_options(&test_prog, emit_restrict)?;
    Ok((c_code, count, filtered_out))
}
