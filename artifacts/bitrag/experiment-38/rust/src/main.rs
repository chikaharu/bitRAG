/// 実験No.38: マルチgramハッシュ化 — gram種の組み合わせ × n-bit空間
///
/// E37 では gram_set（2+3+4-gram の union）固定で n を変えた
/// E38 では n=12 固定でgram種の組み合わせを変え、その後最良組み合わせで n を sweep
///
/// gram 種の候補:
///   2g, 3g, 4g, 2+3g, 2+3+4g, word, word+3g, word+2+3+4g

use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;
use bitrag_core::{load_corpus, ngrams, Vocab};

const CORPUS:       &str   = "corpus_en.txt";
const SAMPLE_PAIRS: usize  = 1_000;
const QUERY_REPS:   usize  = 100;
const QUERY_TEXT:   &str   = "In the beginning God created heaven earth wisdom";
const SWEEP_N:      &[u32] = &[6, 8, 10, 12, 14, 16];

// ── gram 種の定義 ──────────────────────────────────────────────────────────
fn gset_2(s: &str)        -> BTreeSet<String> { collect(ngrams(s, 2)) }
fn gset_3(s: &str)        -> BTreeSet<String> { collect(ngrams(s, 3)) }
fn gset_4(s: &str)        -> BTreeSet<String> { collect(ngrams(s, 4)) }
fn gset_23(s: &str)       -> BTreeSet<String> { union2(gset_2(s), gset_3(s)) }
fn gset_234(s: &str)      -> BTreeSet<String> { union2(gset_23(s), gset_4(s)) }
fn gset_word(s: &str)     -> BTreeSet<String> { s.split_whitespace().map(|w| w.to_lowercase()).collect() }
fn gset_w3(s: &str)       -> BTreeSet<String> { union2(gset_word(s), gset_3(s)) }
fn gset_w234(s: &str)     -> BTreeSet<String> { union2(gset_word(s), gset_234(s)) }

fn collect(v: Vec<String>) -> BTreeSet<String> { v.into_iter().collect() }
fn union2(mut a: BTreeSet<String>, b: BTreeSet<String>) -> BTreeSet<String> { a.extend(b); a }

// ── n-bit ハッシュbitset 構築 ──────────────────────────────────────────────
fn build_hash_docs(gsets: &[BTreeSet<String>], n_bit: u32) -> Vec<Vec<u64>> {
    let bits = 1usize << n_bit;
    let nw   = (bits + 63) / 64;
    gsets.iter().map(|gs| {
        let mut bset = vec![0u64; nw];
        for g in gs {
            let pos = fnv64(g) as usize % bits;
            bset[pos / 64] |= 1u64 << (pos % 64);
        }
        bset
    }).collect()
}

fn query_hash(gs: &BTreeSet<String>, n_bit: u32) -> Vec<u64> {
    let bits = 1usize << n_bit;
    let nw   = (bits + 63) / 64;
    let mut bset = vec![0u64; nw];
    for g in gs { let pos = fnv64(g) as usize % bits; bset[pos/64] |= 1u64 << (pos%64); }
    bset
}

fn jaccard(a: &[u64], b: &[u64]) -> f64 {
    let (mut i, mut u) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b.iter()) { i += (x&y).count_ones(); u += (x|y).count_ones(); }
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}
fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().sum::<f64>()/n; let mb = b.iter().sum::<f64>()/n;
    let num: f64 = a.iter().zip(b).map(|(x,y)|(x-ma)*(y-mb)).sum();
    let da = a.iter().map(|x|(x-ma).powi(2)).sum::<f64>().sqrt();
    let db = b.iter().map(|y|(y-mb).powi(2)).sum::<f64>().sqrt();
    if da<1e-12||db<1e-12 { 0.0 } else { num/(da*db) }
}
fn fnv64(s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in s.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}
fn collision_rate(docs: &[Vec<u64>], bits: usize) -> f64 {
    let avg = docs.iter().map(|d| d.iter().map(|w| w.count_ones() as f64).sum::<f64>()).sum::<f64>()
        / docs.len() as f64;
    avg / bits as f64
}
fn measure_speed(q: &[u64], docs: &[Vec<u64>]) -> f64 {
    let t = Instant::now();
    let mut sink = 0.0f64;
    for _ in 0..QUERY_REPS { for d in docs { sink += jaccard(q, d); } }
    black_box(sink);
    t.elapsed().as_nanos() as f64 / (QUERY_REPS as f64 * 1000.0)
}

// ── gram 種ごとの (label, gset_fn) リスト ────────────────────────────────
type GsetFn = fn(&str) -> BTreeSet<String>;
const GRAMS: &[(&str, GsetFn)] = &[
    ("2g",       gset_2),
    ("3g",       gset_3),
    ("4g",       gset_4),
    ("2+3g",     gset_23),
    ("2+3+4g",   gset_234),
    ("word",     gset_word),
    ("word+3g",  gset_w3),
    ("word+234", gset_w234),
];

