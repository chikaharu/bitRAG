/// E57: 仮想gram温度サンプリング → 疑似文書クエリ評価
///
/// E56の問題: gi_only gramのIDFが均一 → 全スコアが同値 → ランキング無意味
/// E57の改善: TF×IDFスコア (gram頻度×コーパスIDF) で多様な重み付け
///            → softmax温度 τ でソフトサンプリング → 疑似文書生成
///
/// 仮説:
///   H57a: 低温(τ<0.5)は高TF·IDFgramを集中選択 → 高精度・低多様性
///   H57b: 高温(τ>2.0)はランダムに近づき精度低下
///   H57c: 中温(τ≈1.0)がベスト精度を示す
///   H57d: スティッチング手法Bは手法Aより常に高精度
///   H57e: 複数サンプル平均スコアがgreedy(top-K)を上回る
///
/// 評価: 各疑似文書をbloom PPR→top-10検索し、アンカー直接クエリとのJaccard

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::{BTreeSet, HashMap};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const N_SAMPLES: usize = 50;  // 各温度でのサンプル数
const TOP_K:  usize = 30;     // 生成gramの数
const EVAL_N: usize = 10;     // top-K検索数

// テストペア: (anchor_idx, 説明)
const TEST_PAIRS: &[(usize, usize, &str)] = &[
    (0,   50, "遠いペア(Jacc≈0.06)"),
    (10,  20, "近いペア(Jacc≈0.02)"),
    (5,  100, "中程度ペア(Jacc≈0.04)"),
    (30,  80, "追加ペア"),
];

// ── TF × IDF スコアリング ─────────────────────────────────────────────────────

fn corpus_idf(df: usize, n: usize) -> f64 {
    ((n as f64 + 1.0) / (df as f64 + 1.0)).ln() + 1.0
}

fn tf_in_text(gram: &str, text: &str) -> f64 {
    let chars: Vec<char> = text.chars().collect();
    let gchars: Vec<char> = gram.chars().collect();
    let glen = gchars.len();
    if glen == 0 || chars.len() < glen { return 0.0; }
    let count = (0..=(chars.len() - glen))
        .filter(|&i| chars[i..i + glen] == gchars[..])
        .count();
    (count as f64 + 1.0).ln()  // log-TF
}

/// TF×IDF重みで gram スコアを計算（E56改善版）
fn tfidf_gram_scores(
    anchor_text: &str,
    gram_universe: &BTreeSet<String>,
    df_map: &HashMap<String, usize>,
    n: usize,
) -> Vec<(f64, String)> {
    let mut scores: Vec<(f64, String)> = gram_universe.iter().map(|g| {
        let tf = tf_in_text(g, anchor_text);
        let df = *df_map.get(g).unwrap_or(&1);
        let idf = corpus_idf(df, n);
        (tf * idf, g.clone())
    }).collect();
    scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scores
}

// ── softmax サンプリング ──────────────────────────────────────────────────────

fn softmax(scores: &[f64], tau: f64) -> Vec<f64> {
    let max_s = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = scores.iter().map(|&s| ((s - max_s) / tau).exp()).collect();
    let sum: f64 = exps.iter().sum();
    exps.iter().map(|e| e / sum).collect()
}

/// 温度τでTOP_K gramをソフトサンプリング (seed ベース簡易乱数)
fn soft_sample(scores: &[(f64, String)], tau: f64, top_k: usize, seed: u64) -> Vec<String> {
    let n = scores.len().min(200);  // 候補上位200から選ぶ
    let raw: Vec<f64> = scores[..n].iter().map(|(s, _)| *s).collect();
    let probs = softmax(&raw, tau);

    // LCG乱数
    let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut selected: Vec<String> = Vec::new();
    let mut used = vec![false; n];

    for _ in 0..top_k.min(n) {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r = (rng >> 33) as f64 / (u32::MAX as f64);

        // CDF サンプリング (already-used をスキップして再正規化)
        let active_sum: f64 = probs.iter().zip(used.iter()).map(|(p, &u)| if u { 0.0 } else { *p }).sum();
        if active_sum <= 1e-12 { break; }
        let mut cum = 0.0;
        let thresh = r * active_sum;
        let mut chosen = n - 1;
        for (i, (&p, &u)) in probs.iter().zip(used.iter()).enumerate() {
            if u { continue; }
            cum += p;
            if cum >= thresh { chosen = i; break; }
        }
        used[chosen] = true;
        selected.push(scores[chosen].1.clone());
    }
    selected
}

