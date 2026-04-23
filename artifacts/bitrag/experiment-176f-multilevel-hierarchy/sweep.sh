#!/usr/bin/env bash
# E176f: 3 段階層 retrieval (super → cluster → doc) を 3 corpora × NDOC ∈ {16, 20, 32} で評価
set -e
cd "$(dirname "$0")"
SRC=src/main.rs
OUT=results/multilevel_hierarchy.txt
mkdir -p results
: > "$OUT"
echo "=== E176f-OUT-START 3-level cluster-tag hierarchy (super → cluster → doc) ===" | tee -a "$OUT"

run_one() {
  local N=$1; local C=$2
  echo "" | tee -a "$OUT"
  echo "############# (NDOC=${N}, BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$OUT"
  cargo build --release 2>&1 | tail -3 | tee -a "$OUT"
  echo "--- run ---" | tee -a "$OUT"
  # canonical 175c dump が無いため fallback recompute (R=4, T_max=500) を強制
  BITRAG_CORPUS="${C}" BITRAG_RECOMPUTE_BAND=1 ./target/release/experiment-176f-multilevel-hierarchy 2>&1 | tee -a "$OUT"
}

run_one 16 law
run_one 20 rust
run_one 32 mixture

sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"
echo "" | tee -a "$OUT"
echo "=== E176f-OUT-END ===" | tee -a "$OUT"
