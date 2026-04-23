#!/usr/bin/env bash
# E206: 3 コーパス × NDOC sweep ({8,16,24,32}) を実行
set -euo pipefail
cd "$(dirname "$0")"

# 浮動小数型の混入チェック (行頭コメント // は除外)
if grep -vE '^\s*//' src/main.rs | grep -nE '\bf32\b|\bf64\b|as f32|as f64'; then
  echo "FAIL: float type detected in src/main.rs (non-comment line)" >&2
  exit 2
fi

cargo build --release

mkdir -p results
OUT=results/result.txt
: > "$OUT"

for c in law rust mixture; do
  echo "" | tee -a "$OUT"
  echo "############# BITRAG_CORPUS=${c} #############" | tee -a "$OUT"
  BITRAG_CORPUS="${c}" ./target/release/experiment-206-sign2-multiplane-bitrag \
    | tee -a "$OUT"
done

echo "" | tee -a "$OUT"
echo "OK: results/result.txt" | tee -a "$OUT"
