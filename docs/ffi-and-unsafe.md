# Files, C FFI & `unsafe`

---

## RAII Files (`File`)

`File` is a `Send`, `!Copy`, `!TrivialDrop` OS file handle. When a `File` goes out of scope (including on `?` early return), Noor closes it automatically.

```noor
fun read_config(path: String) Result<String, String> {
    mut f = File.open(path, "r")?;
    let contents = f.read_all()?;
    return Ok(contents); // f is closed deterministically here
}
```

---

## Foreign Function Interface (`extern fun` & `Ptr`)

Declare C functions with `extern fun`. Calling `extern fun` or performing raw `Ptr` operations is permitted **only** inside `unsafe { ... }` blocks.

- **Supported ABI types:** `Int` / `Int64`, `CInt`, `CUsize`, `Float` / `Float64`, `Bool`, `Ptr`, `CStr`, `Void`.
- **`Ptr` methods:** `Ptr.null()`, `.is_null()`, `.offset(n)`, `.read_byte()`, `.write_byte(b)`, `.read_int()`, `.write_int(v)`, `.to_string()`, `.to_string_len(len)`.

```noor
extern fun strlen(s: CStr) CUsize;

fun main() {
    let text = "Noor FFI";
    text.with_cstr(fun(cstr_ptr) {
        unsafe {
            let n = strlen(cstr_ptr);
            println(n as Int); // 8
        }
    });
}
```
