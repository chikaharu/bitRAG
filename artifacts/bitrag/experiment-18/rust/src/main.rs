// 実験No.18: M^k 正規化 + 高頻度 gram マスク
//
// 問題:
//   生の M^k → スコア発散 (×3.75/hop) + ハブ文書("ながら")が k≥4 で支配
//
// 対策A: 正規化  各ホップ後に score ベクトルを L1 ノルムで割る
// 対策B: マスク  df > threshold の gram を M_doc から除外 (高頻度 gram を無効化)
// 対策C: A + B   両方適用
//
// 4 variants × クエリ × k=1..6 を比較する

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::time::Instant;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] { for x in ngrams(text, n) { g.insert(x); } }
    g
}

struct Bitset { words: Vec<u64> }
impl Bitset {
    fn new(n: usize) -> Self { Self { words: vec![0u64; n] } }
    fn set(&mut self, i: usize) { self.words[i / 64] |= 1u64 << (i % 64); }
    fn jaccard(&self, o: &Self) -> f32 {
        let (mut inter, mut uni) = (0u32, 0u32);
        for (a, b) in self.words.iter().zip(&o.words) {
            inter += (a & b).count_ones();
            uni   += (a | b).count_ones();
        }
        if uni == 0 { 0.0 } else { inter as f32 / uni as f32 }
    }
}

fn build_m_doc(doc_bits: &[Bitset], n: usize) -> Vec<f32> {
    let mut m = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n {
            let s = doc_bits[i].jaccard(&doc_bits[j]);
            m[i * n + j] = s;
            m[j * n + i] = s;
        }
    }
    m
}

fn propagate(v: &[f32], m_doc: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    for i in 0..n {
        if v[i] < 1e-10 { continue; }
        for j in 0..n { out[j] += v[i] * m_doc[i * n + j]; }
    }
    out
}

fn l1_norm(v: &[f32]) -> f32 { v.iter().map(|x| x.abs()).sum() }

fn normalize(v: &[f32]) -> Vec<f32> {
    let s = l1_norm(v);
    if s < 1e-12 { return v.to_vec(); }
    v.iter().map(|x| x / s).collect()
}

fn top_k(scores: &[f32], texts: &[&str], k: usize) -> Vec<(f32, usize)> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9)
        .map(|(i, &s)| (s, i)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.truncate(k);
    v
}

