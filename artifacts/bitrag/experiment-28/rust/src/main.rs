// 実験No.28: xcorr集中度とハブ度の関係定式化
//
// 仮説: 集中度 = 1 / (1 + ハブ度)
//
// xcorr集中度:
//   concentration(i,j) = xcorr_idf[0] / Σ_{k=-K}^{K} xcorr_idf[k]
//   k=0 ピークが鋭いほど → 集中度 → 1 (完全一致)
//   ピークが広がるほど  → 集中度 → 1/(2K+1) (一様分布)
//
// ハブ度の候補:
//   hub_row(i)   = Σ_j M_doc[i][j]   (行和 = 送出重み合計)
//   hub_col(i)   = Σ_j M_doc[j][i]   (列和 = 受信重み合計)
//   hub_reach(i) = |{j : M_doc[i][j] > θ}|  (到達文書数)
//
// 検証:
//   全ペア(i,j) に対して concentration(i,j) と
//   hub_pair = (hub(i) + hub(j)) / 2 を計算し散布図・R² を出力

use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_idf,
    shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const MAX_K: usize = 5;
const HUB_THRESH: f32 = 0.05;

fn pearson(xs: &[f32], ys: &[f32]) -> f32 {
    let n = xs.len() as f32;
    let mx: f32 = xs.iter().sum::<f32>() / n;
    let my: f32 = ys.iter().sum::<f32>() / n;
    let cov: f32 = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let sx: f32 = xs.iter().map(|x| (x - mx).powi(2)).sum::<f32>().sqrt();
    let sy: f32 = ys.iter().map(|y| (y - my).powi(2)).sum::<f32>().sqrt();
    if sx < 1e-12 || sy < 1e-12 { 0.0 } else { cov / (sx * sy) }
}

/// 回帰残差の RMS
fn rms_residual(xs: &[f32], ys: &[f32]) -> f32 {
    let n = xs.len() as f32;
    let mx: f32 = xs.iter().sum::<f32>() / n;
    let my: f32 = ys.iter().sum::<f32>() / n;
    let cov: f32 = xs.iter().zip(ys.iter()).map(|(x, y)| (x - mx) * (y - my)).sum();
    let sx2: f32 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    if sx2 < 1e-12 { return f32::NAN; }
    let beta = cov / sx2;
    let alpha = my - beta * mx;
    let ss_res: f32 = xs.iter().zip(ys.iter())
        .map(|(x, y)| (y - (alpha + beta * x)).powi(2))
        .sum();
    (ss_res / n).sqrt()
}

