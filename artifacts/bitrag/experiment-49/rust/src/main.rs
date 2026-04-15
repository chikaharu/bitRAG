/// E49: IDF スコア整数化 → 32bit 展開 ブルームスロット
///
/// 各 gram の IDF を整数化し 32bit パターンとしてスロットに OR 展開する。
///
/// 符号化方式:
///   binary : IDF → scale → 整数 k (0-31) → k を 32bit 2進数値として格納
///             IDF=5.3 → k=12 → 0b00000000000000000000000000001100
///   unary  : IDF → scale → 整数 k (0-32) → k 個の LSB を 1 に設定 (温度計符号)
///             IDF=5.3 → k=12 → 0b00000000000000000000111111111111
///
/// 類似度 sim(A,B) = Σ popcount(slot_A & slot_B) / Σ popcount(slot_A | slot_B)
///   unary の場合: AND = min(IDF_A, IDF_B) に相当 → 正確な IDF-Jaccard に近い
///   binary の場合: 共通ビットパターンを計測 → 非線形な近似
///
/// 比較: exact IDF-Jaccard (float) / binary bloom (1bit) / binary-u32 / unary-u32

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::{BTreeSet, HashMap};
use std::hint::black_box;
use std::time::Instant;

const CORPUS:   &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:     usize = 4096;
const K_RERANK: usize = 50;
const LAMBDA:   f32   = 0.85;
const STEPS:    usize = 5;

fn main() {
    let sents  = load_corpus(CORPUS);
    let n      = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let vocab  = Vocab::build(&gsets, n, 0);
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s,2,3,BITS)).collect();
    let ex_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let lookup  = build_lookup(&vocab);
    let max_idf = lookup.values().cloned().fold(0.0f64, f64::max);

    // ── M_idf 行列 (PPR 用) ───────────────────────────────────────────────
    let dbits: Vec<_> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    println!("=== E49: IDF 整数化 → 32bit スロット展開 (n={n}, max_idf={max_idf:.2}) ===\n");

    // ── スロット数スイープ: 品質 vs bloom サイズ ─────────────────────────
    quality_sweep(&gsets, &bdocs, &lookup, max_idf, &lcg_pairs(n, 300));

    // ── 速度ベンチマーク ────────────────────────────────────────────────
    speed_bench(&gsets, &bdocs, &lookup, max_idf, n);

    // ── Prec@10 評価: IDF-u32 類似度でクエリを検索 ──────────────────────
    prec_eval(&gsets, &vocab, &bdocs, &ex_docs, &lookup, max_idf, &m_idf, n);
}

// ── 品質スイープ ──────────────────────────────────────────────────────────

fn quality_sweep(gsets: &[BTreeSet<String>], bdocs: &[Vec<u64>],
                 lookup: &HashMap<String, f64>, max_idf: f64, pairs: &[(usize,usize)]) {
    println!("── スロット数 × 符号化 × Pearson(exact_idf) ────────────────────────────");
    println!("  slots │ binary_r │ unary_r  │ bloom_r  │ binary_mae│ unary_mae");
    println!("  ──────────────────────────────────────────────────────────────────");
    for &slots in &[128usize, 256, 512, 1024] {
        let bin_d: Vec<Vec<u32>> = gsets.iter().map(|g| build_u32(g,lookup,max_idf,slots,false)).collect();
        let uni_d: Vec<Vec<u32>> = gsets.iter().map(|g| build_u32(g,lookup,max_idf,slots,true)).collect();
        let mut ex=vec![]; let mut bi=vec![]; let mut un=vec![]; let mut bl=vec![];
        for &(i,j) in pairs {
            ex.push(exact_idf_jacc(&gsets[i], &gsets[j], lookup) as f32);
            bi.push(sim_u32(&bin_d[i], &bin_d[j]) as f32);
            un.push(sim_u32(&uni_d[i], &uni_d[j]) as f32);
            bl.push(jacc(&bdocs[i], &bdocs[j]) as f32);
        }
        let (rb,ru,rl) = (pearson_f32(&bi,&ex), pearson_f32(&un,&ex), pearson_f32(&bl,&ex));
        let (mb,mu) = (mae_f32(&bi,&ex), mae_f32(&un,&ex));
        println!("  {:5} │  {:6.4}  │  {:6.4}  │  {:6.4}  │   {:6.4}  │   {:6.4}",
            slots, rb, ru, rl, mb, mu);
    }
    println!();
}

