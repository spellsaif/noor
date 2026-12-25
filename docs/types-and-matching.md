# Structs, Enums & Pattern Matching

---

## Structs, Methods & Destructors (`drop`)

Structs are value types. Attach methods with `impl Type { ... }`. If a struct manages a resource, define `fun drop(mut self)`—Noor invokes it deterministically on scope exit, early `return`, `?`, and `break`.

```noor
struct Rect {
    width: Int,
    height: Int,
}

impl Rect {
    fun area(in self) Int {
        return self.width * self.height;
    }

    fun scale(mut self, factor: Int) {
        self.width *= factor;
        self.height *= factor;
    }
}

fun main() {
    mut r = Rect { width: 3, height: 4 };
    r.scale(2);
    println(r.area()); // 48
}
```

---

## Enums & Exhaustive `match`

Enums are tagged unions. `match` requires every variant to be handled, and supports `|` OR-patterns, literal ranges, and `if` guards. You can `match` directly on borrowed `in` enum parameters without cloning (moves out of borrowed payloads are rejected at compile time).

```noor
enum Event {
    Quit,
    Click(Int, Int),
    Key(Int),
}

fun handle(in ev: Event) {
    match ev {
        case Event.Quit {
            println("quit");
        }
        case Event.Click(x, y) if x >= 0 && y >= 0 {
            println(x + y);
        }
        case Event.Click(_, _) {
            println("offscreen");
        }
        case Event.Key(27) | Event.Key(113) {
            println("escape or q");
        }
        case Event.Key(code) {
            println(code);
        }
    }
}
```

---

## `Option<T>` (`T?`), `Result<T, E>`, `??`, `if let` & `?`

`Option<T>` (`Some(T)`, `None`) can be written with the `T?` shorthand. `Result<T, E>` (`Ok(T)`, `Err(E)`) models fallible operations.

- **`??` (Null-coalescing):** Unwraps `Some`/`Ok` or evaluates the right-hand fallback lazily (dropping any unused `Err` payload).
- **`if let`:** Pattern-matches `Option`/`Result` cleanly (bare `if let x = expr` matches `Some(x)` / `Ok(x)`).
- **`?` (Error propagation):** Unwraps `Ok`/`Some` or returns `Err`/`None` early after running reverse-order `drop()` cleanup for live locals.

```noor
fun divide(a: Int, b: Int) Result<Int, String> {
    if b == 0 {
        return Err("division by zero");
    }
    return Ok(a / b);
}

fun compute(x: Int?) Result<Int, String> {
    let val = x ?? 10;
    let q = divide(100, val)?;
    return Ok(q + 1);
}

fun main() {
    if let Ok(res) = compute(Some(5)) {
        println(res); // 21
    } else if let Err(e) = compute(Some(0)) {
        println(e);
    }
}
```

---

## Primitive `.to_string()` & Typed JSON

All scalar primitives—`Int`, sized integers (`Int8`/`Int16`/`Int32`, `UInt8`/`UInt16`/`UInt32`/`UInt64`), `Float`, `Float32`, and `Bool`—support `.to_string()`. User `struct` and `enum` types also work directly with compile-time `json.encode(val)` and `json.decode<T>(text)` via `import "std/json";`.

---

## Compile-Time `@derive(...)`

Attach `@derive(Eq, Clone, Debug, Json)` to any `struct` or `enum` to generate standard methods at compile time with zero runtime reflection:

| Derive | Generated Method | Purpose |
| :--- | :--- | :--- |
| `Eq` | `fun eq(in self, in other: T) Bool` | Structural equality across fields or enum variants |
| `Clone` | `fun clone(in self) T` | Deep copy (copying primitives directly, calling `.clone()` otherwise) |
| `Debug` | `fun debug(in self) String` | Human-readable representation |
| `Json` | `fun to_json(in self) String` | JSON serialization without needing `std/json` imported |

```noor
@derive(Eq, Clone, Debug, Json)
struct Point {
    x: Int,
    y: Int,
}

fun main() {
    let p1 = Point { x: 10, y: 20 };
    let p2 = p1.clone();
    assert(p1.eq(p2));
    println(p1.debug());   // Point { x: 10, y: 20 }
    println(p1.to_json()); // {"x":10,"y":20}
}
```

