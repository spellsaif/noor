---
name: noor
description: Complete language, ownership, stdlib, and CLI reference for writing, checking, testing, and shipping Noor programs.
---

# Noor Programming Language Guide

Noor is a statically typed, compiled systems language with deterministic value ownership (no garbage collector, no lifetime annotations), zero-cost C codegen, automatic bounds-check elimination, and zero-annotation capability inference.

## CLI Workflow

```sh
noor init [dir]                              # Scaffold a new project
noor check [file|dir]                        # Fast type + ownership check (cached)
noor check --caps [file|dir]                 # Show inferred capabilities per function
noor check --deny-caps Net,Process [file]    # Fail build if denied capabilities are used
noor check --caps --json [file]              # Machine-readable diagnostics + capabilities
noor run [--release] [file|dir] [-- args]    # Compile and execute
noor build --release -o app [file|dir]       # Optimized native binary (clang/gcc -O3)
noor build --emit staticlib|cdylib [file]    # C ABI library for Android/iOS/C FFI
noor test [--filter <pat>] [--asan] [dir]    # Run `test "name" { ... }` blocks
noor fmt [--check] [file|dir]                # Format source files
noor guide                                   # Print this reference guide
```

## Core Syntax

### Types & Bindings
- Primitives: `Int` (64-bit signed), `Float` (64-bit IEEE-754), `Bool`, `String`, `Span` (offset/length slice), plus sized numerics (`Int8`, `Int16`, `Int32`, `Int64`, `UInt8`, `UInt16`, `UInt32`, `UInt64`, `Float32`, `Float64`).
- Bindings: `let x = 10;` (immutable) or `mut x = 10;` (mutable). Type annotation is optional: `let n: Int = 10;`.
- String interpolation: `"val={x}"`.

### Functions & Parameter Ownership Modes
Noor uses three explicit parameter modes instead of Rust lifetime annotations:
- `in` (default, read-only borrow — caller keeps ownership): `fun sum(in xs: List<Int>) Int`
- `mut` (exclusive mutable borrow — caller keeps ownership): `fun sort(mut xs: List<Int>)`
- `move` (ownership transfer — caller cannot use value afterward): `fun consume(move s: String)`

```noor
fun clamp(x: Int, lo: Int, hi: Int) Int {
    if x < lo { return lo; }
    if x > hi { return hi; }
    return x;
}
```

### Structs, Enums, Traits & Impl
```noor
struct Point {
    x: Float,
    y: Float,
}

impl Point {
    fun dist_sq(in self) Float {
        return self.x * self.x + self.y * self.y;
    }
}

enum Shape {
    Circle(Float),
    Rect(Float, Float),
}

fun area(s: Shape) Float {
    match s {
        case Circle(r) { return 3.141592653589793 * r * r; }
        case Rect(w, h) { return w * h; }
    }
}
```

### Error Handling (`Option<T>` & `Result<T, E>`)
- `Option<T>`: `Some(v)` / `None`; unwrap with `??` null-coalesce or `if let Some(v) = opt { ... }`.
- `Result<T, E>`: `Ok(v)` / `Err(e)`; propagate with `?` operator inside functions returning `Result`.

### Collections & Zero-Copy Views
- `List<T>`: `[1, 2, 3]`, `List<T>.with_capacity(n)`, `.reserve(n)`, `.push(v)`, `.pop()`, `.clear()`, `.truncate(n)`, `.len()`, `xs[i]`.
- `Map<K, V>`: `Map<K, V>.new()`, `.insert(k, v)`, `.try_get(k)`, `.contains(k)`, `.len()`.
- `StrView` / `StrSlice` (`std/bytes`): zero-copy UTF-8 views with `find_byte_in_slice`, `trim_slice`, and `Span`.
- `Arena`: bump allocator scoped with `with arena = Arena.new() { ... }` for O(1) bulk deallocation.

### Structured Concurrency
```noor
scope {
    spawn { work_a(); }
    spawn { work_b(); }
} // Both tasks are guaranteed joined before leaving `scope`.
```

### Capability Auditing & Sandboxing
Noor automatically infers transitive capabilities (`Fs`, `Net`, `Clock`, `Env`, `Process`, `Rand`, `Io`, `Crypto`, `Tls`, `Ffi`, `Unsafe`) with zero function-signature annotations:
- Run `noor check --caps src/main.noor` to inspect every function's inferred effect footprint.
- Run `noor check --deny-caps Net,Process,Unsafe src/main.noor` in CI or agent loops to guarantee untrusted modules stay sandboxed.

## Performance Tips
1. Compile benchmarks and production binaries with `--release` (enables `-O3 -fno-math-errno`, host AVX2/BMI2 vectorization via `-march=x86-64-v3`, reachable-function tree-shaking, and `restrict` pointer hoisting).
2. Prefer indexed `while i < n` / `while i <= n` loops over `List<T>` with invariant bounds and positive strides (`i += 1` or `i += step`) so Noor's bounds-check eliminator hoists checks outside the loop.
3. Pre-allocate lists with `List<T>.with_capacity(n)` when final size is known, and use `StrView` / `StrSlice` instead of allocating substrings in parsing hot loops.
4. Set `NOOR_CPU=generic` when building portable release binaries for older x86-64 CPUs without AVX2.