fn main() {
    println!("=== 実験No.38: マルチgramハッシュ化 ===\n");

    let t0 = Instant::now();
    let sentences = load_corpus(CORPUS);
    let n_docs = sentences.len();
    println!("コーパス: {}文書  読込: {}ms\n", n_docs, t0.elapsed().as_millis());

    // LCG サンプルペア
    let pairs: Vec<(usize, usize)> = {
        let mut s = 42u64;
        (0..SAMPLE_PAIRS).map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let i = (s >> 33) as usize % n_docs;
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let j = (s >> 33) as usize % n_docs;
            (i, j)
        }).collect()
    };

    // ── Part 1: n=12 固定、gram 種を変える ─────────────────────────────
    const FIX_N: u32 = 12;
    let bits12 = 1usize << FIX_N;

    // 基準: 2+3+4g (gram_set と同じ) の exact Jaccard
    let gsets_234: Vec<BTreeSet<String>> = sentences.iter().map(|s| gset_234(s)).collect();
    let vocab = Vocab::build(&gsets_234, n_docs, 0);
    let exact_docs: Vec<Vec<u64>> = gsets_234.iter()
        .map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let q_exact_gs = gset_234(QUERY_TEXT);
    let q_exact_bv = vocab.to_docbits(&q_exact_gs).words;
    let exact_j: Vec<f64> = pairs.iter().map(|&(i,j)| jaccard(&exact_docs[i], &exact_docs[j])).collect();

    println!("── Part 1: n={} 固定、gram 種変更 ─────────────────────────────────────", FIX_N);
    println!("  gram種       vocab_sz  衝突率   speed(µs)   MAE      r(Pearson)");
    println!("  ─────────────────────────────────────────────────────────────────");

    let mut best_gram_idx = 0usize;
    let mut best_r = -1.0f64;

    for (gi, &(label, gfn)) in GRAMS.iter().enumerate() {
        let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gfn(s)).collect();
        let avg_vocab = gsets.iter().map(|g| g.len()).sum::<usize>() as f64 / n_docs as f64;
        let hash_docs = build_hash_docs(&gsets, FIX_N);
        let q_gs = gfn(QUERY_TEXT);
        let q_bv = query_hash(&q_gs, FIX_N);
        let spd  = measure_speed(&q_bv, &hash_docs);
        let col  = collision_rate(&hash_docs, bits12);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jaccard(&hash_docs[i], &hash_docs[j])).collect();
        let mae = hj.iter().zip(&exact_j).map(|(h,e)|(h-e).abs()).sum::<f64>() / SAMPLE_PAIRS as f64;
        let r   = pearson(&hj, &exact_j);
        println!("  {:12}  {:6.0}    {:5.1}%   {:8.2}   {:7.5}  {:10.4}",
            label, avg_vocab, col*100.0, spd, mae, r);
        if r > best_r { best_r = r; best_gram_idx = gi; }
    }

    // exact 基準行
    let spd_ex = measure_speed(&q_exact_bv, &exact_docs);
    println!("  {:12}  {:6}    exact    {:8.2}   {:7.5}  {:10.4}",
        "exact(2+3+4g)", vocab.terms.len(), spd_ex, 0.0f64, 1.0f64);

    println!();
    let (best_label, best_gfn) = GRAMS[best_gram_idx];
    println!("── Part 2: 最良gram種「{}」で n を sweep ─────────────────────────────────", best_label);
    println!("  n   nw(u64)   KB/doc   speed(µs)   MAE      r(Pearson)  衝突率");
    println!("  ───────────────────────────────────────────────────────────────────");

    let gsets_best: Vec<BTreeSet<String>> = sentences.iter().map(|s| best_gfn(s)).collect();
    let q_best_gs = best_gfn(QUERY_TEXT);
    let bj_exact: Vec<f64> = {
        // best gram の exact Jaccard (語彙ビット配列)
        let vb = Vocab::build(&gsets_best, n_docs, 0);
        let edocs: Vec<Vec<u64>> = gsets_best.iter().map(|gs| vb.to_docbits(gs).words.clone()).collect();
        pairs.iter().map(|&(i,j)| jaccard(&edocs[i], &edocs[j])).collect()
    };

    for &nb in SWEEP_N {
        let bits = 1usize << nb;
        let nw   = (bits + 63) / 64;
        let hd   = build_hash_docs(&gsets_best, nb);
        let qv   = query_hash(&q_best_gs, nb);
        let spd  = measure_speed(&qv, &hd);
        let col  = collision_rate(&hd, bits);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jaccard(&hd[i], &hd[j])).collect();
        let mae  = hj.iter().zip(&bj_exact).map(|(h,e)|(h-e).abs()).sum::<f64>() / SAMPLE_PAIRS as f64;
        let r    = pearson(&hj, &bj_exact);
        println!("  {:2}  {:6}    {:6.2}   {:8.2}   {:7.5}  {:10.4}  {:.1}%",
            nb, nw, nw as f64*8.0/1024.0, spd, mae, r, col*100.0);
    }

    println!();
    println!("── Part 3: n=12 × 全gram種 上位5節確認 (クエリ: 「{}」) ──", QUERY_TEXT);
    for &(label, gfn) in GRAMS.iter() {
        let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gfn(s)).collect();
        let hd = build_hash_docs(&gsets, 12);
        let qv = query_hash(&gfn(QUERY_TEXT), 12);
        let mut scored: Vec<(f64, usize)> = hd.iter().enumerate()
            .map(|(i,d)|(jaccard(&qv,d),i)).filter(|(s,_)|*s>0.0).collect();
        scored.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap());
        let top = scored.iter().take(3).map(|(s,i)| {
            format!("[{:5}]{:.3}", i, s)
        }).collect::<Vec<_>>().join("  ");
        println!("  {:12}  {}", label, top);
    }
}
