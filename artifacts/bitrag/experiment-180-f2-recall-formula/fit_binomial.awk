#!/usr/bin/awk -f
# E180 多変量回帰: recall@10 を NDOC × {pop_avg, seg_w} の二項式で予測する。
#
# 入力: results/summary.tsv (TSV, ヘッダ付き)
# 出力: stdout に各モデルの係数 / R² / 残差を表示
#
# 解法: 正規方程式 (X'X) β = X'y を Gauss-Jordan elimination (倍精度) で解く。
# 集計フェーズのみ f64 を使用 (実験本体の整数性は維持)。

BEGIN { FS = "\t"; OFS = "\t" }

# -------------------- 読み込み --------------------
NR == 1 { next }                        # ヘッダ
{
  n++
  ndoc[n]  = $2 + 0
  segw[n]  = $4 + 0
  pop[n]   = $5 + 0
  r10[n]   = $10 + 0
  corpus[n]= $1
}

# -------------------- ユーティリティ --------------------
function solve(   k, i, j, piv, factor, m, p) {
  # GLOBAL: A[1..p, 1..p+1] (拡大係数行列)
  # GLOBAL: P (パラメータ数)
  m = P
  for (k = 1; k <= m; k++) {
    # 部分ピボット
    piv = k
    for (i = k+1; i <= m; i++) {
      if ((A[i,k] < 0 ? -A[i,k] : A[i,k]) > (A[piv,k] < 0 ? -A[piv,k] : A[piv,k])) piv = i
    }
    if (piv != k) {
      for (j = k; j <= m+1; j++) { tmp = A[k,j]; A[k,j] = A[piv,j]; A[piv,j] = tmp }
    }
    if (A[k,k] == 0) { print "[singular]"; return 0 }
    # 行 k を正規化
    for (j = m+1; j >= k; j--) A[k,j] /= A[k,k]
    # 他の行を消去
    for (i = 1; i <= m; i++) {
      if (i == k) continue
      factor = A[i,k]
      for (j = m+1; j >= k; j--) A[i,j] -= factor * A[k,j]
    }
  }
  return 1
}

function fit(model_name, names, p_in,    i, k, l, ymean, ssr, sst, pred, resid, ss_res, max_abs_resid, idx) {
  # GLOBAL: x[i,k]  (k=1..p_in 特徴; intercept は k=0 扱いで内部追加)
  # 拡大係数行列 A[1..P, 1..P+1] を作る (列 P+1 = 右辺ベクトル)
  P = p_in + 1                          # +1 = intercept
  for (k = 1; k <= P; k++) {
    for (l = 1; l <= P; l++) A[k,l] = 0
    A[k,P+1] = 0
  }
  for (i = 1; i <= n; i++) {
    # 拡張ベクトル z = (1, x1, x2, ...)
    z[1] = 1
    for (k = 1; k <= p_in; k++) z[k+1] = x[i,k]
    for (k = 1; k <= P; k++) {
      for (l = 1; l <= P; l++) A[k,l] += z[k] * z[l]
      A[k,P+1] += z[k] * r10[i]
    }
  }
  if (!solve()) return
  # β は A[1..P, P+1]
  ymean = 0
  for (i = 1; i <= n; i++) ymean += r10[i]
  ymean /= n
  sst = 0
  ss_res = 0
  max_abs_resid = -1
  for (i = 1; i <= n; i++) {
    pred = A[1, P+1]
    for (k = 1; k <= p_in; k++) pred += A[k+1, P+1] * x[i,k]
    resid = r10[i] - pred
    ss_res += resid * resid
    sst    += (r10[i] - ymean) * (r10[i] - ymean)
    pred_arr[i] = pred
    resid_arr[i] = resid
    ar = (resid < 0 ? -resid : resid)
    if (ar > max_abs_resid) { max_abs_resid = ar; idx = i }
  }
  r2 = (sst > 0) ? 1 - ss_res / sst : 0
  # 自由度調整 R²
  df_res = n - P
  df_tot = n - 1
  adj_r2 = (df_res > 0) ? 1 - (ss_res / df_res) / (sst / df_tot) : 0

  printf "\n=== %s ===\n", model_name
  printf "  n=%d, params=%d (intercept + %d feature%s)\n",
         n, P, p_in, (p_in==1 ? "" : "s")
  printf "  intercept = % .6f\n", A[1, P+1]
  for (k = 1; k <= p_in; k++) {
    printf "  β[%s] = % .6e\n", names[k], A[k+1, P+1]
  }
  printf "  SS_res = %.4f, SST = %.4f\n", ss_res, sst
  printf "  R²     = %.4f\n", r2
  printf "  R²_adj = %.4f\n", adj_r2
  printf "  RMSE   = %.3f  (max |resid| = %.2f at i=%d corpus=%s NDOC=%d, y=%d ŷ=%.2f)\n",
         sqrt(ss_res / n), max_abs_resid, idx, corpus[idx], ndoc[idx], r10[idx], pred_arr[idx]

  # 残差表
  printf "  --- per-row residuals ---\n"
  printf "  %-7s %4s  %4s  %7s  %7s\n", "corpus", "NDOC", "y", "ŷ", "resid"
  for (i = 1; i <= n; i++) {
    printf "  %-7s %4d  %4d  %7.2f  %+7.2f\n",
           corpus[i], ndoc[i], r10[i], pred_arr[i], resid_arr[i]
  }

  # キャッシュ
  models_r2[model_name]     = r2
  models_adj_r2[model_name] = adj_r2
  models_b0[model_name]     = A[1, P+1]
  for (k = 1; k <= p_in; k++) {
    models_bk[model_name "|" k] = A[k+1, P+1]
    models_nm[model_name "|" k] = names[k]
  }
  models_pin[model_name]    = p_in
  models_b1[model_name]     = A[2, P+1]
  models_b2[model_name]     = (p_in >= 2) ? A[3, P+1] : 0
  models_rmse[model_name]   = sqrt(ss_res / n)
  models_max[model_name]    = max_abs_resid
  model_order[++n_models]   = model_name
}

