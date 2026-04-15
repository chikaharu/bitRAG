/// E47: クエリ×仮想トークン 類似度行列 A (ポップカウント系)
///
/// A[j][i] = popcount_jacc( q_bloom | anc_j_bloom, doc_i_bloom )
///   j = 仮想トークン候補 (bloom top-m アンカー文書)
///   i = 文書インデックス
///
/// 集計戦略の比較:
///   A_max  : score[i] = max_j A[j][i]          (最善仮想tok選択)
///   A_mean : score[i] = mean_j A[j][i]         (投票平均)
///   A_r1   : score[i] = rank-1近似のv[i]        (SVD第1特異ベクトル)
///   ATA_PPR: A^T A → PPR(λ=0.85) → exact再ランク (仮想tok媒介共起 × PPR)
///   E44    : bloom-PPR + exact再ランク (参照)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::matrix::{row_normalize, ppr};
use std::collections::BTreeSet;
use std::time::Instant;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const LAMBDA: f32   = 0.85;
const STEPS:  usize = 5;
const K_RERANK: usize = 50;

fn main() {
    let sents   = load_corpus(CORPUS);
    let n       = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let vocab   = Vocab::build(&gsets, n, 0);
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s,2,3,BITS)).collect();
    let ex_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();

    // E44 参照用 bloom-PPR 行列 (build_bloom_matrix)
    let mut bloom_mat = build_bloom_matrix(&bdocs, n);
    row_normalize(&mut bloom_mat, n);

    let test_qs = ["夢のやうに美しい","死にたい気持ち","侍の誇りと恥","恋しくて切ない","この世ならぬ"];
    let m_vals  = [1usize, 5, 10, 20];

    println!("=== E47: クエリ×仮想トークン A行列 (n={n}) ===\n");
    println!("── m sweep × 集計戦略 × Prec@10 ──────────────────────────────────────");
    println!("  m  │  A_max │ A_mean │  A_r1  │ ATA_PPR│ E44(参照)");
    println!("  ────────────────────────────────────────────────────");

    let t_start = Instant::now();
    for &m in &m_vals {
        let mut sums = [0.0f32; 5];
        for &q in &test_qs {
            let qg   = gram_set(q);
            let oov  = oov_rate(&qg, &vocab.terms);
            let qb   = virt_query_bloom(q, &qg, &bdocs, oov);
            let q_ex = vocab.to_docbits(&qg).words;
            let gold = top_k_idx(
                &ex_docs.iter().map(|d| jacc(&q_ex, d) as f32).collect::<Vec<_>>(), 10);

            // ── A 行列構築 ──────────────────────────────────────────────────
            // アンカー = bloom上位 m 件
            let bloom_sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
            let anchors  = top_k_idx(&bloom_sv, m);
            let a = build_a(&qb, &anchors, &bdocs, n); // m×n

            // 集計戦略
            let s_max  = col_max(&a, m, n);
            let s_mean = col_mean(&a, m, n);
            let s_r1   = rank1_right(&a, m, n);         // A の右特異ベクトル ≈

            // A^T A (n×n) → PPR → exact 再ランク
            let ata    = ata_matrix(&a, m, n);
            let mut ata_norm = ata.clone();
            row_normalize(&mut ata_norm, n);
            let s_ata  = ppr_rerank(&s_max, &ata_norm, &ex_docs, &q_ex, n);

            // E44: bloom-PPR → exact 再ランク
            let s_e44  = ppr_rerank(&bloom_sv, &bloom_mat, &ex_docs, &q_ex, n);

            let precs = [
                prec10(&gold, &top_k_idx(&s_max,  10)),
                prec10(&gold, &top_k_idx(&s_mean, 10)),
                prec10(&gold, &top_k_idx(&s_r1,   10)),
                prec10(&gold, &top_k_idx(&s_ata,  10)),
                prec10(&gold, &top_k_idx(&s_e44,  10)),
            ];
            for (i,&p) in precs.iter().enumerate() { sums[i] += p; }
        }
        let k = test_qs.len() as f32;
        println!("  m={:2} │ {:6.3}  │ {:6.3}  │ {:6.3}  │ {:6.3}  │ {:6.3}",
            m, sums[0]/k, sums[1]/k, sums[2]/k, sums[3]/k, sums[4]/k);
    }
    println!("  評価時間: {}ms\n", t_start.elapsed().as_millis());

    // ── OOV デモ: A 行列のスコア推移 ────────────────────────────────────────
    println!("=== OOV デモ: 完全OOV クエリで m を増やした時のスコア推移 ===");
    let oov_qs = [("in-vocab ","悲しい思ひは夢のやうに"),
                  ("部分OOV  ","忘れがたき切なき恋しさ"),
                  ("完全OOV  ","エモーショナル センチメンタル")];
    for &(lbl, q) in &oov_qs {
        let qg  = gram_set(q);
        let oov = oov_rate(&qg, &vocab.terms);
        let qb  = virt_query_bloom(q, &qg, &bdocs, oov);
        let bloom_sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
        print!("  {} OOV:{:.0}%  m=", lbl, oov*100.0);
        for &m in &[1usize,5,10,20] {
            let ancs = top_k_idx(&bloom_sv, m);
            let a    = build_a(&qb, &ancs, &bdocs, n);
            let s    = col_max(&a, m, n);
            let top1_score = s.iter().cloned().fold(0.0f32, f32::max);
            print!("{m}→{:.3}  ", top1_score);
        }
        println!();
    }

    println!("\n  仮説結果:");
    println!("  H47a (列max > 列mean): 上表で A_max と A_mean を比較");
    println!("  H47b (A^TA PPR ≈ E44): ATA_PPR vs E44(参照) の差を確認");
    println!("  H47c (最適 m): 各行の ATA_PPR スコアピークを確認");
}

