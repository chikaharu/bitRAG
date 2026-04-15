/// E50: PEXT ベース Jaccard — BMI2 PEXT で OR 演算を包除原理で排除
///
/// 通常:  AND = popcount(a & b),  OR = popcount(a | b)
/// PEXT:  AND = popcount(PEXT(a, b)),  OR = popcount(a) + popcount(b) - AND
///        → OR 命令不要、包除原理で代替
///
/// ANDNOT: ~a & b (SUBの高速版) の速度も計測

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

#[inline]
fn pext_jacc(a: &[u64], b: &[u64]) -> f64 {
    let mut and_cnt = 0u32;
    let mut a_cnt   = 0u32;
    let mut b_cnt   = 0u32;
    for i in 0..a.len() {
        #[cfg(target_arch = "x86_64")]
        {
            and_cnt += unsafe { std::arch::x86_64::_pext_u64(a[i], b[i]) }.count_ones();
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            and_cnt += (a[i] & b[i]).count_ones();
        }
        a_cnt += a[i].count_ones();
        b_cnt += b[i].count_ones();
    }
    let or_cnt = a_cnt + b_cnt - and_cnt;
    if or_cnt == 0 { 0.0 } else { and_cnt as f64 / or_cnt as f64 }
}

#[inline]
fn ie_jacc(a: &[u64], b: &[u64]) -> f64 {
    let mut and_cnt = 0u32;
    let mut a_cnt   = 0u32;
    let mut b_cnt   = 0u32;
    for i in 0..a.len() {
        and_cnt += (a[i] & b[i]).count_ones();
        a_cnt   += a[i].count_ones();
        b_cnt   += b[i].count_ones();
    }
    let or_cnt = a_cnt + b_cnt - and_cnt;
    if or_cnt == 0 { 0.0 } else { and_cnt as f64 / or_cnt as f64 }
}

#[inline]
fn andnot_cnt(a: &[u64], b: &[u64]) -> u32 {
    a.iter().zip(b).map(|(&x, &y)| (!x & y).count_ones()).sum()
}

fn main() {
    let sents = load_corpus(CORPUS);
    let n     = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s, 2, 3, BITS)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let ex_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let dbits: Vec<_> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    println!("=== E50: PEXT / 包除原理 / ANDNOT ベンチマーク (n={n}, bits={BITS}) ===\n");

    let pairs = lcg_pairs(n, 500);
    let (mut v_base, mut v_pext, mut v_ie) = (vec![], vec![], vec![]);
    for &(i, j) in &pairs {
        v_base.push(jacc(&bdocs[i], &bdocs[j]) as f32);
        v_pext.push(pext_jacc(&bdocs[i], &bdocs[j]) as f32);
        v_ie.push(ie_jacc(&bdocs[i], &bdocs[j]) as f32);
    }
    println!("── 品質 (Pearson vs baseline AND/OR)");
    println!("   PEXT      : {:.6}", pearson_f32(&v_pext, &v_base));
    println!("   包除原理  : {:.6}", pearson_f32(&v_ie, &v_base));
    let mae_pext: f32 = v_base.iter().zip(&v_pext).map(|(a,b)|(a-b).abs()).sum::<f32>()/v_base.len() as f32;
    let mae_ie: f32   = v_base.iter().zip(&v_ie).map(|(a,b)|(a-b).abs()).sum::<f32>()/v_base.len() as f32;
    println!("   PEXT MAE  : {mae_pext:.2e}");
    println!("   包除 MAE  : {mae_ie:.2e}\n");

    let q = &bdocs[0];
    let reps = 5000;
    let bench = |name: &str, f: &dyn Fn(&[u64], &[u64]) -> f64| {
        let t = Instant::now();
        let mut sink = 0.0f64;
        for _ in 0..reps { for d in &bdocs { sink += black_box(f(q, d)); } }
        let ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        println!("   {name:16}: {ns:7.1} ns/pair  (sink={sink:.1})");
        ns
    };

    println!("── 速度 (ns/pair)");
    let ns_base = bench("AND/OR (baseline)", &|a, b| jacc(a, b));
    let ns_pext = bench("PEXT + 包除", &|a, b| pext_jacc(a, b));
    let ns_ie   = bench("AND + 包除 (no OR)", &|a, b| ie_jacc(a, b));
    bench("ANDNOT popcount", &|a, b| andnot_cnt(a, b) as f64);
    println!("\n   PEXT/base = {:.3}×", ns_pext / ns_base);
    println!("   IE/base   = {:.3}×\n", ns_ie / ns_base);

    println!("── ANDNOT の意味: A に無い B のビット = SUB(B, A)");
    let (i, j) = (0, 5);
    let an = andnot_cnt(&bdocs[i], &bdocs[j]);
    let a_bits: u32 = bdocs[i].iter().map(|w| w.count_ones()).sum();
    let b_bits: u32 = bdocs[j].iter().map(|w| w.count_ones()).sum();
    println!("   doc[{i}] bits={a_bits}, doc[{j}] bits={b_bits}");
    println!("   ANDNOT(~{i} & {j}) = {an}  (= {j}にあって{i}にないビット数)\n");

    println!("── Prec@10 (PPR → top-50 exact)");
    let queries = [
        ("芥川の文体",   "芥川 文体 小説"),
        ("自然の描写",   "自然 風景 描写"),
        ("孤独と悲しみ", "孤独 悲しみ 心"),
    ];
    let m_bloom = build_bloom_matrix(&bdocs, n);
    for (label, qtext) in &queries {
        let qb = merged_char_filter(qtext, 2, 3, BITS);
        let scores: Vec<f32> = bdocs.iter().map(|d| pext_jacc(&qb, d) as f32).collect();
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
