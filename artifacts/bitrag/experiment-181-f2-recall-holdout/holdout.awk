#!/usr/bin/awk -f
# E181 ホールドアウト検証: E180 の F2 単独 recall@10 予測式が
# 学習に使っていない (corpus, NDOC) でも当たるか検証する。
#
# 入力: results/summary.tsv (TSV ヘッダ付き、E180 と同じ 17 行)
# 出力: stdout に
#       (a) フルフィット (n=17) の係数 / R²
#       (b) Leave-One-NDOC-Out (LOO) ホールドアウト R²
#       (c) Leave-One-Corpus-Out (LOCO) ホールドアウト R²
#       を 4 候補モデル (M2, M_log, M_ndoc2, M_quad) で比較
#
# 解法: 正規方程式 (X'X) β = X'y を Gauss-Jordan elimination で解く。
# 集計フェーズのみ f64 (実験本体の整数性は対象外)。

BEGIN { FS = "\t"; OFS = "\t" }

# ヘッダ整合チェック: 11 列 / 列位置を E180 と固定する。
# 期待: corpus(1) NDOC(2) chars(3) seg_w(4) pop_avg(5) H1_mb(6) H4_mb(7)
#       recall1(8) recall5(9) recall10(10) gt10(11)
NR == 1 {
  if (NF != 11) { printf "[error] %s: 11 列必要 (got %d)\n", FILENAME, NF > "/dev/stderr"; exit 2 }
  if ($1 != "corpus" || $2 != "NDOC" || $4 != "seg_w" || $5 != "pop_avg" || $10 != "recall10") {
    printf "[error] %s: 列名不一致 ($1=%s $2=%s $4=%s $5=%s $10=%s)\n",
           FILENAME, $1, $2, $4, $5, $10 > "/dev/stderr"; exit 2
  }
  next
}
{
  n++
  corpus[n] = $1
  ndoc[n]   = $2 + 0
  segw[n]   = $4 + 0
  pop[n]    = $5 + 0
  r10[n]    = $10 + 0
}

# Gauss-Jordan: A[1..P, 1..P+1] を解いて A[k, P+1] に β を入れる。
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

# 4 モデルの特徴ベクトル (intercept は内部で加算)。
# モデルごとに p_in 個の説明変数値を返す。
function feat(model, i, k,   ldoc) {
  # k=1..p_in
  if (model == "M2") {           # NDOC + seg_w  (E180 ベスト)
    if (k == 1) return ndoc[i]
    if (k == 2) return segw[i]
  } else if (model == "M_log") { # NDOC + log(seg_w)
    if (k == 1) return ndoc[i]
    if (k == 2) return log(segw[i])
  } else if (model == "M_ndoc2") { # NDOC + NDOC^2 + seg_w
    if (k == 1) return ndoc[i]
    if (k == 2) return ndoc[i] * ndoc[i]
    if (k == 3) return segw[i]
  } else if (model == "M_quad") { # NDOC^2 + seg_w  (NDOC を 2 乗のみ)
    if (k == 1) return ndoc[i] * ndoc[i]
    if (k == 2) return segw[i]
  } else if (model == "M_pop") {  # NDOC + pop_avg  (E180 M1)
    if (k == 1) return ndoc[i]
    if (k == 2) return pop[i]
  } else if (model == "M_segwN") { # NDOC + seg_w/NDOC  (per-NDOC 正規化, scale-aware)
    if (k == 1) return ndoc[i]
    if (k == 2) return segw[i] / ndoc[i]
  } else if (model == "M_logpop") { # NDOC + log(pop_avg)  (E180 M6)
    if (k == 1) return ndoc[i]
    if (k == 2) return log(pop[i])
  } else if (model == "M_popN") {   # NDOC + pop_avg/NDOC (E180 M5, scale-aware)
    if (k == 1) return ndoc[i]
    if (k == 2) return pop[i] / ndoc[i]
  }
  return 0
}
function pin(model) {
  if (model == "M2")      return 2
  if (model == "M_log")   return 2
  if (model == "M_ndoc2") return 3
  if (model == "M_quad")  return 2
  if (model == "M_pop")    return 2
  if (model == "M_segwN")  return 2
  if (model == "M_logpop") return 2
  if (model == "M_popN")   return 2
  return 0
}

# train_mask[i] = 1 で i 番点を学習に含める / 0 で除外。
# 戻り値: 学習成功なら 1、特異 (data 不足) なら 0。
# 学習結果は B[1..P] に格納。
function fit_subset(model, train_mask,    p_in, P, k, l, i, ok) {
  p_in = pin(model)
  P = p_in + 1
  for (k = 1; k <= P; k++) {
    for (l = 1; l <= P+1; l++) A[k,l] = 0
  }
  for (i = 1; i <= n; i++) {
    if (!train_mask[i]) continue
    z[1] = 1
    for (k = 1; k <= p_in; k++) z[k+1] = feat(model, i, k)
    for (k = 1; k <= P; k++) {
      for (l = 1; l <= P; l++) A[k,l] += z[k] * z[l]
      A[k,P+1] += z[k] * r10[i]
    }
  }
  ok = solve(P)
  if (!ok) return 0
  for (k = 1; k <= P; k++) B[k] = A[k, P+1]
  return 1
}

