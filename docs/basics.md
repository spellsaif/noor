# Basics & Sized Numerics

---

## Variables: `let` and `mut`

Bindings in Noor are immutable by default with `let`. Use `mut` when a variable needs to be reassigned or mutably borrowed.

```noor
fun main() {
    let max_users = 100;
    mut count = 0;
    count += 1;
    println(max_users);
    println(count);
}
```

> **Note:** Noor uses `mut x = ...;`, not `let mut x = ...;`.

---

## Primitive & Sized Numeric Types

| Type | Width | Description |
| :--- | :--- | :--- |
| `Int` / `Int64` | 64-bit | Default signed integer |
| `Int8`, `Int16`, `Int32` | 8 / 16 / 32-bit | Fixed-width signed integers |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | 8 / 16 / 32 / 64-bit | Fixed-width unsigned integers |
| `Float` / `Float64` | 64-bit | Default IEEE-754 floating point |
| `Float32` | 32-bit | Single-precision floating point |
| `Bool` | 1 byte | `true` or `false` |
| `String` | 24 bytes (SSO) | Owned UTF-8 string |
| `Void` | — | Unit return type (omitted in `fun foo() { ... }`) |

### Contextual Literals & Explicit `as` Casts

Literals adapt to annotated types and are range-checked at compile time. Noor never mixes numeric types implicitly—use `as` for explicit conversions:

```noor
fun main() {
    let port: UInt16 = 8080;
    let offset: Int8 = -128;
    let ratio: Float32 = 0.75;

    let wide: Int64 = port as Int64 + offset as Int64;
    println(wide);
    println(ratio);
}
```

---

## Functions & Control Flow

Functions use `fun`. Parameters default to `in` (immutable borrow).

```noor
fun add(a: Int, b: Int) Int {
    return a + b;
}

fun main() {
    let score = add(10, 25);

    if score >= 30 {
        println("pass");
    } else {
        println("retry");
    }

    // Half-open integer range: 0, 1, 2, 3, 4
    mut sum = 0;
    for i in 0..5 {
        sum += i;
    }
    println(sum); // 10

    // While loop with break / continue
    mut n = 0;
    while n < 5 {
        n += 1;
        if n == 2 {
            continue;
        }
        if n == 4 {
            break;
        }
        println(n);
    }
}
```

---

## Modules & Imports

Split code across `.noor` files or import standard library modules with `import`:

```noor
import "std/fs";
import "std/path";
import "./helpers.noor" as helpers;

fun main() {
    let joined = path.join("src", "main.noor");
    println(joined);
}
```
