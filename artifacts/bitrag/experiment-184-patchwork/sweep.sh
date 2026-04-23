#!/usr/bin/env bash
# E184: パンチカード patchwork 演算子と新規性測定
# 3 コーパス × NDOC ∈ {8, 16, 20} で OR/AND/XOR/DIFF の合成カードを評価
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/patchwork.txt
mkdir -p results
: > "$OUT"
echo "=== E184-OUT-START patchwork operators & novelty ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-184-patchwork 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 8;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E184-OUT-END ===" | tee -a "$OUT"
