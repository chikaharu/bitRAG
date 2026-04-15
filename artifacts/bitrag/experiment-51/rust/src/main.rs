/// E51: TZCNT/CTZ ベース疎ビット走査 vs 密 popcount Jaccard
///
/// 密走査: 全64ワードの popcount(a&b)/popcount(a|b) = O(words)
/// 疎走査: CTZ でセットビット位置リストを構築 → ソートマージ交差 = O(|A|+|B|)
///
/// 充填率ごとの速度クロスオーバーを特定
/// LZCNT/TZCNT の実用: gram 位置を高速に取り出す

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set};
use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

#[inline]
fn extract_positions(words: &[u64]) -> Vec<u16> {
    let mut pos = Vec::with_capacity(512);
    for (wi, &w) in words.iter().enumerate() {
        let base = (wi * 64) as u16;
        let mut bits = w;
        while bits != 0 {
            let tz = bits.trailing_zeros() as u16;
            pos.push(base + tz);
            bits &= bits - 1;
        }
    }
    pos
}

#[inline]
fn sorted_merge_jacc(a: &[u16], b: &[u16]) -> f64 {
    let (mut i, mut j, mut inter, mut union) = (0usize, 0usize, 0u32, 0u32);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] { inter += 1; union += 1; i += 1; j += 1; }
        else if a[i] < b[j] { union += 1; i += 1; }
        else { union += 1; j += 1; }
    }
    union += (a.len() - i + b.len() - j) as u32;
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn make_bloom(text: &str, bits: usize) -> Vec<u64> {
    merged_char_filter(text, 2, 3, bits)
}

fn fill_rate(words: &[u64], bits: usize) -> f64 {
    let set: u32 = words.iter().map(|w| w.count_ones()).sum();
    set as f64 / bits as f64
}

fn main() {
    let sents = load_corpus(CORPUS);
    let n = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();

    println!("=== E51: TZCNT 疎走査 vs POPCNT 密走査 ===\n");

    println!("── 充填率ごとの速度比較 ────────────────────────────────────────────");
    println!("  bits  │ fill%  │ dense(ns) │ sparse(ns) │ ratio │ Pearson");
    println!("  ──────────────────────────────────────────────────────────────────");

    for &bits in &[512usize, 1024, 2048, 4096, 8192, 16384] {
        let docs: Vec<Vec<u64>> = sents.iter().map(|s| make_bloom(s, bits)).collect();
        let fr = docs.iter().map(|d| fill_rate(d, bits)).sum::<f64>() / n as f64;
        let pos_docs: Vec<Vec<u16>> = docs.iter().map(|d| extract_positions(d)).collect();

        let pairs = lcg_pairs(n, 300);
        let reps = 2000;

        let t0 = Instant::now();
        let mut sink = 0.0f64;
        for _ in 0..reps { for &(i, j) in &pairs { sink += black_box(jacc(&docs[i], &docs[j])); } }
        let ns_dense = t0.elapsed().as_nanos() as f64 / (reps * pairs.len()) as f64;

        let t1 = Instant::now();
        let mut sink2 = 0.0f64;
        for _ in 0..reps { for &(i, j) in &pairs { sink2 += black_box(sorted_merge_jacc(&pos_docs[i], &pos_docs[j])); } }
        let ns_sparse = t1.elapsed().as_nanos() as f64 / (reps * pairs.len()) as f64;

        let mut v_d = vec![]; let mut v_s = vec![];
        for &(i, j) in &pairs {
            v_d.push(jacc(&docs[i], &docs[j]) as f32);
            v_s.push(sorted_merge_jacc(&pos_docs[i], &pos_docs[j]) as f32);
        }
        let r = pearson_f32(&v_s, &v_d);

        println!("  {:5} │ {:5.1}% │ {:8.1}  │ {:9.1}  │ {:5.2}×│ {:.4}",
            bits, fr * 100.0, ns_dense, ns_sparse, ns_sparse / ns_dense, r);
    }

    println!("\n── CTZ 位置抽出の速度 (4096bit) ──────────────────────────────────");
    let docs4k: Vec<Vec<u64>> = sents.iter().map(|s| make_bloom(s, 4096)).collect();
    let reps2 = 10000;
    let t2 = Instant::now();
    let mut total_pos = 0usize;
    for _ in 0..reps2 { for d in &docs4k { total_pos += black_box(extract_positions(d).len()); } }
    let ns_extract = t2.elapsed().as_nanos() as f64 / (reps2 * n) as f64;
    let avg_bits: f64 = docs4k.iter().map(|d| d.iter().map(|w| w.count_ones() as f64).sum::<f64>()).sum::<f64>() / n as f64;
    println!("   平均セットビット数: {avg_bits:.1}");
    println!("   位置抽出: {ns_extract:.1} ns/doc ({total_pos} total positions)");

    println!("\n── LZCNT/TZCNT の直接計測 ─────────────────────────────────────────");
    let reps3 = 50000;
    let test_words: Vec<u64> = docs4k[0..64.min(n)].iter().flat_map(|d| d.iter().copied()).collect();
    let tw_len = test_words.len();

    let t3 = Instant::now();
    let mut sink3 = 0u32;
    for _ in 0..reps3 { for &w in &test_words { sink3 += black_box(w.trailing_zeros()); } }
    let ns_tzcnt = t3.elapsed().as_nanos() as f64 / (reps3 * tw_len) as f64;

    let t4 = Instant::now();
    let mut sink4 = 0u32;
    for _ in 0..reps3 { for &w in &test_words { sink4 += black_box(w.leading_zeros()); } }
    let ns_lzcnt = t4.elapsed().as_nanos() as f64 / (reps3 * tw_len) as f64;

    let t5 = Instant::now();
    let mut sink5 = 0u32;
    for _ in 0..reps3 { for &w in &test_words { sink5 += black_box(w.count_ones()); } }
    let ns_popcnt = t5.elapsed().as_nanos() as f64 / (reps3 * tw_len) as f64;

    println!("   TZCNT  : {ns_tzcnt:.2} ns/word  (sink={sink3})");
    println!("   LZCNT  : {ns_lzcnt:.2} ns/word  (sink={sink4})");
    println!("   POPCNT : {ns_popcnt:.2} ns/word  (sink={sink5})");
    println!("\n   理論: 全て 1 cycle latency (x86-64), 差はパイプライン・分岐依存");
}
