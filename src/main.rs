use noor::{
    codegen, compile_tests_to_c,
    diag::{Diagnostic, ErrorFormat},
    ir, lexer, load_program_from_file_with_options,
    manifest::{ResolvedProject, find_manifest, resolve_project},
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
    Init,
    Fmt { check: bool, paths: Vec<String> },
    Lsp,
    Tokens,
    Ast,
    Test {
        release: bool,
        asan: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
    },
    Build {
        release: bool,
        debug: bool,
        no_restrict: bool,
        allocator: Allocator,
        cc: Option<String>,
        links: Vec<String>,
        output_path: Option<String>,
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
    if args.len() == 2 && matches!(args[1].as_str(), "--version" | "-V" | "version") {
        println!("noor {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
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

fn parse_cli(args: &[String]) -> Result<(Mode, Option<PathBuf>, ErrorFormat, Option<String>), String> {
    let usage = || {
        format!(
            "Usage:\n  {0} --version | -V\n  {0} init [dir]\n  {0} fmt [--check] [<file.noor|dir>...]\n  {0} run [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... [<file.noor>] [-- <args>...]\n  {0} build [-o|--output <path>] [--release] [--debug|-g] [--no-restrict] [--error-format <text|json>] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <tcc|clang|gcc>] [--stdlib <dir>] [--link <lib>]... [<file.noor>]\n  {0} test [--asan] [--release] [--no-restrict] [--allocator <system|jemalloc|tcmalloc|mimalloc>] [--cc <clang|gcc|tcc>] [--stdlib <dir>] [--link <lib>]... [<file.noor>]\n  {0} [--tokens | --ast] [--stdlib <dir>] [--error-format <text|json>] <file.noor>",
            args[0]
        )
    };

    if args.len() < 2 {
        return Err(usage());
    }

    let mut idx = 1;
    let mut subcmd = "build";
    if matches!(args[idx].as_str(), "run" | "build" | "test" | "init" | "fmt" | "lsp") {
        subcmd = args[idx].as_str();
        idx += 1;
    }

    let mut inspect_mode: Option<&str> = None;
    let mut release = false;
    let mut debug = false;
    let mut asan = false;
    let mut no_restrict = false;
    let mut error_format = ErrorFormat::Text;
    let mut allocator = Allocator::System;
    let mut cc: Option<String> = None;
    let mut stdlib_dir: Option<PathBuf> = None;
    let mut links: Vec<String> = Vec::new();
    let mut prog_args: Vec<String> = Vec::new();
    let mut input_path: Option<String> = None;
    let mut fmt_check = false;
    let mut fmt_paths: Vec<String> = Vec::new();
    let mut output_path: Option<String> = None;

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
            "--asan" => asan = true,
            "--check" if subcmd == "fmt" => fmt_check = true,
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
            "-o" | "--output" => {
                idx += 1;
                if idx >= args.len() {
                    return Err("expected output path after '-o'/'--output'".to_string());
                }
                output_path = Some(args[idx].clone());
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
                if subcmd == "fmt" {
                    fmt_paths.push(path.to_string());
                } else {
                    if input_path.is_some() {
                        return Err(usage());
                    }
                    input_path = Some(path.to_string());
                }
            }
        }
        idx += 1;
    }

    if subcmd == "init" {
        return Ok((Mode::Init, stdlib_dir, error_format, input_path));
    }
    if subcmd == "fmt" {
        return Ok((
            Mode::Fmt {
                check: fmt_check,
                paths: fmt_paths,
            },
            stdlib_dir,
            error_format,
            None,
        ));
    }
    if subcmd == "lsp" {
        return Ok((Mode::Lsp, stdlib_dir, error_format, None));
    }
    if inspect_mode.is_some() && input_path.is_none() {
        return Err(usage());
    }
    let mode = match inspect_mode {
        Some("tokens") => Mode::Tokens,
        Some("ast") => Mode::Ast,
        _ if subcmd == "test" => Mode::Test {
            release,
            asan,
            no_restrict,
            allocator,
            cc,
            links,
        },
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
            output_path,
        },
    };

    Ok((mode, stdlib_dir, error_format, input_path))
}

fn cmd_init(target_dir: Option<&str>) -> Result<u8, Diagnostic> {
    let dir = PathBuf::from(target_dir.unwrap_or("."));
    let src_dir = dir.join("src");
    let tests_dir = dir.join("tests");
    fs::create_dir_all(&src_dir)
        .map_err(|e| Diagnostic::error(format!("failed to create '{}': {e}", src_dir.display())))?;
    fs::create_dir_all(&tests_dir).map_err(|e| {
        Diagnostic::error(format!("failed to create '{}': {e}", tests_dir.display()))
    })?;

    let pkg_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .unwrap_or("noor_app");

    let manifest_path = dir.join("noor.toml");
    if !manifest_path.exists() {
        let toml = format!(
            "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nentry = \"src/main.noor\"\n\n[build]\nrelease = false\n\n[dependencies]\n"
        );
        fs::write(&manifest_path, toml)
            .map_err(|e| Diagnostic::error(format!("failed to write noor.toml: {e}")))?;
    }

    let main_path = src_dir.join("main.noor");
    if !main_path.exists() {
        let main_src = "fun add(a: Int, b: Int) Int {\n    return a + b;\n}\n\nfun main() {\n    println(\"Hello from Noor!\");\n}\n";
        fs::write(&main_path, main_src)
            .map_err(|e| Diagnostic::error(format!("failed to write src/main.noor: {e}")))?;
    }

    let test_path = tests_dir.join("basic.noor");
    if !test_path.exists() {
        let test_src = "test \"basic arithmetic\" {\n    assert_eq(2 + 2, 4);\n    assert(10 > 3);\n}\n";
        fs::write(&test_path, test_src)
            .map_err(|e| Diagnostic::error(format!("failed to write tests/basic.noor: {e}")))?;
    }

    println!("Initialized Noor project in '{}'", dir.display());
    Ok(0)
}


fn collect_noor_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), Diagnostic> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if !path.is_dir() {
        return Err(Diagnostic::error(format!(
            "path not found: '{}'",
            path.display()
        )));
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| Diagnostic::error(format!("failed to read '{}': {e}", path.display())))?
        .filter_map(|e| e.ok().map(|de| de.path()))
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            let skip = entry
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| matches!(n, "target" | "build" | ".git"));
            if !skip {
                collect_noor_files(&entry, out)?;
            }
        } else if entry.extension().and_then(|e| e.to_str()) == Some("noor") {
            out.push(entry);
        }
    }
    Ok(())
}

