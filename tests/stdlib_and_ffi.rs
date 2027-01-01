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
    assert!(rendered.contains("error[E0301][demo.noor:5:5]:"), "rendered:\n{rendered}");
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
            ..Default::default()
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
                let raw = "  {{ \"lang\": \"noor\\n\", \"ver\": 1, \"ok\": true, \"items\": [10, -2, null] }} ";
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
                match json.parse("{{bad") {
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
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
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
                if let Ok(v) = json.parse("{{\"ok\":true,\"arr\":[10,20,30]}}") {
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




#[test]
fn asan_std_json_edge_cases_and_rfc8259() {
    let dir = std::env::temp_dir().join(format!("noor_std_json_rfc8259_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/json";

            fun main() {
                // 1. INT64_MIN and INT64_MAX
                let min_i = -9223372036854775807 - 1;
                if let Ok(v) = json.parse("-9223372036854775808") {
                    if let Some(n) = v.as_int() {
                        println(n == min_i);
                    }
                }
                if let Err(_) = json.parse("-9223372036854775809") {
                    println("underflow-rejected");
                }

                // 2. Float parsing & stringify round-trip
                if let Ok(fv) = json.parse("3.25") {
                    if let Some(f) = fv.as_float() {
                        println(f == 3.25);
                        println(json.stringify(fv));
                    }
                }
                if let Ok(ev) = json.parse("1.5e-2") {
                    if let Some(f) = ev.as_float() {
                        println(f > 0.014 && f < 0.016);
                    }
                }

                // 3. \b, \f, \uXXXX ASCII, BMP UTF-8, and UTF-16 surrogate pair
                if let Ok(sv) = json.parse("\"A\\b\\f\\u0042\\u00e9\\uD83D\\uDE00\"") {
                    if let Some(s) = sv.as_str() {
                        println(s.byte_at(0) == 65);
                        println(s.byte_at(1) == 8);
                        println(s.byte_at(2) == 12);
                        println(s.byte_at(3) == 66);
                        // U+00E9 -> 0xC3 0xA9 (195, 169)
                        println(s.byte_at(4) == 195 && s.byte_at(5) == 169);
                        // U+1F600 -> 0xF0 0x9F 0x98 0x80 (240, 159, 152, 128)
                        println(s.byte_at(6) == 240 && s.byte_at(7) == 159 && s.byte_at(8) == 152 && s.byte_at(9) == 128);
                    }
                }

                // 4. Control character escaping (< 0x20) in stringify
                let ctrl = String.from_byte(1) + String.from_byte(8) + String.from_byte(12);
                println(json.stringify(json.JsonValue.Str(ctrl)));

                // 5. Reject leading zeros
                if let Err(_) = json.parse("01") {
                    println("leading-zero-rejected");
                }
                if let Err(_) = json.parse("-01") {
                    println("neg-leading-zero-rejected");
                }

                // 6. Reject excessive nesting depth (> 128)
                mut deep = "";
                mut i = 0;
                while i < 135 {
                    deep = deep + "[";
                    i += 1;
                }
                i = 0;
                while i < 135 {
                    deep = deep + "]";
                    i += 1;
                }
                if let Err(_) = json.parse(deep) {
                    println("deep-nesting-rejected");
                }
            }
        "#,
    )
    .expect("write json edge test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std_json_rfc8259");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std_json_rfc8259");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std_json_rfc8259 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        "true\nunderflow-rejected\ntrue\n3.25\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\n\"\\u0001\\b\\f\"\nleading-zero-rejected\nneg-leading-zero-rejected\ndeep-nesting-rejected\n"
    );
}

#[test]
fn asan_std_http_header_dedup_crlf_and_body_cap() {
    let dir = std::env::temp_dir().join(format!("noor_std_http_hardening_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(
        &entry_path,
        r#"
            import "std/http";
            import "std/net";

            fun count_substr(in hay: String, in needle: String) Int {
                mut c = 0;
                mut i = 0;
                let n = hay.len();
                let m = needle.len();
                while i + m <= n {
                    if hay.slice(Span.new(i, m)) == needle {
                        c += 1;
                    }
                    i += 1;
                }
                return c;
            }

            fun main() {
                // 1. Header deduplication + CRLF injection sanitization
                let resp = http.Response.text(200, "ok")
                    .with_header("content-type", "application/custom\r\nX-Injected: evil")
                    .with_header("Connection", "keep-alive");
                let wire = http.format_http_response(resp);
                println(count_substr(wire, "Content-Type:") == 0);
                println(count_substr(wire, "content-type:") == 1);
                println(count_substr(wire, "Connection:") == 1);
                println(!wire.contains("\r\nX-Injected:"));

                // 2. Oversized Content-Length (> 16 MiB) rejected cleanly over loopback
                if let Ok(srv) = http.Server.bind("127.0.0.1", 0) {
                    if let Ok(port) = srv.local_port() {
                        if let Ok(mut client) = net.TcpStream.connect("127.0.0.1", port) {
                            let _ = client.write_all("POST /upload HTTP/1.1\r\nHost: localhost\r\nContent-Length: 20000000\r\n\r\n");
                            match srv.accept_once(fun(in req) {
                                return http.Response.text(200, req.path);
                            }) {
                                case Err(msg) {
                                    println(msg.contains("16 MiB"));
                                }
                                case Ok(_) {
                                    println("should-have-failed");
                                }
                            }
                            client.close();
                        }
                    }
                }
            }
        "#,
    )
    .expect("write http hardening test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std_http_hardening");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std_http_hardening");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std_http_hardening failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(stdout, "true\ntrue\ntrue\ntrue\ntrue\n");
}

#[test]
fn asan_std_env_vars_cwd_and_metadata() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_env_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let sub_dir = dir.join("nested_cwd");
    fs::create_dir_all(&sub_dir).expect("create nested dir");
    let sub_lit = sub_dir.to_string_lossy().replace('\\', "/");

    let entry_path = dir.join("main.noor");
    fs::write(
        &entry_path,
        format!(
            r#"
            import "std/env";

            fun main() {{
                // 1. Missing env var & fallback
                match env.get("NOOR_TEST_UNSET_XYZ_999") {{
                    case None {{ println("missing-ok"); }}
                    case Some(_) {{ println("unexpected-some"); }}
                }}
                println(env.get_or("NOOR_TEST_UNSET_XYZ_999", "fallback-val"));

                // 2. Set, read, overwrite, remove (including >23 byte heap strings)
                match env.set("NOOR_TEST_KEY", "hello-from-noor-env-module-heap-str") {{
                    case Ok(ok) {{ println(ok); }}
                    case Err(e) {{ println("set-err:" + e); }}
                }}
                match env.get("NOOR_TEST_KEY") {{
                    case Some(v) {{ println(v); }}
                    case None {{ println("missing-after-set"); }}
                }}
                println(env.get_or("NOOR_TEST_KEY", "unused"));
                match env.remove("NOOR_TEST_KEY") {{
                    case Ok(ok) {{ println(ok); }}
                    case Err(e) {{ println("rm-err:" + e); }}
                }}
                match env.get("NOOR_TEST_KEY") {{
                    case None {{ println("removed-ok"); }}
                    case Some(_) {{ println("still-present"); }}
                }}

                // 3. Invalid key rejection
                match env.set("", "val") {{
                    case Err(_) {{ println("empty-key-err"); }}
                    case Ok(_) {{ println("empty-key-ok"); }}
                }}
                match env.set("BAD=KEY", "val") {{
                    case Err(_) {{ println("eq-key-err"); }}
                    case Ok(_) {{ println("eq-key-ok"); }}
                }}

                // 4. Current working directory & chdir
                match env.current_dir() {{
                    case Ok(orig) {{
                        println(orig.len() > 0);
                        match env.set_current_dir("{sub_lit}") {{
                            case Ok(ok) {{ println(ok); }}
                            case Err(e) {{ println("chdir-err:" + e); }}
                        }}
                        match env.current_dir() {{
                            case Ok(now) {{ println(now.contains("nested_cwd")); }}
                            case Err(e) {{ println("cwd2-err:" + e); }}
                        }}
                        let _ = env.set_current_dir(orig);
                    }}
                    case Err(e) {{ println("cwd-err:" + e); }}
                }}

                // 5. Platform metadata, temp_dir, and CLI args
                println(env.os().len() > 0);
                println(env.arch().len() > 0);
                println(env.temp_dir().len() > 0);
                let argv = env.cli_args();
                println(argv.len());
                if argv.len() >= 3 {{
                    println(argv[1]);
                    println(argv[2]);
                }}
            }}
            "#
        ),
    )
    .expect("write env test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/env test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path)
        .args(["--mode", "fast"])
        .output()
        .expect("run std/env binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/env test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "missing-ok\n",
            "fallback-val\n",
            "true\n",
            "hello-from-noor-env-module-heap-str\n",
            "hello-from-noor-env-module-heap-str\n",
            "true\n",
            "removed-ok\n",
            "empty-key-err\n",
            "eq-key-err\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "3\n",
            "--mode\n",
            "fast\n",
        )
    );
}

#[test]
fn asan_std_process_command_capture_env_cwd_and_errors() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_proc_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let work_dir = dir.join("child_workdir");
    fs::create_dir_all(&work_dir).expect("create child workdir");
    let work_lit = work_dir.to_string_lossy().replace('\\', "/");

    let entry_path = dir.join("main.noor");
    fs::write(
        &entry_path,
        format!(
            r#"
            import "std/process";
            import "std/process" {{ Command }};

            fun main() {{
                // 1. Current PID
                println(process.pid() > 0);

                // 2. Capture both stdout and stderr concurrently
                let cmd1 = Command.new("sh")
                    .arg("-c")
                    .arg("printf 'hello-out'; printf 'hello-err' >&2");
                match cmd1.output() {{
                    case Ok(out) {{
                        println(out.success());
                        println(out.status);
                        println(out.stdout);
                        println(out.stderr);
                    }}
                    case Err(e) {{ println("cmd1-err:" + e); }}
                }}

                // 3. Non-zero exit code
                let cmd2 = Command.new("sh").arg("-c").arg("exit 42");
                match cmd2.output() {{
                    case Ok(out) {{
                        println(out.success());
                        println(out.status);
                    }}
                    case Err(e) {{ println("cmd2-err:" + e); }}
                }}

                // 4. Child env var + current_dir + .args() list builder
                mut extra = List<String>.new();
                extra.push("-c");
                extra.push("printf '%s|' \"$NOOR_CHILD_VAR\"; pwd");
                let cmd3 = Command.new("sh")
                    .args(extra)
                    .env("NOOR_CHILD_VAR", "passed-to-child-over-23-bytes!")
                    .current_dir("{work_lit}");
                match cmd3.output() {{
                    case Ok(out) {{
                        println(out.success());
                        println(out.stdout.contains("passed-to-child-over-23-bytes!|"));
                        println(out.stdout.contains("child_workdir"));
                    }}
                    case Err(e) {{ println("cmd3-err:" + e); }}
                }}

                // 5. status() without capturing
                let cmd4 = Command.new("sh").arg("-c").arg("exit 7");
                match cmd4.status() {{
                    case Ok(code) {{ println(code); }}
                    case Err(e) {{ println("cmd4-err:" + e); }}
                }}

                // 6. Nonexistent executable returns Err cleanly
                let cmd5 = Command.new("definitely_nonexistent_noor_binary_xyz_999");
                match cmd5.output() {{
                    case Ok(_) {{ println("unexpected-ok"); }}
                    case Err(e) {{ println(e.len() > 0); }}
                }}
            }}
            "#
        ),
    )
    .expect("write process test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/process test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std/process binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/process test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "true\n",
            "true\n",
            "0\n",
            "hello-out\n",
            "hello-err\n",
            "false\n",
            "42\n",
            "true\n",
            "true\n",
            "true\n",
            "7\n",
            "true\n",
        )
    );
}

