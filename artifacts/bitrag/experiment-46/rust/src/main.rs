/// E46: 虚構挿入×仮想トークン × 類似度行列冪乗 × シフト × ポップカウント
///
/// 統合フレームワーク:
///   S[i][j] = α·bloom_jacc(dᵢ,dⱼ) + β·shift_idf(dᵢ,dⱼ)   (popcount ベース)
///   q_virt  = [jacc(q,dᵢ)]   ← 仮想ノード挿入 (虚構挿入)
///
/// 比較戦略:
///   E46-A: q_virt · Sᵏ        (純冪乗: 信号希釈あり)
///   E46-B: PPR(λ, Sᵏ→S)      (個人化ランダムウォーク on Sₐᵤ₉)
///   E44  : PPR(λ, M_idf)      (参照: gram共起行列)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;
use std::time::Instant;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const ALPHA:  f32   = 0.65;
const BETA:   f32   = 0.35;
const LAMBDA: f32   = 0.85;
const STEPS:  usize = 5;

fn main() {
    let sents  = load_corpus(CORPUS);
    let n      = sents.len();
    let gsets:  Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let vocab   = Vocab::build(&gsets, n, 0);
    let dbits:  Vec<DocBits>  = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let bdocs:  Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s,2,3,BITS)).collect();
    let ex_docs: Vec<Vec<u64>>= gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    // ── S_aug = α·S_bloom + β·S_shift ───────────────────────────────────
    let t0 = Instant::now();
    let mut s_aug = build_s(&dbits, &bdocs, &vocab, n);
    let t_build = t0.elapsed().as_millis();
    row_normalize(&mut s_aug, n);  // 行確率行列化 (PPRに備えて)

    // S^k 事前計算
    let s2 = matmul(&s_aug, &s_aug, n);
    let s4 = matmul(&s2,    &s2,    n);
    println!("S_aug 構築:{t_build}ms  S²,S⁴ 計算:{}ms\n", t0.elapsed().as_millis());

    // ── 定量評価 ─────────────────────────────────────────────────────────
    println!("=== E46 定量評価: Prec@10 (n={n}) ===");
    println!("  クエリ              │ S¹PPR │ S²PPR │ S⁴PPR │ S¹⁰mul │ E44(参照)");
    println!("  ─────────────────────────────────────────────────────────────────");
    let test_qs = ["夢のやうに美しい","死にたい気持ち","侍の誇りと恥","恋しくて切ない","この世ならぬ"];
    let mut sums = [0.0f32; 5];
    for &q in &test_qs {
        let qg   = gram_set(q);
        let oov  = oov_rate(&qg, &vocab.terms);
        let (qb, _) = virtual_query_bloom(q, &qg, &bdocs, oov);
        let sv: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
        let q_ex = vocab.to_docbits(&qg).words;
        let gold = top_k_idx(&ex_docs.iter().map(|d| jacc(&q_ex,d) as f32).collect::<Vec<_>>(), 10);

        // E46-A: q·Sᵏ (純冪乗, k=10 ≈ S∞方向)
        let s10 = matvec(&matmul(&s4,&matmul(&s4,&s2,n),n), &sv, n);

        // E46-B: PPR with S_aug (k=1,2,4)
        let p_s1 = ppr_rerank(&sv, &s_aug, &ex_docs, &q_ex, n);
        let p_s2 = ppr_rerank(&sv, &s2,    &ex_docs, &q_ex, n);
        let p_s4 = ppr_rerank(&sv, &s4,    &ex_docs, &q_ex, n);

        // E44 参照
        let e44  = ppr_rerank(&sv, &m_idf,  &ex_docs, &q_ex, n);

        let precs = [
            precision_at_k(&gold, &top_k_idx(&p_s1, 10), 10) as f32,
            precision_at_k(&gold, &top_k_idx(&p_s2, 10), 10) as f32,
            precision_at_k(&gold, &top_k_idx(&p_s4, 10), 10) as f32,
            precision_at_k(&gold, &top_k_idx(&s10,  10), 10) as f32,
            precision_at_k(&gold, &top_k_idx(&e44,  10), 10) as f32,
        ];
        for (i,&p) in precs.iter().enumerate() { sums[i] += p; }
        println!("  {:18}: {:6.3} │ {:6.3} │ {:6.3} │ {:6.3}  │ {:6.3}",
            q, precs[0], precs[1], precs[2], precs[3], precs[4]);
    }
    let k = test_qs.len() as f32;
    println!("  平均Prec@10        : {:6.3} │ {:6.3} │ {:6.3} │ {:6.3}  │ {:6.3}",
        sums[0]/k, sums[1]/k, sums[2]/k, sums[3]/k, sums[4]/k);

    // ── OOV デモ ─────────────────────────────────────────────────────────
    println!("\n=== OOV 虚構挿入デモ ===");
    println!("  仮想トークン: 完全OOV → bloom top-1 bitset を OR 合成");
    println!("  虚構挿入    : q_virt = [jacc(q,dᵢ)] → PPR(S_aug) で伝播\n");
    for &(lbl, q) in &[("in-vocab","悲しい思ひは夢のやうに"),
                        ("部分OOV ","忘れがたき切なき恋しさ"),
                        ("完全OOV ","エモーショナル センチメンタル")] {
        let qg   = gram_set(q);
        let oov  = oov_rate(&qg, &vocab.terms);
        let (qb_base, _) = virtual_query_bloom(q, &qg, &bdocs, 0.0);  // base (no augment)
        let (qb_aug,  nb) = virtual_query_bloom(q, &qg, &bdocs, oov);  // augmented
        let sv_base: Vec<f32> = bdocs.iter().map(|d| jacc(&qb_base, d) as f32).collect();
        let sv_aug:  Vec<f32> = bdocs.iter().map(|d| jacc(&qb_aug,  d) as f32).collect();
        let r_base = ppr(&sv_base, &s_aug, n, LAMBDA, STEPS);
        let r_aug  = ppr(&sv_aug,  &s_aug, n, LAMBDA, STEPS);
        let top_base = top_k_idx(&r_base, 1)[0];
        let top_aug  = top_k_idx(&r_aug,  1)[0];
        println!("  {} OOV:{:.0}% bitOR+:{:4}b │ base:[{:3}]{:.3} aug:[{:3}]{:.3}",
            lbl, oov*100.0, nb, top_base, r_base[top_base], top_aug, r_aug[top_aug]);
        println!("    base→ \"{}\"", sents[top_base].chars().take(28).collect::<String>());
        println!("    aug → \"{}\"", sents[top_aug ].chars().take(28).collect::<String>());
    }
}

