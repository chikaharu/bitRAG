#!/usr/bin/env bash
# E181: 外部ホールドアウト測定 sweep。
# 学習に使った 17 点 (NDOC ∈ {8,12,13,14,15,16,17,18,19,20,24}) では一度も
# 計測されていない NDOC を新規測定し、E180 二項式の汎化を実測ベースで検証する。
#
# 追加候補 NDOC = {10, 11, 21, 22} × {law, rust, mixture}  (= 12 候補)
#   このうち F2 単独 recall が非特異だった点だけが holdout 対象になる。
#
# 仕組み: E180 の Cargo プロジェクトを再利用 (NDOC を sed で書き換え→再 build→3 corpora 実行)。
#         CSV180 行を抽出して results/summary_external.tsv にマージ。

set -euo pipefail
cd "$(dirname "$0")"

E180_DIR=../experiment-180-f2-recall-formula
mkdir -p results
LOG=results/sweep_external.txt
SUMMARY=results/summary_external.tsv
SRC=${E180_DIR}/src/main.rs

NDOCS=(10 11 21 22)
CORPORA=(law rust mixture)

# E180 の元値 (NDOC=16) を保存しておき、interrupt/error/exit のいずれでも復元する。
ORIGINAL_NDOC=$(grep -E '^const NDOC: usize = [0-9]+;' "$SRC" | sed -E 's/.*= ([0-9]+);.*/\1/')
restore_ndoc() {
  if [ -n "${ORIGINAL_NDOC:-}" ]; then
    sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${ORIGINAL_NDOC};/" "$SRC" || true
    echo "[trap] restored const NDOC = ${ORIGINAL_NDOC} in $SRC" | tee -a "$LOG" >&2 || true
  fi
}
trap restore_ndoc EXIT INT TERM HUP

: > "$LOG"
echo "=== E181 外部ホールドアウト測定 sweep ===" | tee -a "$LOG"
echo "外部 NDOC = {${NDOCS[*]}} × CORPUS = {${CORPORA[*]}}  (= 12 候補)" | tee -a "$LOG"
echo "" | tee -a "$LOG"

printf "corpus\tNDOC\tchars\tseg_w\tpop_avg\tH1_mb\tH4_mb\trecall1\trecall5\trecall10\tgt10\n" \
  > "$SUMMARY.tmp"

for N in "${NDOCS[@]}"; do
  echo "############# NDOC = ${N} #############" | tee -a "$LOG"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$LOG"
  echo "--- cargo build --release ---" | tee -a "$LOG"
  ( cd "$E180_DIR" && cargo build --release 2>&1 | tail -3 ) | tee -a "$LOG"
  for C in "${CORPORA[@]}"; do
    echo "--- run NDOC=${N} CORPUS=${C} ---" | tee -a "$LOG"
    OUT=$( cd "$E180_DIR" && BITRAG_CORPUS="${C}" ./target/release/experiment-180-f2-recall-formula 2>&1 )
    echo "$OUT" | grep -E "^(SINGULAR180|CSV180)\b" | tee -a "$LOG"
    echo "$OUT" | grep -E "^CSV180\b" | sed 's/^CSV180\t//' >> "$SUMMARY.tmp" || true
  done
done

# NDOC は trap restore_ndoc で EXIT 時に元値へ戻る (interrupt/error 時も同様)。

# ヘッダ + データ (重複除去)
HEAD=$(head -1 "$SUMMARY.tmp")
tail -n +2 "$SUMMARY.tmp" | awk -F'\t' '!seen[$1"|"$2]++' > "$SUMMARY.body"
{ echo -e "$HEAD"; cat "$SUMMARY.body"; } > "$SUMMARY"
rm -f "$SUMMARY.tmp" "$SUMMARY.body"

echo "" | tee -a "$LOG"
echo "=== summary_external.tsv (= 外部ホールドアウト計測結果) ===" | tee -a "$LOG"
cat "$SUMMARY" | tee -a "$LOG"
echo "" | tee -a "$LOG"
echo "rows: $(($(wc -l < $SUMMARY) - 1))" | tee -a "$LOG"
echo "summary -> $SUMMARY" | tee -a "$LOG"
echo "=== sweep_external done ===" | tee -a "$LOG"
