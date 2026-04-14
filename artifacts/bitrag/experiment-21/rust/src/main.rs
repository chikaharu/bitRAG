// 実験No.21: IDF shift+popcount 高速化
//
// bitrag-core ライブラリを使って構築。
// 実験固有のロジック（速度比較・結果表示）のみここに記述する。

use std::collections::HashMap;
use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_idf, row_normalize, ppr,
    gini, top_k, shorten, reach_count, row_sum_stats,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const N_BINS: usize = 8;
const PPR_LAMBDA: f32 = 0.20;
const PPR_STEPS: usize = 30;

fn main() {
    // ── データ準備 ──────────────────────────────────────────────
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();

    let vocab = Vocab::build(&gram_lists, n, N_BINS);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let doc_bins: Vec<Vec<Vec<u64>>> = gram_lists.iter().map(|gl| vocab.to_bins(gl)).collect();

    // BTreeSet baseline 用: idf_map と btree_idf_jaccard クロージャ
    let idf_map: HashMap<String, f32> = vocab.df.iter().map(|(g, &d)| {
        let idf = ((n as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0;
        (g.clone(), idf)
    }).collect();
    let btree_idf_jaccard = |gi: &std::collections::BTreeSet<String>,
                              gj: &std::collections::BTreeSet<String>| -> f32 {
        let inter: f32 = gi.intersection(gj)
            .map(|g| { let v = idf_map.get(g).copied().unwrap_or(0.0); v * v }).sum();
        let si: f32 = gi.iter()
            .map(|g| { let v = idf_map.get(g).copied().unwrap_or(0.0); v * v }).sum();
        let sj: f32 = gj.iter()
            .map(|g| { let v = idf_map.get(g).copied().unwrap_or(0.0); v * v }).sum();
        let union = si + sj - inter;
        if union < 1e-9 { 0.0 } else { inter / union }
    };

    println!("=== 実験No.21: IDF shift+popcount 高速化 ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64", n, vocab.terms.len(), vocab.nw);
    println!("IDF bins: K={}  PPR λ={}", N_BINS, PPR_LAMBDA);
    println!();

    // ── A. 1ペア × 100,000 回: 3手法の速度比較 ──────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] 1ペア × 100,000回: 速度比較");
    let reps = 100_000usize;
    let (i0, j0) = (0, 1);

    let t = Instant::now();
    let mut r = 0.0f32;
    for _ in 0..reps { r = btree_idf_jaccard(&gram_lists[i0], &gram_lists[j0]); }
    let us_btree = t.elapsed().as_micros();

    let t = Instant::now();
    let mut s = 0.0f32;
    for _ in 0..reps { s = doc_bits[i0].jaccard_idf(&doc_bits[j0], &vocab.idf_sq); }
    let us_shift = t.elapsed().as_micros();

    let t = Instant::now();
    let mut b = 0.0f32;
    for _ in 0..reps {
        b = DocBits::jaccard_idf_bins(
            &doc_bins[i0], &doc_bins[j0], &vocab.bin_weights, vocab.nw,
        );
    }
    let us_bins = t.elapsed().as_micros();

    let t = Instant::now();
    let mut q = 0.0f32;
    for _ in 0..reps { q = doc_bits[i0].jaccard_binary(&doc_bits[j0]); }
    let us_bin = t.elapsed().as_micros();

    println!("  手法                  µs(合計)   速度比     score");
    println!("  ─────────────────────────────────────────────────");
    let row = |name: &str, us: u128, score: f32| {
        println!("  {:<22}{:>8}   {:>6.1}x   {:.5}",
            name, us, us_btree as f64 / us.max(1) as f64, score);
    };
    row("BTreeSet IDF (base)",  us_btree, r);
    row("Bitset shift+pop IDF", us_shift, s);
    row("Bins K=8 (近似)",      us_bins,  b);
    row("Binary popcount",      us_bin,   q);
    let diff = (r - s).abs();
    println!("  スコア誤差 (BTreeSet vs shift+pop): {:.2e}", diff);
    println!();

    // ── B. 全ペア M_doc 構築時間比較 ────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] 全 {}×{} ペア M_doc 構築時間", n, n);

    let t = Instant::now();
    let mut m_btree = vec![0.0f32; n * n];
    for i in 0..n { for j in i..n {
        let v = btree_idf_jaccard(&gram_lists[i], &gram_lists[j]);
        m_btree[i * n + j] = v; m_btree[j * n + i] = v;
    }}
    let ms_btree = t.elapsed().as_millis();

    let t = Instant::now();
    let mut m_shift = build_mdoc_idf(&doc_bits, &vocab, n);
    let ms_shift = t.elapsed().as_millis();

    let t = Instant::now();
    let mut m_bins = vec![0.0f32; n * n];
    for i in 0..n { for j in i..n {
        let v = DocBits::jaccard_idf_bins(
            &doc_bins[i], &doc_bins[j], &vocab.bin_weights, vocab.nw,
        );
        m_bins[i * n + j] = v; m_bins[j * n + i] = v;
    }}
    let ms_bins = t.elapsed().as_millis();

    println!("  手法                  ms     速度比");
    println!("  ─────────────────────────────────");
    println!("  BTreeSet IDF        {:>4}ms   1.0x", ms_btree);
    println!("  shift+pop IDF       {:>4}ms   {:.1}x",
        ms_shift, ms_btree as f64 / ms_shift.max(1) as f64);
    println!("  Bins K=8            {:>4}ms   {:.1}x",
        ms_bins, ms_btree as f64 / ms_bins.max(1) as f64);

    let avg_diff: f32 = m_btree.iter().zip(&m_shift)
        .map(|(a, b)| (a - b).abs()).sum::<f32>() / (n * n) as f32;
    println!("  BTreeSet vs shift+pop 平均絶対誤差: {:.2e}", avg_diff);
    println!();

    // ── C. ハブ度確認 ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] shift+pop IDF M_doc のハブ度");
    let (avg, max, max_i) = row_sum_stats(&m_shift, n);
    println!("  avg={:.3}  max={:.3}", avg, max);
    let mut hub_rank: Vec<(f32, usize)> = (0..n)
        .map(|i| (m_shift[i * n..(i + 1) * n].iter().sum::<f32>(), i))
        .collect();
    hub_rank.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    for (s, i) in hub_rank.iter().take(5) {
        println!("    [{:.4}] {}", s, shorten(texts[*i], 48));
    }
    let _ = max_i;
    println!();

    // ── D. PPR クエリ評価 ──────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] shift+pop IDF M_doc + 行正規化 + PPR(λ={})", PPR_LAMBDA);
    row_normalize(&mut m_shift, n);

    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];

    println!("  クエリ            (種別)   Gini  到達  top-3");
    println!("  ───────────────────────────────────────────────────────────");
    let mut gini_sum = 0.0f32;
    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let v0: Vec<f32> = doc_bits.iter()
            .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
            .collect();
        let vf = ppr(&v0, &m_shift, n, PPR_LAMBDA, PPR_STEPS);
        let g = gini(&vf);
        let rc = reach_count(&vf, 1e-9);
        let tk = top_k(&vf, &texts, 3);
        let ts: Vec<String> = tk.iter()
            .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 18)))
            .collect();
        println!("  {:14} ({:4})   {:.3}  {:3}   {}", q_text, label, g, rc, ts.join(" | "));
        gini_sum += g;
    }
    let avg_gini = gini_sum / queries.len() as f32;
    println!("  avg Gini = {:.3}", avg_gini);
    println!();

    // ── E. 最終サマリ ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] 速度 × 品質 サマリ");
    println!("  手法                       M_doc構築  avg Gini");
    println!("  ─────────────────────────────────────────────────");
    println!("  mask+L1 k=2  [実験18]        ~7ms    0.820  ← 参考");
    println!("  BTreeSet IDF [実験20]        {:>4}ms    0.489", ms_btree);
    println!("  shift+pop IDF [本実験]       {:>4}ms    {:.3}  ({:.1}x 高速)",
        ms_shift, avg_gini,
        ms_btree as f64 / ms_shift.max(1) as f64);
    println!("  bins K=8 近似               {:>4}ms", ms_bins);
    println!();
    println!("[shift+popcount の仕組み]");
    println!("  let mut bits = A & B;          // 積集合ビット列");
    println!("  while bits != 0 {{");
    println!("      let pos = trailing_zeros(bits);  // LSB 位置 ← shift 相当");
    println!("      sum += idf_sq[base + pos];       // 重み積算");
    println!("      bits &= bits - 1;                // LSB クリア");
    println!("  }}");
    println!("  heap 参照ゼロ / set-bit のみ走査 / キャッシュフレンドリー");
}
