#!/usr/bin/env bash
# E177: 3 コーパス × NDOC ∈ {13..19} スイープ
#
# 各 NDOC ごとに src/main.rs の "const NDOC: usize = N;" を sed で書き換え,
# cargo build --release を実行し, 3 コーパス (law / rust / mixture) を
# CORPUS 環境変数で切り替えて 1 行サマリを取得する.
#
# 出力:
#   results/sweep.txt        生ログ (build, run の標準出力を逐次追記)
#   results/summary.txt      コーパス × NDOC 一覧表 (✓/✗)
#
# scheduler 経由で投入する想定: `qsub bash sweep.sh`

set -e
cd "$(dirname "$0")"

mkdir -p results
SRC=src/main.rs
LOG=results/sweep.txt
SUMMARY=results/summary.txt

NDOCS=(13 14 15 16 17 18 19)
CORPORA=(law rust mixture)

: > "$LOG"
echo "=== E177-OUT-START NDOC 臨界点スイープ ===" | tee -a "$LOG"
echo "対象 NDOC = {${NDOCS[*]}}, 対象 CORPUS = {${CORPORA[*]}}" | tee -a "$LOG"
echo "" | tee -a "$LOG"

# (corpus, NDOC) -> rank, mark を保持するための一時 TSV
TSV=results/raw.tsv
: > "$TSV"

for N in "${NDOCS[@]}"; do
  echo "############# NDOC = $N #############" | tee -a "$LOG"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  ACTUAL=$(grep -E "^const NDOC: usize" "$SRC")
  echo "[const] $ACTUAL" | tee -a "$LOG"

  echo "--- cargo build --release ---" | tee -a "$LOG"
  if cargo build --release 2>&1 | tail -3 | tee -a "$LOG"; then
    BUILD_OK=yes
  else
    BUILD_OK=no
  fi

  if [ "$BUILD_OK" = "yes" ] && [ -x ./target/release/experiment-177-ndoc-critical ]; then
    echo "[build] NDOC=$N : pass" | tee -a "$LOG"
    for C in "${CORPORA[@]}"; do
      echo "--- run CORPUS=$C NDOC=$N ---" | tee -a "$LOG"
      OUTPUT=$(CORPUS="$C" ./target/release/experiment-177-ndoc-critical 2>&1)
      echo "$OUTPUT" | tee -a "$LOG"
      LINE=$(echo "$OUTPUT" | grep "^E177-LINE" || true)
      if [ -n "$LINE" ]; then
        RANK=$(echo "$LINE" | sed -n 's/.*rank_f2=\([0-9]*\).*/\1/p')
        MARK=$(echo "$LINE" | sed -n 's/.*mark=\([A-Z]*\).*/\1/p')
        printf "%s\t%s\t%s\t%s\n" "$C" "$N" "$RANK" "$MARK" >> "$TSV"
      fi
    done
  else
    echo "[build] NDOC=$N : FAIL — runs skipped" | tee -a "$LOG"
    for C in "${CORPORA[@]}"; do
      printf "%s\t%s\t%s\t%s\n" "$C" "$N" "-" "BUILDFAIL" >> "$TSV"
    done
  fi
  echo "" | tee -a "$LOG"
done

# default (16) に戻す
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"

# ── マトリクス出力 ───────────────────────────────────────────────
{
  echo "=== E177-SUMMARY コーパス × NDOC マトリクス ==="
  echo "(✓ = AAᵀ mod 2 非特異 [rank=NDOC] / ✗ = 特異 / ! = build fail)"
  echo ""
  printf "%-10s" "corpus\\NDOC"
  for N in "${NDOCS[@]}"; do printf " %4s" "$N"; done
  echo ""
  for C in "${CORPORA[@]}"; do
    printf "%-10s" "$C"
    for N in "${NDOCS[@]}"; do
      MARK=$(awk -v c="$C" -v n="$N" -F'\t' \
        '$1==c && $2==n { print $4 }' "$TSV" | head -1)
      case "$MARK" in
        OK)        SYM="✓ " ;;
        SING)      SYM="✗ " ;;
        BUILDFAIL) SYM="! " ;;
        *)         SYM="? " ;;
      esac
      printf " %4s" "$SYM"
    done
    echo ""
  done
  echo ""
  echo "=== E177-SUMMARY rank マトリクス ==="
  printf "%-10s" "corpus\\NDOC"
  for N in "${NDOCS[@]}"; do printf " %4s" "$N"; done
  echo ""
  for C in "${CORPORA[@]}"; do
    printf "%-10s" "$C"
    for N in "${NDOCS[@]}"; do
      RANK=$(awk -v c="$C" -v n="$N" -F'\t' \
        '$1==c && $2==n { print $3 }' "$TSV" | head -1)
      printf " %4s" "${RANK:-?}"
    done
    echo ""
  done
  echo ""
  echo "=== E177-SUMMARY NDOC* (各コーパスで初めて非特異になった NDOC) ==="
  for C in "${CORPORA[@]}"; do
    NSTAR=$(awk -v c="$C" -F'\t' '$1==c && $4=="OK" { print $2; exit }' "$TSV")
    if [ -n "$NSTAR" ]; then
      echo "  ${C}: NDOC* = ${NSTAR}"
    else
      echo "  ${C}: NDOC* = (このスイープ範囲内では非特異化せず)"
    fi
  done
} | tee "$SUMMARY" | tee -a "$LOG"

echo "" | tee -a "$LOG"
echo "=== E177-OUT-END ===" | tee -a "$LOG"
