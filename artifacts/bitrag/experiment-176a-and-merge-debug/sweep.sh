#!/usr/bin/env bash
# E176a: AND合成 100% 検証 (diagnostic 版 175c clone)
# 3 コーパスで b_and / b_or / b_xor の popcount, q ベクトル, 競合 j を出力
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/and_debug.txt
mkdir -p results
: > "$OUT"
echo "=== E176a-OUT-START AND 合成 100% 検証 (175c clone + diagnostic) ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-176a-and-merge-debug 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E176a-OUT-END ===" | tee -a "$OUT"
