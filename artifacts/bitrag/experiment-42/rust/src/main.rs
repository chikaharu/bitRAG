/// 実験No.42: 最強アルゴリズム — 2段階パイプライン
///
/// 各実験知見の統合:
///   E38: char 2+3g, 4096bit bloom → 高速候補絞り込み (r=0.984, 2300µs)
///   E32: exact Jaccard を top-K のみに適用 → 精度回復
///   E37: n=12 スイートスポット確認済み
///   E30: 位置シフトを最終 top-10 に適用 (optional)
///
/// パイプライン:
///   [全文書] --Stage1:bloom--> [top-K候補] --Stage2:exact--> [top-10]
///
/// 評価:
///   Precision@10 = |2stage_top10 ∩ exact_top10| / 10
///   Speed = stage1_time + stage2_time  (vs exact-all)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use std::collections::BTreeSet;
use std::time::Instant;

const CORPUS:      &str   = "corpus_en.txt";
const BLOOM_BITS:  usize  = 4096;
const SAMPLE_Q:    usize  = 200;   // クエリサンプル数
const TOP_N:       usize  = 10;    // Precision@10
const K_LIST:      &[usize] = &[10, 20, 50, 100, 200, 500];
const QUERIES: &[&str] = &[
    "In the beginning God created heaven earth",
    "love thy neighbour as thyself",
    "wisdom understanding knowledge",
    "fire brimstone darkness weeping gnashing",
    "bread wine body blood covenant",
    "the LORD is my shepherd",
    "forgive us our trespasses",
    "blessed are the pure in heart",
    "seek and ye shall find",
    "the word was made flesh",
];

fn main() {
    println!("=== 実験No.42: 最強アルゴリズム — 2段階パイプライン ===\n");

    // ── データ読み込み ─────────────────────────────────────────────────────
    let t0 = Instant::now();
    let sentences = load_corpus(CORPUS);
    let n = sentences.len();
    let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gram_set(s)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    println!("コーパス: {}文書  vocab: {} gram  読込: {}ms\n",
        n, vocab.terms.len(), t0.elapsed().as_millis());

    // ── Index 構築 ─────────────────────────────────────────────────────────
    // exact: 語彙ビット配列
    let t1 = Instant::now();
    let exact_docs: Vec<Vec<u64>> = gsets.iter()
        .map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let exact_build_ms = t1.elapsed().as_millis();

    // bloom: char 2+3g, 4096bit
    let t2 = Instant::now();
    let bloom_docs: Vec<Vec<u64>> = sentences.iter()
        .map(|s| merged_char_filter(s, 2, 3, BLOOM_BITS)).collect();
    let bloom_build_ms = t2.elapsed().as_millis();

    // byte bloom: byte 1..8, 4096bit (言語非依存)
    let t3 = Instant::now();
    let byte_bloom_docs: Vec<Vec<u64>> = sentences.iter()
        .map(|s| merged_filter(s.as_bytes(), 1, 8, BLOOM_BITS)).collect();
    let byte_bloom_ms = t3.elapsed().as_millis();

    println!("Index 構築時間:");
    println!("  exact (vocab bitarray):    {}ms  {} KB/doc",
        exact_build_ms, vocab.nw * 8 / 1024 + 1);
    println!("  bloom (char 2+3g 4096bit): {}ms  {} B/doc",
        bloom_build_ms, BLOOM_BITS / 8);
    println!("  byte  (byte 1..8 4096bit): {}ms  {} B/doc\n",
        byte_bloom_ms, BLOOM_BITS / 8);

    // ── Part 1: K別 Precision@10 と速度 ─────────────────────────────────
    println!("── Part 1: K別 パイプライン評価 ───────────────────────────────────────");
    println!("            ┌──────────────────── char bloom 2+3g ───────────────────────┐");
    println!("   K     Prec@10   Recall@K  stage1(µs) stage2(µs) total(µs)  speedup");
    println!("  ───────────────────────────────────────────────────────────────────────");

    // exact-all の速度・ランキング (基準)
    let (exact_top10_list, exact_us) = bench_exact_all(&exact_docs, QUERIES, &vocab);

    for &k in K_LIST {
        let (prec, recall, s1_us, s2_us) =
            eval_pipeline(&bloom_docs, &exact_docs, QUERIES, &vocab, k, TOP_N);
        let total_us = s1_us + s2_us;
        let speedup = exact_us / total_us;
        println!("  {:4}   {:6.3}     {:6.3}    {:8.1}   {:8.1}  {:8.1}   {:6.1}×",
            k, prec, recall, s1_us, s2_us, total_us, speedup);
        let _ = exact_top10_list; // suppress unused
    }

    println!();
    println!("  exact-all (参照):                         {:8.1}µs              1.0×", exact_us);

    println!();

    // ── Part 2: bloom種別比較 (K=50 固定) ────────────────────────────────
    println!("── Part 2: bloom種別 × K=50 ───────────────────────────────────────────");
    println!("  bloom種           Prec@10  Recall@50  stage1(µs)  total(µs)  speedup");
    println!("  ─────────────────────────────────────────────────────────────────────");

    let schemes: &[(&str, &Vec<Vec<u64>>)] = &[
        ("char 2+3g 4096bit", &bloom_docs),
        ("byte 1..8 4096bit", &byte_bloom_docs),
    ];
    for &(label, bdocs) in schemes {
        let (prec, recall, s1_us, s2_us) =
            eval_pipeline(bdocs, &exact_docs, QUERIES, &vocab, 50, TOP_N);
        let total_us = s1_us + s2_us;
        println!("  {:20}  {:5.3}    {:5.3}     {:8.1}   {:8.1}   {:6.1}×",
            label, prec, recall, s1_us, total_us, exact_us / total_us);
    }

    println!();

    // ── Part 3: bloom bit数 × K=50 ──────────────────────────────────────
    println!("── Part 3: bloom bit数 sweep × K=50 (char 2+3g) ───────────────────────");
    println!("  bits    Prec@10  Recall@50  stage1(µs)  total(µs)  speedup");
    println!("  ──────────────────────────────────────────────────────────");
    for &bits in &[512usize, 1024, 2048, 4096, 8192, 16384] {
        let bdocs: Vec<Vec<u64>> = sentences.iter()
            .map(|s| merged_char_filter(s, 2, 3, bits)).collect();
        let (prec, recall, s1_us, s2_us) =
            eval_pipeline(&bdocs, &exact_docs, QUERIES, &vocab, 50, TOP_N);
        let total_us = s1_us + s2_us;
        println!("  {:6}   {:5.3}    {:5.3}     {:8.1}   {:8.1}   {:6.1}×",
            bits, prec, recall, s1_us, total_us, exact_us / total_us);
    }

    println!();

    // ── Part 4: 個別クエリ × 2段階 top10 vs exact top10 ─────────────────
    println!("── Part 4: 個別クエリ確認 (bloom 4096bit, K=50) ───────────────────────");
    for q in QUERIES {
        let q_bloom = merged_char_filter(q, 2, 3, BLOOM_BITS);
        let q_exact = vocab.to_docbits(&gram_set(q)).words;

        // Stage1: bloom top-50
        let mut s1: Vec<(f64, usize)> = bloom_docs.iter().enumerate()
            .map(|(i, d)| (jacc(&q_bloom, d), i)).collect();
        s1.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let candidates: Vec<usize> = s1.iter().take(50).map(|&(_, i)| i).collect();

        // Stage2: exact on candidates
        let mut s2: Vec<(f64, usize)> = candidates.iter()
            .map(|&i| (jacc(&q_exact, &exact_docs[i]), i)).collect();
        s2.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

        let top1 = s2.first().map(|&(s, i)| {
            let t: String = sentences[i].chars().take(55).collect();
            format!("{:.3} {}", s, t)
        }).unwrap_or_default();
        println!("  Q: {:42} → {}", &q[..q.len().min(42)], top1);
    }
}

