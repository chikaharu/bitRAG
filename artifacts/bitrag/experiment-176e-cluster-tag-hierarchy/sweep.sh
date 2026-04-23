#!/usr/bin/env bash
# E176e: AND クラスタ ID をタグ bit 化した階層 retrieval
# 3 コーパス × NDOC ∈ {8, 16, 20}
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/cluster_tag_hierarchy.txt
mkdir -p results
: > "$OUT"
echo "=== E176e-OUT-START AND クラスタ ID をタグ bit 化した階層 retrieval ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-176e-cluster-tag-hierarchy 2>&1 | tee -a "$OUT"
}

run_one  8 law
run_one 16 rust
run_one 20 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 8;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E176e-OUT-END ===" | tee -a "$OUT"
