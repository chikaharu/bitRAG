#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p results
OUT=results/balance.txt
: > "$OUT"
RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
echo "" | tee -a "$OUT"
./target/release/e220-bal 2>&1 | tee -a "$OUT"
echo "=== E220-OUT-END ===" | tee -a "$OUT"
