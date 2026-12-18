mod common;

use common::*;
use std::fs;
use std::process::Command;
use std::sync::atomic::Ordering;

#[test]
fn rejects_unsafe_ffi_file_arena_and_try_misuse() {
    assert_compile_fails(
        "extern call outside unsafe",
        r#"
            extern fun puts(s: CStr) CInt;
            fun main() {
                "hi".with_cstr(fun(p) {
                    puts(p);
                });
            }
        "#,
        "requires an `unsafe { ... }` block",
    );
    assert_compile_fails(
        "Ptr dereference outside unsafe",
        r#"
            fun main() {
                let p = Ptr.null();
                println(p.read_byte());
            }
        "#,
        "requires an `unsafe { ... }` block",
    );
    assert_compile_fails(
        "Ptr is not Send across threads",
        r#"
            fun main() {
                let p = Ptr.null();
                let t = spawn_thread(fun() {
                    return p.is_null();
                });
                println(t.join());
            }
        "#,
        "non-Send",
    );
    assert_compile_fails(
        "File rejected inside Arena (not TrivialDrop)",
        r#"
            struct Holder {
                f: File,
            }
            fun main() {
                with scratch = Arena.new() {
                    let _r: ArenaRef<Holder> = scratch.alloc(Holder { f: File.open("x", "r")? });
                }
            }
        "#,
        "TrivialDrop",
    );
    assert_compile_fails(
        "File.close on immutable binding rejected",
        r#"
            fun test() Result<Int, String> {
                let f = File.open("x", "r")?;
                f.close();
                return Ok(1);
            }
            fun main() {}
        "#,
        "immutable binding",
    );
    assert_compile_fails(
        "cloning File rejected",
        r#"
            fun bad(in f: File) {
                let _c = f.clone();
            }
            fun main() {}
        "#,
        "cannot clone `File`",
    );
    assert_compile_fails(
        "? on mismatched Result error type",
        r#"
            fun inner() Result<Int, Int> {
                return Err(7);
            }
            fun outer() Result<Int, String> {
                let v = inner()?;
                return Ok(v);
            }
            fun main() {}
        "#,
        "error type mismatch",
    );
}

#[test]
fn asan_string_byte_at_cstr_and_extern_ffi() {
    let src = r#"
        extern fun atoi(s: CStr) CInt;
        extern fun malloc(n: CUsize) Ptr;
        extern fun free(p: Ptr);

        fun main() {
            let sso = "ABC";
            println(sso.byte_at(0));
            println(sso.byte_at(2));

            let heap = "012345678901234567890123Z";
            println(heap.byte_at(24));

            unsafe {
                let num_str = "42";
                num_str.with_cstr(fun(p) {
                    println(atoi(p));
                });

                let big_num = "                         12345";
                big_num.with_cstr(fun(p) {
                    println(atoi(p));
                });

                let buf = malloc(16);
                let p1 = buf.offset(0);
                p1.write_byte(78);
                buf.offset(1).write_byte(111);
                buf.offset(2).write_byte(111);
                buf.offset(3).write_byte(114);
                buf.offset(4).write_byte(0);
                println(buf.to_string());

                let int_slot = buf.offset(8);
                int_slot.write_int(987654321);
                println(int_slot.read_int());
                free(buf);
            }
            println(Ptr.null().is_null());
        }
    "#;
    let stdout = run_asan_ok(src);
    assert_eq!(stdout, "65\n67\n90\n42\n12345\nNoor\n987654321\ntrue\n");

    let out1 = compile_and_run_asan(
        r#"
            fun main() {
                let s = "abc";
                println(s.byte_at(3));
            }
        "#,
    );
    assert!(!out1.status.success());
    assert!(String::from_utf8_lossy(&out1.stdout).contains("noor panic: String.byte_at index out of bounds"));

    let out2 = compile_and_run_asan(
        r#"
            fun main() {
                let p = Ptr.null();
                unsafe {
                    println(p.read_byte());
                }
            }
        "#,
    );
    assert!(!out2.status.success());
    assert!(String::from_utf8_lossy(&out2.stdout).contains("noor panic: null pointer dereference"));
}

