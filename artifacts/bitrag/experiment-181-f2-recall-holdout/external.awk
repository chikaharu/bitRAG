#!/usr/bin/awk -f
# E181 外部ホールドアウト評価。
# 学習: results/summary.tsv (E180 と同じ 17 (corpus, NDOC) 点)
# 試験: results/summary_external.tsv (E180 で一度も計測されていない NDOC を新規測定した
#        7 点 = law/mixture × NDOC ∈ {10,11,21,22}。rust は全部 F2 特異)
#
# 使い方: awk -f external.awk results/summary.tsv results/summary_external.tsv
#         (FNR で 1 ファイル目=train, 2 ファイル目=test を区別)
#
# 出力:
#   各モデル (M2, M_log, M_ndoc2, M_quad, M_pop, M_segwN, M_logpop, M_popN) について
#     - 17 点 train で fit した係数
#     - 7 点 external test での予測, 残差, holdout R² / RMSE / max|resid|

BEGIN { FS="\t"; OFS="\t" }

# ファイル切り替え + ヘッダ整合チェック (両ファイルとも E180 形式: 11 列, $10=recall10)。
FNR == 1 {
  file_idx++
  if (NF != 11) { printf "[error] %s: 11 列必要 (got %d)\n", FILENAME, NF > "/dev/stderr"; exit 2 }
  if ($1 != "corpus" || $2 != "NDOC" || $4 != "seg_w" || $5 != "pop_avg" || $10 != "recall10") {
    printf "[error] %s: 列名不一致 ($1=%s $2=%s $4=%s $5=%s $10=%s)\n",
           FILENAME, $1, $2, $4, $5, $10 > "/dev/stderr"; exit 2
  }
  next
}
file_idx == 1 {
  ntr++
  tr_corpus[ntr] = $1
  tr_ndoc[ntr]   = $2 + 0
  tr_segw[ntr]   = $4 + 0
  tr_pop[ntr]    = $5 + 0
  tr_r10[ntr]    = $10 + 0
}
file_idx == 2 {
  nte++
  te_corpus[nte] = $1
  te_ndoc[nte]   = $2 + 0
  te_segw[nte]   = $4 + 0
  te_pop[nte]    = $5 + 0
  te_r10[nte]    = $10 + 0
}

# Gauss-Jordan
function solve(P,    k, i, j, piv, factor, m, tmp) {
  m = P
  for (k = 1; k <= m; k++) {
    piv = k
    for (i = k+1; i <= m; i++) {
      if ((A[i,k] < 0 ? -A[i,k] : A[i,k]) > (A[piv,k] < 0 ? -A[piv,k] : A[piv,k])) piv = i
    }
    if (piv != k) {
      for (j = k; j <= m+1; j++) { tmp = A[k,j]; A[k,j] = A[piv,j]; A[piv,j] = tmp }
    }
    if (A[k,k] == 0) return 0
    for (j = m+1; j >= k; j--) A[k,j] /= A[k,k]
    for (i = 1; i <= m; i++) {
      if (i == k) continue
      factor = A[i,k]
      for (j = m+1; j >= k; j--) A[i,j] -= factor * A[k,j]
    }
  }
  return 1
}

function feat_train(model, i, k) {
  if (model == "M2")       { if (k==1) return tr_ndoc[i]; if (k==2) return tr_segw[i] }
  if (model == "M_log")    { if (k==1) return tr_ndoc[i]; if (k==2) return log(tr_segw[i]) }
  if (model == "M_ndoc2")  { if (k==1) return tr_ndoc[i]; if (k==2) return tr_ndoc[i]*tr_ndoc[i]; if (k==3) return tr_segw[i] }
  if (model == "M_quad")   { if (k==1) return tr_ndoc[i]*tr_ndoc[i]; if (k==2) return tr_segw[i] }
  if (model == "M_pop")    { if (k==1) return tr_ndoc[i]; if (k==2) return tr_pop[i] }
  if (model == "M_segwN")  { if (k==1) return tr_ndoc[i]; if (k==2) return tr_segw[i] / tr_ndoc[i] }
  if (model == "M_logpop") { if (k==1) return tr_ndoc[i]; if (k==2) return log(tr_pop[i]) }
  if (model == "M_popN")   { if (k==1) return tr_ndoc[i]; if (k==2) return tr_pop[i] / tr_ndoc[i] }
  return 0
}
function feat_test(model, i, k) {
  if (model == "M2")       { if (k==1) return te_ndoc[i]; if (k==2) return te_segw[i] }
  if (model == "M_log")    { if (k==1) return te_ndoc[i]; if (k==2) return log(te_segw[i]) }
  if (model == "M_ndoc2")  { if (k==1) return te_ndoc[i]; if (k==2) return te_ndoc[i]*te_ndoc[i]; if (k==3) return te_segw[i] }
  if (model == "M_quad")   { if (k==1) return te_ndoc[i]*te_ndoc[i]; if (k==2) return te_segw[i] }
  if (model == "M_pop")    { if (k==1) return te_ndoc[i]; if (k==2) return te_pop[i] }
  if (model == "M_segwN")  { if (k==1) return te_ndoc[i]; if (k==2) return te_segw[i] / te_ndoc[i] }
  if (model == "M_logpop") { if (k==1) return te_ndoc[i]; if (k==2) return log(te_pop[i]) }
  if (model == "M_popN")   { if (k==1) return te_ndoc[i]; if (k==2) return te_pop[i] / te_ndoc[i] }
  return 0
}
function pin(model) {
  if (model == "M_ndoc2") return 3
  return 2
}

