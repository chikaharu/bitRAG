/// 実験No.37: n-bit ハッシュgram × popcount — 圧縮率・速度・精度トレードオフ
///
/// 通常は gram → vocab_index (語彙サイズ分のビット配列)
/// ここでは gram → FNV64(gram) % 2^n  (n = 1〜24)
///
/// n が小さい → bitsetが小さい → popcount 爆速
///           → ハッシュ衝突が増える → Jaccard 近似誤差が増える
///
/// 測定項目:
///   A. bitset サイズ (n/64 u64 words)
///   B. クエリ速度 (µs/クエリ, 10,000回)
///   C. Jaccard 近似誤差 (MAE, Pearson, 1000ペアサンプル)
///   D. Wikipedia外挿 (100万文書でのメモリ・速度)

use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;
use bitrag_core::{load_corpus, gram_set, Vocab};

const CORPUS: &str    = "corpus_en.txt";
const SAMPLE_PAIRS: usize = 1_000;
const QUERY_REPS:   usize = 100;
const QUERY_TEXT:   &str  = "In the beginning God created heaven earth wisdom";

const N_BITS: &[u32] = &[1, 2, 4, 6, 8, 10, 12, 14, 16]; // 18以上はOOM

fn main() {
    println!("=== 実験No.37: n-bit ハッシュgram × popcount ===\n");

    // コーパス読み込み + 正確な語彙ビルド
    let t0 = Instant::now();
    let sentences = load_corpus(CORPUS);
    let n = sentences.len();
    let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gram_set(s)).collect();
    let vocab  = Vocab::build(&gsets, n, 0);
    let exact_nw = vocab.nw;
    let load_ms = t0.elapsed().as_millis();

    println!("コーパス: {}文書  正確語彙: {} gram  exact_nw={}u64  読込: {}ms\n",
        n, vocab.terms.len(), exact_nw, load_ms);

    // 正確な DocBits (exact Jaccard の基準)
    let exact_docs: Vec<Vec<u64>> = gsets.iter()
        .map(|gs| vocab.to_docbits(gs).words.clone())
        .collect();

    // サンプルペア (LCG で決定論的に選択)
    let pairs: Vec<(usize, usize)> = {
        let mut s = 42u64;
        (0..SAMPLE_PAIRS).map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let i = (s >> 33) as usize % n;
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let j = (s >> 33) as usize % n;
            (i, j)
        }).collect()
    };

    // 正確な Jaccard (基準値)
    let exact_jacc: Vec<f64> = pairs.iter().map(|&(i, j)| {
        jaccard_u64(&exact_docs[i], &exact_docs[j])
    }).collect();

    // クエリ用 exact bitset
    let q_gset = gram_set(QUERY_TEXT);
    let q_exact = vocab.to_docbits(&q_gset).words;

    println!("  n   nw(u64)   KB/doc   KB/25k   speed(µs)  MAE      r(Pearson)  衝突率");
    println!("  ─────────────────────────────────────────────────────────────────────────");

    for &n_bit in N_BITS {
        let bits = 1usize << n_bit;
        let nw   = (bits + 63) / 64;

        // ── n-bit ハッシュbitset 構築 ──────────────────────────────────
        let hash_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| {
            let mut bset = vec![0u64; nw];
            for g in gs {
                let pos = fnv64(g) as usize % bits;
                bset[pos / 64] |= 1u64 << (pos % 64);
            }
            bset
        }).collect();

        // クエリ用 hash bitset
        let mut q_hash = vec![0u64; nw];
        for g in &q_gset {
            let pos = fnv64(g) as usize % bits;
            q_hash[pos / 64] |= 1u64 << (pos % 64);
        }

        // ── A. 速度計測 (クエリ vs 全文書) ────────────────────────────
        let t1 = Instant::now();
        let mut sink = 0.0f64;
        for _ in 0..QUERY_REPS {
            for doc in &hash_docs {
                sink += jaccard_u64(&q_hash, doc);
            }
        }
        black_box(sink);
        let q_us = t1.elapsed().as_nanos() as f64 / (QUERY_REPS as f64 * 1000.0);

        // ── B. Jaccard 近似誤差 (MAE, Pearson) ────────────────────────
        let hash_jacc: Vec<f64> = pairs.iter().map(|&(i, j)| {
            jaccard_u64(&hash_docs[i], &hash_docs[j])
        }).collect();
        let mae = hash_jacc.iter().zip(&exact_jacc)
            .map(|(h, e)| (h - e).abs())
            .sum::<f64>() / SAMPLE_PAIRS as f64;
        let pearson = pearson(&hash_jacc, &exact_jacc);

        // ── C. ハッシュ衝突率 (bitset 占有率) ─────────────────────────
        // 平均占有bit数 / bits → 占有率が高いほど衝突多
        let avg_set_bits = hash_docs.iter()
            .map(|d| d.iter().map(|w| w.count_ones() as f64).sum::<f64>())
            .sum::<f64>() / hash_docs.len() as f64;
        let collision_rate = avg_set_bits / bits as f64;

        let kb_per_doc    = nw as f64 * 8.0 / 1024.0;
        let kb_total      = kb_per_doc * hash_docs.len() as f64 / 1024.0 * 1024.0;

        println!("  {:2}  {:6}    {:6.2}   {:7.1}   {:8.2}  {:7.5}  {:10.4}  {:.1}%",
            n_bit, nw, kb_per_doc, kb_total,
            q_us, mae, pearson, collision_rate * 100.0);
    }

    // 正確な語彙での参照値
    {
        let t1 = Instant::now();
        let mut sink = 0.0f64;
        for _ in 0..QUERY_REPS {
            for doc in &exact_docs {
                sink += jaccard_u64(&q_exact, doc);
            }
        }
        black_box(sink);
        let q_us = t1.elapsed().as_nanos() as f64 / (QUERY_REPS as f64 * 1000.0);
        let kb_per_doc = exact_nw as f64 * 8.0 / 1024.0;
        let kb_total   = kb_per_doc * n as f64 / 1024.0 * 1024.0;
        println!("  exact {:4}  {:6.2}   {:7.1}   {:8.2}  {:7.5}  {:10.4}  基準",
            exact_nw, kb_per_doc, kb_total, q_us, 0.0f64, 1.0f64);
    }

    println!();
    println!("── Wikipedia外挿 (100万文書) ──────────────────────────────────────────────");
    println!("  n   メモリ(GB)  クエリ推定(ms)");
    println!("  ─────────────────────────────────");
    let wiki_n = 1_000_000usize;
    for &n_bit in N_BITS {
        let nw = (1usize << n_bit).div_ceil(64);
        let mem_gb = nw as f64 * 8.0 * wiki_n as f64 / 1e9;
        // 速度はコーパスサイズ比例で外挿
        let scale = wiki_n as f64 / n as f64;
        // (q_us for n_bit / QUERY_REPS is already per-query for current corpus size)
        // We just print ratios
        println!("  {:2}  {:9.2}  (25k比 {:.0}×)", n_bit, mem_gb, scale);
    }
    println!("  exact  {:.2}        (25k比 {:.0}×)",
        exact_nw as f64 * 8.0 * wiki_n as f64 / 1e9,
        wiki_n as f64 / n as f64);

    println!();
    println!("── n=16 での上位5節確認 ────────────────────────────────────────────────────");
    let n_bit = 16u32;
    let bits = 1usize << n_bit;
    let nw   = (bits + 63) / 64;
    let hash_docs16: Vec<Vec<u64>> = gsets.iter().map(|gs| {
        let mut bset = vec![0u64; nw];
        for g in gs {
            let pos = fnv64(g) as usize % bits;
            bset[pos / 64] |= 1u64 << (pos % 64);
        }
        bset
    }).collect();
    let mut q16 = vec![0u64; nw];
    for g in &q_gset {
        let pos = fnv64(g) as usize % bits;
        q16[pos / 64] |= 1u64 << (pos % 64);
    }
    let mut scored: Vec<(f64, usize)> = hash_docs16.iter().enumerate()
        .map(|(i, doc)| (jaccard_u64(&q16, doc), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("  Q: 「{}」", QUERY_TEXT);
    for (score, doc_id) in scored.iter().take(5) {
        let text: String = sentences[*doc_id].chars().take(65).collect();
        println!("    [{:5}] {:.4}  {}", doc_id, score, text);
    }
}

// FNV-1a 64bit ハッシュ
fn fnv64(s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// popcount ベース Jaccard
fn jaccard_u64(a: &[u64], b: &[u64]) -> f64 {
    let (mut inter, mut union) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b.iter()) {
        inter += (x & y).count_ones();
        union += (x | y).count_ones();
    }
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().sum::<f64>() / n;
    let mb = b.iter().sum::<f64>() / n;
    let num: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let da: f64  = a.iter().map(|x| (x - ma).powi(2)).sum::<f64>().sqrt();
    let db: f64  = b.iter().map(|y| (y - mb).powi(2)).sum::<f64>().sqrt();
    if da < 1e-12 || db < 1e-12 { 0.0 } else { num / (da * db) }
}

trait DivCeil {
    fn div_ceil(self, rhs: Self) -> Self;
}
impl DivCeil for usize {
    fn div_ceil(self, rhs: usize) -> usize { (self + rhs - 1) / rhs }
}