/// ASCII散布図 (width×height セル)
fn scatter_ascii(xs: &[f32], ys: &[f32], xlabel: &str, ylabel: &str, width: usize, height: usize) {
    let xmin = xs.iter().cloned().fold(f32::INFINITY, f32::min);
    let xmax = xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let ymin = ys.iter().cloned().fold(f32::INFINITY, f32::min);
    let ymax = ys.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let xrng = (xmax - xmin).max(1e-9);
    let yrng = (ymax - ymin).max(1e-9);

    let mut grid = vec![vec![' '; width]; height];
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let col = ((x - xmin) / xrng * (width  - 1) as f32).round() as usize;
        let row = ((ymax - y)  / yrng * (height - 1) as f32).round() as usize;
        let col = col.min(width - 1);
        let row = row.min(height - 1);
        grid[row][col] = if grid[row][col] == ' ' { '·' } else { '●' };
    }

    println!("  {:.3} ┤", ymax);
    for (r, row) in grid.iter().enumerate() {
        let line: String = row.iter().collect();
        if r == height / 2 {
            println!("  {:5.3} │{}│ {}", ymin + yrng * (1.0 - r as f32 / (height - 1) as f32), line, ylabel);
        } else {
            println!("  {:5.3} │{}│", ymin + yrng * (1.0 - r as f32 / (height - 1) as f32), line);
        }
    }
    println!("  {:.3} ┤", ymin);
    println!("         └{}┘", "─".repeat(width));
    let mid = xmin + xrng / 2.0;
    println!("         {:.2}{}  {:.2}{}  {:.2}  {}", xmin, " ".repeat(width / 3), mid, " ".repeat(width / 3 - 2), xmax, xlabel);
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    println!("=== 実験No.28: xcorr集中度とハブ度の関係定式化 ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64  K={}", n, vocab.terms.len(), vocab.nw, MAX_K);
    println!();
    println!("  仮説: 集中度 = 1 / (1 + ハブ度)");
    println!("  集中度  c(i,j) = xcorr_idf[0] / Σ xcorr_idf[k]    (k=-K..+K)");
    println!("  ハブ度  h(i)   = M_doc 行和 / 列和 / 到達文書数 のいずれか");
    println!();

    let n_pairs = n * (n - 1) / 2;
    println!("  文書数 n={} → ペア数 n(n-1)/2 = {}", n, n_pairs);
    println!();

    // ── (1) M_doc 構築 (行正規化なし → 生の類似度行列) ──────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[1] M_doc 構築 (IDF² Jaccard, 行正規化なし)");
    println!();

    let m_doc = build_mdoc_idf(&doc_bits, &vocab, n);

    // ── (2) ハブ度の計算 ────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[2] ハブ度 3指標の計算");
    println!();

    let hub_row: Vec<f32> = (0..n)
        .map(|i| m_doc[i * n..(i + 1) * n].iter().sum::<f32>() - m_doc[i * n + i])
        .collect();

    let hub_col: Vec<f32> = (0..n)
        .map(|j| (0..n).map(|i| if i != j { m_doc[i * n + j] } else { 0.0 }).sum())
        .collect();

    let hub_reach: Vec<f32> = (0..n)
        .map(|i| {
            (0..n).filter(|&j| j != i && m_doc[i * n + j] > HUB_THRESH).count() as f32
        })
        .collect();

    println!("  文書   行和     列和     到達数(θ={:.2})  冒頭テキスト", HUB_THRESH);
    println!("  ─────────────────────────────────────────────────────────");
    for i in 0..n {
        println!("  {:3}  {:6.3}   {:6.3}   {:3}    {}",
            i, hub_row[i], hub_col[i], hub_reach[i] as usize,
            shorten(texts[i], 30));
    }
    println!();

    // ── (3) 全ペアのxcorr集中度計算 ─────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[3] 全{}ペアのxcorr集中度計算 (K={})", n_pairs, MAX_K);
    println!();

    let mut concentrations: Vec<f32> = Vec::with_capacity(n_pairs);
    let mut pair_hub_row: Vec<f32> = Vec::with_capacity(n_pairs);
    let mut pair_hub_col: Vec<f32> = Vec::with_capacity(n_pairs);
    let mut pair_hub_reach: Vec<f32> = Vec::with_capacity(n_pairs);
    let mut pair_idx: Vec<(usize, usize)> = Vec::with_capacity(n_pairs);

    for i in 0..n {
        for j in (i + 1)..n {
            let xc = doc_bits[i].xcorr_idf(&doc_bits[j], &vocab.idf_sq, MAX_K);
            let peak = xc.iter().find(|(k, _)| *k == 0).map(|(_, v)| *v).unwrap_or(0.0);
            let total: f32 = xc.iter().map(|(_, v)| v).sum();
            let conc = if total < 1e-12 { 0.0 } else { peak / total };

            concentrations.push(conc);
            pair_hub_row.push((hub_row[i] + hub_row[j]) / 2.0);
            pair_hub_col.push((hub_col[i] + hub_col[j]) / 2.0);
            pair_hub_reach.push((hub_reach[i] + hub_reach[j]) / 2.0);
            pair_idx.push((i, j));
        }
    }

    // 集中度の統計
    let c_min = concentrations.iter().cloned().fold(f32::INFINITY, f32::min);
    let c_max = concentrations.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let c_mean: f32 = concentrations.iter().sum::<f32>() / n_pairs as f32;
    println!("  集中度統計:  min={:.4}  max={:.4}  mean={:.4}", c_min, c_max, c_mean);
    println!("  理論下限 1/(2K+1) = {:.4}", 1.0 / (2 * MAX_K + 1) as f32);
    println!();

    // 集中度の分布ヒストグラム
    let n_bins = 10usize;
    let mut hist = vec![0usize; n_bins];
    for &c in &concentrations {
        let bin = ((c - c_min) / (c_max - c_min + 1e-9) * n_bins as f32).floor() as usize;
        hist[bin.min(n_bins - 1)] += 1;
    }
    println!("  集中度分布ヒストグラム:");
    let hist_max = *hist.iter().max().unwrap_or(&1);
    for b in 0..n_bins {
        let lo = c_min + (c_max - c_min) * b as f32 / n_bins as f32;
        let hi = c_min + (c_max - c_min) * (b + 1) as f32 / n_bins as f32;
        let bar: String = "█".repeat(hist[b] * 30 / hist_max.max(1));
        println!("  [{:.3},{:.3}) {:4}  {}", lo, hi, hist[b], bar);
    }
    println!();

    // 上位・下位集中度ペアの例示
    let mut sorted_pairs: Vec<(f32, usize, usize)> = concentrations.iter()
        .enumerate()
        .map(|(idx, &c)| (c, pair_idx[idx].0, pair_idx[idx].1))
        .collect();
    sorted_pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

    println!("  集中度 top-5 (鋭いピーク = 高精度一致):");
    for &(c, i, j) in sorted_pairs.iter().take(5) {
        println!("    c={:.4}  ({:2},{:2})  A:{}  /  B:{}",
            c, i, j, shorten(texts[i], 24), shorten(texts[j], 24));
    }
    println!();
    println!("  集中度 bottom-5 (広いピーク = 語彙拡散):");
    for &(c, i, j) in sorted_pairs.iter().rev().take(5) {
        println!("    c={:.4}  ({:2},{:2})  A:{}  /  B:{}",
            c, i, j, shorten(texts[i], 24), shorten(texts[j], 24));
    }
    println!();

    // ── (4) ハブ度との相関 ────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[4] 集中度 vs ハブ度 3指標の相関係数");
    println!();

    let r_row   = pearson(&pair_hub_row,   &concentrations);
    let r_col   = pearson(&pair_hub_col,   &concentrations);
    let r_reach = pearson(&pair_hub_reach, &concentrations);

    println!("  指標         Pearson r   R²      RMS残差");
    println!("  ─────────────────────────────────────────────");
    println!("  行和(row)    {:+.4}    {:.4}   {:.4}",
        r_row, r_row * r_row, rms_residual(&pair_hub_row, &concentrations));
    println!("  列和(col)    {:+.4}    {:.4}   {:.4}",
        r_col, r_col * r_col, rms_residual(&pair_hub_col, &concentrations));
    println!("  到達数(rch)  {:+.4}    {:.4}   {:.4}",
        r_reach, r_reach * r_reach, rms_residual(&pair_hub_reach, &concentrations));
    println!();

    // 最良指標の選択
    let best_r2 = [r_row * r_row, r_col * r_col, r_reach * r_reach];
    let best_idx = best_r2.iter().enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .map(|(i, _)| i)
        .unwrap_or(0);
    let (best_name, best_hub) = match best_idx {
        0 => ("行和(row)",  &pair_hub_row),
        1 => ("列和(col)",  &pair_hub_col),
        _ => ("到達数",     &pair_hub_reach),
    };
    println!("  → 最良指標: {} (R²={:.4})", best_name, best_r2[best_idx]);
    println!();

    // ── (5) 仮説モデル c = 1/(1+h) の検証 ─────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[5] 仮説モデル  c = 1 / (1 + h)  の検証");
    println!();

    // 全3指標で仮説モデルの残差を計算
    for (hub_name, hub_vals) in [
        ("行和(row)",  &pair_hub_row),
        ("列和(col)",  &pair_hub_col),
        ("到達数",     &pair_hub_reach),
    ] {
        let model_vals: Vec<f32> = hub_vals.iter().map(|&h| 1.0 / (1.0 + h)).collect();
        let r_model = pearson(&model_vals, &concentrations);
        let r2_model = r_model * r_model;
        let rms_model: f32 = {
            let ss: f32 = model_vals.iter().zip(concentrations.iter())
                .map(|(m, c)| (m - c).powi(2))
                .sum();
            (ss / n_pairs as f32).sqrt()
        };
        println!("  ハブ度={:<12}  c vs 1/(1+h): r={:+.4}  R²={:.4}  RMS残差={:.4}",
            hub_name, r_model, r2_model, rms_model);
    }
    println!();

    // 最良指標で詳細分析
    let model_best: Vec<f32> = best_hub.iter().map(|&h| 1.0 / (1.0 + h)).collect();
    let r_model_best = pearson(&model_best, &concentrations);
    let r2_model_best = r_model_best * r_model_best;

    // 残差分布
    let residuals: Vec<f32> = model_best.iter().zip(concentrations.iter())
        .map(|(m, c)| c - m)
        .collect();
    let res_mean: f32 = residuals.iter().sum::<f32>() / n_pairs as f32;
    let res_std: f32 = {
        let v: f32 = residuals.iter().map(|r| (r - res_mean).powi(2)).sum::<f32>() / n_pairs as f32;
        v.sqrt()
    };
    let res_max = residuals.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let res_min = residuals.iter().cloned().fold(f32::INFINITY, f32::min);

    println!("  最良指標({})での仮説検証:", best_name);
    println!("    R² = {:.4}  (1.0 = 完全一致)", r2_model_best);
    println!("    残差: mean={:+.4}  std={:.4}  min={:+.4}  max={:+.4}",
        res_mean, res_std, res_min, res_max);
    println!();

    // 採否判定
    println!("  ── 仮説判定 ──");
    if r2_model_best > 0.5 {
        println!("  ✓ 採択: R²={:.4} > 0.5 → 仮説「集中度 = 1/(1+ハブ度)」は有意",
            r2_model_best);
    } else if r2_model_best > 0.2 {
        println!("  △ 部分採択: R²={:.4} (0.2~0.5) → 傾向はあるが説明力弱い",
            r2_model_best);
    } else {
        println!("  ✗ 棄却: R²={:.4} < 0.2 → 仮説「集中度 = 1/(1+ハブ度)」は不成立",
            r2_model_best);
        println!("    別の関数形 (線形・冪乗・対数) の検討が必要");
    }
    println!();

    // ── (6) 散布図 ────────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[6] 散布図: 集中度 vs ハブ度({})", best_name);
    println!();
    scatter_ascii(best_hub, &concentrations, best_name, "集中度", 50, 16);
    println!();

    // 仮説曲線との比較散布図 (c_actual vs c_model)
    println!("  散布図: 実測集中度 vs モデル予測 c=1/(1+h)");
    println!("  対角線上に点が並ぶほど仮説が成立");
    println!();
    scatter_ascii(&model_best, &concentrations, "モデル予測 1/(1+h)", "実測集中度", 50, 16);
    println!();

    // ── (7) 文書レベル集計 ────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[7] 文書別平均集中度 vs ハブ度 (n={} 点)", n);
    println!();

    let mut doc_conc_sum = vec![0.0f32; n];
    let mut doc_conc_cnt = vec![0usize; n];
    for (idx, &(i, j)) in pair_idx.iter().enumerate() {
        doc_conc_sum[i] += concentrations[idx];
        doc_conc_sum[j] += concentrations[idx];
        doc_conc_cnt[i] += 1;
        doc_conc_cnt[j] += 1;
    }
    let doc_avg_conc: Vec<f32> = (0..n)
        .map(|i| if doc_conc_cnt[i] > 0 { doc_conc_sum[i] / doc_conc_cnt[i] as f32 } else { 0.0 })
        .collect();

    let r_doc_row   = pearson(&hub_row,   &doc_avg_conc);
    let r_doc_col   = pearson(&hub_col,   &doc_avg_conc);
    let r_doc_reach = pearson(&hub_reach, &doc_avg_conc);

    println!("  文書別平均集中度 vs ハブ度 相関:");
    println!("  指標      r         R²");
    println!("  ─────────────────────────────");
    println!("  行和    {:+.4}   {:.4}", r_doc_row,   r_doc_row   * r_doc_row);
    println!("  列和    {:+.4}   {:.4}", r_doc_col,   r_doc_col   * r_doc_col);
    println!("  到達数  {:+.4}   {:.4}", r_doc_reach, r_doc_reach * r_doc_reach);
    println!();

    let doc_hub_best: &Vec<f32> = match best_idx {
        0 => &hub_row,
        1 => &hub_col,
        _ => &hub_reach,
    };

    println!("  文書   平均集中度  ハブ度({})  1/(1+h)  残差     テキスト冒頭",
        best_name);
    println!("  ────────────────────────────────────────────────────────────────");
    let mut doc_rows: Vec<(usize, f32, f32)> = (0..n)
        .map(|i| (i, doc_avg_conc[i], doc_hub_best[i]))
        .collect();
    doc_rows.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    for (i, avg_c, h) in &doc_rows {
        let model_c = 1.0 / (1.0 + h);
        let res = avg_c - model_c;
        println!("  {:3}  {:.4}      {:.4}        {:.4}    {:+.4}  {}",
            i, avg_c, h, model_c, res, shorten(texts[*i], 28));
    }
    println!();

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[まとめ] 数式と考察");
    println!();
    println!("  xcorr集中度:  c(i,j) = xcorr_idf[0] / Σ_{{k=-K}}^{{K}} xcorr_idf[k]");
    println!("  仮説モデル:   c = 1 / (1 + h)   (h: ハブ度)");
    println!();
    println!("  検証結果:");
    println!("    全ペア({})での最良ハブ度 {}: R²={:.4}", n_pairs, best_name, best_r2[best_idx]);
    println!("    仮説モデル c=1/(1+h) のR²={:.4}", r2_model_best);
    println!();
    if r2_model_best > 0.5 {
        println!("  解釈: ハブ文書との xcorr はピークが広い (集中度低)");
        println!("        非ハブ文書同士の xcorr はピークが鋭い (集中度高)");
        println!("        → xcorr ピーク幅がハブ検出の軽量指標として有効");
    } else {
        println!("  解釈: xcorr集中度とハブ度の間に単純な反比例関係は成立しない");
        println!("        xcorr集中度は vocab の分散度に強く依存する可能性がある");
        println!("        → より精密な関数形 (多変数・非線形) の検討が必要");
    }
    println!();
    println!("  実装コア:");
    println!("    xcorr_idf[k] = Σ_{{g ∈ A ∩ shift_k(B)}} idf(g)²");
    println!("    c(i,j)       = xcorr_idf[0] / Σ_k xcorr_idf[k]");
    println!("    hub_row(i)   = Σ_j M_doc[i][j]  (j ≠ i)");
}