// ── テキスト生成手法 ─────────────────────────────────────────────────────────

fn method_a_from_grams(grams: &[String]) -> String {
    grams.join(" ")
}

fn gram_overlap_len(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max_ov = ac.len().min(bc.len());
    for ov in (1..=max_ov).rev() {
        if ac[ac.len() - ov..] == bc[..ov] { return ov; }
    }
    0
}

fn method_b_from_grams(grams: &[String]) -> String {
    if grams.is_empty() { return String::new(); }
    let mut used = vec![false; grams.len()];
    let mut result: Vec<char> = grams[0].chars().collect();
    used[0] = true;
    let mut cur_idx = 0;

    for _ in 1..grams.len() {
        let best = (0..grams.len())
            .filter(|&i| !used[i])
            .max_by_key(|&i| gram_overlap_len(&grams[cur_idx], &grams[i]));
        if let Some(bi) = best {
            let ov = gram_overlap_len(&grams[cur_idx], &grams[bi]);
            let next: Vec<char> = grams[bi].chars().collect();
            result.extend_from_slice(&next[ov..]);
            cur_idx = bi;
            used[bi] = true;
        }
    }
    result.into_iter().collect()
}

// ── 検索評価 ─────────────────────────────────────────────────────────────────

fn query_top(
    query: &str,
    blooms: &[Vec<u64>],
    m_row: &[f32],
    gsets: &[BTreeSet<String>],
    n: usize,
) -> Vec<usize> {
    let q_b = merged_char_filter(query, 2, 3, BITS);
    let v0: Vec<f32> = (0..n).map(|j| {
        let (mut and, mut or) = (0u32, 0u32);
        for (a, b) in q_b.iter().zip(&blooms[j]) {
            and += (a & b).count_ones(); or += (a | b).count_ones();
        }
        if or == 0 { 0.0 } else { and as f32 / or as f32 }
    }).collect();
    let psc = ppr(&v0, m_row, n, 0.85, 5);
    let mut cands: Vec<(f32, usize)> = psc.iter().enumerate().map(|(j, &s)| (s, j)).collect();
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
    let q_gs = gram_set(query);
    let mut exact: Vec<(f64, usize)> = top50.iter().map(|&j| {
        let i = q_gs.intersection(&gsets[j]).count();
        let u = q_gs.union(&gsets[j]).count();
        (if u == 0 { 0.0 } else { i as f64 / u as f64 }, j)
    }).collect();
    exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    exact.iter().take(EVAL_N).map(|&(_, j)| j).collect()
}