#[test]
fn asan_file_io_raii_drop_and_question_mark_cleanup() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let tmp_file = std::env::temp_dir().join(format!("noor_io_test_{}_{id}.txt", std::process::id()));
    let path_lit = tmp_file.to_string_lossy().replace('\\', "/");

    let src = format!(
        r#"
        struct Node {{
            val: Int,
        }}

        struct DropTrace {{
            code: Int,
        }}

        impl DropTrace {{
            fun drop(mut self) {{
                println(self.code);
            }}
        }}

        fun fail_open() Result<Int, String> {{
            return Err("boom-missing-resource-over-23-bytes".clone());
        }}

        fun take_and_fail(move s: String, _x: Int) Result<Int, String> {{
            return Err("unused-err".clone());
        }}

        fun try_cleanup_test(in ok_path: String) Result<Int, String> {{
            let _t1 = DropTrace {{ code: 777 }};
            let _f = File.open(ok_path, "r")?;
            let owned_arg = "in-flight-owned-heap-string-over-23-bytes".clone();
            let _unused = take_and_fail(move owned_arg, fail_open()?);
            return Ok(1);
        }}

        fun roundtrip(in path: String) Result<Int, String> {{
            let _written = write_file(path, "line-one\nline-two-longer-than-twenty-three-bytes!\n")?;
            mut f = File.open(path, "r")?;
            match f.read_line() {{
                case Some(l1) {{ println(l1); }}
                case None {{ println("eof1"); }}
            }}
            match f.read_line() {{
                case Some(l2) {{ println(l2); }}
                case None {{ println("eof2"); }}
            }}
            f.close();

            mut f2 = File.open(path, "ab")?;
            let _n = f2.write_str("appended\n")?;
            f2.flush();
            // f2 closed deterministically via RAII drop on scope exit!
            return Ok(99);
        }}

        fun option_try_test(h: Option<Handle<Node>>, mut p: Pool<Node>) Option<Int> {{
            let handle = h?;
            return Some(p[handle].val);
        }}

        fun main() {{
            let path = "{path_lit}";
            match roundtrip(path) {{
                case Ok(n) {{ println(n); }}
                case Err(e) {{ println(e); }}
            }}
            match read_file(path) {{
                case Ok(all) {{ println(all.len()); }}
                case Err(e) {{ println(e); }}
            }}
            match try_cleanup_test(path) {{
                case Ok(v) {{ println(v); }}
                case Err(e) {{ println(e); }}
            }}

            mut pool = Pool<Node>.new();
            let hn = pool.insert(Node {{ val: 55 }});
            match option_try_test(Some(hn), mut pool) {{
                case Some(v) {{ println(v); }}
                case None {{ println(-1); }}
            }}
            match option_try_test(None, mut pool) {{
                case Some(v) {{ println(v); }}
                case None {{ println(-2); }}
            }}
        }}
        "#
    );

    let stdout = run_asan_ok(&src);
    let _ = fs::remove_file(&tmp_file);
    assert_eq!(
        stdout,
        "line-one\nline-two-longer-than-twenty-three-bytes!\n99\n59\n777\nboom-missing-resource-over-23-bytes\n55\n-2\n"
    );
}

