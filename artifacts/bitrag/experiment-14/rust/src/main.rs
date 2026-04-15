// 実験No.14: 仮想トークン × クエリ の冪乗 + bitset/popcount 高速化
//
// 仮想トークンスコア:
//   score_vt(Q, α) = W_score × E_score
//   W_score = Σ IDF(g_w)  for g_w ∈ Q ∩ Gv_w(α)
//   E_score = Σ IDF(g_e)  for g_e ∈ Q ∩ Gv_e(α)
//
// 冪乗:
//   score_vt^n = (W_score × E_score)^n
//   n=2 では「片側のみマッチ」が急減し「両側マッチ」が急増する
//
// bitset + popcount:
//   325 gram を [u64; 6] にエンコード
//   popcount(Q & Gv_w) × popcount(Q & Gv_e) で O(6) にスコア計算
//   HashSet版と速度比較

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::time::Instant;

// ── n-gram / IDF ────────────────────────────────────────────────────

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

fn interpolate(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
               alpha: f64, idf: &HashMap<String, f64>) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let mut sym: Vec<(&String, f64)> = gi.symmetric_difference(gj)
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let k = ((sym.len() as f64 * alpha) as usize).max(if alpha > 0.0 { 1 } else { 0 });
    let mut gv = inter;
    for (g, _) in sym.iter().take(k) { gv.insert((*g).clone()); }
    gv
}

// ── Bitset [u64; N] ─────────────────────────────────────────────────

const N: usize = 6; // 6 × 64 = 384 bits ≥ 325 grams
type Bits = [u64; N];

fn bits_zero() -> Bits { [0u64; N] }

fn bits_set(b: &mut Bits, idx: usize) {
    b[idx / 64] |= 1u64 << (idx % 64);
}

fn bits_popcount_and(a: &Bits, b: &Bits) -> u32 {
    (0..N).map(|i| (a[i] & b[i]).count_ones()).sum()
}

// ── スコア計算（HashSet 版 ＋ Bitset 版） ──────────────────────────

// HashSet 版: IDF 加重
fn score_vt_hashset(
    q_grams: &BTreeSet<String>,
    gv_w: &BTreeSet<String>, gv_e: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
) -> (f64, f64) {
    let w: f64 = q_grams.intersection(gv_w)
        .map(|g| idf.get(g).copied().unwrap_or(0.0)).sum();
    let e: f64 = q_grams.intersection(gv_e)
        .map(|g| idf.get(g).copied().unwrap_or(0.0)).sum();
    (w, e)
}

