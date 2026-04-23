#!/usr/bin/env bash
# E180: 3 コーパス × 複数 NDOC で F2 単独 recall を測定し、CSV に集約。
#
# NDOC リスト: E177 で観測された非特異点 + 周辺。各コーパスで ≥3 点取れる範囲。
#   law:     8(✓ E174d), 13, 14, 18, 19  (E177)
#   rust:    15, 16 (E177); 8, 12, 20, 24 を追試して 3 点以上を確保
#   mixture: 13, 15, 17, 18 (E177); 20 (E174d)
#
# 各 (corpus, NDOC) で sed-replace + cargo build --release + run。
# 特異な (corpus, NDOC) は SINGULAR180 行を出すが CSV180 は出ない。
#
# scheduler 経由で投入する想定: `qrun bash sweep.sh`

set -euo pipefail
cd "$(dirname "$0")"

mkdir -p results
SRC=src/main.rs
LOG=results/sweep.txt
SUMMARY=results/summary.tsv
REPORT=results/report.txt

NDOCS=(8 12 13 14 15 16 17 18 19 20 24)
CORPORA=(law rust mixture)

: > "$LOG"
: > "$SUMMARY"
echo "=== E180-OUT-START F2 単独 recall × 予測式 sweep ===" | tee -a "$LOG"
echo "対象 NDOC = {${NDOCS[*]}}, 対象 CORPUS = {${CORPORA[*]}}" | tee -a "$LOG"
echo "" | tee -a "$LOG"

# CSV ヘッダ (TSV)
printf "corpus\tNDOC\tchars\tseg_w\tpop_avg\tH1_mb\tH4_mb\trecall1\trecall5\trecall10\tgt10\n" \
  > "$SUMMARY"

for N in "${NDOCS[@]}"; do
  echo "############# NDOC = ${N} #############" | tee -a "$LOG"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  echo "[const] $(grep -E '^const NDOC: usize' $SRC)" | tee -a "$LOG"
  echo "--- cargo build --release ---" | tee -a "$LOG"
  BUILD_RC=0
  BUILD_OUT=$(cargo build --release 2>&1) || BUILD_RC=$?
  echo "$BUILD_OUT" | tail -5 | tee -a "$LOG"
  if [ "$BUILD_RC" -ne 0 ]; then
    echo "[BUILD FAIL] NDOC=${N} rc=${BUILD_RC} — sweep を中断" | tee -a "$LOG"
    exit "$BUILD_RC"
  fi
  echo "[BUILD PASS] NDOC=${N}" | tee -a "$LOG"
  for C in "${CORPORA[@]}"; do
    echo "--- run NDOC=${N} CORPUS=${C} ---" | tee -a "$LOG"
    OUT=$(BITRAG_CORPUS="${C}" ./target/release/experiment-180-f2-recall-formula 2>&1)
    echo "$OUT" | tee -a "$LOG"
    echo "$OUT" | grep -E "^CSV180\b" | sed 's/^CSV180\t//' >> "$SUMMARY.tmp" || true
  done
done

# 重複除去 (各 (corpus, NDOC) ごとに 1 行)
if [ -f "$SUMMARY.tmp" ]; then
  awk -F'\t' '!seen[$1"|"$2]++' "$SUMMARY.tmp" >> "$SUMMARY"
  rm -f "$SUMMARY.tmp"
fi

# default に戻す (NDOC=16)
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"

echo "" | tee -a "$LOG"
echo "=== summary.tsv ===" | tee -a "$LOG"
cat "$SUMMARY" | tee -a "$LOG"

# ── 単指標 R² 計算 (analysis フェーズなので awk で double 利用) ─────
echo "" | tee -a "$LOG"
echo "=== 単回帰 R² (recall@10 を目的変数, awk double 計算) ===" | tee -a "$LOG"

