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

Enums are tagged unions. `match` requires every variant to be handled, and supports `|` OR-patterns, literal ranges, and `if` guards.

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
