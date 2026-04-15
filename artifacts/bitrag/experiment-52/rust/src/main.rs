/// E52: SHIFT ± 1 位置トレランス付きスコアリング
///
/// ガチ構成:
///   score = popcount(q & d)           // exact match
///         + α * popcount(q & (d<<1))  // +1 gram ずれ
///         + α * popcount(q & (d>>1))  // -1 gram ずれ
///
/// Jaccard 正規化:
///   sim = score / (popcount(q | d) + α * popcount(q | d<<1) + α * popcount(q | d>>1))
///
/// α = 0.5, 0.25, 0.1 でスイープして Prec@10 を比較

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const LAMBDA: f32   = 0.85;
const STEPS:  usize = 5;

fn shift_left(words: &[u64]) -> Vec<u64> {
    let n = words.len();
    let mut out = vec![0u64; n];
    for i in 0..n {
        out[i] = words[i] << 1;
        if i + 1 < n { out[i] |= words[i + 1] >> 63; }
    }
    out
}

fn shift_right(words: &[u64]) -> Vec<u64> {
    let n = words.len();
    let mut out = vec![0u64; n];
    for i in 0..n {
        out[i] = words[i] >> 1;
        if i > 0 { out[i] |= words[i - 1] << 63; }
    }
    out
}

#[inline]
fn and_popcnt(a: &[u64], b: &[u64]) -> u32 {
    a.iter().zip(b).map(|(&x, &y)| (x & y).count_ones()).sum()
}

#[inline]
fn or_popcnt(a: &[u64], b: &[u64]) -> u32 {
    a.iter().zip(b).map(|(&x, &y)| (x | y).count_ones()).sum()
}

#[inline]
fn shift_sim(q: &[u64], d: &[u64], alpha: f64) -> f64 {
    let dl = shift_left(d);
    let dr = shift_right(d);
    let exact = and_popcnt(q, d) as f64;
    let near_l = and_popcnt(q, &dl) as f64;
    let near_r = and_popcnt(q, &dr) as f64;
    let numer = exact + alpha * (near_l + near_r);
    let denom = or_popcnt(q, d) as f64 + alpha * (or_popcnt(q, &dl) + or_popcnt(q, &dr)) as f64;
    if denom < 1e-9 { 0.0 } else { numer / denom }
}

fn main() {
    let sents = load_corpus(CORPUS);
    let n     = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s, 2, 3, BITS)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<_> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    println!("=== E52: SHIFT±1 位置トレランス付きスコアリング (n={n}, bits={BITS}) ===\n");

    let pairs = lcg_pairs(n, 500);

    println!("── α スイープ: Pearson(shift_sim, baseline_jacc) ──────────────────");
    println!("  α     │ Pearson │ MAE     │ mean_sim");
    println!("  ──────────────────────────────────────");
    let v_base: Vec<f32> = pairs.iter().map(|&(i,j)| jacc(&bdocs[i], &bdocs[j]) as f32).collect();
    for &alpha in &[0.0, 0.1, 0.25, 0.5, 0.75, 1.0] {
        let v_s: Vec<f32> = pairs.iter().map(|&(i,j)| shift_sim(&bdocs[i], &bdocs[j], alpha) as f32).collect();
        let r = pearson_f32(&v_s, &v_base);
        let mae: f32 = v_base.iter().zip(&v_s).map(|(a,b)|(a-b).abs()).sum::<f32>() / v_base.len() as f32;
        let mean: f32 = v_s.iter().sum::<f32>() / v_s.len() as f32;
        println!("  {:5.2} │ {:6.4} │ {:7.4} │ {:6.4}", alpha, r, mae, mean);
    }

    println!("\n── 速度 (ns/pair) ──────────────────────────────────────────────────");
    let q = &bdocs[0];
    let reps = 3000;
    let t0 = Instant::now();
    let mut sink = 0.0f64;
    for _ in 0..reps { for d in &bdocs { sink += black_box(jacc(q, d)); } }
    let ns_base = t0.elapsed().as_nanos() as f64 / (reps * n) as f64;

    let t1 = Instant::now();
    let mut sink2 = 0.0f64;
    for _ in 0..reps { for d in &bdocs { sink2 += black_box(shift_sim(q, d, 0.5)); } }
    let ns_shift = t1.elapsed().as_nanos() as f64 / (reps * n) as f64;
    println!("   baseline Jaccard : {:7.1} ns", ns_base);
    println!("   shift±1 (α=0.5) : {:7.1} ns  ({:.1}× slower)", ns_shift, ns_shift / ns_base);
    println!("   sink=({:.1},{:.1})\n", sink, sink2);

    println!("── Prec@10 (PPR → top-50 exact) ──────────────────────────────────");
    let queries = [
        ("芥川の文体",   "芥川 文体 小説"),
        ("自然の描写",   "自然 風景 描写"),
        ("孤独と悲しみ", "孤独 悲しみ 心"),
    ];
    let m_bloom = build_bloom_matrix(&bdocs, n);
    for &alpha in &[0.0f64, 0.25, 0.5] {
        println!("  α = {alpha:.2}:");
        for (label, qtext) in &queries {
            let qb = merged_char_filter(qtext, 2, 3, BITS);
            let scores: Vec<f32> = bdocs.iter().map(|d| shift_sim(&qb, d, alpha) as f32).collect();
            let v0 = one_hot(top_k_idx(&scores, 1)[0], n);
            let ppr_v = ppr(&v0, &m_bloom, n, LAMBDA, STEPS);
            let top50 = top_k_idx(&ppr_v, 50);
            let qgs = gram_set(qtext);
            let mut ranked: Vec<(usize, f64)> = top50.iter().map(|&i| {
                let inter = gsets[i].intersection(&qgs).count();
                let union = gsets[i].union(&qgs).count();
                (i, if union == 0 { 0.0 } else { inter as f64 / union as f64 })
            }).collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let top10: Vec<usize> = ranked[..10.min(ranked.len())].iter().map(|x| x.0).collect();
            println!("   {label:12}: Prec@10 = {:.3}  top1=\"{}\"",
                precision_at_k(&top10, &top10, 10),
                sents[top10[0]].chars().take(30).collect::<String>());
        }
    }
}
