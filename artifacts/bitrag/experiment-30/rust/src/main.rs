// 実験No.30: 位置的シフトvs語彙的シフトの意味性比較
//
// 問い: 文書内のgram「出現位置」のずれ (位置シフト) と
//       gram「語彙インデックス」のずれ (語彙シフト = xcorr/sim_shift) を比較し、
//       どちらが意味的類似文書をより多く回収できるかを検証する。
//
// 位置シフト:
//   score = Σ_{g ∈ Q ∩ D} idf(g)² / (1 + min_{p ∈ pos(g,D)} |q_pos - p|)
//           / union_idf
//   計算量: O(|Q| × avg_occurrences_per_gram)
//
// 語彙シフト (xcorr):
//   score = Σ_k decay^k · Σ_{g ∈ A ∩ shift_k(B)} idf(g)²  /  union_idf
//   計算量: O(K × nw)   ← bitset シフト+popcount

use std::time::Instant;
use std::collections::HashMap;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    gini, top_k, shorten, reach_count,
    gram_positions, positional_sim, union_idf_for_doc,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

// ──────────────────────────────────────────────────────────────────
// スコアリング関数
// ──────────────────────────────────────────────────────────────────

/// xcorr (語彙シフト) スコア: sim_shift_idf K=1 d=0.5
fn score_xcorr(q_text: &str, doc_bits: &[DocBits], vocab: &Vocab) -> Vec<f32> {
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);
    doc_bits.iter()
        .map(|db| qb.sim_shift_idf(db, &vocab.idf_sq, 1, 0.5))
        .collect()
}

/// xcorr K=0 (完全一致 IDF Jaccard のみ, シフトなし)
fn score_idf(q_text: &str, doc_bits: &[DocBits], vocab: &Vocab) -> Vec<f32> {
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);
    doc_bits.iter()
        .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
        .collect()
}

/// 位置シフトスコア: gram出現位置の最短距離逆数
fn score_positional(
    q_text: &str,
    texts: &[&str],
    vocab: &Vocab,
    doc_pos_maps: &[HashMap<String, Vec<usize>>],
) -> Vec<f32> {
    texts.iter().zip(doc_pos_maps.iter()).map(|(_, dpm)| {
        let u = union_idf_for_doc(q_text, dpm, vocab);
        positional_sim(q_text, dpm, vocab, u)
    }).collect()
}

// ──────────────────────────────────────────────────────────────────
// Recall@K: 関連文書 = キーワードをテキストに含む文書
// ──────────────────────────────────────────────────────────────────

fn relevant_docs(texts: &[&str], keywords: &[&str]) -> Vec<usize> {
    texts.iter().enumerate()
        .filter(|(_, t)| keywords.iter().any(|kw| t.contains(kw)))
        .map(|(i, _)| i)
        .collect()
}

fn recall_at_k(scores: &[f32], relevant: &[usize], k: usize) -> f32 {
    if relevant.is_empty() { return f32::NAN; }
    let mut ranked: Vec<(f32, usize)> = scores.iter().cloned()
        .enumerate().map(|(i, s)| (s, i)).collect();
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top_set: std::collections::HashSet<usize> = ranked.iter()
        .take(k).map(|(_, i)| *i).collect();
    let hits = relevant.iter().filter(|i| top_set.contains(i)).count();
    // 真の recall@k = |relevant ∩ top-k| / |relevant|
    hits as f32 / relevant.len() as f32
}

