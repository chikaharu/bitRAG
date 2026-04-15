/// E48: A行列 × 虚構挿入行列 (A × M_idf)
///
/// E47 の A (m×n, bloom 多視点) に E44 の M_idf (n×n, 語彙 IDF 伝播) を掛け合わせる。
///
/// A_prop^k = A × M_idf^k  (m×n)
///   → 仮想トークン j の bloom 視点を、語彙解像度の共起グラフで k ホップ伝播
///
/// 集計戦略:
///   prop_max   : col_max(A × M_idf)       ← 1ホップ後の最善仮想tok
///   prop2_max  : col_max(A × M_idf²)      ← 2ホップ
///   row_ppr_max: 各行に PPR(M_idf) → 行間 max
///   row_ppr_avg: 各行に PPR(M_idf) → 行間 mean → exact 再ランク
///   E44        : bloom PPR(M_idf) → top-50 exact (参照)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;
use std::time::Instant;

const CORPUS:   &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:     usize = 4096;
const LAMBDA:   f32   = 0.85;
const STEPS:    usize = 5;
const K_RERANK: usize = 50;

fn main() {
    let sents  = load_corpus(CORPUS);
    let n      = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let vocab  = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits>  = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s,2,3,BITS)).collect();
    let ex_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();

    // ── M_idf 構築 (語彙解像度の伝播行列) ────────────────────────────────
    let t0 = Instant::now();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);
    let m_idf2 = matmul(&m_idf, &m_idf, n);      // M²
    println!("M_idf 構築: {}ms\n", t0.elapsed().as_millis());

    let test_qs = ["夢のやうに美しい","死にたい気持ち","侍の誇りと恥","恋しくて切ない","この世ならぬ"];
    let m_vals  = [1usize, 5, 10, 20];

    println!("=== E48: A × M_idf 行列積 (n={n}) ===\n");
    println!("── m sweep × 集計戦略 × Prec@10 ─────────────────────────────────────────");
    println!("  m  │prop_max│prop2max│ppr_max │ppr_avg │ E44(参照)");
    println!("  ──────────────────────────────────────────────────────");

    let t1 = Instant::now();
    for &m in &m_vals {
        let sums = sweep(&test_qs, m, &vocab, &bdocs, &ex_docs, &m_idf, &m_idf2, n);
        let k = test_qs.len() as f32;
        println!("  m={:2} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3}",
            m, sums[0]/k, sums[1]/k, sums[2]/k, sums[3]/k, sums[4]/k);
    }
    println!("  評価時間: {}ms\n", t1.elapsed().as_millis());

    // ── OOV デモ ─────────────────────────────────────────────────────────
    println!("=== OOV デモ: A × M_idf によるスコア推移 (m=10, row_ppr_max) ===");
    let oov_cases = [("in-vocab ","悲しい思ひは夢のやうに"),
                     ("部分OOV  ","忘れがたき切なき恋しさ"),
                     ("完全OOV  ","エモーショナル センチメンタル")];
    for &(lbl, q) in &oov_cases {
        let qg   = gram_set(q);
        let oov  = oov_rate(&qg, &vocab.terms);
        let qb   = virt_bloom(q, &bdocs, oov);
        let q_ex = vocab.to_docbits(&qg).words;
        let sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
        let a    = build_a(&qb, &top_k_idx(&sv, 10), &bdocs, n);
        let s    = row_ppr_agg(&a, 10, &m_idf, &ex_docs, &q_ex, n, true);
        let top1 = top_k_idx(&s, 1)[0];
        println!("  {} OOV:{:3.0}%  top1=[{:3}]{:.3}  \"{}\"",
            lbl, oov*100.0, top1, s[top1], sents[top1].chars().take(25).collect::<String>());
    }
}

// ── sweep ─────────────────────────────────────────────────────────────────