function fit_train(model,    p_in, P, k, l, i) {
  p_in = pin(model)
  P = p_in + 1
  for (k = 1; k <= P; k++) for (l = 1; l <= P+1; l++) A[k,l] = 0
  for (i = 1; i <= ntr; i++) {
    z[1] = 1
    for (k = 1; k <= p_in; k++) z[k+1] = feat_train(model, i, k)
    for (k = 1; k <= P; k++) {
      for (l = 1; l <= P; l++) A[k,l] += z[k] * z[l]
      A[k,P+1] += z[k] * tr_r10[i]
    }
  }
  if (!solve(P)) return 0
  for (k = 1; k <= P; k++) B[k] = A[k, P+1]
  return 1
}

function predict_test(model, i,    p_in, k, p) {
  p_in = pin(model)
  p = B[1]
  for (k = 1; k <= p_in; k++) p += B[k+1] * feat_test(model, i, k)
  return p
}

function eval_external(model,    i, sse, sst, ymean, pred, resid, max_a, idx, mp) {
  if (!fit_train(model)) { printf "[%s] singular train fit\n", model; return }
  ymean = 0
  for (i = 1; i <= nte; i++) ymean += te_r10[i]
  ymean /= nte
  sst = 0; sse = 0; max_a = -1
  printf "\n[%s] β = (% .4f", model, B[1]
  for (k = 2; k <= pin(model)+1; k++) printf ",% .4e", B[k]
  printf ")  (trained on %d points)\n", ntr
  printf "  %-7s %4s  %4s  %7s  %7s\n", "corpus", "NDOC", "y", "ŷ", "resid"
  for (i = 1; i <= nte; i++) {
    pred = predict_test(model, i)
    resid = te_r10[i] - pred
    sse  += resid * resid
    sst  += (te_r10[i] - ymean) * (te_r10[i] - ymean)
    if ((resid<0?-resid:resid) > max_a) { max_a = (resid<0?-resid:resid); idx = i; mp = pred }
    printf "  %-7s %4d  %4d  %7.2f  %+7.2f\n", te_corpus[i], te_ndoc[i], te_r10[i], pred, resid
  }
  ho_r2[model]   = (sst>0 ? 1 - sse/sst : 0)
  ho_rmse[model] = sqrt(sse/nte)
  ho_max[model]  = max_a
  printf "  → external R² = %.4f   RMSE = %.3f   max|resid| = %.2f at corpus=%s NDOC=%d (y=%d ŷ=%.2f)\n",
         ho_r2[model], ho_rmse[model], max_a, te_corpus[idx], te_ndoc[idx], te_r10[idx], mp
}

END {
  if (ntr < 5 || nte < 2) { print "[need >=5 train, >=2 test]"; exit 1 }
  printf "E181 外部ホールドアウト評価\n"
  printf "  train = %d pts (E180 同一 17 点)\n", ntr
  printf "  test  = %d pts (新規測定: NDOC ∈ {10,11,21,22}, rust は全 F2 特異で除外)\n\n", nte

  models[1]="M2"; models[2]="M_log"; models[3]="M_ndoc2"; models[4]="M_quad"
  models[5]="M_pop"; models[6]="M_segwN"; models[7]="M_logpop"; models[8]="M_popN"
  nm = 8

  for (mi = 1; mi <= nm; mi++) eval_external(models[mi])

  print ""
  print "===== 外部ホールドアウト サマリ ====="
  printf "%-9s  %10s  %10s  %12s  %s\n", "model", "ext R²", "ext RMSE", "max|resid|", "判定 (R² ≥ 0.9 & max ≤ 10pt)"
  for (mi = 1; mi <= nm; mi++) {
    m = models[mi]
    pass = (ho_r2[m] >= 0.9 && ho_max[m] <= 10) ? "✓ PASS" : "✗ FAIL"
    printf "%-9s  %10.4f  %10.3f  %12.2f  %s\n",
           m, ho_r2[m], ho_rmse[m], ho_max[m], pass
  }

  # 機械可読 TSV
  tsv = "results/external_metrics.tsv"
  printf "model\text_r2\text_rmse\tmax_abs_resid\tn_train\tn_test\n" > tsv
  for (mi = 1; mi <= nm; mi++) {
    m = models[mi]
    printf "%s\t%.4f\t%.3f\t%.2f\t%d\t%d\n", m, ho_r2[m], ho_rmse[m], ho_max[m], ntr, nte >> tsv
  }
  close(tsv)
  printf "\nmachine-readable -> %s\n", tsv
}
