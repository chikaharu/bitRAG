#!/usr/bin/env bash
# E179 sweep (Task 14): denser corpus series to verify the H(g) → graft accept
# regression that E179 originally fit on n=3 corpora.
#
# We blend law and rust at p_law ∈ {0,10,...,100}% (Bresenham interleave) and
# rerun the V3 graft hill-climb + 4-gram stats. Output: regression with R² and
# 95% CI on the slope (Student t, df=n-2).
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --bins

mkdir -p results results/cache
OUT=results/sweep.txt
CACHE=results/cache
: > "$OUT"

# Per-corpus cache so the (slow) graft runner can be resumed across multiple
# invocations under tight per-shell timeouts. Delete results/cache to force a
# full re-run.
run_graft() {
  local c="$1"
  local safe="${c//:/_}"
  local f="$CACHE/${safe}.graft"
  if [[ ! -s "$f" ]]; then
    ./target/release/e179-graft-runner "$c" > "$f"
  fi
  cat "$f"
}
run_stats() {
  local c="$1"
  local safe="${c//:/_}"
  local f="$CACHE/${safe}.stats"
  if [[ ! -s "$f" ]]; then
    ./target/release/e179-ngram-stats "$c" > "$f"
  fi
  cat "$f"
}

echo "=== experiment-179 sweep: graft accept vs H(g) on 11 blends + 4 wide-band corpora (n=15) ===" | tee -a "$OUT"
echo "axiom: A0 (integer/bitwise) for retrieval/mutation; OLS regression in awk." | tee -a "$OUT"
echo "" | tee -a "$OUT"

RATIOS="0 10 20 30 40 50 60 70 80 90 100"
# Task 19: 4 wider-band corpora (low-H boilerplate / single_rust, high-H
# random_ascii / shuffled_mix) extend the H sweep beyond the [11.53, 12.95]
# bits band of the law/rust blends. Order does not matter for OLS.
EXTRA="boilerplate single_rust random_ascii shuffled_mix"

echo "─── per-corpus graft runner (V3, neutral-OK, HILL_ITERS=8000) ───" | tee -a "$OUT"
for p in $RATIOS; do run_graft "mix:$p" | tee -a "$OUT"; done
for c in $EXTRA; do  run_graft "$c"      | tee -a "$OUT"; done

echo "" | tee -a "$OUT"
echo "─── per-corpus 4-gram statistics ───" | tee -a "$OUT"
for p in $RATIOS; do run_stats "mix:$p" | tee -a "$OUT"; done
for c in $EXTRA; do  run_stats "$c"      | tee -a "$OUT"; done

echo "" | tee -a "$OUT"
echo "─── join + OLS regression (rate_graft% on H_bits) ───" | tee -a "$OUT"

awk -F'\t' '
function getval(s,    p) { p = index(s, "="); return substr(s, p + 1) }
$1 == "CORPUS" || $1 == "STATS" {
  c = $2
  for (i = 3; i <= NF; i++) {
    split($i, kv, "=")
    R[c, kv[1]] = kv[2]
  }
  CORP[c] = 1
}
END {
  printf "%-10s | %10s %10s %10s | %10s %10s %10s\n", \
    "blend",   "V_n", "H_bits", "alpha", "rate_grft%", "acc_grft", "prop_grft"
  print  "-----------+----------------------------------+-----------------------------------"
  # iterate by H_bits ascending (works for both mix:NN blends and named
  # extra corpora added in Task 19).
  k = 0
  for (c in CORP) { K[++k] = c }
  for (i = 1; i <= k; i++) for (j = i+1; j <= k; j++) {
    hi = R[K[i], "H_bits_milli"] + 0
    hj = R[K[j], "H_bits_milli"] + 0
    if (hi > hj) { tmp=K[i]; K[i]=K[j]; K[j]=tmp }
  }
  n = 0
  for (i = 1; i <= k; i++) {
    c = K[i]
    h  = R[c, "H_bits_milli"] / 1000.0
    al = R[c, "alpha_milli"]  / 1000.0
    rg = R[c, "rate_graft_ppm"] / 10000.0
    ag = R[c, "acc_graft"] + 0
    pg = R[c, "prop_graft"] + 0
    vn = R[c, "V_n"] + 0
    printf "%-10s | %10d %10.3f %10.3f | %10.3f %10d %10d\n", \
      c, vn, h, al, rg, ag, pg
    n++
    H[n]  = h
    G[n]  = rg
    GP[n] = rg / 100.0          # fraction (for ppm slope)
    AC[n] = ag
  }
  print ""
  if (n >= 3) {
    # OLS y = a + b*x for (H, rate_graft%) — task asks rate_graft_ppm on H_bits.
    # We report both the % and the ppm form (to compare with the E179 6.7e4·H − 7.0e5).
    ols("rate_graft% on H_bits", H, G, n)
    # ppm = % * 1e4
    for (i=1;i<=n;i++) Gppm[i] = G[i] * 1e4
    ols("rate_graft_ppm on H_bits", H, Gppm, n)
    ols("acc_graft (count) on H_bits", H, AC, n)
    pearson("rate_graft%", "H_bits", G, H, n)
    pearson("acc_graft",   "H_bits", AC, H, n)
  }
}

