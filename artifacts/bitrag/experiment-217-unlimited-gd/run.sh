#!/usr/bin/env bash
# E217: 無制限離散勾配降下 (large sample, first-improvement, multi-restart)
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/unlimited.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E217-OUT-START unlimited-gd ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
for SEED in 0xDEADBEEFC0FFEE 0xCAFEBABE12345678 0xA5A5A5A5A5A5A5A5; do
  echo "############# RUN seed=$SEED #############" | tee -a "$OUT"
  ./target/release/e217-unlimited $SEED 2>&1 | tee -a "$OUT"
  echo "" | tee -a "$OUT"
done

echo "=== E217-OUT-END ===" | tee -a "$OUT"
