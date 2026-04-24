#!/usr/bin/env bash
# E212: K=800 連続0数 (gap) sweep
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/gap_sweep.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E212-OUT-START gap-sweep ==="
  echo ""
} | tee -a "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# SWEEP K=800 seed=0xDEADBEEFC0FFEE #############" | tee -a "$OUT"
./target/release/e212-gap-sweep 0xDEADBEEFC0FFEE 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E212-OUT-END ===" | tee -a "$OUT"