#[test]
fn asan_std_process_exit_and_large_pipes() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_proc_pipe_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");

    // 1. Verify large simultaneous stdout + stderr (> 64 KiB pipe buffer) never deadlocks.
    let pipe_path = dir.join("pipe.noor");
    fs::write(
        &pipe_path,
        r#"
        import "std/process" { Command };

        fun main() {
            let cmd = Command.new("sh")
                .arg("-c")
                .arg("python3 -c 'import sys; sys.stdout.write(\"A\" * 100000); sys.stdout.flush(); sys.stderr.write(\"B\" * 100000); sys.stderr.flush()'");
            match cmd.output() {
                case Ok(out) {
                    println(out.success());
                    println(out.stdout.len());
                    println(out.stderr.len());
                }
                case Err(e) {
                    println("err:" + e);
                }
            }
        }
        "#,
    )
    .expect("write pipe.noor");

    let c_code = noor::compile_file_to_c(&pipe_path).expect("compile pipe.noor");
    let c_path = dir.join("pipe.c");
    let bin_path = dir.join(format!("pipe.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write pipe.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run pipe binary");
    assert!(
        out.status.success(),
        "large pipe test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "true\n100000\n100000\n"
    );

    // 2. Verify process.exit(5) terminates immediately with status 5.
    let exit_path = dir.join("exit.noor");
    fs::write(
        &exit_path,
        r#"
        import "std/process";

        fun main() {
            println("before-exit");
            process.exit(5);
            println("after-exit");
        }
        "#,
    )
    .expect("write exit.noor");

    let c_code2 = noor::compile_file_to_c(&exit_path).expect("compile exit.noor");
    let c_path2 = dir.join("exit.c");
    let bin_path2 = dir.join(format!("exit.{}", exe_ext()));
    fs::write(&c_path2, &c_code2).expect("write exit.c");
    compile_c_file(&c_path2, &bin_path2, &c_code2, Some("-fsanitize=address,undefined"), None);

    let out2 = Command::new(&bin_path2).output().expect("run exit binary");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out2.status.code(), Some(5));
    assert_eq!(
        String::from_utf8_lossy(&out2.stdout).replace("\r\n", "\n"),
        "before-exit\n"
    );
}

#[test]
fn asan_std_math_constants_trig_logs_and_ints() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_math_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/math";
        import "std/math" { E };

        fun main() {
            let eps = 1e-9;
            // Constants & classification (both const and fn forms)
            println(math.approx_eq(math.tau(), math.pi() * 2.0, eps) && math.approx_eq(math.TAU, math.PI * 2.0, eps) && math.approx_eq(E, math.e(), eps));
            println(math.approx_eq(math.exp(1.0), math.e(), eps));
            println(math.approx_eq(math.sqrt(2.0), math.sqrt2(), eps));
            println(math.approx_eq(math.ln(2.0), math.ln2(), eps));
            println(math.approx_eq(math.ln(10.0), math.ln10(), eps));
            println(math.is_nan(math.nan()));
            println(math.is_inf(math.inf()));
            println(math.is_finite(42.5));
            println(!math.is_finite(math.inf()));
            println(!math.is_finite(math.nan()));

            // Basic float ops
            println(math.approx_eq(math.abs(-3.5), 3.5, eps));
            println(math.approx_eq(math.min(2.0, 5.0), 2.0, eps));
            println(math.approx_eq(math.max(2.0, 5.0), 5.0, eps));
            println(math.approx_eq(math.clamp(12.0, 0.0, 10.0), 10.0, eps));
            println(math.approx_eq(math.clamp(-3.0, 0.0, 10.0), 0.0, eps));
            println(math.approx_eq(math.sign(-9.0), -1.0, eps));
            println(math.approx_eq(math.sign(0.0), 0.0, eps));
            println(math.approx_eq(math.sign(9.0), 1.0, eps));
            println(math.approx_eq(math.lerp(10.0, 20.0, 0.25), 12.5, eps));
            println(math.approx_eq(math.floor(2.9), 2.0, eps));
            println(math.approx_eq(math.ceil(2.1), 3.0, eps));
            println(math.approx_eq(math.round(2.6), 3.0, eps));
            println(math.approx_eq(math.trunc(-2.9), -2.0, eps));
            println(math.approx_eq(math.fract(3.25), 0.25, eps));
            println(math.approx_eq(math.fmod(7.5, 2.0), 1.5, eps));

            // Powers, roots, logs
            println(math.approx_eq(math.sqrt(81.0), 9.0, eps));
            println(math.approx_eq(math.cbrt(27.0), 3.0, eps));
            println(math.approx_eq(math.pow(2.0, 10.0), 1024.0, eps));
            println(math.approx_eq(math.hypot(3.0, 4.0), 5.0, eps));
            println(math.approx_eq(math.exp2(8.0), 256.0, eps));
            println(math.approx_eq(math.log2(1024.0), 10.0, eps));
            println(math.approx_eq(math.log10(1000.0), 3.0, eps));
            println(math.approx_eq(math.log_base(81.0, 3.0), 4.0, eps));

            // Trig & hyperbolic
            println(math.approx_eq(math.sin(math.pi() / 2.0), 1.0, eps));
            println(math.approx_eq(math.cos(0.0), 1.0, eps));
            println(math.approx_eq(math.tan(math.pi() / 4.0), 1.0, eps));
            println(math.approx_eq(math.asin(1.0), math.pi() / 2.0, eps));
            println(math.approx_eq(math.acos(1.0), 0.0, eps));
            println(math.approx_eq(math.atan(1.0), math.pi() / 4.0, eps));
            println(math.approx_eq(math.atan2(1.0, 1.0), math.pi() / 4.0, eps));
            println(math.approx_eq(math.sinh(0.0), 0.0, eps));
            println(math.approx_eq(math.cosh(0.0), 1.0, eps));
            println(math.approx_eq(math.tanh(0.0), 0.0, eps));
            println(math.approx_eq(math.to_degrees(math.pi()), 180.0, eps));
            println(math.approx_eq(math.to_radians(180.0), math.pi(), eps));

            // Integer helpers
            println(math.abs_int(-42) == 42);
            println(math.min_int(-5, 3) == -5);
            println(math.max_int(-5, 3) == 3);
            println(math.clamp_int(99, 0, 10) == 10);
            println(math.gcd(48, 18) == 6);
            println(math.gcd(-48, 18) == 6);
            println(math.lcm(12, 18) == 36);
            println(math.pow_int(3, 5) == 243);
            println(math.pow_int(2, 0) == 1);
        }
        "#,
    )
    .expect("write math test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/math test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std/math binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/math test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 54, "stdout:\n{stdout}");
    assert!(
        lines.iter().all(|l| *l == "true"),
        "some std/math checks failed:\n{stdout}"
    );
}

#[test]
fn asan_std_rand_seeded_ranges_shuffle_and_entropy() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_rand_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/rand";
        import "std/rand" { Rng };

        fun main() {
            // 1. Determinism for identical seeds
            mut a = Rng.seed(123456789);
            mut b = Rng.seed(123456789);
            mut same = true;
            mut i = 0;
            while i < 20 {
                if a.next_int() != b.next_int() {
                    same = false;
                }
                i += 1;
            }
            println(same);

            // 2. Float ranges and probability helpers
            mut rng = Rng.seed(42);
            mut floats_ok = true;
            mut saw_true = false;
            mut saw_false = false;
            mut k = 0;
            while k < 200 {
                let f = rng.next_float();
                if f < 0.0 || f >= 1.0 {
                    floats_ok = false;
                }
                let fr = rng.float_range(-5.0, 5.0);
                if fr < -5.0 || fr >= 5.0 {
                    floats_ok = false;
                }
                if rng.next_bool() {
                    saw_true = true;
                } else {
                    saw_false = true;
                }
                if rng.chance(0.0) {
                    floats_ok = false;
                }
                if !rng.chance(1.0) {
                    floats_ok = false;
                }
                k += 1;
            }
            println(floats_ok);
            println(saw_true && saw_false);

            // 3. Unbiased integer ranges [10, 20) and inclusive [1, 6]
            mut range_ok = true;
            mut saw_one = false;
            mut saw_six = false;
            mut m = 0;
            while m < 200 {
                let r = rng.int_range(10, 20);
                if r < 10 || r >= 20 {
                    range_ok = false;
                }
                let die = rng.int_inclusive(1, 6);
                if die < 1 || die > 6 {
                    range_ok = false;
                }
                if die == 1 { saw_one = true; }
                if die == 6 { saw_six = true; }
                m += 1;
            }
            println(range_ok);
            println(saw_one && saw_six);

            // 4. choose_index
            match rng.choose_index(0) {
                case None { println("empty-none"); }
                case Some(_) { println("empty-some"); }
            }
            match rng.choose_index(5) {
                case Some(idx) { println(idx >= 0 && idx < 5); }
                case None { println(false); }
            }

            // 5. Generic Fisher-Yates shuffle on List<Int> and List<String>
            mut nums = List<Int>.new();
            mut x = 0;
            while x < 10 {
                nums.push(x);
                x += 1;
            }
            rand.shuffle(mut rng, mut nums);
            mut sum = 0;
            mut moved = false;
            mut idx = 0;
            while idx < nums.len() {
                sum += nums[idx];
                if nums[idx] != idx {
                    moved = true;
                }
                idx += 1;
            }
            println(sum == 45);
            println(moved);

            mut words = List<String>.new();
            words.push("alpha-heap-string-over-23-bytes!");
            words.push("beta-heap-string-over-23-bytes!!");
            words.push("gamma-heap-string-over-23-bytes!");
            words.push("delta-heap-string-over-23-bytes!");
            rand.shuffle(mut rng, mut words);
            println(words.len() == 4);

            // 6. OS entropy seeding produces non-identical streams
            mut e1 = Rng.from_entropy();
            mut e2 = Rng.from_entropy();
            let v1 = e1.next_int();
            let v2 = e2.next_int();
            println(v1 != v2);
        }
        "#,
    )
    .expect("write rand test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/rand test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std/rand binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/rand test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "empty-none\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
        )
    );
}

