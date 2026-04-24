#!/usr/bin/env bash
# E207 + E208 end-to-end:
#   1. E207 from-corpus-dump で 修復後 snippet を dump_e2e/ に書き出す
#   2. 各 repaired_*.rs に対して E208 eval-file で 4 指標を取得
#   3. 集計表を results/end_to_end.txt へ
set -euo pipefail
cd "$(dirname "$0")"

E207_DIR="../experiment-207-rustc-graft-repair"
DUMP_DIR="$E207_DIR/dump_e2e"
OUT="results/end_to_end.txt"
mkdir -p results

N="${N:-12}"
MAX_ITER="${MAX_ITER:-40}"

: > "$OUT"
{
  echo "=== E2E-OUT-START (E207 → E208) ==="
  echo "[config] N=$N MAX_ITER=$MAX_ITER"
  echo ""
  echo "############# STEP 1: E207 from-corpus-dump #############"
} | tee -a "$OUT"

(cd "$E207_DIR" && cargo build --release 2>&1 | tail -3) | tee -a "$OUT"
"$E207_DIR/target/release/e207-rustc-graft" from-corpus-dump "$DUMP_DIR" "$N" "$MAX_ITER" 2>&1 | tee -a "$OUT"

echo "" | tee -a "$OUT"
echo "############# STEP 2: E208 eval-file × $N #############" | tee -a "$OUT"
cargo build --release 2>&1 | tail -3 | tee -a "$OUT"

echo "" | tee -a "$OUT"
printf "  %3s | %4s | %12s | %10s | %9s | %9s | %8s | %s\n" \
  "idx" "stat" "rustc_errors" "max_substr" "min_jacc%" "max_lcs" "ast_coll" "verdict" | tee -a "$OUT"
echo "  ----+------+--------------+------------+-----------+-----------+----------+--------" | tee -a "$OUT"

PASS_RUSTC=0
PASS_NOVEL=0
TOTAL=0
TMP_RAW="$(mktemp)"
for f in "$DUMP_DIR"/repaired_*.rs; do
  [ -f "$f" ] || continue
  IDX=$(basename "$f" | sed 's/repaired_//;s/\.rs$//')
  # rustc errors を E207 index から取得
  POST_ERR=$(awk -v i="$((10#$IDX))" '$1==i { print $3 }' "$DUMP_DIR/index.txt")
  STATUS=$(awk -v i="$((10#$IDX))" '$1==i { print $8 }' "$DUMP_DIR/index.txt")
  if [ "$POST_ERR" = "0" ]; then PASS_RUSTC=$((PASS_RUSTC+1)); fi

  # 空ファイルは novelty 評価不要 (自明解、自動 FAIL novel)
  if [ ! -s "$f" ]; then
    printf "  %3s | %4s | %12s | %10s | %9s | %9s | %8s | %s\n" \
      "$IDX" "$STATUS" "$POST_ERR" "EMPTY" "EMPTY" "EMPTY" "EMPTY" "FAIL(empty)" | tee -a "$OUT"
    TOTAL=$((TOTAL+1))
    continue
  fi

  # E208 eval-file
  RAW=$(./target/release/e208-novelty eval-file "$f" 2>&1 | tail -8)
  echo "$RAW" > "$TMP_RAW"
  # `max_substr=   6  min_jacc%=  0  max_lcs=  53  ast_coll=0` という出力から sed で抽出
  STATS_LINE=$(grep -E "max_substr=" "$TMP_RAW" | head -1)
  MAXSUB=$(echo "$STATS_LINE" | sed -E 's/.*max_substr=\s*([0-9]+).*/\1/')
  MINJ=$(echo "$STATS_LINE"   | sed -E 's/.*min_jacc%=\s*([0-9]+).*/\1/')
  MAXLCS=$(echo "$STATS_LINE" | sed -E 's/.*max_lcs=\s*([0-9]+).*/\1/')
  ASTC=$(echo "$STATS_LINE"   | sed -E 's/.*ast_coll=\s*([0-9]+).*/\1/')
  VERDICT=$(awk -F'= ' '/is_novel/ { print $2 }' "$TMP_RAW" | tail -1)

  printf "  %3s | %4s | %12s | %10s | %9s | %9s | %8s | %s\n" \
    "$IDX" "$STATUS" "$POST_ERR" "${MAXSUB:-?}" "${MINJ:-?}" "${MAXLCS:-?}" "${ASTC:-?}" "${VERDICT:-?}" | tee -a "$OUT"
  if [ "$VERDICT" = "true" ]; then PASS_NOVEL=$((PASS_NOVEL+1)); fi
  TOTAL=$((TOTAL+1))
done
rm -f "$TMP_RAW"

echo "" | tee -a "$OUT"
{
  echo "  --- end-to-end summary ---"
  echo "  total samples : $TOTAL"
  echo "  rustc-pass    : $PASS_RUSTC / $TOTAL"
  echo "  novel-pass    : $PASS_NOVEL / $TOTAL"
  if [ "$TOTAL" -gt 0 ]; then
    echo "  rustc-pass %% : $((PASS_RUSTC * 100 / TOTAL))%"
    echo "  novel-pass %% : $((PASS_NOVEL * 100 / TOTAL))%"
  fi
  echo ""
  echo "=== E2E-OUT-END ==="
} | tee -a "$OUT"
