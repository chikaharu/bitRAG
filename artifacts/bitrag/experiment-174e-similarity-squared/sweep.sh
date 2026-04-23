#!/usr/bin/env bash
# E174e: 類似度行列 S = A·Aᵀ を sandwich する diffusion retrieval を 3 達成済設定で評価
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/diffusion.txt
: > "$OUT"
echo "=== E174e-OUT-START 類似度行列 sandwich ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-174e-similarity-squared 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E174e-OUT-END ===" | tee -a "$OUT"