fn cmd_fmt(check: bool, paths: &[String]) -> Result<u8, Diagnostic> {
    let mut files = Vec::new();
    if paths.is_empty() {
        collect_noor_files(Path::new("."), &mut files)?;
    } else {
        for p in paths {
            collect_noor_files(Path::new(p), &mut files)?;
        }
    }
    let mut changed = 0usize;
    for file in &files {
        let src = fs::read_to_string(file).map_err(|e| {
            Diagnostic::error(format!("Could not read '{}': {e}", file.display()))
        })?;
        let formatted = noor::fmt::format_source(&src).map_err(|e| {
            Diagnostic::from_compiler_message(&e, Some(&file.display().to_string()))
        })?;
        if formatted != src {
            changed += 1;
            if check {
                eprintln!("needs formatting: {}", file.display());
            } else {
                fs::write(file, &formatted).map_err(|e| {
                    Diagnostic::error(format!("Could not write '{}': {e}", file.display()))
                })?;
                println!("formatted {}", file.display());
            }
        }
    }
    if check {
        if changed > 0 {
            return Ok(1);
        }
        return Ok(0);
    }
    if changed == 0 {
        println!("All {} Noor file(s) already formatted.", files.len());
    } else {
        println!("Formatted {} of {} Noor file(s).", changed, files.len());
    }
    Ok(0)
}

fn load_project_context(input_path: Option<&str>) -> Result<Option<ResolvedProject>, String> {
    let start_dir = if let Some(p) = input_path {
        let pb = PathBuf::from(p);
        if pb.is_dir() {
            pb
        } else {
            pb.parent()
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| d.to_path_buf())
                .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        }
    } else {
        env::current_dir().map_err(|e| format!("failed to read current directory: {e}"))?
    };
    if let Some(manifest_path) = find_manifest(&start_dir) {
        Ok(Some(resolve_project(&manifest_path)?))
    } else {
        Ok(None)
    }
}