// ── A 行列 & 集計 ─────────────────────────────────────────────────────────

/// A (m×n): A[j*n+i] = jacc(q_bloom | anchor_j, doc_i)
fn build_a(qb: &[u64], anchors: &[usize], bdocs: &[Vec<u64>], n: usize) -> Vec<f32> {
    let m = anchors.len();
    let mut a = vec![0.0f32; m * n];
    for (j, &ai) in anchors.iter().enumerate() {
        let aug: Vec<u64> = qb.iter().zip(&bdocs[ai]).map(|(&q, &d)| q | d).collect();
        for i in 0..n {
            a[j*n+i] = jacc(&aug, &bdocs[i]) as f32;
        }
    }
    a
}

fn col_max(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| (0..m).map(|j| a[j*n+i]).fold(0.0f32, f32::max)).collect()
}

fn col_mean(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| (0..m).map(|j| a[j*n+i]).sum::<f32>() / m as f32).collect()
}

/// A の第1右特異ベクトル ≈ (べき乗法: v = A^T A v / ||...||)
fn rank1_right(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    let mut v = vec![1.0f32 / (n as f32).sqrt(); n];
    for _ in 0..10 {
        // w = A v  (m×1)
        let w: Vec<f32> = (0..m).map(|j| (0..n).map(|i| a[j*n+i] * v[i]).sum()).collect();
        // v = A^T w  (n×1)
        let mut v2: Vec<f32> = (0..n).map(|i| (0..m).map(|j| a[j*n+i] * w[j]).sum()).collect();
        let norm: f32 = v2.iter().map(|x| x*x).sum::<f32>().sqrt().max(1e-9);
        v2.iter_mut().for_each(|x| *x /= norm);
        v = v2;
    }
    v
}

/// A^T A (n×n 対称行列)
fn ata_matrix(a: &[f32], m: usize, n: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for j in 0..m {
        for i in 0..n {
            let aij = a[j*n+i];
            if aij < 1e-9 { continue; }
            for k in i..n {
                let v = aij * a[j*n+k];
                c[i*n+k] += v;
                if k != i { c[k*n+i] += v; }
            }
        }
    }
    c
}

fn ppr_rerank(v0: &[f32], m: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    let s_ppr = ppr(v0, m, n, LAMBDA, STEPS);
    let cands = top_k_idx(&s_ppr, K_RERANK);
    let mut out = vec![0.0f32; n];
    for &i in &cands { out[i] = jacc(q_ex, &ex_docs[i]) as f32; }
    out
}

fn prec10(gold: &[usize], pred: &[usize]) -> f32 {
    precision_at_k(gold, pred, 10) as f32
}

/// 完全OOV (oov>=0.95) → bloom top-1 OR 合成
fn virt_query_bloom(q: &str, qg: &BTreeSet<String>, bdocs: &[Vec<u64>], oov_r: f64) -> Vec<u64> {
    let qb = merged_char_filter(q, 2, 3, BITS);
    if oov_r < 0.95 { return qb; }
    let anc_sc: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
    let anc = top_k_idx(&anc_sc, 1)[0];
    qb.iter().zip(&bdocs[anc]).map(|(&a, &b)| a | b).collect()
}
