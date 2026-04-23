#!/usr/bin/env bash
# E176b: ハイブリッドモジュール bit 軸 — V'=V+NDOC 拡張行列
# 3 コーパス × NDOC ∈ {8, 16, 20} で組合せ網羅 + ノイズ耐性
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/hybrid_module.txt
mkdir -p results
: > "$OUT"
echo "=== E176b-OUT-START ハイブリッドモジュール bit 軸 ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-176b-hybrid-module-bit 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E176b-OUT-END ===" | tee -a "$OUT"
