#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.local/zig:$PATH"

OUT_DIR="/tmp/noor_benches"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

NOOR_BIN="$ROOT_DIR/target/release/noor"
if [[ ! -x "$NOOR_BIN" ]]; then
    cargo build --release
fi

CPP_COMPILER=""
if command -v clang++ >/dev/null 2>&1; then
    CPP_COMPILER="clang++"
elif command -v g++ >/dev/null 2>&1; then
    CPP_COMPILER="g++"
fi

HAS_RUST=0; command -v rustc >/dev/null 2>&1 && HAS_RUST=1
HAS_ZIG=0;  command -v zig   >/dev/null 2>&1 && HAS_ZIG=1
HAS_GO=0;   command -v go    >/dev/null 2>&1 && HAS_GO=1

echo "=== Environment ==="
echo "  CPU     : $(lscpu 2>/dev/null | awk -F: '/Model name/ {gsub(/^[ \t]+/, "", $2); print $2; exit}' || uname -m)"
echo "  OS      : $(uname -srm)"
echo "  noor    : $("$NOOR_BIN" --version)"
[[ -n "$CPP_COMPILER" ]] && echo "  C++     : $("$CPP_COMPILER" --version | head -n 1)"
[[ $HAS_RUST -eq 1 ]]    && echo "  rustc   : $(rustc --version)"
[[ $HAS_ZIG -eq 1 ]]     && echo "  zig     : $(zig version)"
[[ $HAS_GO -eq 1 ]]      && echo "  go      : $(go version)"

NOOR_BIN="$NOOR_BIN" CPP_COMPILER="$CPP_COMPILER" HAS_RUST="$HAS_RUST" HAS_ZIG="$HAS_ZIG" HAS_GO="$HAS_GO" OUT_DIR="$OUT_DIR" python3 - <<'PY'
import os, statistics, subprocess, time

OUT_DIR = os.environ["OUT_DIR"]
NOOR_BIN = os.environ["NOOR_BIN"]
CPP = os.environ["CPP_COMPILER"]
HAS_RUST = os.environ["HAS_RUST"] == "1"
HAS_ZIG = os.environ["HAS_ZIG"] == "1"
HAS_GO = os.environ["HAS_GO"] == "1"

WORKLOADS = [
    "01_pool_graph",
    "02_flat_map",
    "03_arena_span",
    "04_channel_pipeline",
    "07_strview_with",
    "08_sieve_primes",
    "09_quicksort",
    "10_nbody",
    "11_dijkstra",
]
NOOR_ONLY = ["05_alloc_churn", "06_json_serde"]
RUNS = 7

LANGS = [("noor", "Noor (--release)")]
if CPP:
    LANGS.append(("cpp", f"C++ ({CPP} -O3)"))
if HAS_RUST:
    LANGS.append(("rust", "Rust (rustc -O)"))
if HAS_ZIG:
    LANGS.append(("zig", "Zig (ReleaseFast)"))
if HAS_GO:
    LANGS.append(("go", "Go"))