function predict(model, i,    p_in, k, p) {
  p_in = pin(model)
  p = B[1]
  for (k = 1; k <= p_in; k++) p += B[k+1] * feat(model, i, k)
  return p
}

# 全点 fit (n=17)、係数と R² を表示し、OUT_B[model, k] にキャッシュ。
function full_fit(model,    i, k, p_in, P, mean, sst, ss, pred, resid, max_a, idx, mname) {
  for (i = 1; i <= n; i++) tm[i] = 1
  if (!fit_subset(model, tm)) { printf "[%s] singular full fit\n", model; return }
  p_in = pin(model)
  P = p_in + 1
  mean = 0
  for (i = 1; i <= n; i++) mean += r10[i]
  mean /= n
  sst = 0; ss = 0; max_a = -1
  for (i = 1; i <= n; i++) {
    pred = predict(model, i)
    resid = r10[i] - pred
    ss   += resid * resid
    sst  += (r10[i] - mean) * (r10[i] - mean)
    if ((resid<0?-resid:resid) > max_a) { max_a = (resid<0?-resid:resid); idx = i }
  }
  printf "[%s] full fit (n=%d, params=%d)\n", model, n, P
  printf "  intercept = % .6f\n", B[1]
  for (k = 1; k <= p_in; k++) {
    printf "  β[%d]      = % .6e\n", k, B[k+1]
  }
  printf "  R²        = %.4f   RMSE = %.3f   max|resid| = %.2f at i=%d (corpus=%s NDOC=%d)\n",
         (sst>0?1-ss/sst:0), sqrt(ss/n), max_a, idx, corpus[idx], ndoc[idx]
  full_r2[model] = (sst>0?1-ss/sst:0)
}

# Leave-One-NDOC-Out (group): NDOC 値 v を持つ全 corpus の点を一括除外して学習し、
# 同じ NDOC=v の点 (1〜3 corpora 分) を予測。NDOC のユニーク値ごとに 1 fit。
function loo(model,    nset, ncs, vi, v, i, j, sse, sst, mean, pred, resid, n_ok, max_a, idx, fail, max_pred, csse, cnk) {
  # NDOC のユニーク値を列挙
  ncs = 0
  for (i = 1; i <= n; i++) {
    if (!(ndoc[i] in seen_v)) { seen_v[ndoc[i]] = 1; nset[++ncs] = ndoc[i] }
  }
  delete seen_v
  mean = 0
  for (i = 1; i <= n; i++) mean += r10[i]
  mean /= n
  sst = 0
  for (i = 1; i <= n; i++) sst += (r10[i] - mean) * (r10[i] - mean)
  sse = 0; n_ok = 0; max_a = -1; fail = 0
  for (vi = 1; vi <= ncs; vi++) {
    v = nset[vi]
    for (j = 1; j <= n; j++) tm[j] = (ndoc[j] == v) ? 0 : 1
    if (!fit_subset(model, tm)) { fail++; continue }
    csse = 0; cnk = 0
    for (i = 1; i <= n; i++) {
      if (ndoc[i] != v) continue
      pred = predict(model, i)
      resid = r10[i] - pred
      sse  += resid * resid
      csse += resid * resid
      cnk++; n_ok++
      if ((resid<0?-resid:resid) > max_a) { max_a = (resid<0?-resid:resid); idx = i; max_pred = pred }
    }
  }
  loo_r2[model] = (sst>0?1 - sse/sst:0)
  loo_rmse[model] = (n_ok>0?sqrt(sse/n_ok):0)
  printf "[%s] LOO (leave-one-NDOC-group-out, %d groups) R²=%.4f  RMSE=%.3f  n_ok=%d  fail=%d  max|resid|=%.2f at corpus=%s NDOC=%d (y=%d ŷ=%.2f)\n",
         model, ncs, loo_r2[model], loo_rmse[model], n_ok, fail, max_a, corpus[idx], ndoc[idx], r10[idx], max_pred
}

