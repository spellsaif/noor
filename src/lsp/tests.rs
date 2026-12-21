use super::nav::path_to_uri;
use super::*;
use std::io::Cursor;

fn frame(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
}

#[test]
fn lsp_initialize_diagnostics_hover_definition_symbols_and_format() {
    let sample = "struct Point { x: Int, y: Int }\nfun add(a: Int, b: Int) Int { return a+b; }\nfun main() { let p = Point { x: 1, y: 2 }; println(add(p.x, p.y)); }\n";
    let broken = "fun main() { let x: Int = \"oops\"; }\n";

    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///test.noor","languageId":"noor","version":1,"text":{}}}}}}}"#,
        Json::Str(sample.to_string()).to_json_string()
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///test.noor"}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///test.noor"},"position":{"line":2,"character":52}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///test.noor"},"position":{"line":2,"character":22}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///test.noor"}}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///test.noor","version":2}},"contentChanges":[{{"text":{}}}]}}}}"#,
        Json::Str(broken.to_string()).to_json_string()
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":6,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut reader = Cursor::new(input.into_bytes());
    let mut output = Vec::new();
    let mut server = LspServer::new(None);
    server.serve(&mut reader, &mut output).unwrap();

    let out_str = String::from_utf8(output).unwrap();
    let mut out_reader = Cursor::new(out_str.into_bytes());
    let mut msgs = Vec::new();
    while let Some(m) = read_lsp_message(&mut out_reader).unwrap() {
        msgs.push(m);
    }

    assert!(msgs.iter().any(|m| m.contains("\"noor-lsp\"")));
    // Clean sample publishes empty diagnostics
    assert!(msgs.iter().any(|m| m.contains("\"diagnostics\":[]")));
    // Document symbols include Point, add, main
    assert!(msgs.iter().any(|m| m.contains("\"id\":2") && m.contains("\"Point\"") && m.contains("\"add\"")));
    // Hover on `add` shows signature
    assert!(msgs.iter().any(|m| m.contains("\"id\":3") && m.contains("fun add(in a: Int, in b: Int) Int")));
    // Definition on `Point` jumps to line 0
    assert!(msgs.iter().any(|m| m.contains("\"id\":4") && m.contains("\"line\":0")));
    // Formatting returns a TextEdit
    assert!(msgs.iter().any(|m| m.contains("\"id\":5") && m.contains("\"newText\"")));
    // Broken didChange publishes a type error diagnostic
    assert!(msgs.iter().any(|m| m.contains("publishDiagnostics") && m.contains("String")));
}

#[test]
fn lsp_completion_for_std_imports_methods_and_symbols() {
    let doc = "import \"std/ht\"
struct Widget { x: Int }
impl Widget { fun render(in self) Int { return self.x; } }
fun helper() Int { return 1; }
fun main() { let w = Widget { x: 1 }; w.ren; hel }
";
    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///comp.noor","languageId":"noor","version":1,"text":{}}}}}}}"#,
        Json::Str(doc.to_string()).to_json_string()
    )));
    // Line 0 col 14: inside `import "std/ht`
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///comp.noor"},"position":{"line":0,"character":14}}}"#,
    ));
    // Line 4 col 43: after `w.ren`
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///comp.noor"},"position":{"line":4,"character":43}}}"#,
    ));
    // Line 4 col 48: `hel` -> `helper`
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///comp.noor"},"position":{"line":4,"character":48}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":5,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut reader = Cursor::new(input.into_bytes());
    let mut output = Vec::new();
    let mut server = LspServer::new(None);
    server.serve(&mut reader, &mut output).unwrap();

    let out_str = String::from_utf8(output).unwrap();
    let mut out_reader = Cursor::new(out_str.into_bytes());
    let mut msgs = Vec::new();
    while let Some(m) = read_lsp_message(&mut out_reader).unwrap() {
        msgs.push(m);
    }

    assert!(msgs.iter().any(|m| m.contains("\"completionProvider\"")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":2") && m.contains("\"std/http\"")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":3") && m.contains("\"render\"")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":4") && m.contains("\"helper\"")));
}

