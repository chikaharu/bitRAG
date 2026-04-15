/// E55: RAG全アルゴリズム評価 — Prec@K / Recall@K / MRR / NDCG@10
///
/// ゴールドセット: leave-one-out — 各文書 i を「クエリ」とし、
///   exact Jaccard(i, j) ≥ GOLD_THR の文書 j を「関連文書」とする
///
/// 評価アルゴリズム (7種):
///   A1: Exact Jaccard                (baseline)
///   A2: bloom Jaccard                (E37-42)
///   A3: bloom → top-20 exact rerank (E42)
///   A4: M_doc binary hop (k=1→M²)   (E16)
///   A5: M_idf PPR (λ=0.85)          (E19/E20)
///   A6: bloom PPR → top-50 exact    (E44, 現行最強)
///   A7: bloom PPR (λ=0.50) → top-50 (λ比較)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};

const CORPUS:   &str  = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:     usize = 4096;
const GOLD_THR: f64   = 0.04;

// ── ユーティリティ ──────────────────────────────────────────────────────────

fn exact_jacc(a: &std::collections::BTreeSet<String>,
              b: &std::collections::BTreeSet<String>) -> f64 {
    let i = a.intersection(b).count();
    let u = a.union(b).count();
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

fn ranked_metrics(ranked: &[usize], gold: &[usize], ks: &[usize]) -> (Vec<f64>, Vec<f64>, f64, f64) {
    let gs: std::collections::HashSet<usize> = gold.iter().copied().collect();
    let ng = gs.len();
    if ng == 0 { return (vec![0.0; ks.len()], vec![0.0; ks.len()], 0.0, 0.0); }
    let precs = ks.iter().map(|&k| {
        ranked[..k.min(ranked.len())].iter().filter(|&&r| gs.contains(&r)).count() as f64 / k as f64
    }).collect();
    let recs = ks.iter().map(|&k| {
        ranked[..k.min(ranked.len())].iter().filter(|&&r| gs.contains(&r)).count() as f64 / ng as f64
    }).collect();
    let mrr = ranked.iter().enumerate()
        .find(|(_, &r)| gs.contains(&r))
        .map(|(i, _)| 1.0 / (i + 1) as f64).unwrap_or(0.0);
    let k10 = 10.min(ranked.len());
    let dcg: f64 = ranked[..k10].iter().enumerate()
        .filter(|(_, &r)| gs.contains(&r))
        .map(|(i, _)| 1.0 / (i as f64 + 2.0).log2()).sum();
    let idcg: f64 = (0..ng.min(k10)).map(|i| 1.0 / (i as f64 + 2.0).log2()).sum();
    let ndcg = if idcg < 1e-12 { 0.0 } else { dcg / idcg };
    (precs, recs, mrr, ndcg)
}

fn rank_f64(scores: &[f64], qi: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..scores.len()).filter(|&i| i != qi).collect();
    idx.sort_by(|&a, &b| scores[b].partial_cmp(&scores[a]).unwrap_or(std::cmp::Ordering::Equal));
    idx
}

fn rank_f32(scores: &[f32], qi: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..scores.len()).filter(|&i| i != qi).collect();
    idx.sort_by(|&a, &b| scores[b].partial_cmp(&scores[a]).unwrap_or(std::cmp::Ordering::Equal));
    idx
}

struct Metrics { prec: [f64; 3], rec10: f64, mrr: f64, ndcg10: f64 }