# -------------------- メイン --------------------
END {
  if (n < 3) { print "[need >=3 rows]"; exit 1 }

  printf "E180 多変量予測式 fit  (n=%d, target=recall@10)\n", n
  printf "baseline (E180 単指標): recall@10 ≈ -3.887·NDOC + 126.22  (R²=0.867)\n"

  # ---------- M1: NDOC + pop_avg ----------
  delete names; names[1]="NDOC"; names[2]="pop_avg"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=pop[i] }
  fit("M1: NDOC + pop_avg", names, 2)

  # ---------- M2: NDOC + seg_w ----------
  delete names; names[1]="NDOC"; names[2]="seg_w"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=segw[i] }
  fit("M2: NDOC + seg_w", names, 2)

  # ---------- M3: NDOC + NDOC*pop_avg (interaction) ----------
  delete names; names[1]="NDOC"; names[2]="NDOC*pop_avg"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=ndoc[i]*pop[i] }
  fit("M3: NDOC + NDOC*pop_avg", names, 2)

  # ---------- M4: NDOC + NDOC*seg_w (interaction) ----------
  delete names; names[1]="NDOC"; names[2]="NDOC*seg_w"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=ndoc[i]*segw[i] }
  fit("M4: NDOC + NDOC*seg_w", names, 2)

  # ---------- M5: NDOC + pop_avg/NDOC ----------
  delete names; names[1]="NDOC"; names[2]="pop_avg/NDOC"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=pop[i]/ndoc[i] }
  fit("M5: NDOC + pop_avg/NDOC", names, 2)

  # ---------- M6: NDOC + log(pop_avg) ----------
  # 単純な比例関係でなく、フェアに log 項も比較
  delete names; names[1]="NDOC"; names[2]="log(pop_avg)"
  for (i=1; i<=n; i++) { x[i,1]=ndoc[i]; x[i,2]=log(pop[i]) }
  fit("M6: NDOC + log(pop_avg)", names, 2)

  # ---------- ランキング ----------
  printf "\n=========== ランキング (R² 降順) ===========\n"
  printf "%-30s  %8s  %8s\n", "model", "R²", "R²_adj"
  # 単純バブルソート
  for (i = 1; i <= n_models; i++) for (j = i+1; j <= n_models; j++) {
    if (models_r2[model_order[j]] > models_r2[model_order[i]]) {
      tmp = model_order[i]; model_order[i] = model_order[j]; model_order[j] = tmp
    }
  }
  for (i = 1; i <= n_models; i++) {
    nm = model_order[i]
    printf "%-30s  %8.4f  %8.4f\n", nm, models_r2[nm], models_adj_r2[nm]
  }

  # 最良モデルの式を表示
  best = model_order[1]
  printf "\n>>> best model: %s\n", best
  printf "    recall@10 ≈ %+.4f", models_b0[best]
  for (k = 1; k <= models_pin[best]; k++) {
    coef = models_bk[best "|" k]
    nm   = models_nm[best "|" k]
    printf " %+.6e · %s", coef, nm
  }
  printf "\n    R² = %.4f  (baseline 単指標 0.867 との Δ = %+.4f)\n",
         models_r2[best], models_r2[best] - 0.867
  if (models_r2[best] >= 0.93) {
    printf "    ✅ 目安 R² > 0.93 を達成\n"
  } else {
    printf "    ⚠️  目安 R² > 0.93 に未到達\n"
  }

  # 機械可読 TSV (下流再利用用)
  tsv = "results/binomial_models.tsv"
  printf "model\tfeature1\tfeature2\tintercept\tbeta1\tbeta2\tr2\tr2_adj\trmse\tmax_abs_resid\tn\n" > tsv
  for (i = 1; i <= n_models; i++) {
    nm = model_order[i]
    f1 = models_nm[nm "|1"]
    f2 = (models_pin[nm] >= 2) ? models_nm[nm "|2"] : ""
    printf "%s\t%s\t%s\t%.6f\t%.6e\t%.6e\t%.4f\t%.4f\t%.3f\t%.2f\t%d\n",
      nm, f1, f2, models_b0[nm], models_b1[nm], models_b2[nm],
      models_r2[nm], models_adj_r2[nm], models_rmse[nm], models_max[nm], n >> tsv
  }
  close(tsv)
  printf "\nmachine-readable summary -> %s\n", tsv
}
