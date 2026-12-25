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
- **Compile-Time `@derive`, Capabilities & Verification:** `@derive(Eq, Clone, Debug, Json)`, transitively inferred capabilities (`noor check --caps` + `std/caps`), `requires`/`ensures` contracts, Tape-based shrinking (`std/prop`), and deterministic simulation testing (`std/sim`).
- **Instant Dev Iteration, Caching & Cross-Targets:** Uses bundled TinyCC (`libtcc`) on Linux, early-cutoff definition caching in `noor check`, `clang`/`gcc -O3` releases, and `--emit staticlib`/`cdylib` plus `--target wasm32` / `android-arm64` / `ios-arm64`.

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

- **Binaries:** Download prebuilt archives from [GitHub Releases](https://github.com/spellsaif/noor/releases).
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

Noor was created by **Saif** ([GitHub](https://github.com/spellsaif) · [X @oxnanasi](https://x.com/oxnanasi)) out of a stubborn itch: *why should getting zero-GC C speed and compile-time safety require either fighting `'a` lifetimes and `Pin` like it's a boss fight, or praying to the undefined-behavior gods in C?*

So Noor takes a whole toolbox of opinionated bets across memory management and concurrency:
- **Scoped ownership without `'a`:** `in`/`mut`/`move` parameters, zero-allocation scoped callbacks (`fun(x) => expr`), owned escaping closures (`move fun` / `Box<fun>`), opt-in dynamic dispatch (`in/mut dyn Trait` & `Box<dyn Trait>`), automatic C `restrict`, and flow-sensitive drop flags so `drop()` fires deterministically (even when `?` bails early or `Task.select` cancels a loser).
- **Zero-GC data structures that don't make you clone everything:** 3-array generational `Pool<T>` with 8-byte niche-packed `Handle<T>?`, bump-allocated `Arena` (statically guarded against leaked file handles), pointer-free `Span` slices, 24-byte SSO `String`, Robin Hood `Map<K, V>`, and disjoint `List.with_pair_mut` / `with_split_mut`.
- **Honest concurrency & cycle policy:** `Shared<T>` / `Weak<T>` with compile-time Tarjan SCC cycle warnings instead of a hidden GC, lock-free `AtomicInt` / `AtomicBool` / `Channel<T>`, and one `scope`/`spawn` model for both OS worker pools and stackless `task fun` state machines.

*Built with AI-assisted engineering as a tireless pair-programmer (that never complains about writing another ASan/TSan edge-case test).*
