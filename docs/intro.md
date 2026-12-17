<p align="center">
  <img src="icon-dark.png" alt="Noor" width="84" class="noor-logo-dark" />
  <img src="icon-light.png" alt="Noor" width="84" class="noor-logo-light" />
</p>

# The Noor Programming Language

**Noor** is a fast, memory-safe, zero-GC systems programming language that compiles to clean C. It gives you Rust-grade compile-time ownership and data-race safety without `'a` lifetime annotations, `Pin`, or garbage collection pauses.

---

## Who Is This Book For?

Whether you are coming from C/C++, Go, Rust, or Python/TypeScript, this guide walks you from installing Noor to writing multi-threaded, async, zero-copy systems programs.

- **Zero `'a` Lifetimes:** Borrows (`in`, `mut`) are scoped to function calls and non-escaping callbacks.
- **Deterministic Memory Cleanup:** Every owned value has a single owner, with compile-time move tracking, drop flags, and automatic `drop()` on scope exit or `?` early return.
- **Compile-Time Race Safety:** `scope { spawn { ... }; }`, `Channel<T>`, `Shared<T>`, `Mutex<T>`, `RwLock<T>`, `AtomicInt`, and `AtomicBool` are checked statically.
- **Instant Dev Iteration & `-O3` Releases:** Uses bundled TinyCC (`libtcc`) on Linux for sub-second `noor run`, and `clang`/`gcc` (`-O3`) on Linux, macOS, and Windows.

---

## Installation

### Build from Source

Requires Rust (`cargo`) and a C compiler (`clang` or `gcc`):

```bash
git clone https://github.com/spellsaif/noor.git
cd noor
cargo build --release
```

The compiler binary is at `target/release/noor` (add it to your `PATH` or run it directly).

### Prebuilt Releases & VS Code Extension

- **Binaries:** Prebuilt archives on [GitHub Releases](https://github.com/spellsaif/noor/releases) *(Coming Soon)*.
- **Editor Support (VS Code):** Install the `vscode/` extension for Noor syntax highlighting, snippets, and theme-aware `.noor` file icons:
  ```bash
  mkdir -p ~/.vscode/extensions
  ln -s "$(pwd)/vscode" ~/.vscode/extensions/noor-lang
  ```
  Then reload VS Code (`Ctrl+Shift+P` → **Developer: Reload Window**). See [CLI, Packages & Tooling](tooling.md#vs-code-extension) for `.vsix` packaging steps.

---

## Your First Project

```bash
noor init hello_noor
cd hello_noor
noor run
```

Open `src/main.noor`:

```noor
fun main() {
    let name = "Noor";
    println("Hello, " + name + "!");
}
```

Run tests or compile an optimized release binary:

```bash
noor test
noor build --release
```

---

## About & Motivation

Noor was created by **Saif** ([GitHub](https://github.com/spellsaif) · [X @oxnanasi](https://x.com/oxnanasi)) out of a simple question: *can a systems language give you Rust-grade compile-time memory and data-race safety, zero-GC C performance, and deterministic cleanup—without `'a` lifetimes, `Pin`, or heavyweight ceremony?*

Instead of fighting borrow-checker lifetimes across structs and async boundaries, Noor bets on **The Golden Simplification**: scoped `in`/`mut` borrows, non-escaping callbacks, generational `Pool<T>` / `Span` handles, and unified `scope`/`spawn` concurrency that compiles straight to clean C.

*Built with AI-assisted engineering as a pair-programmer for compiler implementation, sanitizer testing, and documentation.*
