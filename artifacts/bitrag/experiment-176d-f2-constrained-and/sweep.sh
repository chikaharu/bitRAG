#!/usr/bin/env bash
# E176d: F2 制約付き AND で b_and popcount を絞る (175c+176a clone)
# (a) F2 row-space (= null(A) の補) projection を各 b_r に適用してから AND
# (b) 生 AND と projected AND を popcount=k 制約で greedy 削除し q[g]-max_other を維持
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/f2_constrained_and.txt
mkdir -p results
: > "$OUT"
echo "=== E176d-OUT-START F2 制約付き AND で b_and popcount を絞る ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-176d-f2-constrained-and 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E176d-OUT-END ===" | tee -a "$OUT"
