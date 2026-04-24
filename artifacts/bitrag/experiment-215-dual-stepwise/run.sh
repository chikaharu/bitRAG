#!/usr/bin/env bash
# E215: stepwise rustc-gate + dual deletion (vs indep)
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/dual_step.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E215-OUT-START dual-stepwise ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
for SEED in 0xDEADBEEFC0FFEE 0xCAFEBABE12345678 0xA5A5A5A5A5A5A5A5; do
  echo "############# RUN seed=$SEED #############" | tee -a "$OUT"
  ./target/release/e215-dual-step $SEED 2>&1 | tee -a "$OUT"
  echo "" | tee -a "$OUT"
done

echo "=== E215-OUT-END ===" | tee -a "$OUT"
