/// 実験No.33: α* 普遍性の検証
///
/// 実験11・12でα*≈0.66〜0.75を観測したが、この値は特定のアンカーペア
/// （悲しみ・愛）に対するものだった。別のアンカーペア・別のクエリで
/// α*が同じ範囲に収まるかを検証し、普遍定数仮説を採否判定する。
///
/// 方針:
///   1. コーパス全文書から50ペアをサンプリング（意味距離別に3分類）
///   2. 各ペアのα*をバイナリサーチで特定（到達文書数が増加し始めるα）
///   3. α*分布の統計量とコーパス統計との相関を計算し普遍性仮説を採否判定

use std::collections::{BTreeSet, HashMap};
use std::fs;

// ── n-gram / IDF ──────────────────────────────────────────────────

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i+n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

fn build_idf(gram_lists: &[BTreeSet<String>], n_docs: usize) -> HashMap<String, f64> {
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, d)| (g, ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ── 補間 ─────────────────────────────────────────────────────────

/// Gv = inter ∪ top-k grams from sym (sorted by IDF desc)
fn interpolate(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
               alpha: f64, idf: &HashMap<String, f64>) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let mut sym: Vec<(&String, f64)> = gi.symmetric_difference(gj)
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let k = if alpha <= 0.0 { 0 } else {
        ((sym.len() as f64 * alpha) as usize).max(1)
    };
    let mut gv = inter;
    for (g, _) in sym.iter().take(k) { gv.insert((*g).clone()); }
    gv
}

// ── 到達文書数 ────────────────────────────────────────────────────

fn reachable(gv: &BTreeSet<String>, gram_lists: &[BTreeSet<String>]) -> usize {
    gram_lists.iter()
        .filter(|gl| gv.iter().any(|g| gl.contains(g)))
        .count()
}

// ── α* 探索 ──────────────────────────────────────────────────────

/// α* = 停滞期を抜けた最初のα（R(α) > R(0) となる最小のα）
/// 粗掃引(step=0.02)で候補を絞り、バイナリサーチで精密化。
fn find_alpha_star(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
                   idf: &HashMap<String, f64>,
                   gram_lists: &[BTreeSet<String>]) -> Option<f64> {
    let r0 = reachable(&interpolate(gi, gj, 0.0, idf), gram_lists);

    // 粗掃引: 0.02刻みで増加開始点を見つける
    let mut lo = 0.0f64;
    let mut hi_found: Option<f64> = None;
    for step in 1..=50usize {
        let alpha = step as f64 * 0.02;
        let gv = interpolate(gi, gj, alpha, idf);
        if reachable(&gv, gram_lists) > r0 {
            hi_found = Some(alpha);
            lo = (alpha - 0.02).max(0.0);
            break;
        }
    }

    let hi = hi_found?;

    // バイナリサーチ: lo〜hi の間で精密化 (8回反復 → 精度 ≈ 0.02/256 ≈ 0.00008)
    let mut l = lo;
    let mut h = hi;
    for _ in 0..8 {
        let mid = (l + h) / 2.0;
        let gv = interpolate(gi, gj, mid, idf);
        if reachable(&gv, gram_lists) > r0 {
            h = mid;
        } else {
            l = mid;
        }
    }
    Some((l + h) / 2.0)
}

// ── Jaccard 類似度 ────────────────────────────────────────────────

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let inter = a.intersection(b).count();
    let union = a.union(b).count();
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

// ── ペア生成 ─────────────────────────────────────────────────────