# Leave-One-Corpus-Out: コーパス c の点を全部除外して学習し、c の点を予測。
function loco(model,    cset, ncs, ci, c, i, j, k, sse, sst, mean, pred, resid, n_ok, max_a, idx, fail, max_pred) {
  # コーパス集合
  ncs = 0
  for (i = 1; i <= n; i++) {
    if (!(corpus[i] in seen_c)) { seen_c[corpus[i]] = 1; cset[++ncs] = corpus[i] }
  }
  delete seen_c
  mean = 0
  for (i = 1; i <= n; i++) mean += r10[i]
  mean /= n
  sst = 0
  for (i = 1; i <= n; i++) sst += (r10[i] - mean) * (r10[i] - mean)
  sse = 0; n_ok = 0; max_a = -1; fail = 0
  for (ci = 1; ci <= ncs; ci++) {
    c = cset[ci]
    for (j = 1; j <= n; j++) tm[j] = (corpus[j] == c) ? 0 : 1
    if (!fit_subset(model, tm)) {
      fail++
      printf "  [warn] %s: singular when removing corpus=%s\n", model, c
      continue
    }
    # この c の各点を予測
    csse = 0; cnk = 0
    for (i = 1; i <= n; i++) {
      if (corpus[i] != c) continue
      pred = predict(model, i)
      resid = r10[i] - pred
      sse  += resid * resid
      csse += resid * resid
      cnk++
      n_ok++
      if ((resid<0?-resid:resid) > max_a) { max_a = (resid<0?-resid:resid); idx = i; max_pred = pred }
    }
    printf "  [%s] held-out corpus=%-7s  n=%d  RMSE=%.2f  β=(% .3f,% .3f%s)\n",
           model, c, cnk, (cnk>0?sqrt(csse/cnk):0), B[1], B[2],
           (pin(model) >= 3 ? sprintf(",% .3e", B[3]) : "")
  }
  loco_r2[model] = (sst>0?1 - sse/sst:0)
  loco_rmse[model] = (n_ok>0?sqrt(sse/n_ok):0)
  printf "[%s] LOCO (leave-one-corpus-out) R²=%.4f  RMSE=%.3f  n_ok=%d  fail=%d  max|resid|=%.2f at corpus=%s NDOC=%d (y=%d ŷ=%.2f)\n",
         model, loco_r2[model], loco_rmse[model], n_ok, fail, max_a, corpus[idx], ndoc[idx], r10[idx], max_pred
}

END {
  if (n < 5) { print "[need >=5 rows]"; exit 1 }
  printf "E181 ホールドアウト検証 (n=%d, target=recall@10)\n", n
  printf "対象モデル: M2 (NDOC+seg_w), M_log (NDOC+log seg_w), M_ndoc2 (NDOC+NDOC²+seg_w), M_quad (NDOC²+seg_w)\n"
  printf "学習データ: E180 と同じ 17 (corpus,NDOC) ペア (3 corpora × 計 17)\n\n"

  models[1] = "M2"; models[2] = "M_log"; models[3] = "M_ndoc2"; models[4] = "M_quad"
  models[5] = "M_pop"; models[6] = "M_segwN"; models[7] = "M_logpop"; models[8] = "M_popN"
  nm = 8

  print "===== (a) フルフィット (参考: 学習 = 全 17 点) ====="
  for (mi = 1; mi <= nm; mi++) full_fit(models[mi])

  print ""
  print "===== (b) Leave-One-NDOC-Group-Out (1 NDOC 値で全 corpus 一括除外, NDOC ユニーク値ごとに 1 fit) ====="
  for (mi = 1; mi <= nm; mi++) loo(models[mi])

  print ""
  print "===== (c) Leave-One-Corpus-Out (n_test=corpus 全点, 3 fit) ====="
  for (mi = 1; mi <= nm; mi++) loco(models[mi])

  print ""
  print "===== サマリ表 ====="
  printf "%-9s  %8s  %10s  %10s  %10s  %10s\n", "model", "full R²", "LOO R²", "LOO RMSE", "LOCO R²", "LOCO RMSE"
  for (mi = 1; mi <= nm; mi++) {
    m = models[mi]
    printf "%-9s  %8.4f  %10.4f  %10.3f  %10.4f  %10.3f\n",
           m, full_r2[m], loo_r2[m], loo_rmse[m], loco_r2[m], loco_rmse[m]
  }

  # 機械可読 TSV
  tsv = "results/holdout_metrics.tsv"
  printf "model\tfull_r2\tloo_r2\tloo_rmse\tloco_r2\tloco_rmse\n" > tsv
  for (mi = 1; mi <= nm; mi++) {
    m = models[mi]
    printf "%s\t%.4f\t%.4f\t%.3f\t%.4f\t%.3f\n",
      m, full_r2[m], loo_r2[m], loo_rmse[m], loco_r2[m], loco_rmse[m] >> tsv
  }
  close(tsv)
  printf "\nmachine-readable -> %s\n", tsv

  # 判定: ホールドアウト R² >= 0.9 を維持できる候補を列挙。
  print ""
  print "===== 判定 (ホールドアウト R² >= 0.9 が維持されるか) ====="
  for (mi = 1; mi <= nm; mi++) {
    m = models[mi]
    if (loo_r2[m] >= 0.9 && loco_r2[m] >= 0.9) {
      printf "  [PASS] %-9s  LOO=%.4f  LOCO=%.4f  (両方 >= 0.9)\n", m, loo_r2[m], loco_r2[m]
    } else if (loo_r2[m] >= 0.9) {
      printf "  [LOO-PASS, LOCO-FAIL] %-9s  LOO=%.4f  LOCO=%.4f\n", m, loo_r2[m], loco_r2[m]
    } else if (loco_r2[m] >= 0.9) {
      printf "  [LOO-FAIL, LOCO-PASS] %-9s  LOO=%.4f  LOCO=%.4f\n", m, loo_r2[m], loco_r2[m]
    } else {
      printf "  [FAIL] %-9s  LOO=%.4f  LOCO=%.4f  (両方 < 0.9)\n", m, loo_r2[m], loco_r2[m]
    }
  }
}
