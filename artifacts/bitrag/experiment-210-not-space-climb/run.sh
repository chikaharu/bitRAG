#!/usr/bin/env bash
# E210: NOT空間 hill climb (IDF重み付き swap)
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/not_space.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E210-OUT-START not-space-climb ==="
  echo ""
} | tee -a "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# RUN: seed=0xDEADBEEFC0FFEE #############" | tee -a "$OUT"
./target/release/e210-not-space run 0xDEADBEEFC0FFEE 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E210-OUT-END ===" | tee -a "$OUT"