def run_timed(cmd):
    t0 = time.perf_counter()
    res = subprocess.run(cmd, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    t1 = time.perf_counter()
    return (t1 - t0) * 1000.0, res.stdout.strip()

def run_with_rss(bin_path):
    t0 = time.perf_counter()
    p = subprocess.Popen([bin_path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, rusage = os.wait4(p.pid, 0)
    t1 = time.perf_counter()
    if status != 0:
        raise RuntimeError(f"{bin_path} exited with status {status}")
    return (t1 - t0) * 1000.0, rusage.ru_maxrss

print("\nBuilding benchmark binaries...")
compile_times = {}
for w in WORKLOADS:
    ct = {}
    ct["noor_dbg"], _ = run_timed([NOOR_BIN, "build", f"benches/noor/{w}.noor", "-o", f"{OUT_DIR}/noor_dbg_{w}"])
    ct["noor_rel"], _ = run_timed([NOOR_BIN, "build", "--release", f"benches/noor/{w}.noor", "-o", f"{OUT_DIR}/noor_{w}"])
    if CPP:
        ct["cpp"], _ = run_timed([CPP, "-O3", "-std=c++17", f"benches/cpp/{w}.cpp", "-lpthread", "-lm", "-o", f"{OUT_DIR}/cpp_{w}"])
    if HAS_RUST:
        ct["rust"], _ = run_timed(["rustc", "-O", f"benches/rust/{w}.rs", "-o", f"{OUT_DIR}/rust_{w}"])
    if HAS_ZIG:
        ct["zig"], _ = run_timed(["zig", "build-exe", "-O", "ReleaseFast", f"benches/zig/{w}.zig", f"-femit-bin={OUT_DIR}/zig_{w}"])
    if HAS_GO:
        ct["go"], _ = run_timed(["go", "build", "-o", f"{OUT_DIR}/go_{w}", f"benches/go/{w}.go"])
    compile_times[w] = ct

for w in NOOR_ONLY:
    run_timed([NOOR_BIN, "build", "--release", f"benches/noor/{w}.noor", "-o", f"{OUT_DIR}/noor_{w}"])

print("Verifying checksum equivalence...")
for w in WORKLOADS:
    _, ref = run_timed([f"{OUT_DIR}/noor_{w}"])
    for key, _ in LANGS[1:]:
        _, got = run_timed([f"{OUT_DIR}/{key}_{w}"])
        if got != ref:
            raise SystemExit(f"MISMATCH on {w} ({key}): expected {ref!r}, got {got!r}")
    print(f"  {w:<20}: OK ({ref.replace(chr(10), ', ')})")

print(f"\n=== Cross-Language Benchmarks (median of {RUNS} runs after 1 warmup, lower is faster) ===")
for w in WORKLOADS:
    print(f"\n[{w}]")
    rows = []
    for key, label in LANGS:
        bin_p = f"{OUT_DIR}/{key}_{w}"
        run_with_rss(bin_p)
        times, rsses = [], []
        for _ in range(RUNS):
            ms, rss = run_with_rss(bin_p)
            times.append(ms)
            rsses.append(rss)
        rows.append((label, statistics.median(times), min(times), max(times), statistics.median(rsses)))
    noor_med = rows[0][1]
    for label, med, lo, hi, rss in rows:
        print(f"  {label:<20} median={med:8.2f} ms  (min={lo:7.2f}, max={hi:7.2f})  vs_noor={med/noor_med:5.2f}x  rss={rss/1024.0:6.2f} MiB")

print(f"\n=== Noor-Only Benchmarks (median of {RUNS} runs, ms) ===")
for w in NOOR_ONLY:
    bin_p = f"{OUT_DIR}/noor_{w}"
    run_with_rss(bin_p)
    times = [run_with_rss(bin_p)[0] for _ in range(RUNS)]
    print(f"  {w:<20} median={statistics.median(times):8.2f} ms  (min={min(times):7.2f}, max={max(times):7.2f})")

print("\n=== Compile Times (ms — lower is faster) ===")
for w in WORKLOADS:
    ct = compile_times[w]
    parts = [f"noor(dbg)={ct['noor_dbg']:6.1f}", f"noor(rel)={ct['noor_rel']:6.1f}"]
    for k in ("cpp", "rust", "zig", "go"):
        if k in ct:
            parts.append(f"{k}={ct[k]:7.1f}")
    print(f"  {w:<20} " + "  ".join(parts))

# Optional allocator sweep (only runs allocators that link cleanly on this host)
print("\n=== Allocator Comparison on Noor (--release, available allocators) ===")
avail_allocs = ["system"]
for alloc in ["jemalloc", "tcmalloc", "mimalloc"]:
    probe = subprocess.run(
        [NOOR_BIN, "build", "--release", "--allocator", alloc, "benches/noor/05_alloc_churn.noor", "-o", f"{OUT_DIR}/probe_{alloc}"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if probe.returncode == 0:
        avail_allocs.append(alloc)

if len(avail_allocs) > 1:
    for w in ["01_pool_graph", "03_arena_span", "05_alloc_churn"]:
        print(f"\n[{w}]")
        for alloc in avail_allocs:
            bin_p = f"{OUT_DIR}/noor_{w}_{alloc}"
            run_timed([NOOR_BIN, "build", "--release", "--allocator", alloc, f"benches/noor/{w}.noor", "-o", bin_p])
            run_with_rss(bin_p)
            times = [run_with_rss(bin_p)[0] for _ in range(RUNS)]
            print(f"  {alloc:<12} median={statistics.median(times):8.2f} ms  (min={min(times):7.2f}, max={max(times):7.2f})")
else:
    print("  (only system allocator installed on this host)")
PY

rm -rf "$OUT_DIR"