#[test]
fn asan_multi_file_imports_and_program_args() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_mod_test_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp module dir");
    let lib_path = dir.join("math_lib.noor");
    let entry_path = dir.join("main.noor");
    let cyc_a = dir.join("cyc_a.noor");
    let cyc_b = dir.join("cyc_b.noor");

    let sub_dir = dir.join("extra");
    fs::create_dir_all(&sub_dir).expect("create extra dir");
    let extra_path = sub_dir.join("vec.noor");
    let bad_bare_path = dir.join("bad_bare.noor");
    let bad_sym_path = dir.join("bad_sym.noor");
    let bad_val_path = dir.join("bad_val.noor");

    fs::write(
        &lib_path,
        r#"
        struct Vec2 {
            x: Int,
            y: Int,
        }
        impl Vec2 {
            fun sum(in self) Int {
                return self.x + self.y;
            }
        }
        fun helper() Int {
            return 100;
        }
        "#,
    )
    .expect("write lib module");
    fs::write(
        &extra_path,
        r#"
        fun helper() Int {
            return 7;
        }
        "#,
    )
    .expect("write extra module");
    fs::write(
        &entry_path,
        r#"
        import "math_lib.noor";
        import "math_lib.noor" { Vec2 };
        import "extra/vec.noor" as ev;

        fun main() {
            let v1 = math_lib.Vec2 { x: 11, y: 31 };
            let v2 = Vec2 { x: 1, y: 2 };
            println(v1.sum());
            println(v2.sum() + math_lib.helper() + ev.helper());
            let argv = args();
            println(argv.len());
            if argv.len() >= 3 {
                println(argv[1]);
                println(argv[2]);
            }
        }
        "#,
    )
    .expect("write entry module");

    fs::write(
        &bad_bare_path,
        "import \"math_lib.noor\";\nfun main() { let v = Vec2 { x: 1, y: 2 }; }\n",
    )
    .expect("write bad_bare");
    fs::write(
        &bad_sym_path,
        "import \"math_lib.noor\" { Missing };\nfun main() {}\n",
    )
    .expect("write bad_sym");
    fs::write(
        &bad_val_path,
        "import \"math_lib.noor\";\nfun main() { let x = math_lib; }\n",
    )
    .expect("write bad_val");

    fs::write(&cyc_a, "import \"cyc_b.noor\";\nfun main() {}\n").expect("write cyc_a");
    fs::write(&cyc_b, "import \"cyc_a.noor\";\n").expect("write cyc_b");

    let cyc_err = noor::compile_file_to_c(&cyc_a).expect_err("must detect import cycle");
    assert!(
        cyc_err.contains("import cycle"),
        "unexpected cycle error: {cyc_err}"
    );
    assert!(
        noor::compile_file_to_c(&bad_bare_path)
            .expect_err("namespace must isolate unimported Vec2")
            .contains("unknown struct 'Vec2'")
    );
    assert!(
        noor::compile_file_to_c(&bad_sym_path)
            .expect_err("must reject missing imported symbol")
            .contains("has no symbol 'Missing'")
    );
    assert!(
        noor::compile_file_to_c(&bad_val_path)
            .expect_err("must reject module namespace as value")
            .contains("module namespace 'math_lib' cannot be used as a value")
    );

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile multi-file program");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path)
        .args(["alpha-cli-arg-over-twenty-three-bytes!", "beta"])
        .output()
        .expect("run multi-file binary");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).expect("utf8 stdout").replace("\r\n", "\n");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout,
        "42\n110\n3\nalpha-cli-arg-over-twenty-three-bytes!\nbeta\n"
    );
}

#[test]
fn asan_int_to_string_and_ptr_to_string_len() {
    let src = r#"
        extern fun malloc(size: CUsize) Ptr;
        extern fun free(ptr: Ptr) Void;

        fun main() {
            println((0).to_string());
            println((-42).to_string());
            println((123456789).to_string());
            let min_i = -9223372036854775807 - 1;
            println(min_i.to_string());

            unsafe {
                let p = malloc(8);
                p.offset(0).write_byte(65);
                p.offset(1).write_byte(0);
                p.offset(2).write_byte(66);
                p.offset(3).write_byte(67);
                let s = p.to_string_len(4);
                println(s.len());
                println(s.byte_at(2));
                let empty = p.to_string_len(0);
                println(empty.len());
                free(p);
            }
        }
    "#;
    let stdout = run_asan_ok(src);
    assert_eq!(stdout, "0\n-42\n123456789\n-9223372036854775808\n4\n66\n0\n");
}