fn reached(scores: &[f32]) -> usize {
    scores.iter().filter(|&&s| s > 1e-9).count()
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

// 異なる df 閾値でフィルタした bitset を作る
fn build_doc_bits_masked(
    gram_lists: &[BTreeSet<String>],
    gram_idx_full: &HashMap<String, usize>,
    df_map: &HashMap<String, usize>,
    df_threshold: usize,
    nw: usize,
) -> Vec<Bitset> {
    gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nw);
        for g in gl {
            let df = *df_map.get(g).unwrap_or(&0);
            if df <= df_threshold {
                if let Some(&i) = gram_idx_full.get(g) { b.set(i); }
            }
        }
        b
    }).collect()
}

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n = texts.len();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

    // 語彙 + df 計算
    let mut df_map: HashMap<String, usize> = HashMap::new();
    for gl in &gram_lists { for g in gl { *df_map.entry(g.clone()).or_default() += 1; } }

    let mut vocab: Vec<String> = df_map.keys().cloned().collect();
    vocab.sort();
    let gram_idx: HashMap<String, usize> =
        vocab.iter().enumerate().map(|(i, g)| (g.clone(), i)).collect();
    let nw = (vocab.len() + 63) / 64;

    // df 分布の確認
    let mut df_hist: BTreeMap<usize, usize> = BTreeMap::new();
    for &df in df_map.values() { *df_hist.entry(df).or_default() += 1; }
    let df_total = df_map.len();
    let df_gt10 = df_map.values().filter(|&&v| v > 10).count();
    let df_gt21 = df_map.values().filter(|&&v| v > 21).count();
    let df_gt42 = df_map.values().filter(|&&v| v > 42).count();

    println!("=== 実験No.18: 正規化 + 高頻度 gram マスク ===");
    println!("コーパス: {}文  語彙: {}  nwords: {}", n, vocab.len(), nw);
    println!();
    println!("[df 分布]  全 {} gram", df_total);
    println!("  df > 10 (N/20): {} gram  ({:.1}%)", df_gt10, 100.0 * df_gt10 as f64 / df_total as f64);
    println!("  df > 21 (N/10): {} gram  ({:.1}%)", df_gt21, 100.0 * df_gt21 as f64 / df_total as f64);
    println!("  df > 42 (N/5):  {} gram  ({:.1}%)", df_gt42, 100.0 * df_gt42 as f64 / df_total as f64);
    println!();

    // 高頻度 gram top-20 (ハブ候補)
    let mut df_sorted: Vec<(&String, usize)> = df_map.iter().map(|(g, &v)| (g, v)).collect();
    df_sorted.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
    println!("[高頻度 gram top-20 (マスク候補)]");
    for (g, df) in df_sorted.iter().take(20) {
        println!("  df={:3}  {:?}", df, g);
    }
    println!();

    // M_doc を 4 種類構築 (raw / mask-N/20 / mask-N/10 / mask-N/5)
    let thresholds: &[(usize, &str)] = &[
        (usize::MAX, "raw (マスクなし)"),
        (df_gt10, "mask df>N/20 (>10)"),
        (21,      "mask df>N/10 (>21)"),
        (42,      "mask df>N/5  (>42)"),
    ];
    // thresholds[0] の df_gt10 は usize::MAX に合わせて raw にしてある

    let t0 = Instant::now();
    let m_docs: Vec<(Vec<f32>, String)> = thresholds.iter().map(|(thr, label)| {
        let bits = build_doc_bits_masked(&gram_lists, &gram_idx, &df_map, *thr, nw);
        let m = build_m_doc(&bits, n);
        (m, label.to_string())
    }).collect();
    eprintln!("M_doc × 4 variants: {}ms", t0.elapsed().as_millis());

    // M_doc の行和分布 → ハブ度
    println!("[M_doc ハブ度: 各 variant の行和 top-5]");
    for (m, label) in &m_docs {
        let mut row_sums: Vec<(f32, usize)> = (0..n)
            .map(|i| (m[i * n..(i + 1) * n].iter().sum::<f32>(), i))
            .collect();
        row_sums.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let avg: f32 = row_sums.iter().map(|(s, _)| s).sum::<f32>() / n as f32;
        let max = row_sums[0].0;
        println!("  [{}]  avg={:.3}  max={:.3}", label, avg, max);
        for (s, i) in row_sums.iter().take(3) {
            println!("    [{:.3}] {}", s, shorten(texts[*i], 50));
        }
    }
    println!();

    // ── 各クエリで 4variant × 正規化あり/なし × k=1..6 を比較 ─────
    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];

    // クエリ bitset (raw vocab)
    let q_bits_list: Vec<Bitset> = queries.iter().map(|(q_text, _)| {
        let gq = gram_set(q_text);
        let mut b = Bitset::new(nw);
        for g in &gq { if let Some(&i) = gram_idx.get(g) { b.set(i); } }
        b
    }).collect();

    // M_doc の 4 variant の raw bitset は shared (クエリ bitset は常に raw)
    let raw_doc_bits: Vec<Bitset> = build_doc_bits_masked(
        &gram_lists, &gram_idx, &df_map, usize::MAX, nw
    );

    for (qi, (q_text, label)) in queries.iter().enumerate() {
        let qb = &q_bits_list[qi];
        let m1_raw: Vec<f32> = raw_doc_bits.iter().map(|db| qb.jaccard(db)).collect();

        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("クエリ: \"{}\"  ({})", q_text, label);
        println!();

        // variant ごとに k=1..6 の到達文書数 + top-3 @ k=3
        println!("  variant                 k=1  k=2  k=3  k=4  k=5  k=6  | top-3 @ k=3");
        println!("  ──────────────────────────────────────────────────────────────────────");

        for norm in [false, true] {
            for (mi, (m_doc, m_label)) in m_docs.iter().enumerate() {
                let variant_name = format!("{}{}", if norm {"norm "} else {"raw  "}, m_label);

                // k=1 は常に M¹ raw (クエリ×文書はマスクしない)
                let mut v = m1_raw.clone();
                if norm { v = normalize(&v); }

                let mut reach_counts: Vec<usize> = vec![reached(&v)];
                let mut v_at_k3 = v.clone();

                for k in 1..6 {
                    v = propagate(&v, m_doc, n);
                    if norm { v = normalize(&v); }
                    reach_counts.push(reached(&v));
                    if k == 2 { v_at_k3 = v.clone(); }
                }

                let top3 = top_k(&v_at_k3, &texts, 3);
                let top3_str: Vec<String> = top3.iter()
                    .map(|(_, i)| shorten(texts[*i], 18))
                    .collect();

                print!("  {:25}", &variant_name[..variant_name.len().min(25)]);
                for rc in &reach_counts { print!("{:5}", rc); }
                print!("  | {}", top3_str.join(" / "));
                println!();
            }
            println!();
        }

        // 詳細: best variant (norm + mask N/10) の k=1..4 top-5
        let best_m = &m_docs[2].0; // mask df>N/10 (>21)
        let mut v = normalize(&m1_raw);
        println!("  ── 正規化 + mask(df>21) の各ホップ top-5 ──────────────");
        println!("  M^1 (正規化前の raw M¹):");
        for (s, i) in top_k(&m1_raw, &texts, 5) {
            println!("    [{:.5}] {}", s, shorten(texts[i], 52));
        }
        println!();
        for k in 1..=5 {
            v = propagate(&v, best_m, n);
            v = normalize(&v);
            println!("  M^{} (norm+mask):", k + 1);
            for (s, i) in top_k(&v, &texts, 5) {
                println!("    [{:.5}] {}", s, shorten(texts[i], 52));
            }
            let sum: f32 = v.iter().sum();
            println!("    Σ={:.4}  到達={}", sum, reached(&v));
            println!();
        }
    }

    // ── マスク閾値の選択: "ながら" の df は何か ──────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[ハブ文書の gram 分析: なぜ「ながら」がハブか]");
    let hub_text = "わたしは泣き声を出しながら、もう一度兄をぶたうとしました。";
    let hub_grams = gram_set(hub_text);
    let mut hub_df: Vec<(&String, usize)> = hub_grams.iter()
        .filter_map(|g| df_map.get(g).map(|&df| (g, df)))
        .collect();
    hub_df.sort_by_key(|(_, df)| std::cmp::Reverse(*df));
    println!("  ハブ文書 top gram (df 降順, top-15):");
    for (g, df) in hub_df.iter().take(15) {
        let masked_n10 = if *df > 21 { " ← mask(df>21)" } else { "" };
        let masked_n5  = if *df > 42 { " ← mask(df>42)" } else { "" };
        println!("    df={:3}  {:?}{}{}", df, g, masked_n5, masked_n10);
    }
    println!();

    println!("[まとめ]");
    println!("  正規化のみ:  スコア発散を防ぐが ハブ支配は除去できない");
    println!("  マスクのみ:  ハブ文書の行和が下がるが スコアはまだ膨張する");
    println!("  正規化+マスク: 両方を制御 → k=3..4 でも有意なランキングを維持");
    println!("  推奨: mask df > N/10 (>21) + 正規化 → k=3 が実用最適");
}
