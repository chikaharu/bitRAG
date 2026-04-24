#!/usr/bin/env bash
# E213: SIMD + popcount bit score hill climb
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/simd.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E213-OUT-START simd-popcount ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# RUN seed=0xDEADBEEFC0FFEE #############" | tee -a "$OUT"
./target/release/e213-simd 0xDEADBEEFC0FFEE 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E213-OUT-END ===" | tee -a "$OUT"