fn avg_metrics(acc: &[(Vec<f64>, Vec<f64>, f64, f64)]) -> Metrics {
    let c = acc.len() as f64;
    let prec = [
        acc.iter().map(|v| v.0[0]).sum::<f64>() / c,
        acc.iter().map(|v| v.0[1]).sum::<f64>() / c,
        acc.iter().map(|v| v.0[2]).sum::<f64>() / c,
    ];
    Metrics {
        prec,
        rec10:  acc.iter().map(|v| v.1[2]).sum::<f64>() / c,
        mrr:    acc.iter().map(|v| v.2).sum::<f64>() / c,
        ndcg10: acc.iter().map(|v| v.3).sum::<f64>() / c,
    }
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    let texts = load_corpus(CORPUS);
    let n = texts.len();
    println!("=== E55: RAG評価ベンチ (n={}, bits={}, gold_thr={}) ===\n", n, BITS, GOLD_THR);

    // 前処理
    eprint!("前処理: gram_set...");
    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab.to_docbits(g)).collect();
    eprint!(" bloom...");
    let blooms: Vec<Vec<u64>> = texts.iter()
        .map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    eprint!(" M_idf...");
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);
    eprint!(" gold_set...");
    let gold: Vec<Vec<usize>> = (0..n).map(|i| {
        (0..n).filter(|&j| j != i && exact_jacc(&gsets[i], &gsets[j]) >= GOLD_THR).collect()
    }).collect();
    let valid: Vec<usize> = (0..n).filter(|&i| !gold[i].is_empty()).collect();
    let avg_rel = gold.iter().map(|g| g.len()).sum::<usize>() as f64 / n as f64;
    eprintln!(" done. 有効クエリ {}/{}, avg_rel={:.2}", valid.len(), n, avg_rel);

    let ks = [1usize, 5, 10];
    let mut rows: Vec<(&str, Metrics)> = Vec::new();

    // A1: Exact Jaccard
    eprint!("A1 Exact Jaccard...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let sc: Vec<f64> = (0..n).map(|j| if j == i { 0.0 } else { exact_jacc(&gsets[i], &gsets[j]) }).collect();
            ranked_metrics(&rank_f64(&sc, i), &gold[i], &ks)
        }).collect();
        rows.push(("A1: Exact Jaccard   ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A2: bloom Jaccard
    eprint!("A2 bloom Jaccard...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let sc: Vec<f64> = (0..n).map(|j| if j == i { 0.0 } else {
                let (mut and, mut or) = (0u32, 0u32);
                for (a, b) in blooms[i].iter().zip(&blooms[j]) { and += (a & b).count_ones(); or += (a | b).count_ones(); }
                if or == 0 { 0.0 } else { and as f64 / or as f64 }
            }).collect();
            ranked_metrics(&rank_f64(&sc, i), &gold[i], &ks)
        }).collect();
        rows.push(("A2: bloom Jaccard   ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A3: bloom → top-20 exact rerank
    eprint!("A3 bloom→top20 exact...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let mut sc: Vec<(f64, usize)> = (0..n).filter(|&j| j != i).map(|j| {
                let (mut and, mut or) = (0u32, 0u32);
                for (a, b) in blooms[i].iter().zip(&blooms[j]) { and += (a & b).count_ones(); or += (a | b).count_ones(); }
                (if or == 0 { 0.0 } else { and as f64 / or as f64 }, j)
            }).collect();
            sc.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let top20: Vec<usize> = sc[..20.min(sc.len())].iter().map(|&(_, j)| j).collect();
            let mut exact: Vec<(f64, usize)> = top20.iter()
                .map(|&j| (exact_jacc(&gsets[i], &gsets[j]), j)).collect();
            exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let mut ranked: Vec<usize> = exact.iter().map(|&(_, j)| j).collect();
            ranked.extend(sc[20.min(sc.len())..].iter().map(|&(_, j)| j));
            ranked_metrics(&ranked, &gold[i], &ks)
        }).collect();
        rows.push(("A3: bloom→top20     ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A4: M_doc binary hop (M²)
    eprint!("A4 M_bin M² hop...");
    {
        let m_bin: Vec<f32> = {
            let mut m = vec![0.0f32; n * n];
            for i in 0..n { for j in i..n {
                let s = dbits[i].jaccard_binary(&dbits[j]);
                m[i * n + j] = s; m[j * n + i] = s;
            }}
            m
        };
        let acc: Vec<_> = valid.iter().map(|&i| {
            // v0 = M_bin[i][*]
            let v0: Vec<f32> = (0..n).map(|j| m_bin[i * n + j]).collect();
            // M² = v0 · M_bin
            let mut sc = vec![0.0f32; n];
            for j in 0..n { for k in 0..n { sc[j] += v0[k] * m_bin[k * n + j]; } }
            ranked_metrics(&rank_f32(&sc, i), &gold[i], &ks)
        }).collect();
        rows.push(("A4: M_bin M² hop    ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A5: M_idf PPR (λ=0.85)
    eprint!("A5 M_idf PPR λ=0.85...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let v0: Vec<f32> = (0..n).map(|j| m_idf[i * n + j]).collect();
            let sc = ppr(&v0, &m_idf, n, 0.85, 5);
            ranked_metrics(&rank_f32(&sc, i), &gold[i], &ks)
        }).collect();
        rows.push(("A5: M_idf PPR λ0.85 ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A6: bloom PPR → top-50 exact (E44)
    eprint!("A6 bloom PPR→top50...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let v0: Vec<f32> = (0..n).map(|j| {
                if j == i { 0.0 } else {
                    let (mut and, mut or) = (0u32, 0u32);
                    for (a, b) in blooms[i].iter().zip(&blooms[j]) { and += (a & b).count_ones(); or += (a | b).count_ones(); }
                    if or == 0 { 0.0 } else { and as f32 / or as f32 }
                }
            }).collect();
            let psc = ppr(&v0, &m_idf, n, 0.85, 5);
            let mut cands: Vec<(f32, usize)> = psc.iter().enumerate()
                .filter(|&(j, _)| j != i).map(|(j, &s)| (s, j)).collect();
            cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
            let mut exact: Vec<(f64, usize)> = top50.iter()
                .map(|&j| (exact_jacc(&gsets[i], &gsets[j]), j)).collect();
            exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let t50: std::collections::HashSet<usize> = top50.iter().copied().collect();
            let mut ranked: Vec<usize> = exact.iter().map(|&(_, j)| j).collect();
            ranked.extend(cands[50.min(cands.len())..].iter().map(|&(_, j)| j).filter(|j| !t50.contains(j)));
            ranked_metrics(&ranked, &gold[i], &ks)
        }).collect();
        rows.push(("A6: bloom PPR→top50 ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // A7: bloom PPR (λ=0.50) → top-50 exact
    eprint!("A7 bloom PPR λ=0.50...");
    {
        let acc: Vec<_> = valid.iter().map(|&i| {
            let v0: Vec<f32> = (0..n).map(|j| {
                if j == i { 0.0 } else {
                    let (mut and, mut or) = (0u32, 0u32);
                    for (a, b) in blooms[i].iter().zip(&blooms[j]) { and += (a & b).count_ones(); or += (a | b).count_ones(); }
                    if or == 0 { 0.0 } else { and as f32 / or as f32 }
                }
            }).collect();
            let psc = ppr(&v0, &m_idf, n, 0.50, 5);
            let mut cands: Vec<(f32, usize)> = psc.iter().enumerate()
                .filter(|&(j, _)| j != i).map(|(j, &s)| (s, j)).collect();
            cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
            let mut exact: Vec<(f64, usize)> = top50.iter()
                .map(|&j| (exact_jacc(&gsets[i], &gsets[j]), j)).collect();
            exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let t50: std::collections::HashSet<usize> = top50.iter().copied().collect();
            let mut ranked: Vec<usize> = exact.iter().map(|&(_, j)| j).collect();
            ranked.extend(cands[50.min(cands.len())..].iter().map(|&(_, j)| j).filter(|j| !t50.contains(j)));
            ranked_metrics(&ranked, &gold[i], &ks)
        }).collect();
        rows.push(("A7: bloom PPR λ0.50 ", avg_metrics(&acc)));
        eprintln!(" done");
    }

    // ── 結果表示 ─────────────────────────────────────────────────────────────
    println!("\n=== 評価結果 ===");
    println!("  ゴールド基準: exact Jaccard ≥ {GOLD_THR} (avg_rel={avg_rel:.2}文書/クエリ)");
    println!("  有効クエリ数: {}/{n}\n", valid.len());
    println!("  アルゴリズム          │Prec@1│Prec@5│Prec10│ Rec10│  MRR │NDCG10│");
    println!("  ────────────────────────────────────────────────────────────────");
    for (name, m) in &rows {
        println!("  {name}│{:5.3} │{:5.3} │{:5.3} │{:5.3} │{:5.3} │{:5.3} │",
            m.prec[0], m.prec[1], m.prec[2], m.rec10, m.mrr, m.ndcg10);
    }

    // baseline比 (A1)
    println!("\n=== Exact Jaccard (A1) 比 ===");
    let base = &rows[0].1;
    for (name, m) in &rows[1..] {
        let gain_ndcg = if base.ndcg10 > 1e-9 { m.ndcg10 / base.ndcg10 } else { 0.0 };
        let gain_mrr  = if base.mrr   > 1e-9 { m.mrr   / base.mrr   } else { 0.0 };
        let gain_p10  = if base.prec[2] > 1e-9 { m.prec[2] / base.prec[2] } else { 0.0 };
        println!("  {name}│ Prec@10 {gain_p10:+.3}× │ MRR {gain_mrr:+.3}× │ NDCG {gain_ndcg:+.3}×");
    }

    // Prec@10バーグラフ
    println!("\n=== Prec@10 バー (■=0.033) ===");
    for (name, m) in &rows {
        let bars: String = "■".repeat((m.prec[2] * 30.0) as usize);
        println!("  {name}│{bars:<30}│ {:.3}", m.prec[2]);
    }
}