#[test]
fn lsp_cross_module_hover_def_signature_references_and_rename() {
    let dir = std::env::temp_dir().join(format!(
        "noor_lsp_ide_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let math_path = dir.join("math_util.noor");
    std::fs::write(
        &math_path,
        "fun add_pair(a: Int, b: Int) Int {\n    return a + b;\n}\n",
    )
    .unwrap();

    let main_path = dir.join("main.noor");
    let main_src = concat!(
        "import \"./math_util\";\n",
        "fun compute(seed: Int) Int {\n",
        "    let base = 10;\n",
        "    // seed should not match in comment\n",
        "    let msg = \"seed in string\";\n",
        "    return math_util.add_pair(seed, base);\n",
        "}\n",
    );
    std::fs::write(&main_path, main_src).unwrap();
    let main_uri = path_to_uri(&main_path);

    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"noor","version":1,"text":{}}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string(),
        Json::Str(main_src.to_string()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":5,"character":24}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{{"textDocument":{{"uri":{}}},"position":{{"line":5,"character":24}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":5,"character":37}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/signatureHelp","params":{{"textDocument":{{"uri":{}}},"position":{{"line":5,"character":36}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":6,"method":"textDocument/references","params":{{"textDocument":{{"uri":{}}},"position":{{"line":1,"character":13}},"context":{{"includeDeclaration":true}}}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":7,"method":"textDocument/rename","params":{{"textDocument":{{"uri":{}}},"position":{{"line":1,"character":13}},"newName":"init_val"}}}}"#,
        Json::Str(main_uri.clone()).to_json_string()
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":8,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut reader = Cursor::new(input.into_bytes());
    let mut output = Vec::new();
    let mut server = LspServer::new(None);
    server.serve(&mut reader, &mut output).unwrap();

    let out_str = String::from_utf8(output).unwrap();
    let mut out_reader = Cursor::new(out_str.into_bytes());
    let mut msgs = Vec::new();
    while let Some(m) = read_lsp_message(&mut out_reader).unwrap() {
        msgs.push(m);
    }

    assert!(msgs.iter().any(|m| m.contains("\"referencesProvider\"") && m.contains("\"renameProvider\"") && m.contains("\"signatureHelpProvider\"")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":2") && m.contains("add_pair") && m.contains("math_util")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":3") && m.contains("math_util.noor")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":4") && m.contains("(local) let base: Int")));
    assert!(msgs.iter().any(|m| m.contains("\"id\":5") && m.contains("add_pair") && m.contains("\"activeParameter\":1")));
    let refs_msg = msgs.iter().find(|m| m.contains("\"id\":6")).unwrap();
    assert_eq!(refs_msg.matches("\"range\"").count(), 2, "refs={refs_msg}");
    let rename_msg = msgs.iter().find(|m| m.contains("\"id\":7")).unwrap();
    assert_eq!(rename_msg.matches("\"newText\":\"init_val\"").count(), 2, "rename={rename_msg}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lsp_module_alias_dot_completion_for_std_io() {
    let src = "import \"std/io\" as io;\nfun main() {\n    io.\n}\n";
    let items = compute_completions("file:///tmp/demo.noor", src, 2, 7, None).to_json_string();
    assert!(items.contains("\"label\":\"read_line\""), "items={items}");
    assert!(items.contains("\"label\":\"read_all\""), "items={items}");
    assert!(items.contains("\"label\":\"print\""), "items={items}");
    assert!(items.contains("\"label\":\"flush\""), "items={items}");
    assert!(!items.contains("\"label\":\"trim\""), "should not include common methods on module alias: {items}");
    assert!(!items.contains("\"label\":\"push\""), "should not include common methods on module alias: {items}");
    assert!(!items.contains("\"label\":\"main\""), "should not include local functions on module alias: {items}");
}

#[test]
fn lsp_named_import_braces_completion_for_std_io() {
    let src = "import \"std/io\" { read_";
    let items = compute_completions("file:///tmp/demo.noor", src, 0, src.len(), None).to_json_string();
    assert!(items.contains("\"label\":\"read_line\""), "items={items}");
    assert!(items.contains("\"label\":\"read_all\""), "items={items}");
    assert!(!items.contains("\"label\":\"std/io\""), "should complete exports, not module paths: {items}");

    let empty = "import \"std/io\" { ";
    let all_items = compute_completions("file:///tmp/demo.noor", empty, 0, empty.len(), None).to_json_string();
    assert!(all_items.contains("\"label\":\"print\""), "all_items={all_items}");
    assert!(all_items.contains("\"label\":\"flush\""), "all_items={all_items}");
    assert!(all_items.contains("\"label\":\"read_line\""), "all_items={all_items}");
}
