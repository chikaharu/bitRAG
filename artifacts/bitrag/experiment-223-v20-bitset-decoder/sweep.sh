#!/usr/bin/env bash
# E185: bitset → 文字列デコーダ (beam search) を 3 コーパス × NDOC で実行
# - law @ NDOC=8, rust @ NDOC=16, mixture @ NDOC=20
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/decode.txt
mkdir -p results
: > "$OUT"
echo "=== E185-OUT-START bitset→string beam-search decoder ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-185-bitset-decoder 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 12 mixture

# restore default
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 8;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E185-OUT-END ===" | tee -a "$OUT"