#[test]
fn asan_std_bytes_buf_reader_codecs_and_crc32() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_bytes_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/bytes";
        import "std/bytes" { ByteBuf, ByteReader };

        fun main() {
            // 1. Hex encode/decode + error handling
            println(bytes.hex_encode("Noor!"));
            match bytes.hex_decode("4e6f6f7221") {
                case Ok(b) { println(b.to_string()); }
                case Err(e) { println("hex-err:" + e); }
            }
            match bytes.hex_decode("abc") {
                case Err(_) { println("odd-hex-err"); }
                case Ok(_) { println("unexpected"); }
            }
            match bytes.hex_decode("zzzz") {
                case Err(_) { println("bad-hex-err"); }
                case Ok(_) { println("unexpected"); }
            }

            // 2. Base64 RFC 4648 test vectors (0, 1, 2 padding bytes + whitespace)
            println(bytes.base64_encode(""));
            println(bytes.base64_encode("f"));
            println(bytes.base64_encode("fo"));
            println(bytes.base64_encode("foo"));
            println(bytes.base64_encode("foobar"));
            match bytes.base64_decode("Zm9v\n YmFy") {
                case Ok(b) { println(b.to_string()); }
                case Err(e) { println("b64-err:" + e); }
            }
            match bytes.base64_decode("Zm9v=") {
                case Err(_) { println("bad-b64-err"); }
                case Ok(_) { println("unexpected"); }
            }

            // 3. Endian packing & ByteReader round-trip (including negative i64)
            mut pkt = ByteBuf.new();
            pkt.push(127);
            pkt.push_u16_be(4660);
            pkt.push_u16_le(22136);
            pkt.push_u32_be(3735928559);
            pkt.push_u32_le(287454020);
            pkt.push_i64_be(-987654321012345);
            pkt.push_i64_le(-1);
            pkt.push_str("payload");
            println(pkt.len());

            mut r = ByteReader.from_buf(move pkt);
            match r.read_u8() {
                case Some(v) { println(v == 127); }
                case None { println(false); }
            }
            match r.read_u16_be() {
                case Some(v) { println(v == 4660); }
                case None { println(false); }
            }
            match r.read_u16_le() {
                case Some(v) { println(v == 22136); }
                case None { println(false); }
            }
            match r.read_u32_be() {
                case Some(v) { println(v == 3735928559); }
                case None { println(false); }
            }
            match r.read_u32_le() {
                case Some(v) { println(v == 287454020); }
                case None { println(false); }
            }
            match r.read_i64_be() {
                case Some(v) { println(v == -987654321012345); }
                case None { println(false); }
            }
            match r.read_i64_le() {
                case Some(v) { println(v == -1); }
                case None { println(false); }
            }
            match r.read_bytes(7) {
                case Some(tail) { println(tail.to_string()); }
                case None { println("missing-tail"); }
            }
            println(r.is_eof());
            match r.read_u8() {
                case None { println("eof-none"); }
                case Some(_) { println("unexpected"); }
            }

            // 4. Search, slice, starts_with, ends_with, repeat, equals
            let hay = ByteBuf.from_string("hello-binary-world");
            let pre = ByteBuf.from_string("hello");
            let suf = ByteBuf.from_string("world");
            let mid = ByteBuf.from_string("binary");
            println(hay.starts_with(pre));
            println(hay.ends_with(suf));
            match hay.find(mid) {
                case Some(pos) { println(pos == 6); }
                case None { println(false); }
            }
            let sl = hay.slice(6, 6);
            println(sl.equals(mid));
            let rep = ByteBuf.repeat(65, 4);
            println(rep.to_string());

            // 5. IEEE 802.3 CRC-32 standard check value ("123456789" -> 0xCBF43926 = 3421780262)
            let check = ByteBuf.from_string("123456789");
            println(check.crc32() == 3421780262);
        }
        "#,
    )
    .expect("write bytes test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/bytes test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std/bytes binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/bytes test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "4e6f6f7221\n",
            "Noor!\n",
            "odd-hex-err\n",
            "bad-hex-err\n",
            "\n",
            "Zg==\n",
            "Zm8=\n",
            "Zm9v\n",
            "Zm9vYmFy\n",
            "foobar\n",
            "bad-b64-err\n",
            "36\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "payload\n",
            "true\n",
            "eof-none\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "AAAA\n",
            "true\n",
        )
    );
}

#[test]
fn asan_std_cli_flags_options_positionals_and_errors() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_cli_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/cli" { Parser };

        fun build_parser() Parser {
            return Parser.new("mytool", "Fast Noor CLI demo")
                .flag("verbose", "v", "Enable verbose logging")
                .flag("force", "f", "Overwrite existing files")
                .option("port", "p", "8080", "Port to listen on")
                .optional("include", "I", "Include directory (repeatable)")
                .required_option("config", "c", "Path to config file");
        }

        fun main() {
            let p = build_parser();

            // 1. Auto-generated help text
            let help = p.help_text();
            println(help.contains("mytool - Fast Noor CLI demo"));
            println(help.contains("--port <VALUE>"));
            println(help.contains("[default: 8080]"));
            println(help.contains("(required)"));

            // 2. Parse actual process CLI args passed by test harness
            match p.parse() {
                case Ok(m) {
                    println(m.has_flag("verbose"));
                    println(m.has_flag("force"));
                    println(m.get_or("config", ""));
                    match m.get_int("port") {
                        case Ok(opt) {
                            match opt {
                                case Some(port) { println(port); }
                                case None { println(-1); }
                            }
                        }
                        case Err(e) { println("port-err:" + e); }
                    }
                    let incs = m.get_all("include");
                    println(incs.len());
                    if incs.len() == 2 {
                        println(incs[0] + "|" + incs[1]);
                    }
                    println(m.positional_len());
                    match m.positional_at(0) {
                        case Some(v) { println(v); }
                        case None { println("no-pos0"); }
                    }
                    match m.positional_at(1) {
                        case Some(v) { println(v); }
                        case None { println("no-pos1"); }
                    }
                }
                case Err(e) {
                    println("parse-err:" + e);
                }
            }

            // 3. Default port when omitted + --help bypasses required option
            mut help_argv = List<String>.new();
            help_argv.push("mytool");
            help_argv.push("--help");
            match p.parse_argv(help_argv) {
                case Ok(m) { println(m.help_requested); }
                case Err(e) { println("help-err:" + e); }
            }

            mut def_argv = List<String>.new();
            def_argv.push("mytool");
            def_argv.push("-c=app.toml");
            match p.parse_argv(def_argv) {
                case Ok(m) { println(m.get_or("port", "bad")); }
                case Err(e) { println("def-err:" + e); }
            }

            // 4. Error cases: missing required, unknown option, missing value, bad int
            mut missing_req = List<String>.new();
            missing_req.push("mytool");
            match p.parse_argv(missing_req) {
                case Err(e) { println(e.contains("missing required option '--config'")); }
                case Ok(_) { println(false); }
            }

            mut unknown_opt = List<String>.new();
            unknown_opt.push("mytool");
            unknown_opt.push("--bogus");
            match p.parse_argv(unknown_opt) {
                case Err(e) { println(e.contains("unknown option '--bogus'")); }
                case Ok(_) { println(false); }
            }

            mut missing_val = List<String>.new();
            missing_val.push("mytool");
            missing_val.push("--config");
            match p.parse_argv(missing_val) {
                case Err(e) { println(e.contains("requires a value")); }
                case Ok(_) { println(false); }
            }

            mut bad_int = List<String>.new();
            bad_int.push("mytool");
            bad_int.push("-c");
            bad_int.push("x.toml");
            bad_int.push("--port=notanumber");
            match p.parse_argv(bad_int) {
                case Ok(m) {
                    match m.get_int("port") {
                        case Err(e) { println(e.contains("invalid integer")); }
                        case Ok(_) { println(false); }
                    }
                }
                case Err(_) { println(false); }
            }
        }
        "#,
    )
    .expect("write cli test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/cli test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path)
        .args([
            "-vf",
            "--config",
            "prod-config-over-twenty-three-bytes.toml",
            "--port=9090",
            "-I",
            "src",
            "-I=include",
            "input.noor",
            "--",
            "--literal-dash-file",
        ])
        .output()
        .expect("run std/cli binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/cli test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
            "prod-config-over-twenty-three-bytes.toml\n",
            "9090\n",
            "2\n",
            "src|include\n",
            "2\n",
            "input.noor\n",
            "--literal-dash-file\n",
            "true\n",
            "8080\n",
            "true\n",
            "true\n",
            "true\n",
            "true\n",
        )
    );
}

