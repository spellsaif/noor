# Generics & Traits

Noor monomorphizes generic structs, enums, functions, and trait implementations at compile time by default (zero `void*` boxing), and also supports opt-in dynamic dispatch via `dyn Trait` and `Box<dyn Trait>`.

---

## Defining & Implementing Traits

```noor
trait Summary {
    fun summarize(in self) String;

    // Optional default method body
    fun print_summary(in self) {
        println(self.summarize());
    }
}

struct Article {
    title: String,
    author: String,
}

impl Article: Summary {
    fun summarize(in self) String {
        return self.title + " by " + self.author;
    }
}

fun notify<T: Summary>(in item: T) {
    item.print_summary();
}

fun main() {
    let a = Article { title: "Noor Guide", author: "Saif" };
    notify(a);
}
```

---

## Built-In Structural Constraints

Use `+` to combine trait and structural bounds on generic parameters (`<T: Trait1 + Trait2>`):

| Constraint | Meaning |
| :--- | :--- |
| `Send` | Safe to transfer across `spawn_thread`, `scope`, and `Channel<T>` (`Ptr`, `Arena`, `ArenaRef<T>` are `!Send`) |
| `Copy` | Implicitly copyable without moving |
| `TrivialDrop` | Has no custom `drop()` destructor or heap cleanup; allowed inside `Arena` |
| `Eq` | Supports `==` and `!=` |
| `Clone` | Supports explicit `.clone()` |

```noor
fun same<T: Eq>(a: T, b: T) Bool {
    return a == b;
}

fun clone_twice<T: Clone>(in item: T) List<T> {
    mut out: List<T> = [];
    out.push(item.clone());
    out.push(item.clone());
    return move out;
}
```

---

## Dynamic Dispatch (`dyn Trait` & `Box<dyn Trait>`)

When you need runtime polymorphism or heterogeneous collections without giving up deterministic RAII, Noor provides two trait-object forms:

### 1. Stack-Borrowed Trait Objects (`in dyn Trait` / `mut dyn Trait`)

Allowed on function and method parameters with **zero heap allocation**. Concrete types implementing `Trait`—as well as `Box<dyn Trait>` values—coerce automatically at the call site:

```noor
trait Speaker {
    fun speak(in self) String;
    fun boost(mut self, n: Int);
}

fun announce(in s: dyn Speaker) {
    println(s.speak());
}

fun power_up(mut s: dyn Speaker, n: Int) {
    s.boost(n);
}
```

Because `in dyn Trait` / `mut dyn Trait` are non-escaping stack borrows, bare `dyn Trait` cannot be stored in structs, containers, or returned from functions (preserving zero `'a` lifetime annotations).

### 2. Owned Heap Trait Objects (`Box<dyn Trait>`)

Wrap a concrete value with `Box.new(move val)` (when the target type is inferred) or `Box<dyn Trait>.new(move val)` to store heterogeneous implementations in `List<Box<dyn Trait>>`, `Map`, structs, or `Option`/`Result`:

```noor
mut speakers: List<Box<dyn Speaker>> = [];
speakers.push(Box.new(move dog));
speakers.push(Box<dyn Speaker>.new(move bot));

for item in speakers {
    announce(item); // Box<dyn Speaker> coerces to `in dyn Speaker`
}
// Dropping `speakers` invokes each concrete type's vtable `drop_fn` and frees its box.
```

### Object Safety Rules

A trait is object-safe (usable with `dyn Trait`) when every trait method:
- takes `in self` or `mut self` (not `move self`), and
- has no scoped callback (`fun(...)`) parameters.

`Box<dyn Trait>` is `!Copy`, `!TrivialDrop`, and `!Send` by default.
