# Generics & Traits

Noor monomorphizes generic structs, enums, functions, and trait implementations at compile time—zero `void*` boxing and zero vtables.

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