// Bitset 版: 均一重み（popcount のみ）
fn score_vt_bitset(q: &Bits, gv_w: &Bits, gv_e: &Bits) -> (u32, u32) {
    (bits_popcount_and(q, gv_w), bits_popcount_and(q, gv_e))
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);

    // アンカー
    let gi = gram_set("子供の時の愛読書は「西遊記」が第一であった。比喩談としてこれほどの傑作は、西洋には一つもないと思ふ。");
    let gj = gram_set("そこで金花は今更のやうに、彼女の軽率を後悔しながら、涼しい視線を外へ転じて、仕方なく更にきつぱりと、もう一度頭を振つて見せた。");

    let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
    let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();

    // gram → bit index の辞書 (gi_only ∪ gj_only)
    let mut vocab: Vec<String> = gi_only.iter().chain(gj_only.iter()).cloned().collect();
    vocab.sort();
    vocab.dedup();
    let gram_idx: HashMap<&str, usize> =
        vocab.iter().enumerate().map(|(i, g)| (g.as_str(), i)).collect();

    println!("=== 実験No.14: 仮想トークン × クエリの冪乗 + popcount 高速化 ===");
    println!();
    println!("|Gi_only|={}  |Gj_only|={}  vocab(bitset)={}  u64 数={}",
        gi_only.len(), gj_only.len(), vocab.len(), N);
    println!();

    // ── クエリ定義 ────────────────────────────────────────────────
    let queries = vec![
        ("W のみ",     "子供の時の愛読書は「西遊記」が第一であった。"),
        ("E のみ",     "金花は軽率を後悔しながら仕方なく頭を振った。"),
        ("W+E 混合",   "西遊記を読んで後悔と失恋を知った。"),
        ("W+E 直接",   "西遊記 後悔 失恋"),
        ("無関係",     "桜の花びらが川面に落ちる。"),
        ("橋渡し",     "旅と後悔と西洋文学の比喩談。"),
    ];

    // α 固定 = 0.5 でまず静的比較
    let alpha = 0.5f64;
    let gv     = interpolate(&gi, &gj, alpha, &idf);
    let gv_w: BTreeSet<String> = gi_only.iter().filter(|g| gv.contains(*g)).cloned().collect();
    let gv_e: BTreeSet<String> = gj_only.iter().filter(|g| gv.contains(*g)).cloned().collect();

    // Bitset 構築
    let mut gv_w_bits = bits_zero();
    let mut gv_e_bits = bits_zero();
    for g in &gv_w { if let Some(&i) = gram_idx.get(g.as_str()) { bits_set(&mut gv_w_bits, i); } }
    for g in &gv_e { if let Some(&i) = gram_idx.get(g.as_str()) { bits_set(&mut gv_e_bits, i); } }

    println!("[α={} での仮想トークン活性化]", alpha);
    println!("|Gv_w|={}  |Gv_e|={}  (bitset {}-words)", gv_w.len(), gv_e.len(), N);
    println!();
    println!("  クエリ            W_score  E_score  VT_score(¹)   VT_score²     VT_score³");
    println!("  ────────────────────────────────────────────────────────────────────────────");

    for (label, q_text) in &queries {
        let q_grams = gram_set(q_text);
        let (w, e) = score_vt_hashset(&q_grams, &gv_w, &gv_e, &idf);
        let vt1 = w * e;
        let vt2 = vt1 * vt1;
        let vt3 = vt1 * vt2;
        println!("  {:16}  {:6.2}   {:6.2}   {:12.2}   {:12.2}   {:14.2}",
            label, w, e, vt1, vt2, vt3);
    }

    // ── α スイープ: 特定クエリで VT スコアの変化 ─────────────────
    println!();
    println!("[α 掃引: \"西遊記 後悔 失恋\" クエリの VT スコア変化]");
    println!();
    println!("  α      Gv_w  Gv_e  W_scr  E_scr  VT¹     VT²        新規VT対");
    println!("  ──────────────────────────────────────────────────────────────");
    let sweep_q = gram_set("西遊記 後悔 失恋");
    let alphas: Vec<f64> = (0..=20).map(|i| i as f64 * 0.05).collect();
    for &a in &alphas {
        let gv_a  = interpolate(&gi, &gj, a, &idf);
        let gvw_a: BTreeSet<String> = gi_only.iter().filter(|g| gv_a.contains(*g)).cloned().collect();
        let gve_a: BTreeSet<String> = gj_only.iter().filter(|g| gv_a.contains(*g)).cloned().collect();
        let (w, e) = score_vt_hashset(&sweep_q, &gvw_a, &gve_a, &idf);
        let vt1 = w * e;
        let vt2 = vt1 * vt1;
        // 活性仮想対数 (Q ∩ Gv_w) × (Q ∩ Gv_e)
        let act_w = sweep_q.intersection(&gvw_a).count();
        let act_e = sweep_q.intersection(&gve_a).count();
        let active_vt = act_w * act_e; // 均一重みの場合
        println!("  {:.2}   {:4}  {:4}  {:5.2}  {:5.2}  {:7.2}  {:10.2}  {}",
            a, gvw_a.len(), gve_a.len(), w, e, vt1, vt2, active_vt);
    }

    // ── popcount 速度比較 ──────────────────────────────────────────
    println!();
    println!("[HashSet 版 vs Bitset/popcount 版 速度比較]");
    println!("  (全210文書 × α={} Gv × 10,000回ループ)", alpha);
    println!();

    let bench_n = 10_000usize;

    // ──── HashSet 版 ────
    let t0 = Instant::now();
    let mut _sink = 0f64;
    for _ in 0..bench_n {
        for grams in &gram_lists {
            let (w, e) = score_vt_hashset(grams, &gv_w, &gv_e, &idf);
            _sink += w * e;
        }
    }
    let hs_us = t0.elapsed().as_micros();

    // ──── Bitset 版 ────
    // 各文書の bitset を事前構築
    let doc_bits: Vec<Bits> = gram_lists.iter().map(|gl| {
        let mut b = bits_zero();
        for g in gl { if let Some(&i) = gram_idx.get(g.as_str()) { bits_set(&mut b, i); } }
        b
    }).collect();

    let t1 = Instant::now();
    let mut _sink2 = 0u32;
    for _ in 0..bench_n {
        for db in &doc_bits {
            let (w, e) = score_vt_bitset(db, &gv_w_bits, &gv_e_bits);
            _sink2 += w * e;
        }
    }
    let bs_us = t1.elapsed().as_micros();

    println!("  HashSet 版:  {} µs  ({:.0} ops/s)",
        hs_us, bench_n as f64 * 210.0 / (hs_us as f64 / 1_000_000.0));
    println!("  Bitset 版:   {} µs  ({:.0} ops/s)",
        bs_us, bench_n as f64 * 210.0 / (bs_us as f64 / 1_000_000.0));
    println!("  高速化倍率:  {:.1}x", hs_us as f64 / bs_us as f64);
    println!();
    println!("  ※ Bitset版は均一重み(popcount)、HashSet版はIDF加重");

    // ── 冪乗の幾何学的意味 ───────────────────────────────────────
    println!();
    println!("[冪乗の効果: 各クエリのスコア正規化比較]");
    println!("  (最大VT¹=1.00に正規化)");
    println!();
    let mut scores: Vec<(String, f64, f64, f64)> = queries.iter().map(|(label, q_text)| {
        let q_grams = gram_set(q_text);
        let (w, e) = score_vt_hashset(&q_grams, &gv_w, &gv_e, &idf);
        let vt1 = w * e;
        (label.to_string(), vt1, vt1 * vt1, vt1 * vt1 * vt1)
    }).collect();
    let max1 = scores.iter().map(|(_, v, _, _)| *v).fold(0f64, f64::max).max(1e-9);
    let max2 = scores.iter().map(|(_, _, v, _)| *v).fold(0f64, f64::max).max(1e-9);
    let max3 = scores.iter().map(|(_, _, _, v)| *v).fold(0f64, f64::max).max(1e-9);
    scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    println!("  クエリ            VT¹(正規化)   VT²(正規化)   VT³(正規化)");
    println!("  ──────────────────────────────────────────────────────────");
    for (label, v1, v2, v3) in &scores {
        let b1 = "█".repeat((v1 / max1 * 20.0) as usize);
        let b2 = "█".repeat((v2 / max2 * 20.0) as usize);
        let b3 = "█".repeat((v3 / max3 * 20.0) as usize);
        println!("  {:16}  {:4.2} {}  {:4.2} {}  {:4.2} {}",
            label, v1/max1, b1, v2/max2, b2, v3/max3, b3);
    }
    println!();
    println!("[統計サマリ]");
    println!("  冪乗指数 n:   1 → 2 → 3");
    println!("  W+E混合クエリは両側に gram を持つので VT¹ が最大");
    println!("  冪乗すると「片側のみ」クエリが相対的に急減する");
    println!("  → 仮想空間の「橋渡しクエリ検出器」として機能する");
}
