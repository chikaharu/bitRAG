#!/usr/bin/env bash
# E206b: 単一バイナリ呼び出しで 3 コーパス × NDOC ({8,16,24,32}) +
# Stage A/B/C(E183/E180) + popcount=50 greedy prune + Stage B FP 削減
# + ablation × ノイズ density sweep を一括実行。
set -euo pipefail
cd "$(dirname "$0")"

# 公理 A0: f32/f64 完全不使用 (コメント行除外)
if grep -vE '^\s*//' src/main.rs | grep -nE '\bf32\b|\bf64\b|as f32|as f64'; then
  echo "FAIL: float type detected in src/main.rs (non-comment line)" >&2
  exit 2
fi

cargo build --release

mkdir -p results
OUT=results/result.txt
unset BITRAG_CORPUS
./target/release/experiment-206-sign2-multiplane-bitrag | tee "$OUT"

echo "" | tee -a "$OUT"
echo "OK: results/{result,sign2_multiplane,stage_b_fp_reduction,stage_b_fp_reduction_noisy,prune_popcount50,prune_popcount_sweep,ablation_noise_sweep}.txt" | tee -a "$OUT"
