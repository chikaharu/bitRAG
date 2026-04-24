#!/usr/bin/env bash
# E219: n-gram sweep + logic ops
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p results
OUT=results/ngram.txt
: > "$OUT"
RUSTFLAGS="-C target-cpu=native" cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
echo "" | tee -a "$OUT"
./target/release/e219-ngram 2>&1 | tee -a "$OUT"
echo "=== E219-OUT-END ===" | tee -a "$OUT"
