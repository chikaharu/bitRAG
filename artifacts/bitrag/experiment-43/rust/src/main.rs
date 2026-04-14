/// 実験No.43: bloom popcount × M^k — アンカー接続・行列冪乗との統合
///
/// 問い: exact Jaccard で構築した M_doc を bloom 近似 M_bloom に置き換えても
///       M^k のランク順序は保存されるか？
///
/// E27: M^k → 主題ベクトルへ収束 (exact)
/// E38: char 2+3g 4096bit bloom → r=0.984 (点ペア Jaccard 近似)
/// ここ: M の各要素を bloom Jaccard で置き換え → M^k の品質を評価
///
/// 評価:
///   Pearson(exact M^k スコア, bloom M^k スコア) — 行列全体のランク保存
///   Precision@20 — クエリベクトル伝播後の上位20件一致率

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_binary, row_normalize, hop, ppr};
use std::time::Instant;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const TOP_N:  usize = 20;
const K_MAX:  usize = 8;      // 最大冪乗ステップ数
const BLOOM_SIZES: &[usize] = &[64, 256, 1024, 4096, 16384];

fn main() {
    println!("=== 実験No.43: bloom popcount × M^k 行列冪乗統合 ===\n");

    // ── 読み込み ────────────────────────────────────────────────────────────
    let sentences = load_corpus(CORPUS);
    let n = sentences.len();
    let gsets: Vec<_> = sentences.iter().map(|s| gram_set(s)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let doc_bits: Vec<DocBits> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    println!("コーパス: {}文書  vocab: {} gram\n", n, vocab.terms.len());

    // ── exact M 構築 (E27ベース) ─────────────────────────────────────────
    let t0 = Instant::now();
    let mut m_exact = build_mdoc_binary(&doc_bits, n);
    row_normalize(&mut m_exact, n);
    let exact_build_us = t0.elapsed().as_micros();

    // ── Part 1: bloom bit数 × M_bloom Pearson(exact_M) ────────────────────
    println!("── Part 1: bloom bit数 vs exact M (要素ペア Pearson) ───────────────────");
    println!("  bits    構築(µs)   Pearson(M)  Pearson(M²)  Pearson(M⁴)  Pearson(M⁸)");
    println!("  ───────────────────────────────────────────────────────────────────────");

    // exact M^k を事前に計算
    let m_exact_k: Vec<Vec<f32>> = {
        let mut mks = vec![m_exact.clone()]; // k=1
        for _ in 1..K_MAX.ilog2() as usize + 1 {
            let prev = mks.last().unwrap();
            let next = matmul(prev, &m_exact, n); // M^(2^k) = M^(2^(k-1)) × M
            mks.push(next);
        }
        // k=1,2,4,8
        vec![
            mks[0].clone(),
            hop_k(&m_exact, &m_exact, n, 2),
            hop_k(&m_exact, &m_exact, n, 4),
            hop_k(&m_exact, &m_exact, n, 8),
        ]
    };

    for &bits in BLOOM_SIZES {
        let t1 = Instant::now();
        let bloom_docs: Vec<Vec<u64>> = sentences.iter()
            .map(|s| merged_char_filter(s, 2, 3, bits)).collect();
        let mut mb = build_bloom_matrix(&bloom_docs, n);
        row_normalize(&mut mb, n);
        let build_us = t1.elapsed().as_micros();

        let r1 = pearson_f32(&mb, &m_exact_k[0]);
        let r2 = pearson_f32(&hop_k(&mb, &m_exact, n, 2), &m_exact_k[1]);
        let r4 = pearson_f32(&hop_k(&mb, &m_exact, n, 4), &m_exact_k[2]);
        let r8 = pearson_f32(&hop_k(&mb, &m_exact, n, 8), &m_exact_k[3]);

        println!("  {:6}  {:8}   {:9.4}    {:9.4}    {:9.4}    {:9.4}",
            bits, build_us, r1, r2, r4, r8);
    }
    println!("  exact   {:8}   (基準)      (基準)       (基準)       (基準)",
        exact_build_us);

    println!();

    // ── Part 2: クエリベクトル伝播の Precision@TOP_N ─────────────────────
    println!("── Part 2: クエリ伝播 Precision@{} (各k) ─────────────────────────────",
        TOP_N);
    println!("  bits      k=1    k=2    k=4    k=8   構築(µs)");
    println!("  ──────────────────────────────────────────────────");

    // 5クエリの平均 Precision@20 を計測
    let query_docs: Vec<usize> = (0..5).map(|i| i * (n / 5)).collect();

    for &bits in BLOOM_SIZES {
        let bloom_docs: Vec<Vec<u64>> = sentences.iter()
            .map(|s| merged_char_filter(s, 2, 3, bits)).collect();
        let t1 = Instant::now();
        let mut mb = build_bloom_matrix(&bloom_docs, n);
        row_normalize(&mut mb, n);
        let build_us = t1.elapsed().as_micros();

        let prec: Vec<f64> = [1,2,4,8].iter().map(|&k| {
            let avg = query_docs.iter().map(|&qi| {
                // exact top-N
                let v0 = one_hot(qi, n);
                let exact_scores = apply_hops(&v0, &m_exact, n, k);
                let gold: std::collections::HashSet<usize> =
                    top_k_idx(&exact_scores, TOP_N).into_iter().collect();
                // bloom top-N
                let bloom_scores = apply_hops(&v0, &mb, n, k);
                let pred: std::collections::HashSet<usize> =
                    top_k_idx(&bloom_scores, TOP_N).into_iter().collect();
                gold.intersection(&pred).count() as f64 / TOP_N as f64
            }).sum::<f64>() / query_docs.len() as f64;
            avg
        }).collect();

        println!("  {:6}    {:.3}  {:.3}  {:.3}  {:.3}  {:7}",
            bits, prec[0], prec[1], prec[2], prec[3], build_us);
    }
    // exact vs exact (基準=1.0)
    println!("  exact     1.000  1.000  1.000  1.000  {:7}", exact_build_us);

    println!();

    // ── Part 3: byte gram vs char gram (4096bit, k=4) ─────────────────────
    println!("── Part 3: byte gram vs char gram M^4 の Precision@{} ─────────────────",
        TOP_N);
    for (label, docs) in [
        ("char 2+3g", sentences.iter().map(|s| merged_char_filter(s, 2, 3, 4096)).collect::<Vec<_>>()),
        ("byte 1..8", sentences.iter().map(|s| merged_filter(s.as_bytes(), 1, 8, 4096)).collect::<Vec<_>>()),
    ] {
        let mut mb = build_bloom_matrix(&docs, n);
        row_normalize(&mut mb, n);
        let avg_prec = query_docs.iter().map(|&qi| {
            let v0 = one_hot(qi, n);
            let gold: std::collections::HashSet<usize> =
                top_k_idx(&apply_hops(&v0, &m_exact, n, 4), TOP_N).into_iter().collect();
            let pred: std::collections::HashSet<usize> =
                top_k_idx(&apply_hops(&v0, &mb, n, 4), TOP_N).into_iter().collect();
            gold.intersection(&pred).count() as f64 / TOP_N as f64
        }).sum::<f64>() / query_docs.len() as f64;
        println!("  {:12} 4096bit  Prec@{}: {:.3}", label, TOP_N, avg_prec);
    }

    println!();

    // ── Part 4: PPR (E27の λ=0.85) bloom vs exact ────────────────────────
    println!("── Part 4: PPR λ=0.85 × 5steps、bloom vs exact ───────────────────────");
    for (label, docs) in [
        ("char 2+3g", sentences.iter().map(|s| merged_char_filter(s, 2, 3, 4096)).collect::<Vec<_>>()),
        ("byte 1..8", sentences.iter().map(|s| merged_filter(s.as_bytes(), 1, 8, 4096)).collect::<Vec<_>>()),
    ] {
        let mut mb = build_bloom_matrix(&docs, n);
        row_normalize(&mut mb, n);
        let avg_prec = query_docs.iter().map(|&qi| {
            let v0 = one_hot(qi, n);
            let gold: std::collections::HashSet<usize> =
                top_k_idx(&ppr(&v0, &m_exact, n, 0.85, 5), TOP_N).into_iter().collect();
            let pred: std::collections::HashSet<usize> =
                top_k_idx(&ppr(&v0, &mb, n, 0.85, 5), TOP_N).into_iter().collect();
            gold.intersection(&pred).count() as f64 / TOP_N as f64
        }).sum::<f64>() / query_docs.len() as f64;
        println!("  {:12} 4096bit  PPR Prec@{}: {:.3}", label, TOP_N, avg_prec);
    }
}

// ── ユーティリティ ─────────────────────────────────────────────────────────

/// bloom Jaccard で n×n 類似度行列を構築
fn build_bloom_matrix(docs: &[Vec<u64>], n: usize) -> Vec<f32> {
    let mut m = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            m[i * n + j] = jacc(&docs[i], &docs[j]) as f32;
        }
    }
    m
}

