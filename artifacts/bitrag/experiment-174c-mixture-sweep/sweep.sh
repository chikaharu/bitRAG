#!/usr/bin/env bash
# E174c: Mixture コーパスを NDOC ∈ {4,12,20,24,32} でスイープ
# 各 NDOC ごとに src を sed-replace, build, run
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/sweep.txt
: > "$OUT"
echo "=== E174c-OUT-START Mixture NDOC スイープ ===" | tee -a "$OUT"
echo "対象 NDOC = {4, 12, 20, 24, 32}" | tee -a "$OUT"

for N in 4 12 20 24 32; do
  echo "" | tee -a "$OUT"
  echo "############# NDOC = $N #############" | tee -a "$OUT"
  # sed-replace const NDOC line (line 19 in source)
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  ACTUAL=$(grep -E "^const NDOC: usize" "$SRC")
  echo "[const] $ACTUAL" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  ./target/release/experiment-174c-mixture-sweep 2>&1 | tee -a "$OUT"
done

# restore default
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E174c-OUT-END ===" | tee -a "$OUT"
