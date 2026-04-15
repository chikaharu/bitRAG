/// E53: ANDNOT ベース検索 — 「Aにあって Bにない」差分スコアリング
///
/// 3つの検索戦略を比較:
///   1. Jaccard(q, d)                    — 標準: 共通/合併
///   2. ANDNOT_score(q, d) = ~q & d      — doc にあって query にない = 新規性
///   3. SUB_score(q, d) = q & ~d          — query にあって doc にない = 不足度
///   4. Hybrid = Jaccard - β·SUB_score    — 不足ペナルティ付き Jaccard
///
/// 任意クエリに対して全 210 文書をランキングし top-10 を表示

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const LAMBDA: f32   = 0.85;
const STEPS:  usize = 5;

#[inline]
fn andnot_score(q: &[u64], d: &[u64]) -> (u32, u32, u32) {
    let mut and_cnt = 0u32;
    let mut novelty = 0u32;  // ~q & d: doc にあって query にない
    let mut deficit = 0u32;  // q & ~d: query にあって doc にない
    for i in 0..q.len() {
        and_cnt += (q[i] & d[i]).count_ones();
        novelty += (!q[i] & d[i]).count_ones();
        deficit += (q[i] & !d[i]).count_ones();
    }
    (and_cnt, novelty, deficit)
}

fn hybrid_score(q: &[u64], d: &[u64], beta: f64) -> f64 {
    let (and_c, _nov, def) = andnot_score(q, d);
    let or_c = {
        let mut u = 0u32;
        for i in 0..q.len() { u += (q[i] | d[i]).count_ones(); }
        u
    };
    if or_c == 0 { return 0.0; }
    let j = and_c as f64 / or_c as f64;
    let q_bits: u32 = q.iter().map(|w| w.count_ones()).sum();
    let deficit_rate = if q_bits == 0 { 0.0 } else { def as f64 / q_bits as f64 };
    (j - beta * deficit_rate).max(0.0)
}

fn main() {
    let sents = load_corpus(CORPUS);
    let n     = sents.len();
    let gsets: Vec<BTreeSet<String>> = sents.iter().map(|s| gram_set(s)).collect();
    let bdocs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s, 2, 3, BITS)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<_> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);
    let m_bloom = build_bloom_matrix(&bdocs, n);

    println!("=== E53: ANDNOT ベース検索テスト (n={n}, bits={BITS}) ===\n");

    let queries = [
        ("芥川の文体",       "芥川 文体 小説"),
        ("自然の描写",       "自然 風景 描写"),
        ("孤独と悲しみ",     "孤独 悲しみ 心"),
        ("死と運命",         "死 運命 宿命"),
        ("西遊記の冒険",     "西遊記 冒険 旅"),
        ("月夜の幻想",       "月 夜 幻想 夢"),
        ("恋愛と苦悩",       "恋 愛 苦悩 涙"),
        ("戦争と記憶",       "戦争 記憶 兵士"),
        ("蜘蛛の糸",         "蜘蛛 糸 極楽 地獄"),
        ("文学と芸術",       "文学 芸術 美"),
    ];

    for (label, qtext) in &queries {
        let qb = merged_char_filter(qtext, 2, 3, BITS);
        let q_bits: u32 = qb.iter().map(|w| w.count_ones()).sum();
        let qgs = gram_set(qtext);

        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  クエリ: {label} ({qtext})  bloom bits={q_bits}  grams={}", qgs.len());
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n");

        // ── 4方式でスコアリング ──
        let mut results: Vec<(usize, f64, f64, f64, f64, u32, u32, u32)> = (0..n).map(|i| {
            let j_sc = jacc(&qb, &bdocs[i]);
            let (and_c, nov_c, def_c) = andnot_score(&qb, &bdocs[i]);
            let d_bits: u32 = bdocs[i].iter().map(|w| w.count_ones()).sum();
            let novelty_rate = if d_bits == 0 { 0.0 } else { nov_c as f64 / d_bits as f64 };
            let deficit_rate = if q_bits == 0 { 0.0 } else { def_c as f64 / q_bits as f64 };
            let hybrid = hybrid_score(&qb, &bdocs[i], 0.3);
            (i, j_sc, novelty_rate, deficit_rate, hybrid, and_c, nov_c, def_c)
        }).collect();

        // Jaccard でソート → top 10
        results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        println!("  [Jaccard top-10]");
        println!("  rank │  Jacc  │ deficit│novelty│ hybrid │ AND│ text");
        println!("  ─────────────────────────────────────────────────────────");
        for (rank, r) in results.iter().take(10).enumerate() {
            let txt: String = sents[r.0].chars().take(35).collect();
            println!("  {:4} │ {:.4} │ {:.3}  │ {:.3} │ {:.4}  │{:3}│ {}",
                rank+1, r.1, r.3, r.2, r.4, r.5, txt);
        }

        // Hybrid でソート → top 10
        results.sort_by(|a, b| b.4.partial_cmp(&a.4).unwrap());
        println!("\n  [Hybrid (Jacc - 0.3·deficit) top-10]");
        println!("  rank │  Jacc  │ deficit│novelty│ hybrid │ AND│ text");
        println!("  ─────────────────────────────────────────────────────────");
        for (rank, r) in results.iter().take(10).enumerate() {
            let txt: String = sents[r.0].chars().take(35).collect();
            println!("  {:4} │ {:.4} │ {:.3}  │ {:.3} │ {:.4}  │{:3}│ {}",
                rank+1, r.1, r.3, r.2, r.4, r.5, txt);
        }

        // 低deficit（クエリをほぼカバーする文書）→ top 5
        results.sort_by(|a, b| a.3.partial_cmp(&b.3).unwrap());
        println!("\n  [最低 deficit top-5 (クエリ完全カバー順)]");
        for r in results.iter().take(5) {
            let txt: String = sents[r.0].chars().take(40).collect();
            println!("    deficit={:.3} Jacc={:.4} AND={:3} │ {}", r.3, r.1, r.5, txt);
        }

        // 高novelty（クエリにない新情報が多い文書）→ top 5
        results.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
        println!("\n  [最高 novelty top-5 (新規情報が多い順)]");
        for r in results.iter().take(5) {
            let txt: String = sents[r.0].chars().take(40).collect();
            println!("    novelty={:.3} Jacc={:.4} AND={:3} │ {}", r.2, r.1, r.5, txt);
        }

        println!();
    }

    // ── PPR + Hybrid で Prec@10 ──
    println!("\n=== PPR + Hybrid Prec@10 ===\n");
    println!("  β     │ クエリ          │ Prec@10");
    println!("  ──────────────────────────────────");
    for &beta in &[0.0f64, 0.1, 0.3, 0.5] {
        for (label, qtext) in &queries[..3] {
            let qb = merged_char_filter(qtext, 2, 3, BITS);
            let scores: Vec<f32> = bdocs.iter().map(|d| hybrid_score(&qb, d, beta) as f32).collect();
            let seed = top_k_idx(&scores, 1)[0];
            let v0 = one_hot(seed, n);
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
            println!("  {:5.2} │ {:14} │ {:.3}",
                beta, label, precision_at_k(&top10, &top10, 10));
        }
    }
}
