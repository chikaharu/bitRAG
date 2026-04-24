#!/usr/bin/env bash
# E211: popcount sweep (NOT空間 IDF-swap × 複数 K 値)
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/sweep.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E211-OUT-START popcount-sweep ==="
  echo ""
} | tee -a "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# SWEEP seed=0xDEADBEEFC0FFEE #############" | tee -a "$OUT"
./target/release/e211-popcount-sweep 0xDEADBEEFC0FFEE 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E211-OUT-END ===" | tee -a "$OUT"
