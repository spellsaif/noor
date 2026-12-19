# CLI, Packages, Formatter & LSP

---

## CLI Commands

| Command | Description |
| :--- | :--- |
| `noor init [dir]` | Scaffold a new Noor project with `noor.toml` and `src/main.noor` |
| `noor run [flags] [file] [-- args...]` | Compile and run (TinyCC on Linux for instant dev builds, Clang/GCC elsewhere) |
| `noor build [--release] [-o <path>] [file]` | Emit a native binary (`--release` compiles with `-O3` via Clang/GCC) |
| `noor test [--asan] [file]` | Compile and run `test "..." { ... }` blocks (stripped from release builds) |
| `noor fmt [--check] [<file\|dir>...]` | Zero-config, comment-preserving formatter (`--check` exits non-zero if changes are needed) |
| `noor lsp [--stdlib <dir>]` | Built-in zero-dependency Language Server over stdio |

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
include_dirs = ["csrc"]
libs = ["m"]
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

Run `noor test --asan` to execute all `test` blocks with AddressSanitizer and UndefinedBehaviorSanitizer enabled.

---

## Editor Support (`noor lsp` & VS Code)

`noor lsp` provides live syntax/type/ownership/async diagnostics, format-on-save (`noor fmt`), document symbols, hover signatures, and go-to-definition with zero external dependencies.

- **VS Code**: Syntax highlighting and language configuration live in `editors/vscode/` (and `vscode/`).
- **Neovim & Helix**: See `editors/vscode/README.md` for copy-paste LSP configuration pointing to `noor lsp`.
