#!/usr/bin/env bash
# E178: ℤ gap 分布の測定
#   3 コーパス × 非特異な複数 NDOC で gap の経験分布を取る
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/gap_distribution.txt
mkdir -p results
: > "$OUT"
echo "=== E178-SWEEP-START ℤ gap 分布の測定 ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-178-z-gap-distribution 2>&1 | tee -a "$OUT"
}

# task 指示に従い: 法律 NDOC=8, Rust NDOC=16, Mixture NDOC=20,32
run_one  8 law
run_one 16 rust
run_one 20 mixture
run_one 32 mixture

# default に戻す
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 8;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E178-SWEEP-END ===" | tee -a "$OUT"
