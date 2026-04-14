// 実験No.16: クエリ×文書の類似度行列の冪乗 + bitset/popcount
//
// クエリが OOV トークンを含む場合、直接マッチ (M¹) は失敗する。
// 2ホップ (M²) は「クエリ→中間文書→目標文書」の経路を使って救済する。
//
// M¹[q][i]  = jaccard(G_q, G_i)                    (bitset popcount)
// M_doc[i][j] = jaccard(G_i, G_j)                   (事前計算)
// M²[q][j]  = Σ_i  M¹[q][i] × M_doc[i][j]          (行列積)
//
// 速度比較: HashSet vs [u64; NWORDS] bitset で M¹ を計算

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::time::Instant;

// ── n-gram ──────────────────────────────────────────────────────────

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
    for gl in gram_lists { for g in gl { *df.entry(g.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ── Bitset ──────────────────────────────────────────────────────────

struct Bitset {
    words: Vec<u64>,
    nwords: usize,
}

impl Bitset {
    fn new(nwords: usize) -> Self { Self { words: vec![0u64; nwords], nwords } }
    fn set(&mut self, idx: usize) { self.words[idx / 64] |= 1u64 << (idx % 64); }
    fn and_count(&self, other: &Self) -> u32 {
        self.words.iter().zip(&other.words).map(|(a, b)| (a & b).count_ones()).sum()
    }
    fn or_count(&self, other: &Self) -> u32 {
        self.words.iter().zip(&other.words).map(|(a, b)| (a | b).count_ones()).sum()
    }
    fn jaccard(&self, other: &Self) -> f32 {
        let inter = self.and_count(other);
        let union = self.or_count(other);
        if union == 0 { 0.0 } else { inter as f32 / union as f32 }
    }
}

// ── HashSet Jaccard ──────────────────────────────────────────────────

fn jaccard_hs(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f32 {
    let inter = a.intersection(b).count();
    let union = a.len() + b.len() - inter;
    if union == 0 { 0.0 } else { inter as f32 / union as f32 }
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n_docs = texts.len();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);

    // ── 全 gram を語彙化 ───────────────────────────────────────────
    let mut vocab: Vec<String> = {
        let mut v: BTreeSet<String> = BTreeSet::new();
        for gl in &gram_lists { for g in gl { v.insert(g.clone()); } }
        v.into_iter().collect()
    };
    vocab.sort();
    let gram_idx: HashMap<&str, usize> =
        vocab.iter().enumerate().map(|(i, g)| (g.as_str(), i)).collect();
    let nwords = (vocab.len() + 63) / 64;

    println!("=== 実験No.16: M² 類似度行列冪乗 + bitset/popcount ===");
    println!("コーパス: {}文  語彙: {}  bitset語長: {} u64", n_docs, vocab.len(), nwords);
    println!();

    // ── 全文書 bitset 構築 ────────────────────────────────────────
    let doc_bits: Vec<Bitset> = gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nwords);
        for g in gl { if let Some(&i) = gram_idx.get(g.as_str()) { b.set(i); } }
        b
    }).collect();

    // ── M_doc[i][j] = jaccard(D_i, D_j)  事前計算 ───────────────
    println!("M_doc ({}×{}) 事前計算中…", n_docs, n_docs);
    let t_pre = Instant::now();
    let mut m_doc: Vec<f32> = vec![0.0; n_docs * n_docs];
    for i in 0..n_docs {
        for j in i..n_docs {
            let s = doc_bits[i].jaccard(&doc_bits[j]);
            m_doc[i * n_docs + j] = s;
            m_doc[j * n_docs + i] = s;
        }
    }
    let pre_ms = t_pre.elapsed().as_millis();
    println!("  完了: {}ms  ({} ペア × {} u64 AND/OR)", pre_ms,
        n_docs * (n_docs + 1) / 2, nwords);
    println!();

    // ── OOV 検出関数 ─────────────────────────────────────────────
    let detect_oov = |q_text: &str| -> (BTreeSet<String>, Vec<String>) {
        let gq = gram_set(q_text);
        let oov: Vec<String> = gq.iter()
            .filter(|g| !gram_idx.contains_key(g.as_str()))
            .cloned().collect();
        (gq, oov)
    };

    // ── クエリ定義 ─────────────────────────────────────────────────
    let queries = vec![
        ("OOV=0  直接マッチ",  "西遊記 比喩談"),
        ("OOV=多  失恋を含む", "失恋 西遊記"),
        ("OOV=多  完全OOV",   "失恋 無常 寂滅"),
        ("OOV=0  後悔 別れ",  "後悔 別れ"),
    ];

    for (label, q_text) in &queries {
        let (gq, oov) = detect_oov(q_text);

        println!("════════════════════════════════════════════════════════");
        println!("[クエリ: \"{}\"  ({})]", q_text, label);
        println!("  |G_q|={}  OOV gram 数={}", gq.len(), oov.len());
        if !oov.is_empty() {
            let show: Vec<&str> = oov.iter().take(6).map(|s| s.as_str()).collect();
            println!("  OOV例: {:?}", show);
        }
        println!();

        // ── M¹ 計算 (bitset Jaccard) ────────────────────────────
        let mut q_bits = Bitset::new(nwords);
        for g in &gq { if let Some(&i) = gram_idx.get(g.as_str()) { q_bits.set(i); } }

        let m1: Vec<f32> = doc_bits.iter()
            .map(|db| q_bits.jaccard(db))
            .collect();

        // ── M² 計算 (M¹ · M_doc) ────────────────────────────────
        let mut m2: Vec<f32> = vec![0.0; n_docs];
        for i in 0..n_docs {
            if m1[i] < 1e-9 { continue; }
            for j in 0..n_docs {
                m2[j] += m1[i] * m_doc[i * n_docs + j];
            }
        }

        // ── M³ 計算 (M² · M_doc) ────────────────────────────────
        let mut m3: Vec<f32> = vec![0.0; n_docs];
        for i in 0..n_docs {
            if m2[i] < 1e-9 { continue; }
            for j in 0..n_docs {
                m3[j] += m2[i] * m_doc[i * n_docs + j];
            }
        }

        // top-5 ランキング
        let topk = |scores: &Vec<f32>, k: usize| -> Vec<(f32, usize)> {
            let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
                .map(|(i, &s)| (s, i)).filter(|(s, _)| *s > 0.0).collect();
            v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            v.truncate(k);
            v
        };

        let top1 = topk(&m1, 5);
        let top2 = topk(&m2, 5);
        let top3 = topk(&m3, 5);

        // M¹ にいて M² にいない (消えた)
        let in_m1: BTreeSet<usize> = top1.iter().map(|(_, i)| *i).collect();
        let in_m2: BTreeSet<usize> = top2.iter().map(|(_, i)| *i).collect();
        let rescued: Vec<usize> = top2.iter().map(|(_, i)| *i)
            .filter(|i| !in_m1.contains(i)).collect();
        let dropped: Vec<usize> = top1.iter().map(|(_, i)| *i)
            .filter(|i| !in_m2.contains(i)).collect();

        println!("  M¹ top-5 (直接 Jaccard):");
        if top1.is_empty() {
            println!("    （スコア > 0 の文書なし）");
        }
        for (s, i) in &top1 {
            println!("    [{:.4}] {}", s, shorten(texts[*i], 55));
        }
        println!();
        println!("  M² top-5 (2ホップ):");
        if top2.is_empty() {
            println!("    （スコア > 0 の文書なし）");
        }
        for (s, i) in &top2 {
            let mark = if rescued.contains(i) { " ★救済" } else { "" };
            println!("    [{:.4}] {}{}", s, shorten(texts[*i], 55), mark);
        }
        println!();
        if !rescued.is_empty() {
            println!("  ★ M¹=0 → M² で救済された文書:");
            for i in &rescued {
                println!("       {}", shorten(texts[*i], 65));
            }
        }
        if !dropped.is_empty() {
            println!("  ↓ M¹ top → M² では順位外:");
            for i in &dropped {
                println!("       {}", shorten(texts[*i], 65));
            }
        }
        println!();
        println!("  M³ top-3 (3ホップ):");
        for (s, i) in top3.iter().take(3) {
            println!("    [{:.4}] {}", s, shorten(texts[*i], 55));
        }
        println!();
    }

    // ── 速度比較 ──────────────────────────────────────────────────
    println!("════════════════════════════════════════════════════════");
    println!("[速度比較: HashSet Jaccard vs Bitset Jaccard (M¹ 計算)]");
    println!("  全{}文書, 10,000ループ", n_docs);
    println!();
    let bench_n = 10_000usize;
    let bench_q_gs = gram_set("失恋 西遊記");
    let mut bench_q_bits = Bitset::new(nwords);
    for g in &bench_q_gs {
        if let Some(&i) = gram_idx.get(g.as_str()) { bench_q_bits.set(i); }
    }

    // HashSet
    let t0 = Instant::now();
    let mut _s0 = 0f32;
    for _ in 0..bench_n {
        for gl in &gram_lists { _s0 += jaccard_hs(&bench_q_gs, gl); }
    }
    let hs_us = t0.elapsed().as_micros();

    // Bitset
    let t1 = Instant::now();
    let mut _s1 = 0f32;
    for _ in 0..bench_n {
        for db in &doc_bits { _s1 += bench_q_bits.jaccard(db); }
    }
    let bs_us = t1.elapsed().as_micros();

    println!("  HashSet: {:>10} µs  ({:.0} ops/s)",
        hs_us, bench_n as f64 * n_docs as f64 / (hs_us as f64 / 1_000_000.0));
    println!("  Bitset:  {:>10} µs  ({:.0} ops/s)",
        bs_us, bench_n as f64 * n_docs as f64 / (bs_us as f64 / 1_000_000.0));
    println!("  高速化:  {:.1}x", hs_us as f64 / bs_us.max(1) as f64);
    println!();

    // ── IDF 加重版 M¹ との比較 ────────────────────────────────────
    println!("[IDF加重 M¹ vs Jaccard M¹ (クエリ \"失恋 西遊記\")]");
    println!();
    let q_idf = gram_set("失恋 西遊記");
    let mut idf_scores: Vec<(f64, usize)> = gram_lists.iter().enumerate()
        .map(|(i, gl)| {
            let s: f64 = q_idf.intersection(gl)
                .map(|g| idf.get(g).copied().unwrap_or(0.0)).sum();
            (s, i)
        })
        .filter(|(s, _)| *s > 0.0).collect();
    idf_scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("  IDF加重 top-5:");
    for (s, i) in idf_scores.iter().take(5) {
        println!("    [{:.2}] {}", s, shorten(texts[*i], 55));
    }
    println!();

    // ── 統計サマリ ────────────────────────────────────────────────
    println!("[統計サマリ]");
    println!("  M_doc 計算時間: {}ms", pre_ms);
    println!("  M¹ bitset 速度: {:.0} ops/s", n_docs as f64 * bench_n as f64
        / (bs_us.max(1) as f64 / 1_000_000.0));
    println!("  M² 計算量: {}² = {} 浮動小数積", n_docs, n_docs * n_docs);
    println!();
    println!("  OOV 救済の仕組み:");
    println!("    M¹[q][i] > 0  ← クエリと D_i に共通gramあり (部分マッチ)");
    println!("    M_doc[i][j] > 0  ← D_i と D_j に共通gramあり (文書間類似)");
    println!("    M²[q][j] = Σ_i M¹[q][i] × M_doc[i][j]  ← 2ホップ伝播");
    println!("    → j が q と直接 gram を共有しなくても M²[q][j] > 0 になる");
}