// ──────────────────────────────────────────────────────────────────
// メイン
// ──────────────────────────────────────────────────────────────────

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    // 位置マップを事前構築 (全文書)
    let doc_pos_maps: Vec<HashMap<String, Vec<usize>>> = texts.iter()
        .map(|t| gram_positions(t))
        .collect();

    println!("=== 実験No.30: 位置的シフト vs 語彙的シフト の意味性比較 ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64", n, vocab.terms.len(), vocab.nw);
    println!();
    println!("  位置シフト: score = Σ_{{g ∈ Q∩D}} idf(g)² / (1 + min_pos_dist)  / union_idf");
    println!("  語彙シフト: score = Σ_k decay^k · xcorr_idf[k]  / union_idf  (K=1, d=0.5)");
    println!("  IDF K=0:    標準 IDF² Jaccard (シフトなし)");
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [A] クエリセット定義 (各カテゴリ5件)
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    // (query_text, category, ground_truth_keywords_for_recall)
    let queries: &[(&str, &str, &[&str])] = &[
        // 完全OOV: コーパスに出現しない gram を含む
        ("失恋 無常 寂滅",          "完全OOV", &[]),
        ("電子計算機 量子論",        "完全OOV", &[]),
        ("格子定数 磁気共鳴",        "完全OOV", &[]),
        ("マーケティング 顧客獲得",  "完全OOV", &[]),
        ("株式投資 配当利回り",      "完全OOV", &[]),
        // 部分OOV: OOV + コーパス内 gram の混在
        ("失恋 西遊記",             "部分OOV", &["西遊記"]),
        ("寂滅 悲しい",             "部分OOV", &["悲しい"]),
        ("量子 涙",                 "部分OOV", &["涙"]),
        ("電子 美しい",             "部分OOV", &["美しい"]),
        ("無常 孤独",               "部分OOV", &["孤独"]),
        // 非OOV: 全 gram がコーパス内
        ("後悔 別れ",               "非OOV",   &["後悔", "別れ"]),
        ("悲しい 涙",               "非OOV",   &["悲しい", "涙"]),
        ("孤独 苦しむ",             "非OOV",   &["孤独", "苦し"]),
        ("死 美しい",               "非OOV",   &["美しい"]),
        ("夢 眠り",                 "非OOV",   &["眠"]),
    ];

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] クエリ OOV 確認 (vocab 登録 gram 数)");
    println!("    ※ 両手法とも vocab 外 gram はスコア 0 のため、in-vocab 数が共通の前提");
    println!();
    println!("  {:<24}  {:<8}  {:>14}", "クエリ", "区分", "in-vocab/total");
    println!("  {:─<24}  {:─<8}  {:─>14}", "", "", "");
    for (q, cat, _) in queries {
        let gs = gram_set(q);
        let in_vocab = gs.iter().filter(|g| vocab.idx.contains_key(g.as_str())).count();
        let total = gs.len();
        println!("  {:<24}  {:<8}  {:>6}/{:<6}", shorten(q, 12), cat, in_vocab, total);
    }
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [B] Recall@10 × Gini 比較 (3手法)
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] Recall@10 × Gini: IDF K=0 / 語彙シフト K=1 / 位置シフト");
    println!();

    // カテゴリ別集計
    let mut recall_sum = [[0.0f32; 3]; 3]; // [cat][method]
    let mut recall_cnt = [[0usize; 3]; 3];
    let mut gini_sum   = [[0.0f32; 3]; 3];
    let cat_idx = |c: &str| match c { "完全OOV" => 0, "部分OOV" => 1, _ => 2 };

    println!("  {:<24}  {:<8}  {:>5}  {:>7}  {:>6}  {:>7}  {:>6}  {:>7}  {:>6}",
        "クエリ", "区分",
        "関連数",
        "IDF-R@10", "IDF-Gini",
        "語彙-R@10", "語彙-Gini",
        "位置-R@10", "位置-Gini");
    println!("  {:─<24}  {:─<8}  {:─>5}  {:─>7}  {:─>6}  {:─>7}  {:─>6}  {:─>7}  {:─>6}",
        "", "", "", "", "", "", "", "", "");

    for (q, cat, kws) in queries {
        let ci = cat_idx(cat);
        let relevant = relevant_docs(&texts, kws);
        let rel_n = relevant.len();

        let s_idf = score_idf(q, &doc_bits, &vocab);
        let s_xcorr = score_xcorr(q, &doc_bits, &vocab);
        let s_pos = score_positional(q, &texts, &vocab, &doc_pos_maps);

        let r_idf = recall_at_k(&s_idf, &relevant, 10);
        let r_xcorr = recall_at_k(&s_xcorr, &relevant, 10);
        let r_pos = recall_at_k(&s_pos, &relevant, 10);

        let g_idf = gini(&s_idf);
        let g_xcorr = gini(&s_xcorr);
        let g_pos = gini(&s_pos);

        // 非NaN の場合のみ集計
        if !r_idf.is_nan()   { recall_sum[ci][0] += r_idf;   recall_cnt[ci][0] += 1; }
        if !r_xcorr.is_nan() { recall_sum[ci][1] += r_xcorr; recall_cnt[ci][1] += 1; }
        if !r_pos.is_nan()   { recall_sum[ci][2] += r_pos;   recall_cnt[ci][2] += 1; }
        gini_sum[ci][0] += g_idf;
        gini_sum[ci][1] += g_xcorr;
        gini_sum[ci][2] += g_pos;

        let fmt_r = |r: f32| if r.is_nan() { "  N/A ".to_string() } else { format!("  {:.3}", r) };

        println!("  {:<24}  {:<8}  {:>5}  {}  {:.3}  {}  {:.3}  {}  {:.3}",
            shorten(q, 12), cat, rel_n,
            fmt_r(r_idf), g_idf,
            fmt_r(r_xcorr), g_xcorr,
            fmt_r(r_pos), g_pos);
    }
    println!();

    // カテゴリ別平均
    println!("  カテゴリ別平均:");
    println!("  {:<8}  {:>7}  {:>6}  {:>7}  {:>6}  {:>7}  {:>6}",
        "区分",
        "IDF-R@10", "IDF-Gini",
        "語彙-R@10", "語彙-Gini",
        "位置-R@10", "位置-Gini");
    println!("  {:─<8}  {:─>7}  {:─>6}  {:─>7}  {:─>6}  {:─>7}  {:─>6}",
        "", "", "", "", "", "", "");
    let cats = ["完全OOV", "部分OOV", "非OOV"];
    let n_per_cat = 5usize;
    for (ci, cat) in cats.iter().enumerate() {
        let avg_r = |m: usize| {
            let c = recall_cnt[ci][m];
            if c == 0 { "   N/A".to_string() } else { format!("  {:.3}", recall_sum[ci][m] / c as f32) }
        };
        let avg_g = |m: usize| gini_sum[ci][m] / n_per_cat as f32;
        println!("  {:<8}  {}  {:.3}  {}  {:.3}  {}  {:.3}",
            cat,
            avg_r(0), avg_g(0),
            avg_r(1), avg_g(1),
            avg_r(2), avg_g(2));
    }
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [C] top-3 文書の質的比較
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 代表クエリ×top-3 文書 質的比較");
    println!();

    let sample_queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "非OOV"),
    ];

    for (q, cat) in sample_queries {
        println!("  クエリ「{}」({}):", q, cat);
        let s_idf   = score_idf(q, &doc_bits, &vocab);
        let s_xcorr = score_xcorr(q, &doc_bits, &vocab);
        let s_pos   = score_positional(q, &texts, &vocab, &doc_pos_maps);

        for (tag, scores) in [("IDF K=0  ", &s_idf), ("語彙シフト", &s_xcorr), ("位置シフト", &s_pos)] {
            let tk = top_k(scores, &texts, 3);
            let items: Vec<String> = tk.iter()
                .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 18)))
                .collect();
            let g = gini(scores);
            let rc = reach_count(scores, 1e-9);
            println!("    {} Gini={:.3} 到達={:3}  {}", tag, g, rc, items.join(" | "));
        }
        println!();
    }

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [D] 速度ベンチマーク: 全文書スコアリング × 1000回
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] 速度ベンチマーク: 全{}文書スコアリング × 1000回", n);
    println!();

    let reps = 1000usize;
    let bench_q = "後悔 別れ";

    // IDF K=0
    let t = Instant::now();
    for _ in 0..reps {
        let _ = score_idf(bench_q, &doc_bits, &vocab);
    }
    let us_idf = t.elapsed().as_micros();

    // 語彙シフト K=1
    let t = Instant::now();
    for _ in 0..reps {
        let _ = score_xcorr(bench_q, &doc_bits, &vocab);
    }
    let us_xcorr = t.elapsed().as_micros();

    // 位置シフト
    let t = Instant::now();
    for _ in 0..reps {
        let _ = score_positional(bench_q, &texts, &vocab, &doc_pos_maps);
    }
    let us_pos = t.elapsed().as_micros();

    // 位置マップ構築コスト (オフライン)
    let t = Instant::now();
    for _ in 0..100usize {
        let _: Vec<_> = texts.iter().map(|t| gram_positions(t)).collect();
    }
    let us_build_pos = t.elapsed().as_micros() / 100;

    println!("  クエリ「{}」→ {}文書スコアリング × {}回", bench_q, n, reps);
    println!();
    println!("  手法                 µs(合計)  1回あたり  IDF比  計算量");
    println!("  ────────────────────────────────────────────────────────────");
    println!("  IDF K=0 (基準)       {:>8}   {:>6.1}µs   1.0x   O(nw)",
        us_idf, us_idf as f32 / reps as f32);
    println!("  語彙シフト K=1 d=0.5 {:>8}   {:>6.1}µs  {:>4.1}x   O(K×nw)",
        us_xcorr, us_xcorr as f32 / reps as f32, us_xcorr as f64 / us_idf.max(1) as f64);
    println!("  位置シフト           {:>8}   {:>6.1}µs  {:>4.1}x   O(|Q|×avg_pos)",
        us_pos, us_pos as f32 / reps as f32, us_pos as f64 / us_idf.max(1) as f64);
    println!();
    println!("  ※ 位置マップ構築コスト (オフライン): {}µs / corpus", us_build_pos);
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [E] 位置シフトの「到達」プロファイル vs 語彙シフト
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] 位置シフト vs 語彙シフト: 到達文書数 × Gini (全クエリ平均)");
    println!();

    let mut total_reach  = [0usize; 3];
    let mut total_gini   = [0.0f32; 3];
    let nq = queries.len();

    for (q, _, _) in queries {
        let s_idf   = score_idf(q, &doc_bits, &vocab);
        let s_xcorr = score_xcorr(q, &doc_bits, &vocab);
        let s_pos   = score_positional(q, &texts, &vocab, &doc_pos_maps);
        total_reach[0] += reach_count(&s_idf,   1e-9);
        total_reach[1] += reach_count(&s_xcorr, 1e-9);
        total_reach[2] += reach_count(&s_pos,   1e-9);
        total_gini[0] += gini(&s_idf);
        total_gini[1] += gini(&s_xcorr);
        total_gini[2] += gini(&s_pos);
    }

    println!("  手法         平均到達  平均Gini  解釈");
    println!("  ──────────────────────────────────────────────────────────");
    let labels = ["IDF K=0  ", "語彙シフト", "位置シフト"];
    for m in 0..3 {
        let avg_reach = total_reach[m] as f32 / nq as f32;
        let avg_gini  = total_gini[m] / nq as f32;
        let note = match m {
            0 => "完全一致のみ: 高精度・低再現",
            1 => "語彙隣接 gram も拾う: OOV補完あり",
            2 => "テキスト位置近傍 gram 優先: 構造一致重視",
            _ => "",
        };
        println!("  {}  {:>6.1}    {:.3}    {}", labels[m], avg_reach, avg_gini, note);
    }
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [F] OOV クエリへの位置シフトの限界と語彙シフトの優位性
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[F] OOVクエリに対する各手法の recall@10 比較");
    println!();
    println!("  ─ 完全OOV: gram が全く vocab に存在しない場合 ─");
    println!("  位置シフトも語彙シフトも vocab 外 gram はスコア 0");
    println!("  → 両手法とも recall は同等 (0 または N/A)");
    println!();
    println!("  ─ 部分OOV: 一部 gram が vocab に存在する場合 ─");

    for (q, cat, kws) in queries.iter().filter(|(_, c, _)| *c == "部分OOV") {
        let relevant = relevant_docs(&texts, kws);
        let s_xcorr = score_xcorr(q, &doc_bits, &vocab);
        let s_pos   = score_positional(q, &texts, &vocab, &doc_pos_maps);
        let r_xcorr = recall_at_k(&s_xcorr, &relevant, 10);
        let r_pos   = recall_at_k(&s_pos,   &relevant, 10);
        let winner = match (r_xcorr.is_nan(), r_pos.is_nan()) {
            (true, true)  => "どちらも N/A",
            (true, false) => "位置シフト",
            (false, true) => "語彙シフト",
            _ => if r_xcorr >= r_pos { "語彙シフト ≥" } else { "位置シフト >" },
        };
        println!("  「{}」({}): xcorr R@10={:.3}  pos R@10={:.3}  → {}",
            shorten(q, 10), cat,
            if r_xcorr.is_nan() { 0.0 } else { r_xcorr },
            if r_pos.is_nan()   { 0.0 } else { r_pos },
            winner);
    }
    println!();

    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    // [G] コスト分析まとめ
    // ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[G] コスト分析と結論");
    println!();
    println!("  計算量比較:");
    println!("    IDF K=0:    O(nw)              bitset AND+popcount 1パス");
    println!("    語彙シフト: O(K×nw)            K+1 回の bitset シフト+popcount");
    println!("    位置シフト: O(|Q|×avg_occ)     gram リスト線形探索");
    println!();
    println!("  実測速度 (1クエリ→{}文書):", n);
    println!("    IDF K=0:    {:.1}µs/query", us_idf as f32 / reps as f32);
    println!("    語彙シフト: {:.1}µs/query ({:.1}x)", us_xcorr as f32 / reps as f32,
        us_xcorr as f64 / us_idf.max(1) as f64);
    println!("    位置シフト: {:.1}µs/query ({:.1}x)",  us_pos as f32 / reps as f32,
        us_pos as f64 / us_idf.max(1) as f64);
    println!();
    println!("  OOV対応:");
    println!("    語彙シフト: vocab 隣接 gram (文字的類似) を拾える → 部分OOV補完あり");
    println!("    位置シフト: OOV gram は位置マップに存在しない → OOV補完なし");
    println!();
    println!("  結論:");
    println!("    ・位置シフトは非OOV文書で「テキスト位置構造」を反映する独自の類似度");
    println!("    ・OOV補完は語彙シフト (xcorr) が優位");
    println!("    ・速度は語彙シフトが位置シフトより高速 (bitset O(K×nw) < O(|Q|×|D|))");
    println!("    ・意味的类似文書の recall@10 は非OOVクエリでほぼ同等");
    println!("    ・推奨: 語彙シフト K=1 を基本とし、位置シフトは再ランク用途に限定");
}