function pearson(yn, xn, Y, X, n,    i, sx, sy, sxx, syy, sxy, num, den) {
  sx=0; sy=0; sxx=0; syy=0; sxy=0
  for (i = 1; i <= n; i++) {
    sx += X[i]; sy += Y[i]
    sxx += X[i]*X[i]; syy += Y[i]*Y[i]
    sxy += X[i]*Y[i]
  }
  num = n*sxy - sx*sy
  den = sqrt((n*sxx - sx*sx) * (n*syy - sy*sy))
  if (den == 0) printf "corr(%s, %s) = NaN (zero variance)\n", yn, xn
  else          printf "corr(%s, %s) = %+.4f  (n=%d)\n", yn, xn, num/den, n
}

# OLS regression with R² and 95% CI on slope.
# t critical values for two-sided 95%, df = n-2 (n=3..15)
function tcrit(df) {
  if (df==1) return 12.706; if (df==2) return 4.303; if (df==3) return 3.182
  if (df==4) return 2.776;  if (df==5) return 2.571; if (df==6) return 2.447
  if (df==7) return 2.365;  if (df==8) return 2.306; if (df==9) return 2.262
  if (df==10) return 2.228; if (df==11) return 2.201; if (df==12) return 2.179
  if (df==13) return 2.160; if (df==14) return 2.145; if (df==15) return 2.131
  return 1.96
}
function ols(label, X, Y, n,   i, mx, my, sxx, syy, sxy, slope, icpt, sse, sst, r2, se, t, ci, df) {
  mx = 0; my = 0
  for (i = 1; i <= n; i++) { mx += X[i]; my += Y[i] }
  mx /= n; my /= n
  sxx = 0; syy = 0; sxy = 0
  for (i = 1; i <= n; i++) {
    dx = X[i] - mx; dy = Y[i] - my
    sxx += dx*dx; syy += dy*dy; sxy += dx*dy
  }
  if (sxx == 0) { printf "OLS %s: zero x-variance\n", label; return }
  slope = sxy / sxx
  icpt  = my - slope * mx
  # residual sum of squares
  sse = 0
  for (i = 1; i <= n; i++) {
    yhat = icpt + slope * X[i]
    e = Y[i] - yhat
    sse += e*e
  }
  sst = syy
  r2 = (sst > 0) ? 1 - sse/sst : 0
  df = n - 2
  if (df < 1) { printf "OLS %s: df<1\n", label; return }
  se = sqrt((sse/df) / sxx)
  t = tcrit(df)
  ci = t * se
  printf "OLS %-32s : y = %+.4g + (%+.4g)·x   R²=%.4f   slope SE=%.4g   95%% CI=[%+.4g, %+.4g]   df=%d\n", \
    label, icpt, slope, r2, se, slope - ci, slope + ci, df
}
' "$OUT" | tee -a "$OUT"

echo ""
echo "OK: $OUT"