awk -F'\t' '
NR == 1 { next }                # ヘッダ skip
{
  # 列インデックス (1-based, ヘッダなし時)
  # 1=corpus 2=NDOC 3=chars 4=seg_w 5=pop_avg 6=H1_mb 7=H4_mb 8=r1 9=r5 10=r10 11=gt10
  ndoc[NR]=$2+0; chars[NR]=$3+0; segw[NR]=$4+0; pop[NR]=$5+0;
  h1[NR]=$6+0; h4[NR]=$7+0; r10[NR]=$10+0; gt[NR]=$11+0;
  n++
}
END {
  if (n < 2) { print "(< 2 点しかなく R² 不能)"; exit }
  # ターゲット y = recall@10
  metrics["NDOC"]    = "ndoc"
  metrics["chars"]   = "chars"
  metrics["seg_w"]   = "segw"
  metrics["pop_avg"] = "pop"
  metrics["H1_mb"]   = "h1"
  metrics["H4_mb"]   = "h4"

  # y mean
  sy=0; for (i=2; i<=n+1; i++) sy += r10[i]
  ymean = sy / n
  syy=0; for (i=2; i<=n+1; i++) syy += (r10[i]-ymean)^2

  best_name=""; best_r2=-1; best_slope=0; best_intercept=0
  printf "%-10s  %8s  %8s  %8s\n", "metric", "R²", "slope", "intercept"
  for (mname in metrics) {
    sx=0
    for (i=2; i<=n+1; i++) {
      v = (metrics[mname]=="ndoc")? ndoc[i] : \
          (metrics[mname]=="chars")? chars[i] : \
          (metrics[mname]=="segw")? segw[i] : \
          (metrics[mname]=="pop")? pop[i] : \
          (metrics[mname]=="h1")? h1[i] : h4[i]
      sx += v
    }
    xmean = sx / n
    sxx=0; sxy=0
    for (i=2; i<=n+1; i++) {
      v = (metrics[mname]=="ndoc")? ndoc[i] : \
          (metrics[mname]=="chars")? chars[i] : \
          (metrics[mname]=="segw")? segw[i] : \
          (metrics[mname]=="pop")? pop[i] : \
          (metrics[mname]=="h1")? h1[i] : h4[i]
      dx = v - xmean; dy = r10[i] - ymean
      sxx += dx*dx; sxy += dx*dy
    }
    if (sxx == 0 || syy == 0) { r2 = 0; slope = 0; intercept = ymean }
    else {
      slope = sxy / sxx
      intercept = ymean - slope * xmean
      r2 = (sxy*sxy) / (sxx*syy)
    }
    printf "%-10s  %8.4f  %8.4f  %8.4f\n", mname, r2, slope, intercept
    if (r2 > best_r2) { best_r2=r2; best_name=mname; best_slope=slope; best_intercept=intercept }
  }
  printf "\n>>> best single-metric predictor: %s   R²=%.4f   recall10 ≈ %.4f * %s + %.4f\n",
         best_name, best_r2, best_slope, best_name, best_intercept

  # ASCII scatter: x=best metric, y=r10
  # 範囲決定
  xmin=1e18; xmax=-1e18; ymin=1e18; ymax=-1e18
  for (i=2; i<=n+1; i++) {
    v = (metrics[best_name]=="ndoc")? ndoc[i] : \
        (metrics[best_name]=="chars")? chars[i] : \
        (metrics[best_name]=="segw")? segw[i] : \
        (metrics[best_name]=="pop")? pop[i] : \
        (metrics[best_name]=="h1")? h1[i] : h4[i]
    if (v<xmin) xmin=v; if (v>xmax) xmax=v
    y = r10[i]
    if (y<ymin) ymin=y; if (y>ymax) ymax=y
  }
  if (xmax==xmin) xmax=xmin+1
  if (ymax==ymin) ymax=ymin+1
  W=60; H=18
  for (r=0; r<H; r++) for (c=0; c<W; c++) grid[r,c]=" "
  for (i=2; i<=n+1; i++) {
    v = (metrics[best_name]=="ndoc")? ndoc[i] : \
        (metrics[best_name]=="chars")? chars[i] : \
        (metrics[best_name]=="segw")? segw[i] : \
        (metrics[best_name]=="pop")? pop[i] : \
        (metrics[best_name]=="h1")? h1[i] : h4[i]
    cx = int( (v-xmin)/(xmax-xmin) * (W-1) )
    cy = int( (1 - (r10[i]-ymin)/(ymax-ymin)) * (H-1) )
    grid[cy,cx] = "*"
  }
  printf "\n--- ASCII scatter: x=%s ∈ [%.0f, %.0f], y=recall@10 ∈ [%.0f, %.0f] ---\n",
         best_name, xmin, xmax, ymin, ymax
  for (r=0; r<H; r++) {
    line=""
    for (c=0; c<W; c++) line = line grid[r,c]
    printf "|%s|\n", line
  }
  bar=""; for (c=0;c<W;c++) bar = bar "-"
  printf "+%s+\n", bar
}
' "$SUMMARY" | tee -a "$LOG" > "$REPORT"

echo "" | tee -a "$LOG"
echo "=== 二項式 (NDOC × {pop_avg, seg_w} 交互作用込み) 多変量回帰 ===" | tee -a "$LOG"
BINOMIAL_REPORT=results/binomial_fit.txt
if [ -f fit_binomial.awk ]; then
  awk -f fit_binomial.awk "$SUMMARY" | tee -a "$LOG" > "$BINOMIAL_REPORT"
  echo "binomial -> $BINOMIAL_REPORT" | tee -a "$LOG"
else
  echo "[warn] fit_binomial.awk not found, skip multivariate fit" | tee -a "$LOG"
fi

echo "" | tee -a "$LOG"
echo "=== E180-OUT-END ===" | tee -a "$LOG"
echo "report -> $REPORT"
echo "summary -> $SUMMARY"
echo "binomial -> $BINOMIAL_REPORT"