fn jaccard_lists(a: &[usize], b: &[usize]) -> f64 {
    let sa: std::collections::HashSet<usize> = a.iter().copied().collect();
    let sb: std::collections::HashSet<usize> = b.iter().copied().collect();
    let i = sa.intersection(&sb).count();
    let u = sa.union(&sb).count();
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    let texts = load_corpus(CORPUS);
    let n = texts.len();
    println!("=== E57: 仮想gram温度サンプリング → 疑似文書クエリ (n={n}) ===\n");
    println!("設定: TOP_K={TOP_K}, N_SAMPLES={N_SAMPLES} per τ, EVAL_N={EVAL_N}");
    println!();

    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab.to_docbits(g)).collect();
    let blooms: Vec<Vec<u64>> = texts.iter().map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);
    let df_map: HashMap<String, usize> = vocab.df.clone();

    let taus: &[f64] = &[0.1, 0.3, 0.5, 1.0, 2.0, 5.0, 20.0];

    // 結果収集
    let mut all_results: Vec<(String, f64, f64, f64, f64)> = Vec::new();  // (label, tau, A_mean, B_mean, baseline_w)

    for &(wi, ei, label) in TEST_PAIRS {
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  [{label}] W=#{wi} × E=#{ei}");
        println!("  W: {}", texts[wi].chars().take(50).collect::<String>());
        println!("  E: {}", texts[ei].chars().take(50).collect::<String>());

        let g_w = &gsets[wi];
        let g_e = &gsets[ei];

        // gi_only: Wにしかないgram (仮想gramの素材)
        let gi_only: BTreeSet<String> = g_w.iter().filter(|g| !g_e.contains(*g)).cloned().collect();
        let gj_only: BTreeSet<String> = g_e.iter().filter(|g| !g_w.contains(*g)).cloned().collect();
        let gram_universe: BTreeSet<String> = gi_only.union(&gj_only).cloned().collect();

        // TF×IDFスコア (W文書のTFを優先)
        let scores_w = tfidf_gram_scores(&texts[wi], &gram_universe, &df_map, n);
        let scores_e = tfidf_gram_scores(&texts[ei], &gram_universe, &df_map, n);

        println!("\n  TF×IDF 上位10 (W基準):");
        let score_range_w = scores_w.first().map(|(s,_)| *s).unwrap_or(0.0);
        let score_range_min = scores_w.iter().take(20).last().map(|(s,_)| *s).unwrap_or(0.0);
        for (s, g) in scores_w.iter().take(10) {
            println!("    {:8.4}  {g}", s);
        }
        println!("  スコアレンジ: {:.4} 〜 {:.4} (E56の均一化問題が解消されているか確認)",
            score_range_w, score_range_min);

        // ベースライン: W直接クエリ、E直接クエリ、W+E連結クエリ
        let top_w = query_top(&texts[wi], &blooms, &m_idf, &gsets, n);
        let top_e = query_top(&texts[ei], &blooms, &m_idf, &gsets, n);
        let anchor_concat = format!("{} {}", &texts[wi], &texts[ei]);
        let top_concat = query_top(&anchor_concat, &blooms, &m_idf, &gsets, n);

        println!("\n  ベースライン (concat を基準として比較):");
        println!("    W直接クエリ:     Jacc={:.3}", jaccard_lists(&top_concat, &top_w));
        println!("    E直接クエリ:     Jacc={:.3}", jaccard_lists(&top_concat, &top_e));

        println!("\n  温度別サンプリング結果 (N={N_SAMPLES} samples, A=連結, B=スティッチ):");
        println!("  τ      A_mean  A_std   B_mean  B_std   A_max   B_max");
        println!("  ─────────────────────────────────────────────────────");

        for &tau in taus {
            let mut jacc_a: Vec<f64> = Vec::new();
            let mut jacc_b: Vec<f64> = Vec::new();

            for s in 0..N_SAMPLES {
                // W × E のgramを混合スコアリング (α=0.72)
                let alpha = 0.72f64;
                let mut mixed_scores: HashMap<String, f64> = HashMap::new();
                for (sc, g) in &scores_w {
                    *mixed_scores.entry(g.clone()).or_insert(0.0) += alpha * sc;
                }
                for (sc, g) in &scores_e {
                    *mixed_scores.entry(g.clone()).or_insert(0.0) += (1.0 - alpha) * sc;
                }
                let mut mixed: Vec<(f64, String)> = mixed_scores.into_iter().map(|(g, s)| (s, g)).collect();
                mixed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

                let sampled = soft_sample(&mixed, tau, TOP_K, (s as u64) * 31337 + wi as u64 * 997 + ei as u64);

                let text_a = method_a_from_grams(&sampled);
                let text_b = method_b_from_grams(&sampled);

                if !text_a.is_empty() {
                    let top_a = query_top(&text_a, &blooms, &m_idf, &gsets, n);
                    jacc_a.push(jaccard_lists(&top_concat, &top_a));
                }
                if !text_b.is_empty() {
                    let top_b = query_top(&text_b, &blooms, &m_idf, &gsets, n);
                    jacc_b.push(jaccard_lists(&top_concat, &top_b));
                }
            }

            let mean = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
            let std  = |v: &[f64]| {
                let m = mean(v);
                (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
            };
            let max  = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

            let ma = mean(&jacc_a); let sa = std(&jacc_a); let xa = max(&jacc_a);
            let mb = mean(&jacc_b); let sb = std(&jacc_b); let xb = max(&jacc_b);

            println!("  {tau:5.1}  {ma:.3}   {sa:.3}   {mb:.3}   {sb:.3}   {xa:.3}   {xb:.3}");

            all_results.push((format!("{label}/τ={tau}"), tau, ma, mb,
                jaccard_lists(&top_concat, &top_w)));
        }

        // greedy (τ→0 近似: top-K確定選択) と比較
        println!();
        let alpha = 0.72f64;
        let mut mixed_scores_h: HashMap<String, f64> = HashMap::new();
        for (sc, g) in &scores_w { *mixed_scores_h.entry(g.clone()).or_insert(0.0) += alpha * sc; }
        for (sc, g) in &scores_e { *mixed_scores_h.entry(g.clone()).or_insert(0.0) += (1.0-alpha) * sc; }
        let mut mixed_h: Vec<(f64, String)> = mixed_scores_h.into_iter().map(|(g, s)| (s, g)).collect();
        mixed_h.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

        let greedy_grams: Vec<String> = mixed_h.iter().take(TOP_K).map(|(_, g)| g.clone()).collect();
        let greedy_a = method_a_from_grams(&greedy_grams);
        let greedy_b = method_b_from_grams(&greedy_grams);
        let j_ga = jaccard_lists(&top_concat, &query_top(&greedy_a, &blooms, &m_idf, &gsets, n));
        let j_gb = jaccard_lists(&top_concat, &query_top(&greedy_b, &blooms, &m_idf, &gsets, n));

        println!("  greedy(τ→0)  A={j_ga:.3}  B={j_gb:.3}  (参考: W直接={:.3})",
            jaccard_lists(&top_concat, &top_w));

        // ベスト手法のサンプル表示
        println!();
        let best_sample = soft_sample(&{
            let mut m: HashMap<String,f64> = HashMap::new();
            for (sc,g) in &scores_w { *m.entry(g.clone()).or_insert(0.0) += 0.72*sc; }
            for (sc,g) in &scores_e { *m.entry(g.clone()).or_insert(0.0) += 0.28*sc; }
            let mut v: Vec<(f64,String)> = m.into_iter().map(|(g,s)|(s,g)).collect();
            v.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap()); v
        }, 1.0, TOP_K, 42);
        let text_b_sample = method_b_from_grams(&best_sample);
        println!("  [τ=1.0 サンプル例 手法B]:");
        println!("    「{}」", text_b_sample.chars().take(100).collect::<String>());
        println!();
    }

    // ── 全ペア集計 ────────────────────────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("=== τ別 全ペア平均 (A=連結, B=スティッチ) ===");
    println!("  τ      A_avg   B_avg");
    println!("  ─────────────────────");
    for &tau in taus {
        let entries: Vec<&(String, f64, f64, f64, f64)> = all_results.iter()
            .filter(|(_, t, _, _, _)| (*t - tau).abs() < 1e-9).collect();
        if entries.is_empty() { continue; }
        let a_avg = entries.iter().map(|(_, _, a, _, _)| a).sum::<f64>() / entries.len() as f64;
        let b_avg = entries.iter().map(|(_, _, _, b, _)| b).sum::<f64>() / entries.len() as f64;
        let baseline = entries.iter().map(|(_, _, _, _, w)| w).sum::<f64>() / entries.len() as f64;
        println!("  {tau:5.1}  {a_avg:.3}   {b_avg:.3}   (W直接={baseline:.3})");
    }
    println!();
    println!("=== 仮説検証 ===");
    println!("H57a: 低温(τ<0.5)は高精度 → 上記表で確認");
    println!("H57b: 高温(τ>2.0)は精度低下 → 上記表で確認");
    println!("H57c: 中温(τ≈1.0)がベスト → 上記表で確認");
    println!("H57d: スティッチングB > 連結A → B_avg > A_avg で確認");
    println!("H57e: W直接クエリに近いτが理想温度 → 上記表で確認");
}
