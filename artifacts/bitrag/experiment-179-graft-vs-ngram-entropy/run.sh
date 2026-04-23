#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --bins

mkdir -p results
OUT=results/result.txt
: > "$OUT"

echo "=== experiment-179: graft acceptance vs n-gram entropy ===" | tee -a "$OUT"
echo "axiom: A0 (integer/bitwise) for retrieval/mutation; floats only used for"  | tee -a "$OUT"
echo "Shannon entropy / Zipf regression in the auxiliary stats binary." | tee -a "$OUT"
echo "" | tee -a "$OUT"

echo "─── per-corpus E202 V3 re-run (graft enabled, neutral accept) ───" | tee -a "$OUT"
for c in law rust mixture; do
  ./target/release/e179-graft-runner "$c" | tee -a "$OUT"
done

echo "" | tee -a "$OUT"
echo "─── per-corpus 4-gram statistics ───" | tee -a "$OUT"
for c in law rust mixture; do
  ./target/release/e179-ngram-stats "$c" | tee -a "$OUT"
done

echo "" | tee -a "$OUT"
echo "─── join: corpus × (accept_rate / H / alpha / |V_n|) ───" | tee -a "$OUT"

awk -F'\t' '
function getval(s,    p) { p = index(s, "="); return substr(s, p + 1) }
$1 == "CORPUS" {
  c = $2
  for (i = 3; i <= NF; i++) {
    split($i, kv, "=")
    R[c, kv[1]] = kv[2]
  }
  CORP[c] = 1
}
$1 == "STATS" {
  c = $2
  for (i = 3; i <= NF; i++) {
    split($i, kv, "=")
    R[c, kv[1]] = kv[2]
  }
  CORP[c] = 1
}
END {
  printf "%-8s | %10s %10s %10s %10s | %10s %10s %10s %10s %10s\n", \
    "corpus", "V_n", "H_bits", "alpha", "hapax%", \
    "rate_sub%", "rate_ins%", "rate_del%", "rate_grft%", "acc_grft"
  print  "---------+--------------------------------------------+--------------------------------------------------------"
  n = 0
  for (c in CORP) {
    h = R[c, "H_bits_milli"] / 1000.0
    al = R[c, "alpha_milli"] / 1000.0
    hp = R[c, "hapax_frac_ppm"] / 10000.0
    rs = R[c, "rate_sub_ppm"]   / 10000.0
    ri = R[c, "rate_ins_ppm"]   / 10000.0
    rd = R[c, "rate_del_ppm"]   / 10000.0
    rg = R[c, "rate_graft_ppm"] / 10000.0
    ag = R[c, "acc_graft"]
    vn = R[c, "V_n"]
    printf "%-8s | %10d %10.3f %10.3f %10.3f | %10.3f %10.3f %10.3f %10.3f %10s\n", \
      c, vn, h, al, hp, rs, ri, rd, rg, ag
    n++
    H[n] = h; G[n] = rg; A[n] = al; ACG[n] = ag + 0
  }
  print ""
  if (n >= 2) {
    pearson("graft accept rate (%)", "H(g) [bits]", G, H, n)
    pearson("graft accept rate (%)", "Zipf alpha",  G, A, n)
    pearson("graft accepts (count)", "H(g) [bits]", ACG, H, n)
  }
}

function pearson(xn, yn, X, Y, n,    i, sx, sy, sxx, syy, sxy, num, den) {
  sx = 0; sy = 0; sxx = 0; syy = 0; sxy = 0
  for (i = 1; i <= n; i++) {
    sx += X[i]; sy += Y[i]
    sxx += X[i]*X[i]; syy += Y[i]*Y[i]
    sxy += X[i]*Y[i]
  }
  num = n*sxy - sx*sy
  den = sqrt((n*sxx - sx*sx) * (n*syy - sy*sy))
  if (den == 0) { printf "corr(%s, %s) = NaN (zero variance)\n", xn, yn }
  else          { printf "corr(%s, %s) = %+.4f  (n=%d)\n", xn, yn, num/den, n }
}
' "$OUT" | tee -a "$OUT"

echo ""
echo "OK: $OUT"
