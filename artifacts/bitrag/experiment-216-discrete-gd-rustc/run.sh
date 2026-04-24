#!/usr/bin/env bash
# E216: 真の離散勾配降下 (Hamming-1 + popcount自由) on rustc_err
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/disc_gd.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E216-OUT-START discrete-gd-rustc ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
for SEED in 0xDEADBEEFC0FFEE 0xCAFEBABE12345678 0xA5A5A5A5A5A5A5A5; do
  echo "############# RUN seed=$SEED #############" | tee -a "$OUT"
  ./target/release/e216-disc-gd $SEED 2>&1 | tee -a "$OUT"
  echo "" | tee -a "$OUT"
done

echo "=== E216-OUT-END ===" | tee -a "$OUT"