/// k ステップの hop (M^k) を v0 に適用
fn apply_hops(v0: &[f32], m: &[f32], n: usize, k: usize) -> Vec<f32> {
    let mut v = v0.to_vec();
    for _ in 0..k { v = hop(&v, m, n); }
    v
}

/// 2つの f32 ベクトルの Pearson 相関 (行列全要素)
fn pearson_f32(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().map(|&x| x as f64).sum::<f64>() / n;
    let mb = b.iter().map(|&x| x as f64).sum::<f64>() / n;
    let num: f64 = a.iter().zip(b).map(|(x,y)| ((*x as f64)-ma)*((*y as f64)-mb)).sum();
    let da  = a.iter().map(|x| ((*x as f64)-ma).powi(2)).sum::<f64>().sqrt();
    let db  = b.iter().map(|y| ((*y as f64)-mb).powi(2)).sum::<f64>().sqrt();
    if da < 1e-12 || db < 1e-12 { 0.0 } else { num / (da * db) }
}

/// 行列積 A × B (n×n dense)
fn matmul(a: &[f32], b: &[f32], n: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            if aik == 0.0 { continue; }
            for j in 0..n {
                c[i * n + j] += aik * b[k * n + j];
            }
        }
    }
    c
}

/// k ステップの行列伝播 (M^k として使用、ただしベクトル × 行列)
fn hop_k(init_m: &[f32], base_m: &[f32], n: usize, k: usize) -> Vec<f32> {
    // 行列全体を k ステップ伝播した結果を返す (M^k の代わりに全行について hop)
    // 各行 i について apply_hops(unit_i, base_m, n, k) を計算
    let mut result = vec![0.0f32; n * n];
    for i in 0..n {
        let v0: Vec<f32> = (0..n).map(|j| init_m[i * n + j]).collect();
        let vk = apply_hops(&v0, base_m, n, k - 1);
        for j in 0..n { result[i * n + j] = vk[j]; }
    }
    result
}

fn one_hot(idx: usize, n: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; n];
    v[idx] = 1.0;
    v
}

fn top_k_idx(v: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| v[b].partial_cmp(&v[a]).unwrap());
    idx.into_iter().take(k).collect()
}