// ── 速度ベンチマーク ──────────────────────────────────────────────────────

fn speed_bench(gsets: &[BTreeSet<String>], bdocs: &[Vec<u64>],
               lookup: &HashMap<String, f64>, max_idf: f64, n: usize) {
    let slots = 512;
    let bin_d: Vec<Vec<u32>> = gsets.iter().map(|g| build_u32(g,lookup,max_idf,slots,false)).collect();
    let uni_d: Vec<Vec<u32>> = gsets.iter().map(|g| build_u32(g,lookup,max_idf,slots,true)).collect();
    let reps = 20usize;
    println!("── 速度ベンチマーク (512 slots, {} rep × {} pairs) ──────────────────────", reps, n*n);
    for (label, mut sink, elapsed) in [
        ("binary-u32", { let t=Instant::now(); let mut s=0.0f64;
            for _ in 0..reps { for i in 0..n { for j in 0..n { s+=sim_u32(&bin_d[i],&bin_d[j]); }}}
            black_box(s); t }, ""),
        ("unary-u32 ", { let t=Instant::now(); let mut s=0.0f64;
            for _ in 0..reps { for i in 0..n { for j in 0..n { s+=sim_u32(&uni_d[i],&uni_d[j]); }}}
            black_box(s); t }, ""),
        ("bloom-1bit", { let t=Instant::now(); let mut s=0.0f64;
            for _ in 0..reps { for i in 0..n { for j in 0..n { s+=jacc(&bdocs[i],&bdocs[j]); }}}
            black_box(s); t }, ""),
    ] {
        let ns = sink.elapsed().as_nanos() as f64 / (reps as f64 * n as f64 * n as f64);
        println!("  {label}: {ns:.1} ns/pair");
        let _ = elapsed;
    }
    println!();
}

// ── Prec@10 評価 ──────────────────────────────────────────────────────────

fn prec_eval(gsets: &[BTreeSet<String>], vocab: &Vocab, bdocs: &[Vec<u64>], ex_docs: &[Vec<u64>],
             lookup: &HashMap<String, f64>, max_idf: f64, m_idf: &[f32], n: usize) {
    let slots = 512;
    let uni_d: Vec<Vec<u32>> = gsets.iter().map(|g| build_u32(g,lookup,max_idf,slots,true)).collect();
    let test_qs = ["夢のやうに美しい","死にたい気持ち","侍の誇りと恥","恋しくて切ない","この世ならぬ"];
    println!("── Prec@10 比較 (5クエリ平均) ──────────────────────────────────────────");
    println!("  クエリ              │unary-PPR│bloom-PPR│ E44(参照)");
    println!("  ─────────────────────────────────────────────────────────");
    let (mut su, mut sb, mut se) = (0.0f32, 0.0f32, 0.0f32);
    for &q in &test_qs {
        let qg   = gram_set(q);
        let oov  = oov_rate(&qg, &vocab.terms);
        let qb   = virt_bloom(q, bdocs, oov);
        let q_ex = vocab.to_docbits(&qg).words;
        let gold = top_k_idx(&ex_docs.iter().map(|d| jacc(&q_ex,d) as f32).collect::<Vec<_>>(), 10);
        let q_u32 = build_u32(&qg, lookup, max_idf, slots, true);

        let sv_u  = uni_d.iter().map(|d| sim_u32(&q_u32, d) as f32).collect::<Vec<_>>();
        let sv_bl = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect::<Vec<_>>();
        let pu = p10(&gold, &ppr_rerank(&sv_u,  m_idf, ex_docs, &q_ex, n));
        let pb = p10(&gold, &ppr_rerank(&sv_bl, m_idf, ex_docs, &q_ex, n));
        let pe = p10(&gold, &ppr_rerank(&sv_bl, m_idf, ex_docs, &q_ex, n)); // E44
        su += pu; sb += pb; se += pe;
        println!("  {:18}: {:6.3}   │ {:6.3}   │ {:6.3}",
            q, pu, pb, pe);
    }
    let k = test_qs.len() as f32;
    println!("  平均Prec@10        : {:6.3}   │ {:6.3}   │ {:6.3}", su/k, sb/k, se/k);
}