#[test]
fn asan_std_crypto_sha256_hmac_ct_eq_and_tokens() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_crypto_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");

    fs::write(
        &entry_path,
        r#"
        import "std/crypto";

        fun main() {
            // 1. Official NIST FIPS 180-4 SHA-256 test vectors
            println(crypto.sha256("") == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
            println(crypto.sha256("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
            println(
                crypto.sha256("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")
                    == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
            );
            let raw_hash = crypto.sha256_raw("abc");
            println(raw_hash.len() == 32);
            println(raw_hash.byte_at(0) == 186); // 0xba

            // 2. Official RFC 4231 HMAC-SHA256 test vector #2 ("Jefe" / "what do ya want for nothing?")
            let mac = crypto.hmac_sha256("Jefe", "what do ya want for nothing?");
            println(mac == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");

            // Long key (> 64 bytes) HMAC-SHA256
            let long_key = "01234567890123456789012345678901234567890123456789012345678901234567890123456789";
            let mac_long = crypto.hmac_sha256(long_key, "hello-world");
            println(mac_long.len() == 64);
            let raw_mac = crypto.hmac_sha256_raw("Jefe", "what do ya want for nothing?");
            println(raw_mac.len() == 32);
            println(raw_mac.byte_at(0) == 91); // 0x5b

            // 3. Constant-time comparison & HMAC verification (case-insensitive)
            println(crypto.constant_time_eq("secret-token-123", "secret-token-123"));
            println(!crypto.constant_time_eq("secret-token-123", "secret-token-124"));
            println(!crypto.constant_time_eq("short", "longer"));
            println(crypto.verify_hmac_sha256(
                "Jefe",
                "what do ya want for nothing?",
                "5BDCC146BF60754E6A042426089575C75A003F089D2739839DEC58B964EC3843"
            ));
            println(!crypto.verify_hmac_sha256(
                "Jefe",
                "tampered message",
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
            ));

            // 4. Cryptographic random hex tokens
            match crypto.random_token_hex(16) {
                case Ok(t1) {
                    match crypto.random_token_hex(16) {
                        case Ok(t2) {
                            println(t1.len() == 32);
                            println(t2.len() == 32);
                            println(t1 != t2);
                        }
                        case Err(_) { println(false); }
                    }
                }
                case Err(_) { println(false); }
            }
            match crypto.random_token_hex(0) {
                case Err(_) { println(true); }
                case Ok(_) { println(false); }
            }
        }
        "#,
    )
    .expect("write crypto test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile std/crypto test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run std/crypto binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "std/crypto test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 18, "stdout:\n{stdout}");
    assert!(
        lines.iter().all(|l| *l == "true"),
        "some std/crypto checks failed:\n{stdout}"
    );
}

#[test]
fn asan_std_json_struct_encode_and_decode() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_std_json_serde_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");

    let entry_path = dir.join("main.noor");
    fs::write(
        &entry_path,
        r#"
        import "std/json";
        import "std/json" { encode, decode };

        enum Role {
            Admin,
            Member,
        }

        struct Address {
            city: String,
            zip: UInt32,
        }

        struct User {
            id: Int,
            name: String,
            active: Bool,
            score: Float,
            port: UInt16,
            role: Role,
            tags: List<String>,
            bio: Option<String>,
            address: Address,
        }

        struct Page<T> {
            total: Int,
            items: List<T>,
        }

        fun main() {
            // 1. Full round-trip struct encode -> decode (heap strings > 23 bytes, escapes, nested structs, lists, Option, enum)
            let u1 = User {
                id: 42,
                name: "Ada \"Lovelace\"\nLong-Heap-Name-Over-23-Bytes!",
                active: true,
                score: 98.5,
                port: 8080 as UInt16,
                role: Role.Admin,
                tags: ["compiler", "systems-programming-over-23-bytes!"],
                bio: Some("first computer programmer in history (heap string)"),
                address: Address {
                    city: "London, United Kingdom (heap city string)",
                    zip: 10001 as UInt32,
                },
            };

            let raw1 = json.encode(u1);
            match json.decode<User>(raw1) {
                case Ok(back) {
                    println("id={}", back.id);
                    println("active={}", back.active);
                    println("port={}", back.port);
                    println("tags_len={}", back.tags.len());
                    println("tag1={}", back.tags[1]);
                    println("city={}", back.address.city);
                    println("zip={}", back.address.zip);
                    println("role={}", match back.role {
                        case Role.Admin { "Admin" }
                        case Role.Member { "Member" }
                    });
                    println("bio={}", match back.bio.clone() {
                        case Some(b) { b }
                        case None { "none" }
                    });
                    // Re-encoding decoded struct produces identical JSON
                    println("roundtrip_eq={}", encode(back) == raw1);
                }
                case Err(e) {
                    println("ERR1:" + e);
                }
            }

            // 2. Generic struct Page<User> with Option::None
            let u2 = User {
                id: 7,
                name: "Grace",
                active: false,
                score: 100.0,
                port: 443 as UInt16,
                role: Role.Member,
                tags: [],
                bio: None,
                address: Address { city: "NYC", zip: 10002 as UInt32 },
            };
            let page = Page<User> { total: 1, items: [move u2] };
            let page_json = json.encode(page);
            match decode<Page<User>>(page_json) {
                case Ok(p) {
                    println("page_total={}", p.total);
                    println("page_user={}", p.items[0].name);
                    println("page_bio_none={}", match p.items[0].bio {
                        case Some(_) { false }
                        case None { true }
                    });
                }
                case Err(e) {
                    println("ERR2:" + e);
                }
            }

            // 3. Omitted Option field defaults to None, extra fields ignored, Int accepted for Float
            let sparse = `{"id": 9, "name": "Alan", "active": true, "score": 50, "port": 80, "role": "Member", "tags": ["math"], "extra_ignored": [1, 2, 3], "address": {"city": "Cambridge", "zip": 12345}}`;
            match json.decode<User>(sparse) {
                case Ok(u) {
                    println("sparse_ok={} score={} bio_none={}", u.name, u.score, match u.bio {
                        case Some(_) { false }
                        case None { true }
                    });
                }
                case Err(e) {
                    println("ERR3:" + e);
                }
            }

            // 4. Runtime decode errors (must clean up already-decoded heap Strings with zero leaks)
            let missing_req = `{"id": 1, "name": "a very long heap string allocated before missing field error!"}`;
            match json.decode<User>(missing_req) {
                case Ok(_) { println("unexpected-ok-missing"); }
                case Err(e) { println("missing_err={}", e.contains("missing required field")); }
            }

            let bad_range = `{"id": 1, "name": "heap-string-before-range-error-over-23-bytes!", "active": true, "score": 1.0, "port": 99999, "role": "Admin", "tags": [], "address": {"city": "X", "zip": 1}}`;
            match json.decode<User>(bad_range) {
                case Ok(_) { println("unexpected-ok-range"); }
                case Err(e) { println("range_err={}", e.contains("out of range")); }
            }

            let bad_enum = `{"id": 1, "name": "heap-string-before-enum-error-over-23-bytes!", "active": true, "score": 1.0, "port": 80, "role": "SuperRoot", "tags": [], "address": {"city": "X", "zip": 1}}`;
            match json.decode<User>(bad_enum) {
                case Ok(_) { println("unexpected-ok-enum"); }
                case Err(e) { println("enum_err={}", e.contains("unknown variant")); }
            }

            // 5. Top-level List<Int> encode/decode
            let nums = [10, 20, 30];
            let nums_raw = json.encode(nums);
            println("nums={nums_raw}");
            match json.decode<List<Int>>(nums_raw) {
                case Ok(v) { println("nums_sum={}", v[0] + v[1] + v[2]); }
                case Err(e) { println("ERR5:" + e); }
            }
        }
        "#,
    )
    .expect("write json serde test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile json serde test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run json serde binary");
    assert!(
        out.status.success(),
        "json serde test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(
        stdout,
        concat!(
            "id=42\n",
            "active=true\n",
            "port=8080\n",
            "tags_len=2\n",
            "tag1=systems-programming-over-23-bytes!\n",
            "city=London, United Kingdom (heap city string)\n",
            "zip=10001\n",
            "role=Admin\n",
            "bio=first computer programmer in history (heap string)\n",
            "roundtrip_eq=true\n",
            "page_total=1\n",
            "page_user=Grace\n",
            "page_bio_none=true\n",
            "sparse_ok=Alan score=50 bio_none=true\n",
            "missing_err=true\n",
            "range_err=true\n",
            "enum_err=true\n",
            "nums=[10,20,30]\n",
            "nums_sum=60\n",
        )
    );

    // 6. Compile-time rejection of unsupported types (payload enum / File)
    let bad_path = dir.join("bad_enc.noor");
    fs::write(
        &bad_path,
        r#"
        import "std/json";
        enum Payload { Val(Int) }
        fun main() {
            let p = Payload.Val(1);
            let _ = json.encode(p);
        }
        "#,
    )
    .expect("write bad_enc.noor");
    let err = noor::compile_file_to_c(&bad_path).expect_err("expected payload enum encode error");
    assert!(
        err.contains("cannot JSON-encode enum"),
        "unexpected error: {err}"
    );

    let bad_dec_path = dir.join("bad_dec.noor");
    fs::write(
        &bad_dec_path,
        r#"
        import "std/json";
        fun main() {
            let _ = json.decode<File>("{}");
        }
        "#,
    )
    .expect("write bad_dec.noor");
    let err = noor::compile_file_to_c(&bad_dec_path).expect_err("expected File decode error");
    assert!(
        err.contains("cannot JSON-decode type 'File'"),
        "unexpected error: {err}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asan_std_bytes_zero_copy_bytes_view_and_str_view() {
    let src = r#"
        import "std/bytes" { ByteBuf, BytesView, StrView };

        struct HttpRequest {
            method: StrView,
            path: StrView,
            version: StrView,
        }

        fun parse_request_line(move raw: String) Option<HttpRequest> {
            let view = StrView.from_string(move raw);
            let m = view.try_slice(0, 3)?;
            let p = view.try_slice(4, 14)?;
            let v = view.try_slice(19, 8)?;
            return Some(HttpRequest {
                method: m,
                path: p,
                version: v,
            });
        }

        fun main() {
            let line = "GET /api/v1/status HTTP/1.1 — long backing buffer over 23 bytes";
            match parse_request_line(move line) {
                case Some(req) {
                    // All 3 StrViews share the exact same backing Shared<String> (count == 3)
                    println(req.method.strong_count());
                    println(req.method.eq_str("GET"));
                    println(req.path.starts_with("/api/"));
                    println(req.path.to_string());
                    println(req.version.to_string());
                }
                case None {
                    println("parse-failed");
                }
            }

            let raw_bytes = BytesView.from_string("HEADER:payload_zero_copy_buffer_over_23_bytes");
            let hdr = raw_bytes.slice(0, 6);
            let body = raw_bytes.try_slice(7, 7);
            println(raw_bytes.strong_count());
            println(hdr.to_string());
            match body {
                case Some(b) {
                    println(b.to_string());
                    println(b.eq(BytesView.from_string("payload")));
                }
                case None { println("bad"); }
            }
            match raw_bytes.try_slice(999, 4) {
                case Some(_) { println("bad"); }
                case None { println("oob-view-none"); }
            }
        }
    "#;
    let dir = std::env::temp_dir().join(format!("noor_bytes_view_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write bytes_view test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile BytesView/StrView test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run BytesView/StrView binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "BytesView/StrView ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "3\ntrue\ntrue\n/api/v1/status\nHTTP/1.1\n3\nHEADER\npayload\ntrue\noob-view-none\n"
    );
}

#[test]
fn asan_std_string_builder_and_from_bytes() {
    let src = r#"
        import "std/string" { StringBuilder };
        import "std/bytes" { ByteBuf };

        fun make_temp_bytes() List<UInt8> {
            mut v = List<UInt8>.new();
            v.push(116 as UInt8);
            v.push(101 as UInt8);
            v.push(109 as UInt8);
            v.push(112 as UInt8);
            return v;
        }

        fun early_return_drop(flag: Bool) Int {
            mut sb = StringBuilder.from_string("allocated-and-dropped-without-finish-over-23-bytes");
            sb.push_repeat("!", 32);
            if flag {
                return sb.len();
            }
            return sb.finish().len();
        }

        fun main() {
            // 1. String.from_bytes on empty, SSO, heap, and rvalue temporary
            let empty = List<UInt8>.new();
            assert(String.from_bytes(empty) == "");
            assert(String.from_bytes(make_temp_bytes()) == "temp");

            // 2. StringBuilder methods
            mut sb = StringBuilder.new();
            assert(sb.is_empty());
            sb.push_str("noor:");
            sb.push_int(42);
            sb.push_byte(32);
            sb.push_bool(true);
            sb.push_u8(47 as UInt8);
            sb.push_bool(false);
            sb.push_str(" ");
            sb.push_float(3.5);
            sb.push_line("!");
            let snap = sb.to_string();
            assert(snap == "noor:42 true/false 3.5!\n");
            assert(!sb.is_empty());

            sb.clear();
            assert(sb.is_empty());
            sb.push_bytes(make_temp_bytes());
            sb.push_repeat("ab", 15);
            let built = sb.finish();
            assert(built.len() == 34);
            assert(built.starts_with("tempabab"));

            // 3. Early return RAII drop (must not leak under ASan)
            assert(early_return_drop(true) == 82);

            // 4. Large O(N) build + ByteBuf O(N) to_string / to_hex / to_base64
            mut big = StringBuilder.new();
            big.push_repeat("0123456789abcdef", 1024);
            let big_s = big.finish();
            assert(big_s.len() == 16384);
            let bb = ByteBuf.from_string(big_s);
            assert(bb.to_string().len() == 16384);
            assert(bb.to_hex().len() == 32768);

            println("sb-ok");
        }
    "#;
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_sb_test_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write sb test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile StringBuilder test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run StringBuilder binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "StringBuilder ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "sb-ok\n");
}

#[test]
fn asan_async_nested_block_on_and_worker_thread_reactor() {
    let src = r#"
        task fun inner_bg(move acc: Shared<AtomicInt>) {
            wait Task.yield_now();
            acc.with(fun(a) { a.fetch_add(10); });
        }

        task fun inner_main(move acc: Shared<AtomicInt>) Int {
            Task.spawn(inner_bg(acc.clone()));
            wait Task.yield_now();
            wait Task.yield_now();
            return 7;
        }

        fun run_inner_sync(move acc: Shared<AtomicInt>) Int {
            return Task.run(inner_main(move acc));
        }

        task fun outer_bg(move acc: Shared<AtomicInt>) {
            wait Task.yield_now();
            wait Task.yield_now();
            wait Task.yield_now();
            acc.with(fun(a) { a.fetch_add(100); });
        }

        task fun outer_main(move acc: Shared<AtomicInt>) Int {
            Task.spawn(outer_bg(acc.clone()));
            wait Task.yield_now();
            let v = run_inner_sync(acc.clone());
            // Outer spawned task must STILL be alive and run after nested Task.run returns!
            wait Task.yield_now();
            wait Task.yield_now();
            wait Task.yield_now();
            return v;
        }

        fun main() {
            let acc = Shared<AtomicInt>.new(AtomicInt.new(0));
            let r = Task.run(outer_main(acc.clone()));
            assert(r == 7);
            mut total = 0;
            acc.with(fun(a) { total = a.load(); });
            assert(total == 110);

            // Also run nested reactors across spawned OS threads to verify zero TLS leaks.
            let t_acc = Shared<AtomicInt>.new(AtomicInt.new(0));
            let a1 = t_acc.clone();
            let t1 = spawn_thread(fun() {
                let _ = Task.run(outer_main(move a1));
            });
            let a2 = t_acc.clone();
            let t2 = spawn_thread(fun() {
                let _ = Task.run(outer_main(move a2));
            });
            t1.join();
            t2.join();
            mut t_total = 0;
            t_acc.with(fun(a) { t_total = a.load(); });
            assert(t_total == 220);

            println("nested-reactor-ok");
        }
    "#;
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_nested_reactor_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write nested reactor test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile nested reactor test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run nested reactor binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "nested reactor ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "nested-reactor-ok\n"
    );
}

#[test]
fn asan_std_http_client_url_query_and_chunked() {
    let src = r#"
        import "std/http";

        fun main() {
            // 1. URL, query, percent-encoding, and chunked decoding
            match http.parse_url("http://localhost:8080/api/items?q=hello+world&n=2#top") {
                case Ok(u) {
                    assert(u.scheme == "http");
                    assert(u.host == "localhost");
                    assert(u.port == 8080);
                    assert(u.path == "/api/items");
                    assert(u.query == "q=hello+world&n=2");
                    let qp = http.parse_query(u.query);
                    with v = qp["q"] { assert(v == "hello world"); }
                    with v = qp["n"] { assert(v == "2"); }
                }
                case Err(_) { assert(false); }
            }
            match http.parse_url("https://[::1]:8443/v2") {
                case Ok(u) {
                    assert(u.scheme == "https");
                    assert(u.host == "::1");
                    assert(u.port == 8443);
                    assert(u.path == "/v2");
                }
                case Err(_) { assert(false); }
            }
            assert(http.url_encode("a b+c/d") == "a%20b%2Bc%2Fd");
            match http.url_decode("a%20b%2Bc%2Fd") {
                case Ok(s) { assert(s == "a b+c/d"); }
                case Err(_) { assert(false); }
            }
            match http.decode_chunked_body("5\r\nHello\r\n7;ext=1\r\n, Noor!\r\n0\r\n\r\n") {
                case Ok(b) { assert(b == "Hello, Noor!"); }
                case Err(_) { assert(false); }
            }

            // 2. End-to-end loopback HTTP Server + Client (including DNS "localhost")
            match http.Server.bind("127.0.0.1", 0) {
                case Ok(srv) {
                    mut port = 0;
                    match srv.local_port() {
                        case Ok(p) { port = p; }
                        case Err(_) { assert(false); }
                    }
                    let t = spawn_thread(fun() {
                        let _ = srv.accept_once(fun(req) {
                            let qp = req.query_params();
                            mut who = "anon";
                            if qp.contains("name") {
                                with v = qp["name"] { who = v.clone(); }
                            }
                            return http.Response.text(200, "hi:" + who + ":" + req.path)
                                .with_header("X-Server", "noor");
                        });
                        let _ = srv.accept_once(fun(req) {
                            return http.Response.json(201, req.body)
                                .with_header("X-Method", req.method);
                        });
                        mut srv_done = move srv;
                        srv_done.close();
                    });

                    let get_url = "http://localhost:" + port.to_string() + "/hello?name=Noor+Lang";
                    match http.get(get_url) {
                        case Ok(resp) {
                            assert(resp.status == 200);
                            assert(resp.body == "hi:Noor Lang:/hello");
                            assert(resp.has_header("x-server"));
                            match resp.header("x-server") {
                                case Some(v) { assert(v == "noor"); }
                                case None { assert(false); }
                            }
                        }
                        case Err(_) { assert(false); }
                    }

                    let post_url = "http://127.0.0.1:" + port.to_string() + "/echo";
                    match http.post(post_url, "application/json", "{{\"ok\":true}}") {
                        case Ok(resp) {
                            assert(resp.status == 201);
                            assert(resp.body == "{{\"ok\":true}}");
                            match resp.header("X-Method") {
                                case Some(v) { assert(v == "POST"); }
                                case None { assert(false); }
                            }
                        }
                        case Err(_) { assert(false); }
                    }

                    t.join();
                }
                case Err(_) { assert(false); }
            }

            match http.get("ftp://example.com/") {
                case Ok(_) { assert(false); }
                case Err(e) { assert(e.contains("ftp")); }
            }

            println("http-client-asan-ok");
        }
    "#;
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_http_client_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write http client test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile http client test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run http client binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "http client ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "http-client-asan-ok\n"
    );
}

#[test]
fn asan_std_fs_extended_ops() {
    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("noor_fs_ext_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let root_str = root.to_string_lossy().replace('\\', "/");

    let src = format!(
        r#"
        import "std/fs";

        fun contains_str(in items: List<String>, in target: String) Bool {{
            mut i = 0;
            while i < items.len() {{
                if items[i] == target {{
                    return true;
                }}
                i += 1;
            }}
            return false;
        }}

        fun main() {{
            let base = "{root_str}";
            let nested = base + "/a/b/c";

            match fs.create_dir_all(nested) {{
                case Ok(ok) {{ assert(ok); }}
                case Err(_) {{ assert(false); }}
            }}
            assert(fs.is_dir(nested));
            // Idempotent when already a directory
            match fs.create_dir_all(nested) {{
                case Ok(ok) {{ assert(ok); }}
                case Err(_) {{ assert(false); }}
            }}

            let f1 = base + "/a/hello.txt";
            let payload = "Noor std/fs test payload 0123456789";
            match write_file(f1, payload) {{
                case Ok(_) {{}}
                case Err(_) {{ assert(false); }}
            }}

            // create_dir_all must reject colliding with a regular file
            match fs.create_dir_all(f1) {{
                case Ok(_) {{ assert(false); }}
                case Err(_) {{}}
            }}

            // file_size & modified_ms
            match fs.file_size(f1) {{
                case Ok(sz) {{ assert(sz == payload.len()); }}
                case Err(_) {{ assert(false); }}
            }}
            match fs.file_size(nested) {{
                case Ok(_) {{ assert(false); }}
                case Err(_) {{}}
            }}
            match fs.modified_ms(f1) {{
                case Ok(ms) {{ assert(ms > 1577836800000); }}
                case Err(_) {{ assert(false); }}
            }}
            match fs.modified_ms(base + "/does_not_exist") {{
                case Ok(_) {{ assert(false); }}
                case Err(_) {{}}
            }}

            // copy_file
            let f2 = base + "/a/copied.txt";
            match fs.copy_file(f1, f2) {{
                case Ok(ok) {{ assert(ok); }}
                case Err(_) {{ assert(false); }}
            }}
            match read_file(f2) {{
                case Ok(txt) {{ assert(txt == payload); }}
                case Err(_) {{ assert(false); }}
            }}
            match fs.copy_file(nested, base + "/a/should_fail") {{
                case Ok(_) {{ assert(false); }}
                case Err(_) {{}}
            }}

            // rename (including overwriting an existing destination)
            let f3 = base + "/a/renamed.txt";
            match write_file(f3, "old") {{
                case Ok(_) {{}}
                case Err(_) {{ assert(false); }}
            }}
            match fs.rename(f2, f3) {{
                case Ok(ok) {{ assert(ok); }}
                case Err(_) {{ assert(false); }}
            }}
            assert(!fs.exists(f2));
            assert(fs.is_file(f3));
            match read_file(f3) {{
                case Ok(txt) {{ assert(txt == payload); }}
                case Err(_) {{ assert(false); }}
            }}

            // read_dir
            match fs.read_dir(base + "/a") {{
                case Ok(entries) {{
                    assert(entries.len() == 3);
                    assert(contains_str(entries, "b"));
                    assert(contains_str(entries, "hello.txt"));
                    assert(contains_str(entries, "renamed.txt"));
                    assert(!contains_str(entries, "."));
                    assert(!contains_str(entries, ".."));
                }}
                case Err(_) {{ assert(false); }}
            }}
            match fs.read_dir(base + "/missing_dir") {{
                case Ok(_) {{ assert(false); }}
                case Err(_) {{}}
            }}

            // remove_dir_all
            match fs.remove_dir_all(base) {{
                case Ok(ok) {{ assert(ok); }}
                case Err(_) {{ assert(false); }}
            }}
            assert(!fs.exists(base));

            println("fs-ext-asan-ok");
        }}
        "#
    );

    let dir = std::env::temp_dir().join(format!("noor_fs_ext_build_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp build dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, &src).expect("write fs ext test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile fs ext test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run fs ext binary");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&root);
    assert!(
        out.status.success(),
        "fs ext ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "fs-ext-asan-ok\n"
    );
}

#[test]
fn asan_std_string_helpers_and_time_iso8601() {
    let src = r#"
        import "std/string";
        import "std/time";

        fun main() {
            // std/string helpers
            assert(string.to_lower("Hello, NOOR 123!") == "hello, noor 123!");
            assert(string.to_upper("Hello, Noor 123!") == "HELLO, NOOR 123!");
            assert(string.trim_start(" \t\r\nhello ") == "hello ");
            assert(string.trim_end(" hello \t\r\n") == " hello");

            match string.index_of("abracadabra", "abra") {
                case Some(i) { assert(i == 0); }
                case None { assert(false); }
            }
            match string.index_of_from("abracadabra", "abra", 1) {
                case Some(i) { assert(i == 7); }
                case None { assert(false); }
            }
            match string.last_index_of("abracadabra", "abra") {
                case Some(i) { assert(i == 7); }
                case None { assert(false); }
            }
            match string.index_of("hello", "xyz") {
                case Some(_) { assert(false); }
                case None {}
            }

            match string.strip_prefix("https://noor.dev", "https://") {
                case Some(rest) { assert(rest == "noor.dev"); }
                case None { assert(false); }
            }
            match string.strip_suffix("report.json", ".json") {
                case Some(rest) { assert(rest == "report"); }
                case None { assert(false); }
            }
            assert(string.count("banana", "an") == 2);
            assert(string.count("aaaa", "aa") == 2);
            assert(string.count("abc", "") == 0);

            assert(string.replace("foo bar foo baz foo", "foo", "qux") == "qux bar qux baz qux");
            assert(string.replace_n("foo bar foo baz foo", "foo", "qux", 2) == "qux bar qux baz foo");
            assert(string.repeat("ab", 3) == "ababab");
            assert(string.repeat("ab", 0) == "");
            assert(string.pad_left("42", 5, 48) == "00042");
            assert(string.pad_right("hi", 5, 46) == "hi...");

            mut parts = List<String>.new();
            parts.push("alpha");
            parts.push("beta");
            parts.push("gamma");
            assert(string.join(parts, ", ") == "alpha, beta, gamma");

            let ls = string.lines("first\r\nsecond\nthird\n");
            assert(ls.len() == 3);
            assert(ls[0] == "first");
            assert(ls[1] == "second");
            assert(ls[2] == "third");

            match string.parse_int("  -42  ") {
                case Ok(v) { assert(v == -42); }
                case Err(_) { assert(false); }
            }
            match string.parse_int("+9223372036854775807") {
                case Ok(v) { assert(v == 9223372036854775807); }
                case Err(_) { assert(false); }
            }
            match string.parse_int("-9223372036854775808") {
                case Ok(v) { assert(v == -9223372036854775807 - 1); }
                case Err(_) { assert(false); }
            }
            match string.parse_int("9223372036854775808") {
                case Ok(_) { assert(false); }
                case Err(_) {}
            }
            match string.parse_int("12x3") {
                case Ok(_) { assert(false); }
                case Err(_) {}
            }

            // std/time Duration & Instant
            let d1 = time.Duration.from_secs(2);
            let d2 = time.Duration.from_ms(500);
            assert(d1.add(d2).as_ms() == 2500);
            assert(d1.sub(d2).as_ms() == 1500);
            assert(d2.sub(d1).as_ms() == 0);
            assert(time.Duration.from_hours(1).as_secs() == 3600);
            assert(time.Duration.from_days(1).as_secs() == 86400);
            let inst = time.Instant.now();
            let elapsed = inst.elapsed();
            assert(elapsed.as_ms() >= 0);

            // std/time DateTime & ISO-8601
            let epoch = time.DateTime.from_unix_ms(0);
            assert(epoch.year == 1970 && epoch.month == 1 && epoch.day == 1);
            assert(epoch.hour == 0 && epoch.minute == 0 && epoch.second == 0 && epoch.millis == 0);
            assert(epoch.weekday() == 4);
            assert(epoch.to_iso8601() == "1970-01-01T00:00:00Z");
            assert(epoch.to_iso8601_ms() == "1970-01-01T00:00:00.000Z");
            assert(epoch.to_unix_ms() == 0);

            // Pre-1970 negative timestamp
            let pre = time.DateTime.from_unix_ms(-500);
            assert(pre.year == 1969 && pre.month == 12 && pre.day == 31);
            assert(pre.hour == 23 && pre.minute == 59 && pre.second == 59 && pre.millis == 500);
            assert(pre.to_iso8601() == "1969-12-31T23:59:59.500Z");
            assert(pre.to_unix_ms() == -500);

            // Leap year + fractional ms + timezone offset parsing
            match time.DateTime.parse_iso8601("2024-02-29T23:59:59.123Z") {
                case Ok(dt) {
                    assert(dt.year == 2024 && dt.month == 2 && dt.day == 29);
                    assert(dt.millis == 123);
                    assert(dt.weekday() == 4);
                    let ms = dt.to_unix_ms();
                    assert(time.format_iso8601(ms) == "2024-02-29T23:59:59.123Z");
                }
                case Err(_) { assert(false); }
            }

            // +05:30 offset converts cleanly to UTC
            match time.DateTime.parse_iso8601("2026-12-19T23:30:00+05:30") {
                case Ok(dt) {
                    assert(dt.to_iso8601() == "2026-12-19T18:00:00Z");
                    assert(dt.weekday() == 6);
                }
                case Err(_) { assert(false); }
            }

            // Top-level parse_iso8601 + format_iso8601 roundtrip
            match time.parse_iso8601("2025-07-04T12:34:56.7Z") {
                case Ok(ms) {
                    assert(time.format_iso8601(ms) == "2025-07-04T12:34:56.700Z");
                }
                case Err(_) { assert(false); }
            }

            // Invalid leap day rejected
            match time.DateTime.parse_iso8601("2023-02-29T00:00:00Z") {
                case Ok(_) { assert(false); }
                case Err(_) {}
            }

            // Current UTC clock sanity
            let now = time.DateTime.now_utc();
            assert(now.year >= 2024);

            println("string-time-asan-ok");
        }
    "#;

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_str_time_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write string/time test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile string/time test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run string/time binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "string/time ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "string-time-asan-ok\n"
    );
}

#[test]
fn asan_std_net_timeouts_and_nodelay() {
    let src = r#"
        import "std/net";
        import "std/time";

        fun main() {
            match net.TcpListener.bind("127.0.0.1", 0) {
                case Ok(mut listener) {
                    // Accept timeout with no client should return Err rather than hang
                    match listener.set_accept_timeout_ms(50) {
                        case Ok(ok) { assert(ok); }
                        case Err(_) { assert(false); }
                    }
                    match listener.accept() {
                        case Ok(_) { assert(false); }
                        case Err(_) {}
                    }
                    // Clear accept timeout before spawning client
                    match listener.set_accept_timeout_ms(0) {
                        case Ok(ok) { assert(ok); }
                        case Err(_) { assert(false); }
                    }
                    match listener.set_accept_timeout_ms(-1) {
                        case Ok(_) { assert(false); }
                        case Err(_) {}
                    }

                    mut port = 0;
                    match listener.local_port() {
                        case Ok(p) { port = p; }
                        case Err(_) { assert(false); }
                    }

                    let t = spawn_thread(fun() {
                        match net.TcpStream.connect("localhost", port) {
                            case Ok(mut client) {
                                match client.set_nodelay(true) {
                                    case Ok(ok) { assert(ok); }
                                    case Err(_) { assert(false); }
                                }
                                match client.set_write_timeout_ms(500) {
                                    case Ok(ok) { assert(ok); }
                                    case Err(_) { assert(false); }
                                }
                                match client.set_write_timeout_ms(-5) {
                                    case Ok(_) { assert(false); }
                                    case Err(_) {}
                                }
                                // Wait longer than server's 60ms read timeout, then send payload
                                time.sleep_ms(160);
                                let _ = client.write_all("pong");
                                client.close();
                            }
                            case Err(_) { assert(false); }
                        }
                    });

                    match listener.accept() {
                        case Ok(mut srv) {
                            match srv.set_nodelay(true) {
                                case Ok(ok) { assert(ok); }
                                case Err(_) { assert(false); }
                            }
                            match srv.set_read_timeout_ms(60) {
                                case Ok(ok) { assert(ok); }
                                case Err(_) { assert(false); }
                            }
                            // First read should time out before client writes
                            match srv.read_bytes(64) {
                                case Ok(_) { assert(false); }
                                case Err(e) { assert(e.contains("timed out")); }
                            }
                            // Clear timeout (or give plenty of room) and read delayed payload
                            match srv.set_read_timeout_ms(2000) {
                                case Ok(ok) { assert(ok); }
                                case Err(_) { assert(false); }
                            }
                            match srv.read_bytes(64) {
                                case Ok(msg) { assert(msg == "pong"); }
                                case Err(_) { assert(false); }
                            }
                            srv.close();
                        }
                        case Err(_) { assert(false); }
                    }

                    t.join();
                    listener.close();
                }
                case Err(_) { assert(false); }
            }
            println("net-timeouts-asan-ok");
        }
    "#;

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_net_to_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write net timeout test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile net timeout test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run net timeout binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "net timeout ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "net-timeouts-asan-ok\n"
    );
}

#[test]
fn asan_std_csv_log_and_path_extended() {
    let src = r#"
        import "std/csv" as csv;
        import "std/log" as log;
        import "std/path" as path;

        fun main() {
            // --- std/csv ---
            let raw = "name,note,score\r\nAlice,\"hello, \"\"world\"\"\",42\r\nBob,\"line1\nline2\",\r\n";
            match csv.parse(raw) {
                case Ok(rows) {
                    assert(rows.len() == 3);
                    assert(rows[0][0] == "name");
                    assert(rows[1][0] == "Alice");
                    assert(rows[1][1] == "hello, \"world\"");
                    assert(rows[1][2] == "42");
                    assert(rows[2][0] == "Bob");
                    assert(rows[2][1] == "line1\nline2");
                    assert(rows[2][2] == "");

                    let out = csv.stringify(rows);
                    match csv.parse(out) {
                        case Ok(rt) {
                            assert(rt.len() == 3);
                            assert(rt[1][1] == "hello, \"world\"");
                            assert(rt[2][1] == "line1\nline2");
                            assert(rt[2][2] == "");
                        }
                        case Err(_) { assert(false); }
                    }
                }
                case Err(_) { assert(false); }
            }

            match csv.parse_records("k,v\na,1\nb") {
                case Ok(recs) {
                    assert(recs.len() == 2);
                    recs[0].with("k", fun(in v) { assert(v == "a"); });
                    recs[0].with("v", fun(in v) { assert(v == "1"); });
                    recs[1].with("k", fun(in v) { assert(v == "b"); });
                    recs[1].with("v", fun(in v) { assert(v == ""); });
                }
                case Err(_) { assert(false); }
            }

            match csv.parse_with_delimiter("x;\"y;z\"", 59) {
                case Ok(rows) {
                    assert(rows.len() == 1);
                    assert(rows[0][0] == "x");
                    assert(rows[0][1] == "y;z");
                }
                case Err(_) { assert(false); }
            }

            match csv.parse("\"unterminated") {
                case Ok(_) { assert(false); }
                case Err(e) { assert(e.contains("unterminated")); }
            }
            match csv.parse("\"abc\"x,1") {
                case Ok(_) { assert(false); }
                case Err(e) { assert(e.contains("unexpected")); }
            }

            // --- std/log ---
            match log.parse_level("WARN") {
                case Ok(lvl) { assert(log.level_name(lvl) == "WARN"); }
                case Err(_) { assert(false); }
            }
            match log.parse_level("bogus") {
                case Ok(_) { assert(false); }
                case Err(_) {}
            }

            mut logger = log.Logger.with_level("api", log.Level.Info);
            assert(!logger.enabled(log.Level.Debug));
            assert(logger.enabled(log.Level.Info));
            assert(logger.enabled(log.Level.Error));
            logger.set_level(log.Level.Warn);
            assert(!logger.enabled(log.Level.Info));
            assert(logger.enabled(log.Level.Warn));

            mut fields = Map<String, String>.new();
            fields.insert("port", "8080");
            let text_line = logger.format_line_at("2026-12-19T18:00:00.123Z", log.Level.Info, "listening", fields);
            assert(text_line == "2026-12-19T18:00:00.123Z INFO  [api] listening port=8080");

            let jlog = log.Logger.json("api", log.Level.Debug);
            let jline = jlog.format_line_at("2026-12-19T18:00:00.123Z", log.Level.Error, "bad \"q\"\nline", fields);
            assert(jline.byte_at(0) == 123);
            assert(jline.byte_at(jline.len() - 1) == 125);
            assert(jline.contains("\"ts\":\"2026-12-19T18:00:00.123Z\""));
            assert(jline.contains("\"level\":\"ERROR\""));
            assert(jline.contains("\"target\":\"api\""));
            assert(jline.contains("\"msg\":\"bad \\\"q\\\"\\nline\""));
            assert(jline.contains("\"port\":\"8080\""));

            // --- std/path extended ---
            assert(path.normalize("/a/b/../c//./d/") == "/a/c/d");
            assert(path.normalize("a/b/../../..") == "..");
            assert(path.normalize("./a/..") == ".");
            assert(path.normalize("/") == "/");
            assert(path.resolve("/var/log", "../tmp/app.log") == "/var/tmp/app.log");
            assert(path.resolve("/var/log", "/etc/hosts") == "/etc/hosts");
            assert(path.with_extension("/tmp/data.csv", "json") == "/tmp/data.json");
            assert(path.with_extension("/tmp/data.csv", ".parquet") == "/tmp/data.parquet");
            assert(path.with_extension("/tmp/data.csv", "") == "/tmp/data");
            assert(path.with_extension("/tmp/.gitignore", "bak") == "/tmp/.gitignore.bak");

            match path.relative("/a/b/c", "/a/d/e.txt") {
                case Ok(r) { assert(r == "../../d/e.txt"); }
                case Err(_) { assert(false); }
            }
            match path.relative("/a/b", "/a/b") {
                case Ok(r) { assert(r == "."); }
                case Err(_) { assert(false); }
            }
            match path.relative("/a/b", "c/d") {
                case Ok(_) { assert(false); }
                case Err(_) {}
            }

            println("csv-log-path-asan-ok");
        }
    "#;

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_clp_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write clp test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile clp test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run clp binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "csv/log/path ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "csv-log-path-asan-ok\n"
    );
}

#[test]
fn asan_std_net_udp_and_io_read_all() {
    let src = r#"
        import "std/net" as net;
        import "std/io" as io;

        fun main() {
            // --- std/io read_all ---
            match io.read_all() {
                case Ok(all) {
                    assert(all == "alpha\nbeta\ngamma");
                }
                case Err(_) { assert(false); }
            }

            // --- std/net UdpSocket ---
            match net.UdpSocket.bind("127.0.0.1", 0) {
                case Ok(mut srv) {
                    mut srv_port = 0;
                    match srv.local_port() {
                        case Ok(p) { srv_port = p; }
                        case Err(_) { assert(false); }
                    }
                    assert(srv_port > 0);

                    match srv.set_read_timeout_ms(50) {
                        case Ok(ok) { assert(ok); }
                        case Err(_) { assert(false); }
                    }
                    // No datagram sent yet: should time out cleanly.
                    match srv.recv_from(128) {
                        case Ok(_) { assert(false); }
                        case Err(e) { assert(e.contains("timed out")); }
                    }

                    match net.UdpSocket.bind("127.0.0.1", 0) {
                        case Ok(mut cli) {
                            mut cli_port = 0;
                            match cli.local_port() {
                                case Ok(p) { cli_port = p; }
                                case Err(_) { assert(false); }
                            }
                            match cli.send_to("hello udp", "127.0.0.1", srv_port) {
                                case Ok(n) { assert(n == 9); }
                                case Err(_) { assert(false); }
                            }
                            match srv.set_read_timeout_ms(1000) {
                                case Ok(ok) { assert(ok); }
                                case Err(_) { assert(false); }
                            }
                            match srv.recv_from(128) {
                                case Ok(pkt) {
                                    assert(pkt.data == "hello udp");
                                    assert(pkt.host == "127.0.0.1");
                                    assert(pkt.port == cli_port);
                                    match srv.send_to("echo:" + pkt.data, pkt.host, pkt.port) {
                                        case Ok(n) { assert(n == 14); }
                                        case Err(_) { assert(false); }
                                    }
                                }
                                case Err(_) { assert(false); }
                            }
                            match cli.recv_from(128) {
                                case Ok(reply) {
                                    assert(reply.data == "echo:hello udp");
                                    assert(reply.port == srv_port);
                                }
                                case Err(_) { assert(false); }
                            }
                            cli.close();
                        }
                        case Err(_) { assert(false); }
                    }
                    srv.close();
                }
                case Err(_) { assert(false); }
            }

            println("udp-io-asan-ok");
        }
    "#;

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_udp_io_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write udp+io test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile udp+io test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let mut child = Command::new(&bin_path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn udp+io binary");
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().expect("stdin");
        stdin.write_all(b"alpha\nbeta\ngamma").expect("write stdin");
    }
    let out = child.wait_with_output().expect("wait udp+io binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "udp/io ASan test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "udp-io-asan-ok\n"
    );
}

#[test]
fn asan_std_tls_and_https_loopback() {
    // Skip gracefully if openssl or python3 is unavailable on the host.
    let openssl_ok = Command::new("openssl")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let python_ok = Command::new("python3")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !openssl_ok || !python_ok {
        return;
    }

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_tls_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");

    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.pem");
    let cert_out = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-keyout",
            key_path.to_str().unwrap(),
            "-out",
            cert_path.to_str().unwrap(),
            "-days",
            "1",
            "-nodes",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost,IP:127.0.0.1",
        ])
        .output()
        .expect("run openssl req");
    assert!(
        cert_out.status.success(),
        "openssl req failed: {}",
        String::from_utf8_lossy(&cert_out.stderr)
    );

    let server_py = dir.join("https_srv.py");
    fs::write(
        &server_py,
        r#"import http.server, ssl, sys

cert, key = sys.argv[1], sys.argv[2]

class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        body = b"hello over https"
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("X-Tls-Test", "verified")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)
    def do_POST(self):
        n = int(self.headers.get("Content-Length", "0"))
        data = self.rfile.read(n)
        body = b"echo:" + data
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(certfile=cert, keyfile=key)
srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
print(srv.server_address[1], flush=True)
srv.serve_forever()
"#,
    )
    .expect("write https_srv.py");

    let mut srv = Command::new("python3")
        .arg(&server_py)
        .arg(&cert_path)
        .arg(&key_path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn python https server");

    let port: u16 = {
        use std::io::{BufRead, BufReader};
        let stdout = srv.stdout.as_mut().expect("server stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).expect("read server port");
        line.trim().parse().expect("parse server port")
    };

    let cert_escaped = cert_path.to_str().unwrap().replace('\\', "\\\\");
    let src = format!(
        r#"
        import "std/tls" as tls;
        import "std/http" as http;

        fun main() {{
            assert(tls.is_available());
            let port = {port};
            let ca = "{cert_escaped}";

            // 1. Default system CA verification must reject self-signed cert
            match tls.TlsStream.connect("localhost", port) {{
                case Ok(_) {{ assert(false); }}
                case Err(e) {{ assert(e.contains("TLS")); }}
            }}

            // 2. Verified TLS connection with custom CA + hostname check
            match tls.TlsStream.connect_with_ca("localhost", port, ca) {{
                case Ok(mut s) {{
                    match s.set_nodelay(true) {{
                        case Ok(ok) {{ assert(ok); }}
                        case Err(_) {{ assert(false); }}
                    }}
                    match s.set_read_timeout_ms(2000) {{
                        case Ok(ok) {{ assert(ok); }}
                        case Err(_) {{ assert(false); }}
                    }}
                    match s.write_all("GET /hello HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n") {{
                        case Ok(n) {{ assert(n > 0); }}
                        case Err(_) {{ assert(false); }}
                    }}
                    mut got = "";
                    while true {{
                        match s.read_bytes(4096) {{
                            case Ok(chunk) {{
                                if chunk.len() == 0 {{ break; }}
                                got = got + chunk;
                            }}
                            case Err(_) {{ assert(false); }}
                        }}
                    }}
                    assert(got.contains("200 OK"));
                    assert(got.contains("hello over https"));
                    s.close();
                }}
                case Err(_) {{ assert(false); }}
            }}

            // 3. Explicit connect_insecure succeeds
            match tls.TlsStream.connect_insecure("localhost", port) {{
                case Ok(mut s) {{
                    s.close();
                }}
                case Err(_) {{ assert(false); }}
            }}

            // 4. High-level std/http HTTPS GET & POST with custom CA
            let empty_headers = List<http.Header>.new();
            let url_get = "https://localhost:" + port.to_string() + "/hello";
            match http.request_with_ca("GET", url_get, empty_headers, "", ca) {{
                case Ok(resp) {{
                    assert(resp.status == 200);
                    assert(resp.body == "hello over https");
                    match resp.header("x-tls-test") {{ case Some(v) {{ assert(v == "verified"); }} case None {{ assert(false); }} }}
                }}
                case Err(_) {{ assert(false); }}
            }}

            mut post_headers = List<http.Header>.new();
            post_headers.push(http.Header {{ name: "Content-Type", value: "text/plain" }});
            let url_post = "https://localhost:" + port.to_string() + "/echo";
            match http.request_with_ca("POST", url_post, post_headers, "noor-tls", ca) {{
                case Ok(resp) {{
                    assert(resp.status == 200);
                    assert(resp.body == "echo:noor-tls");
                }}
                case Err(_) {{ assert(false); }}
            }}

            println("tls-https-asan-ok");
        }}
        "#
    );

    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, &src).expect("write tls test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile tls test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run tls binary");
    let _ = srv.kill();
    let _ = srv.wait();
    let _ = fs::remove_dir_all(&dir);

    assert!(
        out.status.success(),
        "TLS/HTTPS ASan test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "tls-https-asan-ok\n"
    );
}

