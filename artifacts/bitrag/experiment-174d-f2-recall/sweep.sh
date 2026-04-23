#!/usr/bin/env bash
# E174d: 3 コーパス達成済 (NDOC, corpus) で F2 単独 recall@k 実測
# (Law @ NDOC=8) (Rust @ NDOC=16) (Mixture @ NDOC=20)
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/recall.txt
: > "$OUT"
echo "=== E174d-OUT-START F2 単独 逆引き recall ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-174d-f2-recall 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

# restore default
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E174d-OUT-END ===" | tee -a "$OUT"