fn sweep(qs: &[&str], m: usize, vocab: &Vocab, bdocs: &[Vec<u64>], ex_docs: &[Vec<u64>],
         m_idf: &[f32], m_idf2: &[f32], n: usize) -> [f32; 5] {
    let mut sums = [0.0f32; 5];
    for &q in qs {
        let qg   = gram_set(q);
        let oov  = oov_rate(&qg, &vocab.terms);
        let qb   = virt_bloom(q, bdocs, oov);
        let q_ex = vocab.to_docbits(&qg).words;
        let gold = top_k_idx(&ex_docs.iter().map(|d| jacc(&q_ex,d) as f32).collect::<Vec<_>>(), 10);
        let sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb,d) as f32).collect();
        let anchors = top_k_idx(&sv, m);
        let a    = build_a(&qb, &anchors, bdocs, n);

        // A × M_idf  (col_max)
        let ap1  = matvec_rows(&a, m_idf, m, n);
        let s1   = col_max(&ap1, m, n);
        // A × M_idf² (col_max)
        let ap2  = matvec_rows(&a, m_idf2, m, n);
        let s2   = col_max(&ap2, m, n);
        // 各行 PPR(M_idf) → max 集計 → exact 再ランク
        let s3   = row_ppr_agg(&a, m, m_idf, ex_docs, &q_ex, n, true);
        // 各行 PPR(M_idf) → mean 集計 → exact 再ランク
        let s4   = row_ppr_agg(&a, m, m_idf, ex_docs, &q_ex, n, false);
        // E44: bloom PPR(M_idf) → exact 再ランク
        let s5   = ppr_rerank(&sv, m_idf, ex_docs, &q_ex, n);

        let ps = [p10(&gold,&s1), p10(&gold,&s2), p10(&gold,&s3),
                  p10(&gold,&s4), p10(&gold,&s5)];
        for (i,&v) in ps.iter().enumerate() { sums[i] += v; }
    }
    sums
}

// ── 行列演算 ──────────────────────────────────────────────────────────────

/// A (m×n) の各行に M (n×n) を掛ける → B (m×n)
fn matvec_rows(a: &[f32], m_mat: &[f32], m: usize, n: usize) -> Vec<f32> {
    let mut b = vec![0.0f32; m * n];
    for j in 0..m {
        for k in 0..n {
            let ajk = a[j*n+k]; if ajk < 1e-9 { continue; }
            for i in 0..n { b[j*n+i] += ajk * m_mat[k*n+i]; }
        }
    }
    b
}

fn matmul(a: &[f32], b: &[f32], n: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for i in 0..n { for k in 0..n {
        let aik = a[i*n+k]; if aik < 1e-9 { continue; }
        for j in 0..n { c[i*n+j] += aik * b[k*n+j]; }
    }}
    c
}

fn col_max(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| (0..m).map(|j| a[j*n+i]).fold(0.0f32, f32::max)).collect()
}

/// 各行 j に PPR(M_idf) → max/mean 集計 → top-50 exact 再ランク
fn row_ppr_agg(a: &[f32], m: usize, m_mat: &[f32], ex_docs: &[Vec<u64>],
               q_ex: &[u64], n: usize, use_max: bool) -> Vec<f32> {
    let mut agg = vec![0.0f32; n];
    for j in 0..m {
        let v0: Vec<f32> = (0..n).map(|i| a[j*n+i]).collect();
        let pv = ppr(&v0, m_mat, n, LAMBDA, STEPS);
        if use_max {
            for i in 0..n { if pv[i] > agg[i] { agg[i] = pv[i]; } }
        } else {
            for i in 0..n { agg[i] += pv[i] / m as f32; }
        }
    }
    ppr_rerank(&agg, m_mat, ex_docs, q_ex, n)
}

fn ppr_rerank(v0: &[f32], m_mat: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    let s = ppr(v0, m_mat, n, LAMBDA, STEPS);
    let mut out = vec![0.0f32; n];
    for &i in &top_k_idx(&s, K_RERANK) { out[i] = jacc(q_ex, &ex_docs[i]) as f32; }
    out
}

// ── A 行列 ────────────────────────────────────────────────────────────────

fn build_a(qb: &[u64], anchors: &[usize], bdocs: &[Vec<u64>], n: usize) -> Vec<f32> {
    let m = anchors.len();
    let mut a = vec![0.0f32; m * n];
    for (j, &ai) in anchors.iter().enumerate() {
        let aug: Vec<u64> = qb.iter().zip(&bdocs[ai]).map(|(&q,&d)| q|d).collect();
        for i in 0..n { a[j*n+i] = jacc(&aug, &bdocs[i]) as f32; }
    }
    a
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
