#!/usr/bin/env bash
# E209: 入力 bit hill climb (rustc-pass 目的関数)
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/bit_search.txt
mkdir -p results
: > "$OUT"

{
  echo "=== E209-OUT-START bit-search-optimize ==="
  echo ""
} | tee -a "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# RUN: seed=0xDEADBEEFC0FFEE #############" | tee -a "$OUT"
./target/release/e209-bit-search run 0xDEADBEEFC0FFEE 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E209-OUT-END ===" | tee -a "$OUT"