#[test]
fn asan_std_http_async_server_and_client() {
    let src = r#"
        import "std/http" as http;
        import "std/net" as net;

        fun handle_req(in req: http.Request) http.Response {
            if req.path == "/hello" {
                let qp = req.query_params();
                mut who = "world";
                if qp.contains("name") {
                    qp.with("name", fun(in v) {
                        who = v.clone();
                    });
                }
                return http.Response.text(200, "hello " + who);
            }
            if req.path == "/echo" {
                return http.Response.text(201, "echo:" + req.body);
            }
            return http.Response.text(404, "not found");
        }

        task fun handle_conn(move peer: net.AsyncTcpStream) {
            mut conn = move peer;
            match wait http.async_read_request(conn.fd) {
                case Ok(req) {
                    let resp = handle_req(req);
                    let _ = wait http.async_write_response(conn.fd, move resp);
                }
                case Err(msg) {
                    let _ = wait http.async_write_bad_request(conn.fd, move msg);
                }
            }
            conn.close();
        }

        task fun run_test(listen_fd: Int, port: Int) Int {
            let base = "http://127.0.0.1:" + port.to_string();
            mut r1 = "";
            mut r2 = "";
            mut r3 = "";
            mut served = 0;
            scope {
                spawn {
                    wait Task.yield_now();
                    match wait http.async_get(base + "/hello?name=noor") {
                        case Ok(resp) { r1 = resp.status.to_string() + ":" + resp.body; }
                        case Err(e) { r1 = "err:" + e; }
                    }
                };
                spawn {
                    wait Task.yield_now();
                    match wait http.async_post(base + "/echo", "text/plain", "async-payload") {
                        case Ok(resp) { r2 = resp.status.to_string() + ":" + resp.body; }
                        case Err(e) { r2 = "err:" + e; }
                    }
                };
                spawn {
                    wait Task.yield_now();
                    match wait http.async_get(base + "/missing") {
                        case Ok(resp) { r3 = resp.status.to_string() + ":" + resp.body; }
                        case Err(e) { r3 = "err:" + e; }
                    }
                };
                spawn {
                    while served < 3 {
                        match wait net.async_accept(listen_fd) {
                            case Ok(peer) {
                                Task.spawn(handle_conn(move peer));
                                served += 1;
                            }
                            case Err(_) {
                                break;
                            }
                        }
                    }
                };
            }
            assert(r1 == "200:hello noor");
            assert(r2 == "201:echo:async-payload");
            assert(r3 == "404:not found");
            return served;
        }

        fun main() {
            match http.AsyncServer.bind("127.0.0.1", 0) {
                case Ok(mut srv) {
                    mut port = 0;
                    match srv.local_port() {
                        case Ok(p) { port = p; }
                        case Err(_) { assert(false); }
                    }
                    let served = Task.run(run_test(srv.fd(), port));
                    assert(served == 3);
                    srv.close();
                }
                case Err(_) { assert(false); }
            }
            println("http-async-asan-ok");
        }
    "#;

    let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("noor_http_async_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let entry_path = dir.join("main.noor");
    fs::write(&entry_path, src).expect("write async http test");

    let c_code = noor::compile_file_to_c(&entry_path).expect("compile async http test");
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run async http binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "async HTTP ASan test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "http-async-asan-ok\n"
    );
}