fn run_cli(args: &[String], _error_format: ErrorFormat) -> Result<u8, Diagnostic> {
    let (mode, stdlib_dir, error_format, input_opt) =
        parse_cli(args).map_err(Diagnostic::error)?;

    if matches!(mode, Mode::Init) {
        return cmd_init(input_opt.as_deref());
    }
    if let Mode::Fmt { check, paths } = mode {
        return cmd_fmt(check, &paths);
    }
    if matches!(mode, Mode::Lsp) {
        noor::lsp::run_stdio_server(stdlib_dir).map_err(Diagnostic::error)?;
        return Ok(0);
    }

    let project = load_project_context(input_opt.as_deref()).map_err(Diagnostic::error)?;
    let mut load_opts = LoadOptions {
        stdlib_dir,
        pkg_entries: Default::default(),
        pkg_dirs: Default::default(),
    };
    let mut extra_c_sources: Vec<PathBuf> = Vec::new();
    let mut extra_c_includes: Vec<PathBuf> = Vec::new();
    let mut manifest_links: Vec<String> = Vec::new();
    let mut manifest_cc: Option<String> = None;
    let mut manifest_release = false;
    let mut manifest_alloc: Option<Allocator> = None;

    if let Some(proj) = &project {
        load_opts.pkg_entries = proj.pkg_entries.clone();
        load_opts.pkg_dirs = proj.pkg_dirs.clone();
        extra_c_sources = proj.c_sources.clone();
        extra_c_includes = proj.c_includes.clone();
        manifest_links = proj.links.clone();
        if let Some(m) = &proj.manifest {
            manifest_cc = m.build.cc.clone();
            manifest_release = m.build.release;
            if load_opts.stdlib_dir.is_none() {
                load_opts.stdlib_dir = m.build.stdlib.clone();
            }
            if let Some(al) = m.build.allocator.as_deref() {
                manifest_alloc = match al {
                    "system" => Some(Allocator::System),
                    "jemalloc" => Some(Allocator::Jemalloc),
                    "tcmalloc" => Some(Allocator::Tcmalloc),
                    "mimalloc" => Some(Allocator::Mimalloc),
                    other => {
                        return Err(Diagnostic::error(format!(
                            "unknown allocator '{other}' in noor.toml"
                        )));
                    }
                };
            }
        }
    }

    if let Mode::Test {
        release,
        asan,
        no_restrict,
        allocator,
        cc,
        links,
    } = mode
    {
        let mut test_files: Vec<PathBuf> = Vec::new();
        if let Some(p) = &input_opt {
            test_files.push(PathBuf::from(p));
        } else if let Some(proj) = &project {
            if proj.entry_path.is_file() {
                test_files.push(proj.entry_path.clone());
            }
            let tests_dir = proj.root_dir.join("tests");
            if tests_dir.is_dir() {
                let mut entries: Vec<PathBuf> = fs::read_dir(&tests_dir)
                    .map_err(|e| Diagnostic::error(format!("failed to read tests/: {e}")))?
                    .filter_map(|e| e.ok().map(|de| de.path()))
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("noor"))
                    .collect();
                entries.sort();
                test_files.extend(entries);
            }
        } else {
            return Err(Diagnostic::error(
                "no test file given and no 'noor.toml' found in current directory".to_string(),
            ));
        }

        let mut all_links = manifest_links;
        all_links.extend(links);
        let eff_cc = cc.or(manifest_cc);
        let eff_alloc = if allocator == Allocator::System {
            manifest_alloc.unwrap_or(Allocator::System)
        } else {
            allocator
        };
        let eff_release = release || manifest_release;

        fs::create_dir_all("build")
            .map_err(|e| Diagnostic::error(format!("Could not create 'build' directory: {e}")))?;

        let mut total_tests = 0usize;
        for (idx, tf) in test_files.iter().enumerate() {
            let label = tf.display().to_string();
            let wrap = |e: String| Diagnostic::from_compiler_message(&e, Some(&label));
            let prog = load_program_from_file_with_options(tf, &load_opts).map_err(wrap)?;
            if prog.tests.is_empty() {
                continue;
            }
            let (c_code, count) =
                compile_tests_to_c(&prog, !no_restrict).map_err(wrap)?;
            total_tests += count;
            let c_path = format!("build/test_{idx}.c");
            let bin_path = format!("build/test_{idx}{}", env::consts::EXE_SUFFIX);
            fs::write(&c_path, &c_code)
                .map_err(|e| Diagnostic::error(format!("Could not write '{c_path}': {e}")))?;
            let use_pthread = c_code.contains("<pthread.h>");
            let use_winsock = c_code.contains("<winsock2.h>");
            compile_c(
                &c_code,
                &c_path,
                &bin_path,
                eff_release,
                asan,
                asan,
                !asan,
                use_pthread,
                use_winsock,
                eff_alloc,
                eff_cc.as_deref(),
                &all_links,
                &extra_c_sources,
                &extra_c_includes,
            )
            .map_err(Diagnostic::error)?;
            let status = Command::new(&bin_path)
                .status()
                .map_err(|e| Diagnostic::error(format!("Failed to run '{bin_path}': {e}")))?;
            if !status.success() {
                return Ok(status.code().unwrap_or(1).clamp(1, 255) as u8);
            }
        }
        if total_tests == 0 {
            println!("no `test \"...\" {{ ... }}` blocks found");
        }
        return Ok(0);
    }

    let input_path = match input_opt {
        Some(p) => p,
        None => match &project {
            Some(proj) => proj.entry_path.display().to_string(),
            None => {
                return Err(Diagnostic::error(
                    "no input file specified and no 'noor.toml' found in current directory"
                        .to_string(),
                ));
            }
        },
    };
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
    let program = load_program_from_file_with_options(Path::new(&input_path), &load_opts)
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

    let (
        release,
        debug,
        no_restrict,
        allocator,
        cc_override,
        links,
        prog_args,
        should_run,
        output_path,
    ) = match mode {
            Mode::Build {
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
                output_path,
            } => (
                release,
                debug,
                no_restrict,
                allocator,
                cc,
                links,
                Vec::new(),
                false,
                output_path,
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
                None,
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
    let bin_path = if let Some(custom) = output_path {
        if let Some(parent) = Path::new(&custom).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| {
                Diagnostic::error(format!(
                    "Could not create output directory '{}': {e}",
                    parent.display()
                ))
            })?;
        }
        custom
    } else {
        format!("build/out{}", env::consts::EXE_SUFFIX)
    };

    let mut all_links = manifest_links;
    all_links.extend(links);
    let eff_release = release || manifest_release;
    let eff_cc = cc_override.or(manifest_cc);
    let eff_alloc = if allocator == Allocator::System {
        manifest_alloc.unwrap_or(Allocator::System)
    } else {
        allocator
    };

    compile_c(
        &c_code,
        c_path,
        &bin_path,
        eff_release,
        debug,
        false,
        should_run,
        use_pthread,
        use_winsock,
        eff_alloc,
        eff_cc.as_deref(),
        &all_links,
        &extra_c_sources,
        &extra_c_includes,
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

#[allow(clippy::too_many_arguments)]
fn compile_c(
    c_source: &str,
    c_path: &str,
    bin_path: &str,
    release: bool,
    debug: bool,
    asan: bool,
    prefer_tcc: bool,
    use_pthread: bool,
    use_winsock: bool,
    allocator: Allocator,
    cc_override: Option<&str>,
    links: &[String],
    extra_c_sources: &[PathBuf],
    extra_c_includes: &[PathBuf],
) -> Result<(), String> {
    let alloc_args = allocator_link_args(allocator);
    let can_use_tcc = extra_c_sources.is_empty() && !asan;
    let candidates: Vec<&str> = if let Some(cc) = cc_override {
        vec![cc]
    } else if prefer_tcc && !release && can_use_tcc {
        vec!["tcc", "clang", "gcc", "cc"]
    } else {
        vec!["clang", "gcc", "cc", "tcc"]
    };

    for compiler in candidates {
        if compiler == "tcc" && can_use_tcc && noor::tcc::is_available() {
            match noor::tcc::compile_c_to_exe(
                c_source,
                Path::new(bin_path),
                use_pthread,
                use_winsock,
                allocator == Allocator::Mimalloc,
                debug,
                links,
                &alloc_args,
            ) {
                Ok(()) => return Ok(()),
                Err(e) if cc_override.is_none() => {
                    let _ = e;
                    continue;
                }
                Err(e) => return Err(e),
            }
        }

        let mut cmd = Command::new(compiler);
        cmd.arg(c_path);
        for src in extra_c_sources {
            cmd.arg(src);
        }
        for inc in extra_c_includes {
            cmd.arg("-I").arg(inc);
        }
        cmd.args(["-o", bin_path]);
        if asan && compiler != "tcc" {
            cmd.args(["-fsanitize=address,undefined", "-fno-sanitize-recover=undefined", "-fno-omit-frame-pointer", "-g"]);
        }
        if use_pthread && !cfg!(target_os = "windows") {
            cmd.arg("-lpthread");
        }
        if c_source.contains("<math.h>") && !cfg!(target_os = "windows") {
            cmd.arg("-lm");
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