// ── ユーティリティ ────────────────────────────────────────────────────────

fn build_s(dbits: &[DocBits], bdocs: &[Vec<u64>], vocab: &Vocab, n: usize) -> Vec<f32> {
    let mut s = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n {
            let sb = jacc(&bdocs[i], &bdocs[j]) as f32;
            let ss = dbits[i].sim_shift_idf(&dbits[j], &vocab.idf_sq, 1, 0.5);
            let v  = ALPHA * sb + BETA * ss;
            s[i*n+j] = v;  s[j*n+i] = v;
        }
    }
    s
}

fn matvec(s: &[f32], v: &[f32], n: usize) -> Vec<f32> {
    (0..n).map(|i| (0..n).map(|j| s[i*n+j] * v[j]).sum()).collect()
}

fn matmul(a: &[f32], b: &[f32], n: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for i in 0..n { for k in 0..n {
        let aik = a[i*n+k]; if aik < 1e-9 { continue; }
        for j in 0..n { c[i*n+j] += aik * b[k*n+j]; }
    }}
    c
}

/// PPR(λ=0.85) → top-50 exact 再ランク
fn ppr_rerank(v0: &[f32], m: &[f32], ex_docs: &[Vec<u64>], q_ex: &[u64], n: usize) -> Vec<f32> {
    let s_ppr = ppr(v0, m, n, LAMBDA, STEPS);
    let cands = top_k_idx(&s_ppr, 50);
    let mut out = vec![0.0f32; n];
    for &i in &cands { out[i] = jacc(q_ex, &ex_docs[i]) as f32; }
    out
}

/// 仮想トークン: 完全OOV (oov>=0.95) → bloom top-1 の bitset を OR 合成
fn virtual_query_bloom(q: &str, qg: &BTreeSet<String>,
    bdocs: &[Vec<u64>], oov_r: f64) -> (Vec<u64>, usize) {
    let qb = merged_char_filter(q, 2, 3, BITS);
    if oov_r < 0.95 { return (qb, 0); }
    let anc_sc: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
    let anc = top_k_idx(&anc_sc, 1)[0];
    let mut merged = qb.clone();
    let mut bits_added = 0usize;
    for (i, w) in bdocs[anc].iter().enumerate() {
        let new_bits = w & !merged[i];
        bits_added += new_bits.count_ones() as usize;
        merged[i] |= w;
    }
    (merged, bits_added)
}