#[test]
fn asan_std_strview_slice_find_and_trim() {
    let dir = std::env::temp_dir().join(format!("noor_strview_slices_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let entry_path = dir.join("main.noor");
    let src = r#"
import "std/bytes" { StrView };
import "std/string";
import "std/http";

fun main() {
    let raw = "  GET /hello?a=1 HTTP/1.1\r\nHost: example.com\r\n\r\nbody  ";
    let raw_owned = raw.clone();
    let sv = StrView.from_string(move raw_owned);
    let inner = sv.borrow_slice(0, 27);
    let trimmed = sv.trim_slice(inner);
    println(sv.slice_to_string(trimmed));
    println(sv.find_byte_in_slice(trimmed, 32, 0));
    println(sv.find_byte_in_slice(trimmed, 63, 0));
    println(sv.find_byte_in_slice(trimmed, 58, 0));
    println(sv.find_byte_in_slice(trimmed, 32, -5));
    println(sv.find_byte_in_slice(trimmed, 999, 0));

    let ws_only = sv.borrow_slice(0, 2);
    println(sv.trim_slice(ws_only).len());

    match string.index_of_from(raw, "Host:", 10) {
        case Some(idx) { println(idx); }
        case None { println(-1); }
    }
    match string.index_of_from(raw, "missing", 0) {
        case Some(_) { println(999); }
        case None { println(-1); }
    }
    println(http.find_crlfcrlf(raw));
}
"#;
    fs::write(&entry_path, src).expect("write main.noor");
    let c_code = noor::compile_file_to_c(&entry_path).expect("compile strview slice test");
    assert!(
        c_code.contains("noor_str_find_byte(") && c_code.contains("noor_str_find("),
        "expected SIMD find helpers to be emitted"
    );
    let c_path = dir.join("out.c");
    let bin_path = dir.join(format!("out.{}", exe_ext()));
    fs::write(&c_path, &c_code).expect("write out.c");
    compile_c_file(&c_path, &bin_path, &c_code, Some("-fsanitize=address,undefined"), None);

    let out = Command::new(&bin_path).output().expect("run binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "strview slice test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "GET /hello?a=1 HTTP/1.1\n3\n10\n-1\n3\n-1\n0\n27\n-1\n44\n"
    );
}

#[test]
fn asan_extern_sized_numeric_and_struct_ffi() {
    let dir = std::env::temp_dir().join(format!("noor_ffi_structs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");

    let c_helper = r#"
#include <stdint.h>

typedef struct {
    int32_t x;
    int32_t y;
} Vec2;

typedef struct {
    Vec2 origin;
    uint16_t w;
    uint16_t h;
} Rect;

int8_t test_i8(int8_t a, int8_t b) { return (int8_t)(a + b); }
int16_t test_i16(int16_t a, int16_t b) { return (int16_t)(a - b); }
int32_t test_i32(int32_t a, int32_t b) { return a * b; }
uint8_t test_u8(uint8_t a, uint8_t b) { return (uint8_t)(a ^ b); }
uint16_t test_u16(uint16_t a, uint16_t b) { return (uint16_t)(a + b); }
uint32_t test_u32(uint32_t a, uint32_t b) { return a + b; }
uint64_t test_u64(uint64_t a, uint64_t b) { return a + b; }
float test_f32(float a, float b) { return a * b; }

Vec2 vec2_add(Vec2 a, Vec2 b) {
    Vec2 out;
    out.x = a.x + b.x;
    out.y = a.y + b.y;
    return out;
}

Rect rect_shift(Rect r, int32_t dx, int32_t dy) {
    r.origin.x += dx;
    r.origin.y += dy;
    return r;
}

uint32_t rect_area(Rect r) {
    return (uint32_t)r.w * (uint32_t)r.h;
}
"#;
    let noor_src = r#"
struct Vec2 {
    x: Int32,
    y: Int32,
}

struct Rect {
    origin: Vec2,
    w: UInt16,
    h: UInt16,
}

extern fun test_i8(a: Int8, b: Int8) Int8;
extern fun test_i16(a: Int16, b: Int16) Int16;
extern fun test_i32(a: Int32, b: Int32) Int32;
extern fun test_u8(a: UInt8, b: UInt8) UInt8;
extern fun test_u16(a: UInt16, b: UInt16) UInt16;
extern fun test_u32(a: UInt32, b: UInt32) UInt32;
extern fun test_u64(a: UInt64, b: UInt64) UInt64;
extern fun test_f32(a: Float32, b: Float32) Float32;
extern fun vec2_add(a: Vec2, b: Vec2) Vec2;
extern fun rect_shift(r: Rect, dx: Int32, dy: Int32) Rect;
extern fun rect_area(r: Rect) UInt32;

fun main() {
    unsafe {
        println(test_i8(-10 as Int8, 3 as Int8) as Int);
        println(test_i16(1000 as Int16, 250 as Int16) as Int);
        println(test_i32(-12 as Int32, 7 as Int32) as Int);
        println(test_u8(0xF0 as UInt8, 0x0F as UInt8) as Int);
        println(test_u16(60000 as UInt16, 5000 as UInt16) as Int);
        println(test_u32(100000 as UInt32, 23456 as UInt32) as Int);
        println(test_u64(10000000000 as UInt64, 42 as UInt64));
        println(test_f32(1.5 as Float32, 4.0 as Float32));
        let a = Vec2 { x: 10 as Int32, y: 20 as Int32 };
        let b = Vec2 { x: -3 as Int32, y: 5 as Int32 };
        let c = vec2_add(a, b);
        println("{},{}", c.x as Int, c.y as Int);
        let r = Rect { origin: c, w: 30 as UInt16, h: 40 as UInt16 };
        let r2 = rect_shift(r, 100 as Int32, -5 as Int32);
        println("{},{},{}", r2.origin.x as Int, r2.origin.y as Int, rect_area(r2) as Int);
    }
}
"#;
    let c_code = noor::compile_to_c(noor_src).expect("compile sized/struct externs");
    let noor_c_path = dir.join("noor_prog.c");
    let helper_c_path = dir.join("helper.c");
    let bin_path = dir.join(format!("ffi_test.{}", exe_ext()));
    fs::write(&noor_c_path, &c_code).expect("write noor_prog.c");
    fs::write(&helper_c_path, c_helper).expect("write helper.c");

    let cc_out = if cfg!(windows) {
        Command::new("gcc")
            .args(["-Wall", "-Wextra", "-Werror", "-O0"])
            .arg(&noor_c_path)
            .arg(&helper_c_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("invoke gcc")
    } else {
        Command::new("clang")
            .args([
                "-Wall",
                "-Wextra",
                "-Werror",
                "-O0",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=undefined",
                "-fno-omit-frame-pointer",
            ])
            .arg(&noor_c_path)
            .arg(&helper_c_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("invoke clang")
    };
    assert!(
        cc_out.status.success(),
        "C compile failed:\nstderr: {}\nC code:\n{c_code}",
        String::from_utf8_lossy(&cc_out.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run ffi test");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "FFI binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "-7\n750\n-84\n255\n65000\n123456\n10000000042\n6\n7,25\n107,20,1200\n"
    );
}

#[test]
fn rejects_non_ffi_extern_structs() {
    assert_compile_fails(
        "extern_struct_with_string",
        r#"
        struct Bad { name: String }
        extern fun f(b: Bad);
        fun main() {}
        "#,
        "cannot be used in extern FFI",
    );
    assert_compile_fails(
        "extern_struct_with_drop",
        r#"
        struct Bad { id: Int }
        impl Bad { fun drop(mut self) {} }
        extern fun f(b: Bad);
        fun main() {}
        "#,
        "cannot be used in extern FFI",
    );
    assert_compile_fails(
        "extern_struct_with_enum",
        r#"
        enum Tag { A, B }
        struct Bad { t: Tag }
        extern fun f(b: Bad);
        fun main() {}
        "#,
        "non-FFI type",
    );
    assert_compile_fails(
        "extern_generic_struct",
        r#"
        struct Boxed<T> { v: T }
        extern fun f(b: Boxed);
        fun main() {}
        "#,
        "generic struct 'Boxed' cannot be used in extern FFI",
    );
}