/// 50ペアを意味距離別に生成
/// 近い(J>0.08): ~17ペア, 中間(0.02<J≤0.08): ~17ペア, 無関係(J≤0.02): ~16ペア
fn sample_pairs(gram_lists: &[BTreeSet<String>]) -> Vec<(usize, usize, &'static str)> {
    let n = gram_lists.len();
    let mut close: Vec<(usize, usize, f64)> = Vec::new();
    let mut mid_dist: Vec<(usize, usize, f64)> = Vec::new();
    let mut unrelated: Vec<(usize, usize, f64)> = Vec::new();

    // 全ペアを評価（n≈209 → 約21k ペア）
    for i in 0..n {
        for j in (i+1)..n {
            let j_sim = jaccard(&gram_lists[i], &gram_lists[j]);
            if j_sim > 0.08 {
                close.push((i, j, j_sim));
            } else if j_sim > 0.02 {
                mid_dist.push((i, j, j_sim));
            } else {
                unrelated.push((i, j, j_sim));
            }
        }
    }

    // Jaccardで並び替えて代表的なペアを均等に取る
    close.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    mid_dist.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    unrelated.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());

    let mut pairs: Vec<(usize, usize, &'static str)> = Vec::new();

    // 近いペア: 分散して17ペア取る
    let close_take = 17usize.min(close.len());
    if close_take > 0 {
        let step = (close.len() as f64 / close_take as f64).max(1.0) as usize;
        for k in (0..close.len()).step_by(step).take(close_take) {
            pairs.push((close[k].0, close[k].1, "close"));
        }
    }

    // 中間ペア: 均等に17ペア
    let mid_take = 17usize.min(mid_dist.len());
    if mid_take > 0 {
        let step = (mid_dist.len() as f64 / mid_take as f64).max(1.0) as usize;
        for k in (0..mid_dist.len()).step_by(step).take(mid_take) {
            pairs.push((mid_dist[k].0, mid_dist[k].1, "mid"));
        }
    }

    // 無関係ペア: 均等に16ペア
    let un_take = 16usize.min(unrelated.len());
    if un_take > 0 {
        let step = (unrelated.len() as f64 / un_take as f64).max(1.0) as usize;
        for k in (0..unrelated.len()).step_by(step).take(un_take) {
            pairs.push((unrelated[k].0, unrelated[k].1, "unrelated"));
        }
    }

    pairs
}

// ── コーパス統計 ─────────────────────────────────────────────────

/// 各ペアのコーパス統計: 平均df（逆算）, IDF分散
fn pair_corpus_stats(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
                     idf: &HashMap<String, f64>,
                     n_docs: usize) -> (f64, f64) {
    let union: Vec<&String> = gi.union(gj).collect();
    if union.is_empty() { return (0.0, 0.0); }
    let idf_vals: Vec<f64> = union.iter()
        .map(|g| idf.get(*g).copied().unwrap_or(0.0))
        .collect();
    let mean_idf = idf_vals.iter().sum::<f64>() / idf_vals.len() as f64;
    let var_idf = idf_vals.iter().map(|v| (v - mean_idf).powi(2)).sum::<f64>()
        / idf_vals.len() as f64;
    // 平均df: idf = ln((N+1)/(df+1))+1 → df = (N+1)/exp(idf-1) - 1
    let mean_df = idf_vals.iter().map(|&idf_v| {
        ((n_docs as f64 + 1.0) / ((idf_v - 1.0).exp()) - 1.0).max(0.0)
    }).sum::<f64>() / idf_vals.len() as f64;
    (mean_df, var_idf)
}

// ── 相関係数 ─────────────────────────────────────────────────────

fn pearson(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len() as f64;
    if n < 2.0 { return 0.0; }
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let num: f64 = xs.iter().zip(ys).map(|(x, y)| (x-mx)*(y-my)).sum();
    let dx: f64 = xs.iter().map(|x| (x-mx).powi(2)).sum::<f64>().sqrt();
    let dy: f64 = ys.iter().map(|y| (y-my).powi(2)).sum::<f64>().sqrt();
    if dx < 1e-12 || dy < 1e-12 { return 0.0; }
    num / (dx * dy)
}

