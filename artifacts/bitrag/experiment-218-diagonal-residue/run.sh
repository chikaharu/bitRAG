#!/usr/bin/env bash
# E218: 対角残差検証
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/diag.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E218-OUT-START diagonal-residue ==="
  echo ""
} | tee -a "$OUT"

RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
./target/release/e218-diag 2>&1 | tee -a "$OUT"
echo "" | tee -a "$OUT"

echo "=== E218-OUT-END ===" | tee -a "$OUT"
