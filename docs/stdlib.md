# Noor Standard Library Reference (`std/`)

Noor's standard library modules are written in Noor and bundled into the compiler binary (with `--stdlib <dir>` and `NOOR_STDLIB` overrides for local development).

---

## `import "std/net";`

POSIX TCP networking primitives (Linux `AF_INET` / `SOCK_STREAM`).

### `TcpListener`
- `TcpListener.bind(in host: String, port: Int) Result<TcpListener, String>`
  - Binds an IPv4 TCP socket (`"127.0.0.1"`, `"0.0.0.0"`, etc.). Passing `port: 0` requests an ephemeral OS port.
- `listener.local_port(in self) Result<Int, String>`
  - Returns the bound TCP port via `getsockname`.
- `listener.accept(in self) Result<TcpStream, String>`
  - Blocks until a client connects and returns the accepted `TcpStream`.
- `listener.close(mut self)`
  - Closes the underlying socket descriptor.

### `TcpStream`
- `TcpStream.connect(in host: String, port: Int) Result<TcpStream, String>`
  - Connects to an IPv4 TCP endpoint.
- `stream.read_bytes(in self, max_bytes: Int) Result<String, String>`
  - Reads up to `max_bytes` bytes (returning an empty `String` on EOF).
- `stream.write_all(in self, in data: String) Result<Int, String>`
  - Writes the full `String` buffer (`MSG_NOSIGNAL`) and returns bytes written.
- `stream.close(mut self)`
  - Closes the stream socket descriptor.

---

## `import "std/http";`

HTTP/1.1 server built on `std/net`.

### `Header`
- Fields: `name: String`, `value: String`

### `Request`
- Fields: `method: String`, `target: String`, `path: String`, `query: String`, `version: String`, `headers: List<Header>`, `body: String`
- `req.header(in self, in name: String) Option<String>` *(case-insensitive)*
- `req.has_header(in self, in name: String) Bool`

### `Response`
- Fields: `status: Int`, `content_type: String`, `headers: List<Header>`, `body: String`
- `Response.new(status: Int, in content_type: String, in body: String) Response`
- `Response.text(status: Int, in body: String) Response`
- `Response.html(status: Int, in body: String) Response`
- `Response.json(status: Int, in body: String) Response`
- `Response.no_content() Response`
- `Response.redirect(status: Int, in location: String) Response`
- `resp.with_header(move self, in name: String, in value: String) Response`

### `Server` & `http.listen`
- `Server.bind(in host: String, port: Int) Result<Server, String>`
- `server.local_port(in self) Result<Int, String>`
- `server.accept_once(in self, handler: fun(in Request) Response) Result<Int, String>`
- `server.serve(in self, handler: fun(in Request) Response) Result<Int, String>`
- `server.close(mut self)`
- `http.listen(in host: String, port: Int, handler: fun(in Request) Response) Result<Int, String>`

---

## `import "std/json";`

Zero-dependency JSON parser and serializer using `Span` slicing.

### `JsonValue` & `JsonField`
- `JsonField` fields: `key: String`, `value: JsonValue`
- `JsonValue` variants: `Null`, `Bool(Bool)`, `Int(Int)`, `Str(String)`, `Array(List<JsonValue>)`, `Object(List<JsonField>)`
- `val.is_null(in self) Bool`
- `val.as_bool(in self) Option<Bool>`
- `val.as_int(in self) Option<Int>`
- `val.as_str(in self) Option<String>`
- `val.has_field(in self, in key: String) Bool`
- `val.with_field(in self, in key: String, f: fun(in JsonValue))`
- `val.with_array(in self, f: fun(in List<JsonValue>))`
- `val.to_string(in self) String`

### Functions
- `json.parse(in input: String) Result<JsonValue, String>`
- `json.stringify(in val: JsonValue) String`

---

## `import "std/path";`

Cross-platform path utilities supporting `/` and `\` separators.

- `path.is_absolute(in p: String) Bool`
- `path.join(in a: String, in b: String) String`
- `path.parent(in p: String) String`
- `path.file_name(in p: String) String`
- `path.extension(in p: String) String`
- `path.stem(in p: String) String`

---

## `import "std/time";`

Cross-platform wall-clock and monotonic timing.

- `time.now_ms() Int` — Unix epoch milliseconds.
- `time.monotonic_ms() Int` — Monotonic clock milliseconds.
- `time.sleep_ms(ms: Int)` — Sleeps the current OS thread for `ms` milliseconds.
- `Instant.now() Instant` / `inst.elapsed_ms(in self) Int` — Monotonic stopwatch.

---

## `import "std/fs";`

Cross-platform filesystem queries and directory/file management.

- `fs.exists(in path: String) Bool`
- `fs.is_file(in path: String) Bool`
- `fs.is_dir(in path: String) Bool`
- `fs.create_dir(in path: String) Result<Bool, String>`
- `fs.remove_file(in path: String) Result<Bool, String>`
- `fs.remove_dir(in path: String) Result<Bool, String>`

---

## `import "std/io";`

Standard input/output helpers for `stdout`, `stderr`, and line-oriented `stdin` reading.

- `io.print(in s: String)` — Writes `s` to `stdout` without a trailing newline.
- `io.eprint(in s: String)` — Writes `s` to `stderr` without a trailing newline.
- `io.eprintln(in s: String)` — Writes `s` followed by `\n` to `stderr`.
- `io.flush()` — Flushes `stdout`.
- `io.flush_err()` — Flushes `stderr`.
- `io.read_line() String?` — Reads a line from `stdin` (stripping trailing `\n` / `\r\n`), returning `None` on EOF.

```noor
import "std/io";

fun main() {
    io.print("Name: ");
    io.flush();
    if let name = io.read_line() {
        println("Hello, " + name);
    } else {
        io.eprintln("no input (EOF)");
    }
}
```