// ── 評価関数 ─────────────────────────────────────────────────────────────

/// exact-all のランキングと速度を計測
fn bench_exact_all(
    exact_docs: &[Vec<u64>],
    queries: &[&str],
    vocab: &Vocab,
) -> (Vec<Vec<usize>>, f64) {
    let reps = 20usize;
    let t = Instant::now();
    let mut all_top10 = Vec::new();
    for _ in 0..reps {
        all_top10.clear();
        for q in queries {
            let qv = vocab.to_docbits(&gram_set(q)).words;
            let mut scored: Vec<(f64, usize)> = exact_docs.iter().enumerate()
                .map(|(i, d)| (jacc(&qv, d), i)).collect();
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            all_top10.push(scored.iter().take(10).map(|&(_, i)| i).collect());
        }
    }
    let us = t.elapsed().as_nanos() as f64 / (reps as f64 * queries.len() as f64 * 1000.0);
    (all_top10, us)
}

/// 2段階パイプラインの Precision@top_n, Recall@K, 速度を計測
fn eval_pipeline(
    bloom_docs: &[Vec<u64>],
    exact_docs: &[Vec<u64>],
    queries: &[&str],
    vocab: &Vocab,
    k: usize,
    top_n: usize,
) -> (f64, f64, f64, f64) {
    let reps = 20usize;
    let n_q = queries.len();

    let mut total_prec = 0.0f64;
    let mut total_recall = 0.0f64;
    let mut t1_total = 0u128;
    let mut t2_total = 0u128;

    for _ in 0..reps {
        for q in queries {
            let q_bloom = merged_char_filter(q, 2, 3, BLOOM_BITS);
            let q_exact = vocab.to_docbits(&gram_set(q)).words;

            // exact-all ランキング (正解)
            let mut exact_all: Vec<(f64, usize)> = exact_docs.iter().enumerate()
                .map(|(i, d)| (jacc(&q_exact, d), i)).collect();
            exact_all.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let gold: std::collections::HashSet<usize> =
                exact_all.iter().take(top_n).map(|&(_, i)| i).collect();

            // Stage 1: bloom
            let ta = Instant::now();
            let mut s1: Vec<(f64, usize)> = bloom_docs.iter().enumerate()
                .map(|(i, d)| (jacc(&q_bloom, d), i)).collect();
            s1.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            t1_total += ta.elapsed().as_nanos();

            let candidates: Vec<usize> = s1.iter().take(k).map(|&(_, i)| i).collect();

            // Recall@K
            let in_cands: usize = gold.iter().filter(|&&g| candidates.contains(&g)).count();
            total_recall += in_cands as f64 / gold.len() as f64;

            // Stage 2: exact on candidates
            let tb = Instant::now();
            let mut s2: Vec<(f64, usize)> = candidates.iter()
                .map(|&i| (jacc(&q_exact, &exact_docs[i]), i)).collect();
            s2.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            t2_total += tb.elapsed().as_nanos();

            let pipeline_top: std::collections::HashSet<usize> =
                s2.iter().take(top_n).map(|&(_, i)| i).collect();
            total_prec += gold.intersection(&pipeline_top).count() as f64 / top_n as f64;
        }
    }

    let denom = (reps * n_q) as f64;
    (
        total_prec / denom,
        total_recall / denom,
        t1_total as f64 / (denom * 1000.0),
        t2_total as f64 / (denom * 1000.0),
    )
}