#[test]
fn asan_std_http_server_and_net_client_loopback() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_http_test_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp http dir");
    let entry_path = dir.join("http_loopback.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/http";
        import "std/http" { Request, Response };
        import "std/net";

        fun route_req(in req: Request) Response {
            match req.path {
                case "/hello" {
                    mut hdr = "none";
                    match req.header("x-custom") {
                        case Some(v) { hdr = v; }
                        case None {}
                    }
                    return Response.html(200, "<h1>" + req.query.clone() + ":" + hdr + "</h1>")
                        .with_header("X-Powered-By", "Noor");
                }
                case "/echo" {
                    return Response.json(200, req.body.clone());
                }
                case _ {
                    return Response.text(404, "missing");
                }
            }
        }

        fun send_raw_http(port: Int, in raw_req: String) String {
            match net.TcpStream.connect("127.0.0.1", port) {
                case Ok(mut stream) {
                    let _wr = stream.write_all(raw_req);
                    mut out = "";
                    while true {
                        match stream.read_bytes(1024) {
                            case Ok(chunk) {
                                if chunk.len() == 0 {
                                    break;
                                }
                                out = out + chunk;
                            }
                            case Err(_) {
                                break;
                            }
                        }
                    }
                    stream.close();
                    return out;
                }
                case Err(e) {
                    return "CONNECT_ERR:" + e;
                }
            }
        }

        fun main() {
            match http.Server.bind("127.0.0.1", 0) {
                case Ok(mut srv) {
                    match srv.local_port() {
                        case Ok(port) {
                            let client = spawn_thread(fun() {
                                let r1 = send_raw_http(
                                    port,
                                    "GET /hello?lang=noor HTTP/1.1\r\nHost: localhost\r\nX-Custom: ok\r\n\r\n",
                                );
                                let r2 = send_raw_http(
                                    port,
                                    "POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9\r\n\r\nnoor-body",
                                );
                                return r1 + "\n---\n" + r2;
                            });

                            let _a1 = srv.accept_once(fun(in req) { return route_req(req); });
                            let _a2 = srv.accept_once(fun(in req) { return route_req(req); });
                            srv.close();

                            let combined = client.join();
                            println(combined);
                        }
                        case Err(e) {
                            println("port failed: " + e);
                            srv.close();
                        }
                    }
                }
                case Err(e) {
                    println("bind failed: " + e);
                }
            }
        }
        "#,
    )
    .expect("write http loopback test");

    // Verify embedded stdlib resolution works from temp directory outside repo std/.
    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/http loopback");
    // Also verify `--stdlib` / LoadOptions disk loading resolves the repo `std/` cleanly.
    let disk_prog = noor::load_program_from_file_with_options(
        &entry_path,
        &noor::module::LoadOptions {
            stdlib_dir: Some(std::path::PathBuf::from("std")),
            ..Default::default()
        },
    )
    .expect("load std/http via explicit stdlib_dir");
    assert!(disk_prog.functions.iter().any(|f| f.name == "main"));

    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path).output().expect("run http loopback");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).expect("utf8 stdout").replace("\r\r\n", "\r\n");
    let _ = fs::remove_dir_all(&dir);

    assert!(stdout.contains("HTTP/1.1 200 OK\r\n"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("Content-Type: text/html; charset=utf-8\r\n"),
        "stdout:\n{stdout}"
    );
    assert!(stdout.contains("X-Powered-By: Noor\r\n"), "stdout:\n{stdout}");
    assert!(stdout.contains("<h1>lang=noor:ok</h1>"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("Content-Type: application/json; charset=utf-8\r\n"),
        "stdout:\n{stdout}"
    );
    assert!(stdout.contains("Content-Length: 9\r\n"), "stdout:\n{stdout}");
    assert!(stdout.contains("\r\n\r\nnoor-body"), "stdout:\n{stdout}");
}

#[test]
fn diagnostics_debug_line_ir_verify_and_deterministic_builds() {
    // 1. IR move error carries `line X, col Y:` and Diagnostic renders source caret + JSON.
    let bad_src = "fun take(move s: String) {}\nfun main() {\n    let s = \"hello\";\n    take(move s);\n    println(s);\n}\n";
    let err = noor::compile_to_c(bad_src).expect_err("use after move must fail");
    assert!(err.starts_with("line 5, col 5:"), "unexpected err: {err}");
    let diag = noor::diag::Diagnostic::from_compiler_message(&err, Some("demo.noor"));
    let rendered = diag.render(Some(bad_src));
    assert!(rendered.contains("error[demo.noor:5:5]:"), "rendered:\n{rendered}");
    assert!(rendered.contains("5 |     println(s);"), "rendered:\n{rendered}");
    assert!(rendered.contains("^"), "rendered:\n{rendered}");
    let json = diag.render_json();
    assert!(json.contains("\"severity\":\"error\""), "json: {json}");
    assert!(json.contains("\"line\":5"), "json: {json}");
    assert!(json.contains("\"col\":5"), "json: {json}");

    // 2. `#line` directives emit cleanly when `debug_info: true` and compile with `clang -g`.
    let ok_src = "fun main() {\n    let x = 40 + 2;\n    println(x);\n}\n";
    let tokens = noor::lexer::tokenize(ok_src).unwrap();
    let program = noor::parser::parse(tokens).unwrap();
    let typed = noor::typecheck::check(&program).unwrap();
    let mut ir = noor::ir::lower_and_check(&typed).unwrap();
    ir.source_file = Some("hello_dbg.noor".to_string());
    let dbg_c = noor::codegen::emit_program_with_options(
        &ir,
        noor::codegen::CodegenOptions {
            emit_restrict: true,
            debug_info: true,
        },
    );
    assert!(dbg_c.contains("#line 2 \"hello_dbg.noor\""), "dbg_c:\n{dbg_c}");
    assert!(dbg_c.contains("#line 3 \"hello_dbg.noor\""), "dbg_c:\n{dbg_c}");

    // 3. IR verifier rejects corrupt IR (undeclared drop flag / invalid callback id).
    let mut bad_ir = ir.clone();
    bad_ir.functions[0].body.push(noor::ir::IrStmt::SetDropFlag {
        flag_name: "__nonexistent_flag".to_string(),
        active: false,
    });
    assert!(
        noor::ir::verify::verify(&bad_ir)
            .expect_err("verifier must reject undeclared flag")
            .contains("undeclared drop flag")
    );

    // 4. Deterministic builds: compiling `examples/http_server.noor` twice produces identical C.
    let http_ex = std::path::Path::new("examples/http_server.noor");
    let c1 = noor::compile_file_to_c(http_ex).expect("first build");
    let c2 = noor::compile_file_to_c(http_ex).expect("second build");
    assert_eq!(c1, c2, "C codegen output must be deterministic");
}

#[test]
fn asan_std_http_helpers() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_http_helpers_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("helpers.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/http";
            import "std/http" { Response };

            fun main() {
                let raw = "GET /hello HTTP/1.1\r\nHost: example.com";
                match http.parse_request_headers(raw, "") {
                    case Ok(req) {
                        println(req.has_header("Host"));
                        println(req.has_header("X-Missing"));
                    }
                    case Err(e) {
                        println(e);
                    }
                }
                let r1 = Response.no_content();
                println(r1.status);
                let r2 = Response.redirect(302, "/next");
                println(r2.status);
                println(r2.headers.len());
            }
        "#,
    )
    .expect("write helpers.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/http helpers");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path).output().expect("run binary");
    assert!(
        run.status.success(),
        "binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(out.trim(), "true\nfalse\n204\n302\n1");
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(target_os = "linux")]
#[test]
fn bundled_tcc_compiles_and_runs_noor_program() {
    assert!(
        noor::tcc::is_available(),
        "bundled TinyCC should be available on Linux x86_64/aarch64"
    );
    let c_code = noor::compile_file_to_c(std::path::Path::new("examples/concurrency.noor"))
        .expect("compile examples/concurrency.noor to C");
    let use_pthread = c_code.contains("<pthread.h>");
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_bundled_tcc_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let bin_path = dir.join("conc_tcc_bin");
    noor::tcc::compile_c_to_exe(&c_code, &bin_path, use_pthread, false, false, false, &[], &[])
        .expect("bundled tcc compile");
    let run = Command::new(&bin_path).output().expect("run tcc binary");
    assert!(
        run.status.success(),
        "bundled tcc binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(out.contains("job-alpha-zero-copy-thread-transfer"));
    assert!(out.contains("job-beta-zero-copy-thread-transfer"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_std_json_parse_and_stringify() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_json_test_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("json_test.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/json";
            import "std/json" { JsonValue };

            fun main() {
                let raw = "  { \"lang\": \"noor\\n\", \"ver\": 1, \"ok\": true, \"items\": [10, -2, null] } ";
                match json.parse(raw) {
                    case Ok(doc) {
                        doc.with_field("lang", fun(v) {
                            match v.as_str() {
                                case Some(s) { println(s.len()); }
                                case None {}
                            }
                        });
                        doc.with_field("ver", fun(v) {
                            match v.as_int() {
                                case Some(n) { println(n); }
                                case None {}
                            }
                        });
                        doc.with_field("ok", fun(v) {
                            match v.as_bool() {
                                case Some(b) { println(b); }
                                case None {}
                            }
                        });
                        println(json.stringify(doc).len() > 20);
                    }
                    case Err(e) {
                        println("ERR:" + e);
                    }
                }
                match json.parse("{bad") {
                    case Ok(_) { println("unexpected"); }
                    case Err(_) { println("bad-err"); }
                }
            }
        "#,
    )
    .expect("write json_test.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/json test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path).output().expect("run json binary");
    assert!(
        run.status.success(),
        "json binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(out.trim(), "5\n1\ntrue\ntrue\nbad-err");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_async_net_loopback() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_async_net_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("async_net_test.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/net";

            task fun client_task(port: Int, move tx: Sender<String>) {
                wait Task.yield_now();
                match net.AsyncTcpStream.connect("127.0.0.1", port) {
                    case Ok(mut conn) {
                        let _ = wait net.async_write(conn.fd, "ping");
                        match wait net.async_read(conn.fd, 64) {
                            case Ok(reply) {
                                tx.send(move reply);
                            }
                            case Err(e) {
                                tx.send("client-read-err:" + e);
                            }
                        }
                        conn.close();
                    }
                    case Err(e) {
                        tx.send("connect-err:" + e);
                    }
                }
            }

            task fun server_task(listen_fd: Int, port: Int, move tx: Sender<String>) String {
                Task.spawn(client_task(port, move tx));
                match wait net.async_accept(listen_fd) {
                    case Ok(mut peer) {
                        match wait net.async_read(peer.fd, 64) {
                            case Ok(req) {
                                let _ = wait net.async_write(peer.fd, "pong:" + req);
                                peer.close();
                                wait Task.sleep_ms(25);
                                return req;
                            }
                            case Err(e) {
                                peer.close();
                                return "accept-read-err:" + e;
                            }
                        }
                    }
                    case Err(e) {
                        return "accept-err:" + e;
                    }
                }
            }

            fun main() {
                match net.AsyncTcpListener.bind("127.0.0.1", 0) {
                    case Ok(mut listener) {
                        match listener.local_port() {
                            case Ok(port) {
                                let ch: Channel<String> = Channel.new();
                                let tx = ch.sender();
                                let rx = ch.receiver();
                                let srv_msg = Task.run(server_task(listener.fd, port, move tx));
                                println(srv_msg);
                                match rx.recv() {
                                    case Some(cli_msg) { println(cli_msg); }
                                    case None { println("no-client-msg"); }
                                }
                            }
                            case Err(e) { println("port-err:" + e); }
                        }
                        listener.close();
                    }
                    case Err(e) { println("bind-err:" + e); }
                }
            }
        "#,
    )
    .expect("write async_net_test.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile async std/net test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");

    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path)
        .output()
        .expect("run async net binary");
    assert!(
        run.status.success(),
        "async net binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(out.trim(), "ping\npong:ping");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_std_path_time_and_fs() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_ptf_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let base_str = dir.to_string_lossy().replace('\\', "/");
    let entry_path = dir.join("ptf_test.noor");
    fs::write(
        &entry_path,
        format!(
            r#"
                import "std/path";
                import "std/time";
                import "std/time" {{ Instant }};
                import "std/fs";

                fun main() {{
                    let p = path.join("{base_str}", "sub");
                    let fp = path.join(p, "hello.noor");
                    println(path.file_name(fp));
                    println(path.extension(fp));
                    println(path.stem(fp));
                    println(path.is_absolute(fp));

                    let inst = Instant.now();
                    time.sleep_ms(10);
                    println(inst.elapsed_ms() >= 5);
                    println(time.now_ms() > 1000000000000);

                    match fs.create_dir(p) {{
                        case Ok(_) {{}}
                        case Err(e) {{ println("mkdir-err:" + e); }}
                    }}
                    println(fs.is_dir(p));
                    let _ = write_file(fp, "noor-fs");
                    println(fs.exists(fp));
                    println(fs.is_file(fp));
                    match fs.create_dir(p) {{
                        case Ok(_) {{ println("unexpected-mkdir"); }}
                        case Err(_) {{ println("mkdir-dup-err"); }}
                    }}
                    match fs.remove_dir(p) {{
                        case Ok(_) {{ println("unexpected-rmdir"); }}
                        case Err(_) {{ println("rmdir-nonempty-err"); }}
                    }}
                    let _ = fs.remove_file(fp);
                    let _ = fs.remove_dir(p);
                    println(fs.exists(p));
                    println(path.parent("/") == "/");
                    println(path.is_absolute("C:\\foo\\bar"));
                    println(path.file_name("a/b/"));
                    println(path.stem("a/b/c.tar.gz"));
                }}
            "#
        ),
    )
    .expect("write ptf_test.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std path/time/fs test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");

    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);
    let run = Command::new(&bin_path).output().expect("run ptf binary");
    assert!(
        run.status.success(),
        "ptf binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        out.trim(),
        "hello.noor\nnoor\nhello\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\nmkdir-dup-err\nrmdir-nonempty-err\nfalse\ntrue\ntrue\nb\nc.tar"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_std_io() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("noor_std_io_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("io_test.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/io";

            fun main() {
                io.print("prompt:");
                io.flush();
                if let l1 = io.read_line() {
                    io.print(l1 + "\n");
                }
                if let l2 = io.read_line() {
                    println(l2.len());
                }
                println(io.read_line() ?? "eof");
                io.eprint("err1:");
                io.eprintln("err2");
                io.flush_err();
            }
        "#,
    )
    .expect("write io_test.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/io test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");

    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let mut child = Command::new(&bin_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn io binary");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        stdin
            .write_all(b"hello-world\r\nstd-io-heap-line-over-twenty-three-bytes!\n")
            .expect("write stdin");
    }
    let out = child.wait_with_output().expect("wait io binary");
    assert!(
        out.status.success(),
        "io binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "prompt:hello-world\n41\neof\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"), "err1:err2\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_async_reactor_dynamic_fd_growth() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_async_fds_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("async_fds.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/net";

            task fun handle_peer(move peer: net.AsyncTcpStream, move release: Shared<AtomicBool>) {
                mut p = move peer;
                let _ = wait net.async_read(p.fd, 16);
                while true {
                    mut go = false;
                    release.with(fun(r) { go = r.load(); });
                    if go {
                        break;
                    }
                    wait Task.sleep_ms(2);
                }
                let _ = wait net.async_write(p.fd, "ok");
                p.close();
            }

            task fun accept_batch(
                listen_fd: Int,
                count: Int,
                move accepted: Shared<AtomicInt>,
                move release: Shared<AtomicBool>
            ) {
                for _ in 0..count {
                    match wait net.async_accept(listen_fd) {
                        case Ok(peer) {
                            accepted.with(fun(a) { a.fetch_add(1); });
                            let r = release.clone();
                            Task.spawn(handle_peer(move peer, move r));
                        }
                        case Err(_) {}
                    }
                }
            }

            task fun echo_client_shared(port: Int, move done: Shared<AtomicInt>) {
                match net.AsyncTcpStream.connect("127.0.0.1", port) {
                    case Ok(mut conn) {
                        let _ = wait net.async_write(conn.fd, "hi");
                        match wait net.async_read(conn.fd, 16) {
                            case Ok(reply) {
                                if reply == "ok" {
                                    done.with(fun(a) { a.fetch_add(1); });
                                }
                            }
                            case Err(_) {}
                        }
                        conn.close();
                    }
                    case Err(_) {}
                }
            }

            task fun run_many(l1: Int, p1: Int, l2: Int, p2: Int, l3: Int, p3: Int) Int {
                let per = 90;
                let total_clients = 270;
                let accepted = Shared.new(AtomicInt.new(0));
                let done = Shared.new(AtomicInt.new(0));
                let release = Shared.new(AtomicBool.new(false));

                Task.spawn(accept_batch(l1, per, accepted.clone(), release.clone()));
                Task.spawn(accept_batch(l2, per, accepted.clone(), release.clone()));
                Task.spawn(accept_batch(l3, per, accepted.clone(), release.clone()));

                for _ in 0..per {
                    Task.spawn(echo_client_shared(p1, done.clone()));
                    Task.spawn(echo_client_shared(p2, done.clone()));
                    Task.spawn(echo_client_shared(p3, done.clone()));
                }

                // Wait until all 270 connections are accepted and clients are waiting in poll().
                for _ in 0..2000 {
                    mut acc = 0;
                    accepted.with(fun(a) { acc = a.load(); });
                    if acc >= total_clients {
                        break;
                    }
                    wait Task.sleep_ms(2);
                }
                // Let all 270 client async_read() calls register in __noor_watch_fds (>256!).
                wait Task.sleep_ms(10);
                release.with(fun(r) { r.store(true); });

                for _ in 0..2000 {
                    mut cur = 0;
                    done.with(fun(a) { cur = a.load(); });
                    if cur >= total_clients {
                        break;
                    }
                    wait Task.sleep_ms(2);
                }
                mut total = 0;
                done.with(fun(a) { total = a.load(); });
                return total;
            }

            fun run_all() Result<Int, String> {
                mut l1 = net.AsyncTcpListener.bind("127.0.0.1", 0)?;
                mut l2 = net.AsyncTcpListener.bind("127.0.0.1", 0)?;
                mut l3 = net.AsyncTcpListener.bind("127.0.0.1", 0)?;
                let p1 = l1.local_port()?;
                let p2 = l2.local_port()?;
                let p3 = l3.local_port()?;
                let total = Task.run(run_many(l1.fd, p1, l2.fd, p2, l3.fd, p3));
                l1.close();
                l2.close();
                l3.close();
                return Ok(total);
            }

            fun main() {
                match run_all() {
                    case Ok(total) { println(total); }
                    case Err(e) { println("err:" + e); }
                }
            }
        "#,
    )
    .expect("write async_fds.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile async_fds.noor");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");

    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run async_fds binary");
    assert!(
        out.status.success(),
        "async_fds binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "270\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_string_helpers_and_stdlib_audit_fixes() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_audit_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("std_audit.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/net";
            import "std/json";
            import "std/path";

            task fun async_str_check() Int {
                let s = "  alpha::beta::gamma  ".trim();
                let parts = s.split("::");
                wait Task.yield_now();
                return parts.len();
            }

            fun main() {
                // 1. String helpers (SSO & heap)
                let long = "hello_noor_long_heap_string_over_23_bytes!";
                println(long.contains("long_heap"));
                println(long.contains("missing"));
                println(long.starts_with("hello_noor"));
                println(long.ends_with("23_bytes!"));
                println("".contains(""));
                println("  \t  noor_trimmed_long_heap_string_over_23_bytes! \r\n ".trim());

                let csv = "one,two,,four";
                let parts = csv.split(",");
                println(parts.len());
                println(parts[0]);
                println(parts[2]);
                println(parts[3]);
                println(Task.run(async_str_check()));

                // 2. std/net async port validation + RAII drop without .close()
                if let Err(_) = net.AsyncTcpListener.bind("127.0.0.1", -1) {
                    println("bad-bind-port");
                }
                if let Err(_) = net.AsyncTcpStream.connect("127.0.0.1", 70000) {
                    println("bad-conn-port");
                }
                if let Ok(_l) = net.TcpListener.bind("127.0.0.1", 0) {
                    println("raii-listener-ok");
                }

                // 3. std/json has_field, with_array, and Int64 overflow guard
                if let Ok(v) = json.parse("{\"ok\":true,\"arr\":[10,20,30]}") {
                    println(v.has_field("ok"));
                    println(v.has_field("nope"));
                    v.with_field("arr", fun(a) {
                        a.with_array(fun(items) {
                            println(items.len());
                        });
                    });
                }
                if let Err(_) = json.parse("99999999999999999999999999") {
                    println("json-overflow-caught");
                }

                // 4. std/path drive root parent
                println(path.parent("C:\\"));
                println(path.parent("C:\\foo"));
            }
        "#,
    )
    .expect("write std_audit.noor");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std_audit.noor");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std_audit");
    assert!(
        out.status.success(),
        "std_audit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout,
        "true\nfalse\ntrue\ntrue\ntrue\nnoor_trimmed_long_heap_string_over_23_bytes!\n4\none\n\nfour\n3\nbad-bind-port\nbad-conn-port\nraii-listener-ok\ntrue\nfalse\n3\njson-overflow-caught\nC:\\\nC:\\\n"
    );
}