// ── IDF u32 bloom 構築 ────────────────────────────────────────────────────

/// gram の IDF を整数化して 32bit パターンに変換し、slots スロットに OR 展開
fn build_u32(grams: &BTreeSet<String>, lookup: &HashMap<String, f64>,
             max_idf: f64, slots: usize, unary: bool) -> Vec<u32> {
    let mut v = vec![0u32; slots];
    for g in grams {
        if let Some(&idf) = lookup.get(g.as_str()) {
            let code = if unary { idf_unary(idf, max_idf) } else { idf_binary(idf, max_idf) };
            v[fnv64_str(g) as usize % slots] |= code;
        }
    }
    v
}

/// 温度計符号: IDF → k (0-32) → k 個の LSB を 1 にする
/// → AND=min(IDF_A,IDF_B), OR=max(IDF_A,IDF_B) に相当 (無衝突時)
fn idf_unary(idf: f64, max_idf: f64) -> u32 {
    let k = ((idf / max_idf) * 32.0).round() as u32;
    let k = k.min(32);
    if k == 0 { 0 } else { (1u64 << k) as u32 - 1 }
}

/// 2進数符号: IDF → k (0-31) → k を 32bit 整数値として格納
fn idf_binary(idf: f64, max_idf: f64) -> u32 {
    ((idf / max_idf) * 31.0).round() as u32
}

/// u32 スロット Jaccard: popcount(AND) / popcount(OR)
fn sim_u32(a: &[u32], b: &[u32]) -> f64 {
    let (mut i, mut u) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b) { i += (x & y).count_ones(); u += (x | y).count_ones(); }
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

/// 正確な IDF-Jaccard (float): Σ min(IDF) / Σ max(IDF) for all grams in A ∪ B
fn exact_idf_jacc(a: &BTreeSet<String>, b: &BTreeSet<String>, lookup: &HashMap<String, f64>) -> f64 {
    let (mut inter, mut union_v) = (0.0f64, 0.0f64);
    for g in a.iter().chain(b.iter()) {
        if b.contains(g) && a.contains(g) {
            let v = lookup.get(g.as_str()).copied().unwrap_or(0.0);
            inter += v; union_v += v;
        } else {
            union_v += lookup.get(g.as_str()).copied().unwrap_or(0.0);
        }
    }
    if union_v < 1e-12 { 0.0 } else { inter / union_v }
}

fn build_lookup(vocab: &Vocab) -> HashMap<String, f64> {
    vocab.terms.iter().zip(&vocab.idf_sq)
        .map(|(t, &sq)| (t.clone(), (sq as f64).sqrt()))
        .collect()
}

fn mae_f32(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x,y)| (x-y).abs()).sum::<f32>() / a.len() as f32
}

fn ppr_rerank(v0: &[f32], m_mat: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    let s = ppr(v0, m_mat, n, LAMBDA, STEPS);
    let mut out = vec![0.0f32; n];
    for &i in &top_k_idx(&s, K_RERANK) { out[i] = jacc(q_ex, &ex_docs[i]) as f32; }
    out
}

fn virt_bloom(q: &str, bdocs: &[Vec<u64>], oov_r: f64) -> Vec<u64> {
    let qb = merged_char_filter(q, 2, 3, BITS);
    if oov_r < 0.95 { return qb; }
    let anc = top_k_idx(&bdocs.iter().map(|d| jacc(&qb,d) as f32).collect::<Vec<_>>(), 1)[0];
    qb.iter().zip(&bdocs[anc]).map(|(&a,&b)| a|b).collect()
}

fn p10(gold: &[usize], s: &[f32]) -> f32 {
    precision_at_k(gold, &top_k_idx(s, 10), 10) as f32
}
