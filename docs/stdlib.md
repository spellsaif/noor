# Noor Standard Library Reference (`std/`)

Noor ships **18 embedded standard library modules** written in Noor and bundled into the compiler binary (override with `--stdlib <dir>` or `NOOR_STDLIB`).

| Module | Purpose |
| :--- | :--- |
| `std/net` | Blocking & async POSIX TCP sockets (`TcpListener`, `TcpStream`, `AsyncTcpListener`, `AsyncTcpStream`) |
| `std/tls` | TLS/HTTPS client streams via dynamically loaded system OpenSSL (`TlsStream`, `is_available`) |
| `std/http` | Blocking & async HTTP/1.1 client & server (`Server`, `AsyncServer`, `Request`, `Response`, `Header`, `Url`, `get`/`post`/`put`/`delete`, `async_get`/`async_post`) |
| `std/json` | Dynamic `JsonValue` parser/serializer + compile-time `json.encode(val)` / `json.decode<T>(text)` |
| `std/csv` | RFC-4180 CSV parser & serializer (`parse`, `parse_records`, `stringify`, `stringify_row`, custom delimiters) |
| `std/string` | `StringBuilder`, case conversion, trimming, searching, replacing, splitting `lines`, padding, and `parse_int` |
| `std/log` | Structured text & JSON logger with `Level` filtering (`Logger`, `Level`) |
| `std/bytes` | Mutable `ByteBuf`, cursor `ByteReader`, endian codecs, hex/base64, CRC32 |
| `std/crypto` | SHA-256, HMAC-SHA256, constant-time equality, OS CSPRNG tokens |
| `std/cli` | Flag, option, integer, and positional CLI argument parser (`Parser`, `Matches`) |
| `std/fs` | Filesystem queries (`exists`, `is_file`, `is_dir`, `create_dir`, `remove_file`, `remove_dir`) |
| `std/path` | Cross-platform path joining, parent, file name, stem, and extension helpers |
| `std/io` | `stdout`/`stderr` printing & flushing, line-oriented `stdin` (`read_line`) |
| `std/env` | Environment variables (`get`, `set`, `remove`, `has`), `cwd`, `set_cwd`, `temp_dir`, `home_dir` |
| `std/process` | Subprocess execution, captured stdout/stderr, exit codes, custom env/cwd (`Command`, `Output`) |
| `std/time` | Wall-clock (`now_ms`), monotonic clock (`monotonic_ms`, `Instant`), thread sleep (`sleep_ms`) |
| `std/math` | Constants (`PI`, `E`, `TAU`), trig, logs, powers, rounding, min/max/clamp |
| `std/rand` | Seeded & OS-entropy PRNG (`Rng`), ranges, booleans, generic `shuffle<T>` |

---

## `import "std/net";`

Blocking and non-blocking TCP networking (`AF_INET` / `SOCK_STREAM`).

- **Blocking**: `TcpListener.bind(host, port)`, `.local_port()`, `.accept()`, `.close()`; `TcpStream.connect(host, port)`, `.read_bytes(max)`, `.write_all(data)`, `.close()`.
- **Async (`task fun`)**: `AsyncTcpListener.bind(host, port)`, `.local_port()`, `.close()`; `AsyncTcpStream.connect(host, port)`, `.close()`; `wait net.async_accept(fd)`, `wait net.async_read(fd, max)`, `wait net.async_write(fd, move data)`.

---

## `import "std/tls";`

TLS client streams using dynamically loaded system OpenSSL (no link-time OpenSSL requirement).

- `tls.is_available() -> Bool`
- `TlsStream.connect(host, port)`, `TlsStream.connect_with_ca(host, port, ca_file)`, `TlsStream.connect_insecure(host, port)`
- `.read_bytes(max)`, `.write_all(data)`, `.close()`

---

## `import "std/http";`

Blocking and async HTTP/1.1 client and server built on `std/net` and `std/tls`.

- **Core Types**:
  - `Request`: `method`, `target`, `path`, `query`, `version`, `headers: List<Header>`, `body`; `.header(name)`, `.has_header(name)`, `.query_params()`.
  - `Response`: `Response.new(status, content_type, body)`, `.text(...)`, `.html(...)`, `.json(...)`, `.no_content()`, `.redirect(status, location)`, `.with_header(name, value)`, `.header(name)`, `.has_header(name)`.
  - URL helpers: `http.parse_url(raw)`, `http.parse_query(raw_query)`, `http.url_encode(s)`, `http.url_decode(s)`.
