#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

OUT_DIR="/tmp/noor_benches"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

NOOR_BIN="$ROOT_DIR/target/release/noor"
if [[ ! -x "$NOOR_BIN" ]]; then
    cargo build --release
fi

echo "Building benchmark binaries..."
WORKLOADS=(01_pool_graph 02_flat_map 03_arena_span 04_channel_pipeline)

for w in "${WORKLOADS[@]}"; do
    "$NOOR_BIN" build --release "benches/noor/$w.noor" >/dev/null
    cp build/out "$OUT_DIR/noor_$w"
    clang++ -O3 -std=c++17 "benches/cpp/$w.cpp" -lpthread -o "$OUT_DIR/cpp_$w"
    rustc -O "benches/rust/$w.rs" -o "$OUT_DIR/rust_$w"
    go build -o "$OUT_DIR/go_$w" "benches/go/$w.go"
done

for alloc in system jemalloc tcmalloc mimalloc; do
    for w in 01_pool_graph 03_arena_span 05_alloc_churn; do
        "$NOOR_BIN" build --release --allocator "$alloc" "benches/noor/$w.noor" >/dev/null
        cp build/out "$OUT_DIR/noor_${w}_${alloc}"
    done
done

echo "Verifying checksum equivalence..."
for w in "${WORKLOADS[@]}"; do
    ref="$("$OUT_DIR/noor_$w")"
    for lang in cpp rust go; do
        got="$("$OUT_DIR/${lang}_$w")"
        if [[ "$got" != "$ref" ]]; then
            echo "MISMATCH on $w ($lang): expected [$ref], got [$got]" >&2
            exit 1
        fi
    done
done
echo "All checksums match!"

python3 - <<'PY'
import statistics
import subprocess
import time

OUT_DIR = "/tmp/noor_benches"
WORKLOADS = ["01_pool_graph", "02_flat_map", "03_arena_span", "04_channel_pipeline"]
LANGS = [("noor", "Noor (-O3)"), ("cpp", "C++ (clang++ -O3)"), ("rust", "Rust (-O)"), ("go", "Go (1.26)")]
RUNS = 5

def bench(bin_path, runs=RUNS):
    # Warmup
    subprocess.run([bin_path], check=True, stdout=subprocess.DEVNULL)
    samples = []
    for _ in range(runs):
        t0 = time.perf_counter()
        subprocess.run([bin_path], check=True, stdout=subprocess.DEVNULL)
        t1 = time.perf_counter()
        samples.append((t1 - t0) * 1000.0)
    return statistics.median(samples), min(samples), max(samples)

print("\n=== Cross-Language Benchmarks (median of 5 runs, ms — lower is faster) ===")
for w in WORKLOADS:
    print(f"\n[{w}]")
    results = []
    for key, label in LANGS:
        med, lo, hi = bench(f"{OUT_DIR}/{key}_{w}")
        results.append((label, med, lo, hi))
    noor_med = results[0][1]
    for label, med, lo, hi in results:
        ratio = med / noor_med
        print(f"  {label:<20} median={med:8.2f} ms  (min={lo:7.2f}, max={hi:7.2f})  vs_noor={ratio:.2f}x")

print("\n=== Allocator Comparison on Noor (-O3, median of 5 runs, ms) ===")
for w in ["01_pool_graph", "03_arena_span", "05_alloc_churn"]:
    print(f"\n[{w}]")
    for alloc in ["system", "jemalloc", "tcmalloc", "mimalloc"]:
        med, lo, hi = bench(f"{OUT_DIR}/noor_{w}_{alloc}")
        print(f"  {alloc:<12} median={med:8.2f} ms  (min={lo:7.2f}, max={hi:7.2f})")
PY

rm -rf "$OUT_DIR"
