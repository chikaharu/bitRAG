/// E48: A行列 × 虚構挿入行列 — 前向き・後ろ向き・双方向伝播
///
/// 前向き : A × M_idf       (m×n) 仮想tok→文書へ押し出す
/// 後ろ向き: A × M_idf^T    (m×n) 文書←仮想tokへ引き寄せる
/// 双方向AND: (A×M) ⊙ (A×M^T)     両側が合意した文書だけ残す
/// 双方向OR : (A×M) + (A×M^T)      双方向の到達度を合算
/// 2ホップ  : A × M_idf²           2段語彙伝播
/// row_PPR  : 各行 PPR(M_idf) → max/mean 集計 → exact 再ランク
/// E44      : bloom PPR(M_idf) → top-50 exact (参照)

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

    let t0 = Instant::now();
    let mut m_fwd = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_fwd, n);
    let m_bwd  = transpose(&m_fwd, n);          // M^T (後ろ向き)
    let m_fwd2 = matmul(&m_fwd, &m_fwd, n);    // M² (2ホップ)
    println!("M_idf 構築: {}ms\n", t0.elapsed().as_millis());

    let test_qs = ["夢のやうに美しい","死にたい気持ち","侍の誇りと恥","恋しくて切ない","この世ならぬ"];
    let m_vals  = [1usize, 5, 10, 20];

    println!("=== E48: A × M / A × M^T 双方向伝播 (n={n}) ===\n");
    println!("── m sweep × Prec@10 (5クエリ平均) ──────────────────────────────────────");
    println!("  m  │ fwd_max│ bwd_max│AND_max │ OR_max │ M²_max │ppr_max │ E44");
    println!("  ──────────────────────────────────────────────────────────────────");

    let t1 = Instant::now();
    for &m in &m_vals {
        let r = sweep(&test_qs, m, &vocab, &bdocs, &ex_docs,
                      &m_fwd, &m_bwd, &m_fwd2, n);
        let k = test_qs.len() as f32;
        println!("  m={:2} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3} │ {:6.3}",
            m, r[0]/k, r[1]/k, r[2]/k, r[3]/k, r[4]/k, r[5]/k, r[6]/k);
    }
    println!("  評価時間: {}ms\n", t1.elapsed().as_millis());

    // ── OOV デモ (m=10, AND vs OR vs E44) ───────────────────────────────
    println!("=== OOV デモ: 双方向伝播スコア推移 (m=10) ===");
    let oov_cases = [("in-vocab ","悲しい思ひは夢のやうに"),
                     ("部分OOV  ","忘れがたき切なき恋しさ"),
                     ("完全OOV  ","エモーショナル センチメンタル")];
    for &(lbl, q) in &oov_cases {
        let qg    = gram_set(q);
        let oov   = oov_rate(&qg, &vocab.terms);
        let qb    = virt_bloom(q, &bdocs, oov);
        let q_ex  = vocab.to_docbits(&qg).words;
        let sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb,d) as f32).collect();
        let a = build_a(&qb, &top_k_idx(&sv, 10), &bdocs, n);
        let af = matvec_rows(&a, &m_fwd, 10, n);
        let ab = matvec_rows(&a, &m_bwd, 10, n);
        let s_and = exact_rerank(&col_hadamard(&af,&ab,10,n,false), &ex_docs, &q_ex, n);
        let s_or  = exact_rerank(&col_hadamard(&af,&ab,10,n,true),  &ex_docs, &q_ex, n);
        let s_e44 = ppr_rerank(&sv, &m_fwd, &ex_docs, &q_ex, n);
        let top_a = top_k_idx(&s_and, 1)[0];
        let top_o = top_k_idx(&s_or,  1)[0];
        let top_e = top_k_idx(&s_e44, 1)[0];
        println!("  {} OOV:{:3.0}%  AND[{:3}]{:.3}  OR[{:3}]{:.3}  E44[{:3}]{:.3}",
            lbl, oov*100.0, top_a, s_and[top_a], top_o, s_or[top_o], top_e, s_e44[top_e]);
    }
}

// ── sweep ─────────────────────────────────────────────────────────────────