- **Blocking Server & Client**:
  - `Server.bind(host, port)`, `.local_port()`, `.accept_once(handler)`, `.serve(handler)`, `.close()`, `http.listen(host, port, handler)`.
  - `http.get(url)`, `http.post(url, content_type, body)`, `http.put(...)`, `http.delete(url)`, `http.request(method, url, headers, body)`, `http.request_with_ca(...)` (supports `http://` and `https://`).
- **Async (`task fun`)**:
  - `AsyncServer.bind(host, port)`, `.local_port()`, `.fd()`, `.close()`.
  - `wait http.async_read_request(fd)`, `wait http.async_write_response(fd, move resp)`, `wait http.async_get(url)`, `wait http.async_post(...)`, `wait http.async_put(...)`, `wait http.async_delete(...)`, `wait http.async_request(...)`.

---

## `import "std/json";`

- **Compile-time typed serde**:
  - `json.encode(val) -> String` — encodes structs, enums, `Option<T>`, `List<T>`, primitives, and `String`.
  - `json.decode<T>(in text: String) -> Result<T, String>` — decodes JSON directly into `T` with type validation.
- **Dynamic JSON (`JsonValue`)**:
  - `json.parse(in input: String) -> Result<JsonValue, String>`
  - `json.stringify(in val: JsonValue) -> String`
  - Helpers: `.is_null()`, `.as_bool()`, `.as_int()`, `.as_str()`, `.has_field(k)`, `.with_field(k, cb)`, `.with_array(cb)`.

---

## `import "std/csv";`, `import "std/string";` & `import "std/log";`

- **`std/csv`**: `csv.parse(text)`, `csv.parse_with_delimiter(text, delim)`, `csv.parse_records(text) -> Result<List<Map<String, String>>, String>`, `csv.parse_records_with_delimiter(text, delim)`, `csv.stringify(rows)`, `csv.stringify_with_delimiter(rows, delim)`, `csv.stringify_row(row)`.
- **`std/string`**: `StringBuilder` (`.new()`, `.push_str(s)`, `.push_byte(b)`, `.len()`, `.to_string()`), `to_lower`, `to_upper`, `trim_start`, `trim_end`, `index_of`, `index_of_from`, `last_index_of`, `strip_prefix`, `strip_suffix`, `count`, `replace`, `replace_n`, `join`, `repeat`, `lines`, `pad_left`, `pad_right`, `parse_int`.
- **`std/log`**: `Level` (`Trace`, `Debug`, `Info`, `Warn`, `Error`), `log.parse_level(s)`, `Logger.new(target)`, `Logger.with_level(target, level)`, `Logger.json(target, level)`, `.set_level(level)`, `.trace/debug/info/warn/error(msg)`.

---

## `import "std/bytes";`

Binary buffers, framing, and codecs.

- **`ByteBuf`**: `.new()`, `.repeat(byte, count)`, `.from_string(s)`, `.from_hex(h)`, `.from_base64(b)`, `.len()`, `.is_empty()`, `.get(i)`, `.set(i, b)`, `.push(b)`, `.push_buf(other)`, `.push_str(s)`, `.push_u16_be/le`, `.push_u32_be/le`, `.push_i64_be/le`, `.read_u16_be/le`, `.read_u32_be/le`, `.read_i64_be/le`, `.slice(start, len)`, `.find(needle)`, `.crc32()`, `.to_string()`, `.to_hex()`, `.to_base64()`.
- **`ByteReader`**: `.from_buf(move buf)`, `.position()`, `.remaining()`, `.is_eof()`, `.skip(n)`, `.read_u8()`, `.read_u16_be/le()`, `.read_u32_be/le()`, `.read_i64_be/le()`, `.read_bytes(n)`.
- **Convenience**: `bytes.hex_encode(s)`, `bytes.hex_decode(h)`, `bytes.base64_encode(s)`, `bytes.base64_decode(b)`.

---

## `import "std/crypto";`

- `crypto.sha256(in data: String) -> String` (lowercase hex) / `crypto.sha256_raw(data)`
- `crypto.hmac_sha256(in key: String, in data: String) -> String` / `crypto.hmac_sha256_raw(key, data)`
- `crypto.constant_time_eq(in a: String, in b: String) -> Bool`
- `crypto.verify_hmac_sha256(in key: String, in data: String, in expected_hex: String) -> Bool`
- `crypto.random_token_hex(num_bytes: Int) -> Result<String, String>`

---

## `import "std/cli";`

