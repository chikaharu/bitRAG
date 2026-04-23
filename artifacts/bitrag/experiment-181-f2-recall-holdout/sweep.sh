#!/usr/bin/env bash
# E181: ホールドアウト検証 sweep.
# E180 と同じ 17 (corpus, NDOC) 点を学習データとして再利用し、
# Leave-One-NDOC-Out / Leave-One-Corpus-Out で予測式の汎化を測る。
#
# 入力:  results/summary.tsv (E180 result.md からコピーした 17 行)
# 出力:  results/holdout.txt          フル人間可読レポート
#        results/holdout_metrics.tsv  機械可読サマリ (model, full/loo/loco R²)

set -euo pipefail
cd "$(dirname "$0")"

mkdir -p results
LOG=results/sweep.txt
: > "$LOG"

echo "=== E181-OUT-START F2 単独 recall 予測式 ホールドアウト検証 ===" | tee -a "$LOG"
echo "summary.tsv rows: $(($(wc -l < results/summary.tsv) - 1))" | tee -a "$LOG"
echo "" | tee -a "$LOG"

echo "[1/2] 内部 CV (LOO + LOCO)" | tee -a "$LOG"
awk -f holdout.awk results/summary.tsv | tee -a "$LOG" > results/holdout.txt
echo "" | tee -a "$LOG"

# 外部ホールドアウト測定が必要な場合は sweep_external.sh を先に走らせる。
if [ ! -f results/summary_external.tsv ]; then
  echo "[2/2] 外部ホールドアウト = 未測定 (sweep_external.sh を先に実行してください)" | tee -a "$LOG"
else
  echo "[2/2] 外部ホールドアウト評価 (新規測定 NDOC を試験データに使用)" | tee -a "$LOG"
  awk -f external.awk results/summary.tsv results/summary_external.tsv \
    | tee -a "$LOG" > results/external.txt
fi

echo "" | tee -a "$LOG"
echo "report (内部 CV) -> results/holdout.txt" | tee -a "$LOG"
echo "tsv    (内部 CV) -> results/holdout_metrics.tsv" | tee -a "$LOG"
echo "report (外部)    -> results/external.txt" | tee -a "$LOG"
echo "tsv    (外部)    -> results/external_metrics.tsv" | tee -a "$LOG"
echo "=== E181-OUT-END ===" | tee -a "$LOG"
