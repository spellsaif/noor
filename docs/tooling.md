# CLI, Packages & Tooling

---

## CLI Commands

| Command | Description |
| :--- | :--- |
| `noor init <name>` | Scaffold a new Noor project with `noor.toml` and `src/main.noor` |
| `noor run [file]` | Compile and run using the fast dev backend (TinyCC on Linux, Clang/GCC elsewhere) |
| `noor build [--release]` | Emit a native binary (`--release` compiles with `-O3` via Clang/GCC) |
| `noor test [file]` | Compile and execute `test "..." { ... }` blocks (stripped from release builds) |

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
    assert_eq!(x, 4);
}
```

---

## VS Code Extension

The repository includes a VS Code language extension in `vscode/` providing:
- Full TextMate syntax highlighting for Noor (`*.noor`)
- Language configuration (comments, bracket matching, auto-closing pairs)
- Snippets (`fun`, `task`, `struct`, `enum`, `scope`, `spawn`, `match`, `test`)
- Theme-aware file icons (`icon-dark.png` / `icon-light.png`)

### Install Locally (Symlink)

```bash
mkdir -p ~/.vscode/extensions
ln -s /path/to/noor/vscode ~/.vscode/extensions/noor-lang
```

Then run **Developer: Reload Window** in VS Code (`Ctrl+Shift+P` / `Cmd+Shift+P`).

### Package & Install `.vsix`

```bash
cd vscode
npx @vscode/vsce package
code --install-extension noor-lang-0.1.0.vsix
```