- **`Parser`**: `Parser.new(name, about)`, `.flag(long, short, help)`, `.option(long, short, default, help)`, `.optional(long, short, help)`, `.required_option(long, short, help)`, `.help_text()`, `.parse()`, `.parse_argv(argv)`.
- **`Matches`**: `.has_flag(name)`, `.get(name)`, `.get_or(name, fallback)`, `.get_all(name)`, `.get_int(name) -> Result<Option<Int>, String>`, `.positional_len()`, `.positional_at(idx)`.

---

## `import "std/fs";` & `import "std/path";`

- **`std/fs`**: `fs.exists(p)`, `fs.is_file(p)`, `fs.is_dir(p)`, `fs.create_dir(p)`, `fs.remove_file(p)`, `fs.remove_dir(p)`. (For reading/writing file contents, use the built-in RAII `File.open(path, mode)` with `.read_all()`, `.read_line()`, `.write_str(s)`, `.flush()`, `.close()`.)
- **`std/path`**: `path.is_absolute(p)`, `path.join(a, b)`, `path.parent(p)`, `path.file_name(p)`, `path.extension(p)`, `path.stem(p)`.

---

## `import "std/io";`, `import "std/env";`, `import "std/process";`

- **`std/io`**: `io.print(s)`, `io.eprint(s)`, `io.eprintln(s)`, `io.flush()`, `io.flush_err()`, `io.read_line() -> Option<String>`.
- **`std/env`**: `env.get(k)`, `env.get_or(k, def)`, `env.has(k)`, `env.set(k, v)`, `env.remove(k)`, `env.cwd()`, `env.set_cwd(dir)`, `env.temp_dir()`, `env.home_dir()`.
- **`std/process`**: `process.Command.new(program)`, `.arg(a)`, `.args(list)`, `.env(k, v)`, `.current_dir(dir)`, `.output() -> Result<Output, String>`, `.status() -> Result<Int, String>`, `process.exit(code)`.

---

## `import "std/time";`, `import "std/math";`, `import "std/rand";`

- **`std/time`**: `time.now_ms()`, `time.monotonic_ms()`, `time.sleep_ms(ms)`, `time.Instant.now()`, `inst.elapsed_ms()`.
- **`std/math`**: `PI`, `E`, `TAU`, `sqrt`, `pow`, `abs`, `floor`, `ceil`, `round`, `sin`, `cos`, `tan`, `log`, `exp`, `min`, `max`, `clamp`.
- **`std/rand`**: `Rng.seed(s)`, `Rng.from_entropy()`, `.next_int()`, `.next_float()`, `.next_bool()`, `.chance(p)`, `.int_range(lo, hi)`, `.int_inclusive(lo, hi)`, `.choose_index(len)`, `rand.shuffle<T>(mut rng, mut items)`.

---

## `import "std/prop";`, `import "std/caps";`, `import "std/sim";`

- **`std/prop`** (Seeded property testing & shrinking):
  - `PropRng.new(seed)`, `.next_int(lo, hi)`, `.next_bool()`, `.next_ascii_string(max_len)`.
  - `for_all(seed, trials, prop)`, `shrink_int(failing, target, prop)`.
  - `Tape.from_seed(seed, len)`, `Tape.from_list(data)`, `.clone()`, `.len()`, `.reset()`, `.next_int(lo, hi)`, `.next_bool()`, `.next_ascii_string(max_len)`.
  - `shrink_tape(failing, prop)` and `check_tape(seed, trials, tape_len, prop) -> Option<Tape>`.
- **`std/caps`** (Deterministic in-memory capability handlers for testing):
  - `MemFs.new()`, `.write_text(path, text)`, `.read_text(path) -> Option<String>`, `.exists(path)`, `.remove(path)`, `.file_count()`.
  - `FixedClock.at(ms)`, `.now_ms()`, `.advance_ms(delta)`, `.sleep_ms(delta)`.
  - `FakeEnv.new()`, `.set(key, val)`, `.get(key) -> Option<String>`, `.remove(key)`.
  - `LoopbackHttp.new()`, `.route(path, body)`, `.get(path) -> Option<String>`, `.route_count()`.
- **`std/sim`** (Deterministic Simulation Testing):
  - `SimWorld.new(seed)`, `.now_ms()`, `.pending()`, `.trace_len()`, `.next_int(lo, hi)`, `.should_fail(percent)`, `.schedule(delay_ms, task_id, tag)`, `.next_event() -> Option<SimEvent>`, `.run_until_idle()`.

