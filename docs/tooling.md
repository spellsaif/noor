# CLI, Packages, Formatter, Diagnostics & LSP

---

## CLI Commands

| Command | Description |
| :--- | :--- |
| `noor --help` / `noor --version` | Print usage help or compiler version |
| `noor init [dir]` | Scaffold a new Noor project with `noor.toml` and `src/main.noor` |
| `noor check [--caps] [--json] [file\|dir]` | Parse, typecheck, and run ownership/borrow verification with early-cutoff definition caching (`--caps` prints inferred ambient capabilities) |
| `noor run [flags] [file] [-- args...]` | Compile and run (TinyCC on Linux for instant dev builds, Clang/GCC elsewhere) |
| `noor build [--emit <exe\|staticlib\|cdylib\|c>] [--target <host\|wasm32\|android-arm64\|ios-arm64>] [--release] [--emit-c[=<path>\|-]] [-o <path>] [file]` | Emit a native binary, static/shared C-ABI library, WebAssembly/mobile target, or generated C |
| `noor test [--filter\|-k <pattern>] [--asan] [file]` | Compile and run matching `test "..." { ... }` blocks (stripped from release builds) |
| `noor fmt [--check] [<file\|dir>...]` | Zero-config, comment-preserving formatter (`--check` exits non-zero if changes are needed) |
| `noor lsp [--stdlib <dir>]` | Built-in zero-dependency Language Server over stdio |

---

## Cross-Target & Library Outputs

```bash
noor build --emit staticlib -o build/libmy_app.a src/main.noor   # static archive (.a / .lib)
noor build --emit cdylib    -o build/libmy_app.so src/main.noor  # shared library (.so / .dylib / .dll)
noor build --target wasm32  -o build/my_app.wasm src/main.noor   # WebAssembly (emcc / clang wasm32)
noor build --target android-arm64 src/main.noor                  # Android NDK clang
noor build --target ios-arm64 src/main.noor                      # Xcode iOS SDK clang
```

For `staticlib` and `cdylib` outputs, Noor omits `int main(...)` and emits `NOOR_EXPORT` C-ABI wrapper symbols for top-level C-ABI-compatible functions.

---

## Incremental Caching & Inferred Capabilities

- **Early-cutoff definition cache:** `noor check` computes span-independent `(sig_hash, body_hash, deps)` fingerprints per definition. Body-only edits recheck only the modified definition without invalidating callers; signature changes invalidate only transitive dependents. Set `NOOR_NO_CACHE=1` to disable caching.
- **Inferred capabilities (`noor check --caps`):** Noor transitively infers ambient capabilities (`Fs`, `Net`, `Clock`, `Env`, `Process`, `Rand`, `Io`, `Crypto`, `Tls`, `Unsafe`) with zero annotation boilerplate, printing `pure` or `[...]` per function.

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

## Native Testing, Contracts & Simulation

```noor
fun divide(a: Int, b: Int) Int {
    requires b != 0;
    let q = a / b;
    ensures q * b <= a;
    return q;
}

test "basic arithmetic and assertions" {
    let x = 2 + 2;
    assert(x == 4);
    assert_eq(x, 4);
}
```

- Run `noor test --filter arithmetic` (or `-k arithmetic`) to run a subset of tests.
- Run `noor test --asan` to execute all `test` blocks with AddressSanitizer and UndefinedBehaviorSanitizer enabled.
- Use `std/prop` for seeded property testing and replayable `Tape` shrinking (`for_all`, `check_tape`, `shrink_tape`, `shrink_int`), `std/caps` for deterministic in-memory handlers (`MemFs`, `FixedClock`, `FakeEnv`, `LoopbackHttp`), and `std/sim` (`SimWorld`) for deterministic simulation testing.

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
