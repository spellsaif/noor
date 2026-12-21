# CLI, Packages, Formatter, Diagnostics & LSP

---

## CLI Commands

| Command | Description |
| :--- | :--- |
| `noor --help` / `noor --version` | Print usage help or compiler version |
| `noor init [dir]` | Scaffold a new Noor project with `noor.toml` and `src/main.noor` |
| `noor check [--json] [file\|dir]` | Parse, typecheck, and run ownership/borrow verification without codegen (reports multiple errors per pass) |
| `noor run [flags] [file] [-- args...]` | Compile and run (TinyCC on Linux for instant dev builds, Clang/GCC elsewhere) |
| `noor build [--release] [--emit-c[=<path>\|-]] [-o <path>] [file]` | Emit a native binary (`--release` compiles with `-O3` via Clang/GCC; `--emit-c` writes generated C) |
| `noor test [--filter\|-k <pattern>] [--asan] [file]` | Compile and run matching `test "..." { ... }` blocks (stripped from release builds) |
| `noor fmt [--check] [<file\|dir>...]` | Zero-config, comment-preserving formatter (`--check` exits non-zero if changes are needed) |
| `noor lsp [--stdlib <dir>]` | Built-in zero-dependency Language Server over stdio |

---

## Diagnostics & Error Recovery

- **Multi-error reporting:** `noor check`, `noor build`, `noor run`, and `noor lsp` collect and report errors across all functions and `impl` methods in a single pass.
- **Structured error codes & underlines:** Diagnostics carry stable codes (`E0101` syntax, `E0201`–`E0206` name/type/member/arity errors, `E0301` ownership/borrowing, `E0401` module imports, `E0501` missing `main`, `W0100`/`W0101` warnings), full-token underlines (`^^^^^`), and `--json` output.
- **Fuzzy "did you mean?" suggestions:** Misspelled variables, functions, types, structs, enums, struct fields, and methods suggest the closest in-scope match.

---

## Project Manifest (`noor.toml`) & Lockfile (`noor.lock`)

```toml
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.noor"

[dependencies]
mylib = { path = "../mylib" }
netutil = { git = "https://github.com/example/netutil.git", rev = "main" }

[c_deps]
sources = ["csrc/helper.c"]
includes = ["csrc"]
```

- `noor.lock` pins exact dependency revisions and SHA-256 digests and rejects tampered lockfiles.

---

## Native Testing

```noor
test "basic arithmetic and assertions" {
    let x = 2 + 2;
    assert(x == 4);
    assert_eq(x, 4);
}
```

- Run `noor test --filter arithmetic` (or `-k arithmetic`) to run a subset of tests.
- Run `noor test --asan` to execute all `test` blocks with AddressSanitizer and UndefinedBehaviorSanitizer enabled.

---

## Editor Support (`noor lsp` & VS Code)

`noor lsp` provides zero-dependency IDE support over stdio:
- Live multi-error syntax, type, ownership, and async diagnostics (`textDocument/publishDiagnostics`)
- Cross-module & local Hover (`textDocument/hover`) and Go-to-Definition (`textDocument/definition`)
- Autocomplete (`textDocument/completion` for `std/...` imports, `.` members/methods, and symbols)
- Signature Help (`textDocument/signatureHelp`) with active parameter tracking
- Find All References (`textDocument/references`, ignoring comments and string literals)
- Symbol Rename (`textDocument/rename`)
- Quick Fixes (`textDocument/codeAction` for typo suggestions, missing `fun main()`, immutable assignments, and unused variables)
- Document Outline (`textDocument/documentSymbol`) and Format-on-Save (`textDocument/formatting` via `noor fmt`)

- **VS Code**: Zero-dependency extension in `vscode/` (`code --extensionDevelopmentPath="$(pwd)/vscode" .`, or install the `.vsix` attached to GitHub Releases).
- **Neovim & Helix**: See `editors/vscode/README.md` for copy-paste LSP configuration pointing to `noor lsp`.