// ── メイン ───────────────────────────────────────────────────────

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt が見つかりません");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n_docs = texts.len();

    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists, n_docs);

    println!("=== 実験No.33: α* 普遍性の検証 ===");
    println!("コーパス: {}文  語彙サイズ: {}", n_docs, idf.len());
    println!();

    // ── ペアサンプリング ──────────────────────────────────────────
    let pairs = sample_pairs(&gram_lists);
    let total_pairs = pairs.len();
    println!("サンプリングされたアンカーペア数: {}", total_pairs);
    println!("  内訳: close={}, mid={}, unrelated={}",
        pairs.iter().filter(|p| p.2 == "close").count(),
        pairs.iter().filter(|p| p.2 == "mid").count(),
        pairs.iter().filter(|p| p.2 == "unrelated").count());
    println!();

    // ── CSV ヘッダ ────────────────────────────────────────────────
    println!("[CSV: α* 計測結果]");
    println!("pair_id,category,jaccard,alpha_star,mean_df,var_idf,sym_size");
    println!("────────────────────────────────────────────────────────────────");

    let mut alpha_stars: Vec<f64> = Vec::new();
    let mut cat_close_stars: Vec<f64> = Vec::new();
    let mut cat_mid_stars: Vec<f64> = Vec::new();
    let mut cat_un_stars: Vec<f64> = Vec::new();

    let mut all_mean_df: Vec<f64> = Vec::new();
    let mut all_var_idf: Vec<f64> = Vec::new();
    let mut none_count = 0usize;

    for (pid, (i, j, cat)) in pairs.iter().enumerate() {
        let gi = &gram_lists[*i];
        let gj = &gram_lists[*j];
        let j_sim = jaccard(gi, gj);
        let sym_size = gi.symmetric_difference(gj).count();
        let (mean_df, var_idf) = pair_corpus_stats(gi, gj, &idf, n_docs);

        let alpha_star = find_alpha_star(gi, gj, &idf, &gram_lists);

        match alpha_star {
            Some(a) => {
                println!("{},{},{:.4},{:.4},{:.2},{:.4},{}",
                    pid+1, cat, j_sim, a, mean_df, var_idf, sym_size);
                alpha_stars.push(a);
                match *cat {
                    "close" => cat_close_stars.push(a),
                    "mid" => cat_mid_stars.push(a),
                    _ => cat_un_stars.push(a),
                }
                all_mean_df.push(mean_df);
                all_var_idf.push(var_idf);
            }
            None => {
                println!("{},{},{:.4},N/A,{:.2},{:.4},{}",
                    pid+1, cat, j_sim, mean_df, var_idf, sym_size);
                none_count += 1;
            }
        }
    }
    println!();

    // ── α* 分布統計 ───────────────────────────────────────────────
    println!("[α* 分布統計]");
    println!();
    if alpha_stars.is_empty() {
        println!("  測定可能なペアがありません。");
        return;
    }

    let n = alpha_stars.len() as f64;
    let mean_a = alpha_stars.iter().sum::<f64>() / n;
    let min_a = alpha_stars.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_a = alpha_stars.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let var_a = alpha_stars.iter().map(|a| (a - mean_a).powi(2)).sum::<f64>() / n;
    let std_a = var_a.sqrt();

    let mut sorted = alpha_stars.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_a = if sorted.len() % 2 == 0 {
        (sorted[sorted.len()/2 - 1] + sorted[sorted.len()/2]) / 2.0
    } else {
        sorted[sorted.len()/2]
    };

    // [0.66, 0.75] 区間に収まる割合
    let in_range = alpha_stars.iter().filter(|&&a| a >= 0.66 && a <= 0.75).count();
    let in_range_pct = in_range as f64 / n * 100.0;

    // [0.60, 0.80] 広域区間
    let in_wide = alpha_stars.iter().filter(|&&a| a >= 0.60 && a <= 0.80).count();
    let in_wide_pct = in_wide as f64 / n * 100.0;

    println!("  測定ペア数: {} (N/A: {})", alpha_stars.len(), none_count);
    println!("  平均  α*: {:.4}", mean_a);
    println!("  中央値α*: {:.4}", median_a);
    println!("  標準偏差: {:.4}", std_a);
    println!("  最小  α*: {:.4}", min_a);
    println!("  最大  α*: {:.4}", max_a);
    println!();
    println!("  [0.66, 0.75] 区間内: {}/{} = {:.1}%", in_range, alpha_stars.len(), in_range_pct);
    println!("  [0.60, 0.80] 区間内: {}/{} = {:.1}%", in_wide, alpha_stars.len(), in_wide_pct);
    println!();

    // カテゴリ別
    println!("[カテゴリ別α*統計]");
    for (cat_name, cat_vals) in [
        ("close    ", &cat_close_stars),
        ("mid      ", &cat_mid_stars),
        ("unrelated", &cat_un_stars),
    ] {
        if cat_vals.is_empty() {
            println!("  {}: データなし", cat_name);
            continue;
        }
        let cn = cat_vals.len() as f64;
        let cm = cat_vals.iter().sum::<f64>() / cn;
        let cmin = cat_vals.iter().cloned().fold(f64::INFINITY, f64::min);
        let cmax = cat_vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let cstd = (cat_vals.iter().map(|a| (a-cm).powi(2)).sum::<f64>() / cn).sqrt();
        println!("  {}: n={:2}  mean={:.4}  std={:.4}  [{:.4}, {:.4}]",
            cat_name, cat_vals.len(), cm, cstd, cmin, cmax);
    }
    println!();

    // ── コーパス統計との相関 ─────────────────────────────────────
    println!("[コーパス統計との相関係数]");
    println!();
    let r_meandf = pearson(&alpha_stars, &all_mean_df);
    let r_varidf = pearson(&alpha_stars, &all_var_idf);
    println!("  r(α*, 平均df)   = {:.4}", r_meandf);
    println!("  r(α*, IDF分散)  = {:.4}", r_varidf);
    println!("  ※ |r| < 0.3: 弱い相関 (コーパス独立性の証拠)");
    println!("     |r| ≥ 0.3: 中等度以上の相関 (コーパス依存性あり)");
    println!();

    // ── ヒストグラム ──────────────────────────────────────────────
    println!("[α* ヒストグラム]");
    println!();
    let bins: &[(f64, f64)] = &[
        (0.0, 0.50), (0.50, 0.60), (0.60, 0.65), (0.65, 0.70),
        (0.70, 0.75), (0.75, 0.80), (0.80, 0.90), (0.90, 1.01),
    ];
    for &(lo, hi) in bins {
        let cnt = alpha_stars.iter().filter(|&&a| a >= lo && a < hi).count();
        let bar: String = "█".repeat(cnt * 2);
        let marker = if lo >= 0.66 && hi <= 0.76 { " ★" } else { "  " };
        println!("  [{:.2},{:.2}):{} {:3}  {}", lo, hi, marker, cnt, bar);
    }
    println!("  ★ = 実験11・12で観測されたα*の範囲 [0.66, 0.75]");
    println!();

    // ── 普遍性仮説の採否判定 ─────────────────────────────────────
    println!("[普遍性仮説の採否判定]");
    println!();
    println!("  仮説: α* はアンカーペアに依らず [0.66, 0.75] 付近に収束する普遍定数である。");
    println!();

    // 判定基準:
    //   採択  : 区間内率 ≥ 70% かつ |r(α*, corpus)| < 0.3
    //   部分採択: 区間内率 ≥ 50%
    //   棄却  : 区間内率 < 50%
    let independence = r_meandf.abs() < 0.3 && r_varidf.abs() < 0.3;

    if in_range_pct >= 70.0 && independence {
        println!("  ★ 採択: α* ≈ 普遍定数");
        println!("    区間内率 {:.1}% ≥ 70% かつ コーパス統計との相関が弱い", in_range_pct);
        println!("    平均α* = {:.4} ± {:.4} (中央値 {:.4})", mean_a, std_a, median_a);
        println!("    α* はコーパスサイズ・IDF分布に依存せず安定している。");
        println!("    → [0.66, 0.75] への収束は偶然ではなく普遍的構造を示す。");
    } else if in_range_pct >= 70.0 && !independence {
        println!("  △ 条件付き採択: 区間内率 {:.1}% は高いが", in_range_pct);
        println!("    r(α*, 平均df)={:.4} または r(α*, IDF分散)={:.4} が閾値 ±0.3 を超える。", r_meandf, r_varidf);
        println!("    コーパス統計との相関が存在するため完全な普遍定数とは言えない。");
    } else if in_range_pct >= 50.0 {
        println!("  △ 部分採択: α* はおおむね [0.60, 0.80] に集中するが,");
        println!("    狭域 [0.66, 0.75] への収束は {:.1}% にとどまる。", in_range_pct);
        println!("    広域区間 [0.60, 0.80] 内: {:.1}%", in_wide_pct);
        println!("    r(α*, 平均df)={:.4}, r(α*, IDF分散)={:.4}", r_meandf, r_varidf);
        if !independence {
            println!("    コーパス統計との相関が認められるため追加検証が必要。");
        }
    } else {
        println!("  ✗ 棄却: α* の分散が大きく普遍定数仮説を支持しない。");
        println!("    区間内率 {:.1}% < 50%, 標準偏差 {:.4}", in_range_pct, std_a);
        println!("    r(α*, 平均df)={:.4}, r(α*, IDF分散)={:.4}", r_meandf, r_varidf);
    }

    println!();
    println!("[実験No.33 完了]");
    println!("  全{}ペア中{}ペアでα*を計測 (N/A={})", total_pairs, alpha_stars.len(), none_count);
    println!("  平均α* = {:.4} ± {:.4}  中央値 = {:.4}  min={:.4}  max={:.4}",
        mean_a, std_a, median_a, min_a, max_a);
    println!("  [0.66, 0.75] 区間内率: {:.1}%  [0.60, 0.80] 区間内率: {:.1}%",
        in_range_pct, in_wide_pct);
}
