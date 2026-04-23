#!/usr/bin/env bash
# E175: F2 制約 PoW 風探索 — null(A mod 2) 上の greedy hill-climb で
#       ℤ argmax = g 達成率がベースライン (E174f) からどこまで上がるかを測定
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/simd_merge.txt
mkdir -p results
: > "$OUT"
echo "=== E175c-OUT-START 離散GD + SIMD (パターン辞書) + 並列スレッド + 加法性マージ ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-175c-simd-merge 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E175c-OUT-END ===" | tee -a "$OUT"
