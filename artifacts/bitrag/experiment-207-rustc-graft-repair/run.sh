#!/usr/bin/env bash
# E207: rustc-graft-repair — corpus 由来 fn snippet を rustc 受理可能な形へ修復
set -euo pipefail
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

OUT=results/repair.txt
mkdir -p results
: > "$OUT"

echo "=== E207-OUT-START rustc-graft-repair ===" | tee -a "$OUT"
echo "" | tee -a "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# PHASE-1: self-test #############" | tee -a "$OUT"
./target/release/e207-rustc-graft self-test 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# PHASE-2: from-corpus N=30, max_iter=40 #############" | tee -a "$OUT"
./target/release/e207-rustc-graft from-corpus 30 40 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# PHASE-3: from-corpus N=8, max_iter=100 (deeper) #############" | tee -a "$OUT"
./target/release/e207-rustc-graft from-corpus 8 100 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "=== E207-OUT-END ===" | tee -a "$OUT"