fn sweep(qs: &[&str], m: usize, vocab: &Vocab, bdocs: &[Vec<u64>], ex_docs: &[Vec<u64>],
         m_fwd: &[f32], m_bwd: &[f32], m_fwd2: &[f32], n: usize) -> [f32; 7] {
    let mut r = [0.0f32; 7];
    for &q in qs {
        let qg  = gram_set(q);
        let oov = oov_rate(&qg, &vocab.terms);
        let qb  = virt_bloom(q, bdocs, oov);
        let q_ex = vocab.to_docbits(&qg).words;
        let gold = top_k_idx(&ex_docs.iter().map(|d| jacc(&q_ex,d) as f32).collect::<Vec<_>>(), 10);
        let sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb,d) as f32).collect();
        let a   = build_a(&qb, &top_k_idx(&sv, m), bdocs, n);

        let af  = matvec_rows(&a, m_fwd,  m, n);   // A × M
        let ab  = matvec_rows(&a, m_bwd,  m, n);   // A × M^T
        let af2 = matvec_rows(&a, m_fwd2, m, n);   // A × M²

        let s_fwd = exact_rerank(&col_max(&af, m, n),                       ex_docs, &q_ex, n);
        let s_bwd = exact_rerank(&col_max(&ab, m, n),                       ex_docs, &q_ex, n);
        let s_and = exact_rerank(&col_hadamard(&af,&ab,m,n,false),          ex_docs, &q_ex, n);
        let s_or  = exact_rerank(&col_hadamard(&af,&ab,m,n,true),           ex_docs, &q_ex, n);
        let s_m2  = exact_rerank(&col_max(&af2, m, n),                      ex_docs, &q_ex, n);
        let s_ppr = row_ppr_max(&a, m, m_fwd, ex_docs, &q_ex, n);
        let s_e44 = ppr_rerank(&sv, m_fwd, ex_docs, &q_ex, n);

        let ps = [p10(&gold,&s_fwd), p10(&gold,&s_bwd), p10(&gold,&s_and),
                  p10(&gold,&s_or),  p10(&gold,&s_m2),  p10(&gold,&s_ppr),
                  p10(&gold,&s_e44)];
        for (i,&v) in ps.iter().enumerate() { r[i] += v; }
    }
    r
}

// ── 行列演算 ──────────────────────────────────────────────────────────────

fn matvec_rows(a: &[f32], m_mat: &[f32], m: usize, n: usize) -> Vec<f32> {
    let mut b = vec![0.0f32; m * n];
    for j in 0..m { for k in 0..n {
        let ajk = a[j*n+k]; if ajk < 1e-9 { continue; }
        for i in 0..n { b[j*n+i] += ajk * m_mat[k*n+i]; }
    }}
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

fn transpose(m: &[f32], n: usize) -> Vec<f32> {
    let mut t = vec![0.0f32; n * n];
    for i in 0..n { for j in 0..n { t[j*n+i] = m[i*n+j]; } }
    t
}

fn col_max(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| (0..m).map(|j| a[j*n+i]).fold(0.0f32, f32::max)).collect()
}

/// AND (積): fwd ⊙ bwd の col_max / OR (和): (fwd + bwd) の col_max
fn col_hadamard(af: &[f32], ab: &[f32], m: usize, n: usize, use_sum: bool) -> Vec<f32> {
    (0..n).map(|i| {
        (0..m).map(|j| {
            if use_sum { af[j*n+i] + ab[j*n+i] }
            else       { af[j*n+i] * ab[j*n+i] }
        }).fold(0.0f32, f32::max)
    }).collect()
}

fn row_ppr_max(a: &[f32], m: usize, m_mat: &[f32], ex_docs: &[Vec<u64>],
               q_ex: &[u64], n: usize) -> Vec<f32> {
    let mut agg = vec![0.0f32; n];
    for j in 0..m {
        let v0: Vec<f32> = (0..n).map(|i| a[j*n+i]).collect();
        let pv = ppr(&v0, m_mat, n, LAMBDA, STEPS);
        for i in 0..n { if pv[i] > agg[i] { agg[i] = pv[i]; } }
    }
    exact_rerank(&agg, ex_docs, q_ex, n)
}

fn exact_rerank(sv: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    for &i in &top_k_idx(sv, K_RERANK) { out[i] = jacc(q_ex, &ex_docs[i]) as f32; }
    out
}

fn ppr_rerank(v0: &[f32], m_mat: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    exact_rerank(&ppr(v0, m_mat, n, LAMBDA, STEPS), ex_docs, q_ex, n)
}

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
