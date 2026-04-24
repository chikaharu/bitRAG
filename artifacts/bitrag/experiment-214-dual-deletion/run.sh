#!/usr/bin/env bash
# E214: dual deletion — joint (a, r) selection by IDF gap
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/dual.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E214-OUT-START dual-deletion ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
for SEED in 0xDEADBEEFC0FFEE 0xCAFEBABE12345678 0xA5A5A5A5A5A5A5A5; do
  echo "############# RUN seed=$SEED #############" | tee -a "$OUT"
  ./target/release/e214-dual $SEED 2>&1 | tee -a "$OUT"
  echo "" | tee -a "$OUT"
done

echo "=== E214-OUT-END ===" | tee -a "$OUT"
