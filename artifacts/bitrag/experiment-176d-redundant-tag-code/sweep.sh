#!/usr/bin/env bash
# E176d: 冗長タグ符号 (k-of-M) — 3 コーパス × ベースライン+冗長 (M, w) スイープ
set -euo pipefail
cd "$(dirname "$0")"

OUT=results/redundant_tag.txt
mkdir -p results
: > "$OUT"

cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

for C in law rust mixture; do
  echo "" | tee -a "$OUT"
  echo "############# (BITRAG_CORPUS=${C}) #############" | tee -a "$OUT"
  BITRAG_CORPUS="${C}" ./target/release/experiment-176d-redundant-tag-code 2>&1 | tee -a "$OUT"
done

echo "" | tee -a "$OUT"
echo "=== E176d-SWEEP-END ===" | tee -a "$OUT"
