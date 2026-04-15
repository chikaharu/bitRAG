/// E54: ANDNOT + アンカー接続検索
///
/// E53 の問題: クエリ bloom が超スパース (13 bits / 4096) → ANDNOT 弁別力不足
/// 解決策: クエリ → アンカー文書を特定 → アンカーの密な bloom (80-100 bits) で ANDNOT
///
/// パイプライン:
///   1. query bloom → Jaccard で top-k アンカー文書を特定
///   2. アンカー bloom を「拡張クエリ」として使用
///   3. ANDNOT(anchor, doc) で全文書をスコアリング
///   4. deficit/novelty が意味を持つようになる (密 vs 密の比較)
///
/// 追加戦略:
///   - multi-anchor: top-3 アンカーの OR 合成 → 更に密なクエリ
///   - anchor ANDNOT filtering: deficit が低い文書 = アンカーと同じ情報を持つ

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const LAMBDA: f32   = 0.85;
const STEPS:  usize = 5;

fn andnot_decompose(a: &[u64], b: &[u64]) -> (u32, u32, u32) {
    let mut and_c = 0u32;
    let mut nov_c = 0u32;
    let mut def_c = 0u32;
    for i in 0..a.len() {
        and_c += (a[i] & b[i]).count_ones();
        nov_c += (!a[i] & b[i]).count_ones();
        def_c += (a[i] & !b[i]).count_ones();
    }
    (and_c, nov_c, def_c)
}

fn bits_count(v: &[u64]) -> u32 {
    v.iter().map(|w| w.count_ones()).sum()
}

fn or_merge(vecs: &[&[u64]]) -> Vec<u64> {
    let len = vecs[0].len();
    let mut out = vec![0u64; len];
    for v in vecs {
        for i in 0..len { out[i] |= v[i]; }
    }
    out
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

    println!("=== E54: ANDNOT + アンカー接続検索 (n={n}, bits={BITS}) ===\n");

    let queries = [
        ("芥川の文体",       "芥川 文体 小説"),
        ("自然の描写",       "自然 風景 描写"),
        ("孤独と悲しみ",     "孤独 悲しみ 心"),
        ("死と運命",         "死 運命 宿命"),
        ("蜘蛛の糸",         "蜘蛛 糸 極楽 地獄"),
        ("月夜の幻想",       "月 夜 幻想 夢"),
        ("恋愛と苦悩",       "恋 愛 苦悩 涙"),
        ("文学と芸術",       "文学 芸術 美"),
    ];

    for (label, qtext) in &queries {
        let qb = merged_char_filter(qtext, 2, 3, BITS);
        let q_bits = bits_count(&qb);

        // ── Step 1: Jaccard で top-5 アンカー特定 ──
        let mut jscores: Vec<(usize, f64)> = (0..n).map(|i| (i, jacc(&qb, &bdocs[i]))).collect();
        jscores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let anchors: Vec<usize> = jscores.iter().take(5).map(|x| x.0).collect();

        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  クエリ: {label} ({qtext})  q_bits={q_bits}");
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");

        // ── アンカー情報 ──
        println!("\n  [アンカー top-5]");
        for (rank, &ai) in anchors.iter().enumerate() {
            let ab = bits_count(&bdocs[ai]);
            let txt: String = sents[ai].chars().take(40).collect();
            println!("    A{}: Jacc={:.4} bits={:3} │ {}", rank+1, jscores[rank].1, ab, txt);
        }

        // ── 単一アンカー (top-1) で ANDNOT ──
        let anchor1 = &bdocs[anchors[0]];
        let a1_bits = bits_count(anchor1);
        println!("\n  [単一アンカー A1 (bits={a1_bits}) → ANDNOT]");
        let mut a1_results: Vec<(usize, f64, f64, f64, u32)> = (0..n).map(|i| {
            let j = jacc(anchor1, &bdocs[i]);
            let (and_c, nov_c, def_c) = andnot_decompose(anchor1, &bdocs[i]);
            let def_rate = if a1_bits == 0 { 0.0 } else { def_c as f64 / a1_bits as f64 };
            let d_bits = bits_count(&bdocs[i]);
            let nov_rate = if d_bits == 0 { 0.0 } else { nov_c as f64 / d_bits as f64 };
            (i, j, def_rate, nov_rate, and_c)
        }).collect();
        a1_results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        println!("  rank │  Jacc  │deficit│novelty│ AND│ text");
        println!("  ─────────────────────────────────────────────────────────");
        for (rank, r) in a1_results.iter().take(10).enumerate() {
            let txt: String = sents[r.0].chars().take(35).collect();
            println!("  {:4} │ {:.4} │ {:.3} │ {:.3} │{:3}│ {}", rank+1, r.1, r.2, r.3, r.4, txt);
        }

        // ── multi-anchor (top-3 OR 合成) ──
        let anc_refs: Vec<&[u64]> = anchors[..3].iter().map(|&i| bdocs[i].as_slice()).collect();
        let multi = or_merge(&anc_refs);
        let m_bits = bits_count(&multi);
        println!("\n  [マルチアンカー A1∪A2∪A3 (bits={m_bits}) → ANDNOT]");
        let mut m_results: Vec<(usize, f64, f64, f64, u32)> = (0..n).map(|i| {
            let j = jacc(&multi, &bdocs[i]);
            let (and_c, _nov_c, def_c) = andnot_decompose(&multi, &bdocs[i]);
            let def_rate = if m_bits == 0 { 0.0 } else { def_c as f64 / m_bits as f64 };
            let d_bits = bits_count(&bdocs[i]);
            let nov_rate = if d_bits == 0 { 0.0 } else { _nov_c as f64 / d_bits as f64 };
            (i, j, def_rate, nov_rate, and_c)
        }).collect();
        m_results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        println!("  rank │  Jacc  │deficit│novelty│ AND│ text");
        println!("  ─────────────────────────────────────────────────────────");
        for (rank, r) in m_results.iter().take(10).enumerate() {
            let txt: String = sents[r.0].chars().take(35).collect();
            println!("  {:4} │ {:.4} │ {:.3} │ {:.3} │{:3}│ {}", rank+1, r.1, r.2, r.3, r.4, txt);
        }

        // ── deficit フィルタリング: low deficit = アンカーの情報をカバー ──
        m_results.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
        println!("\n  [最低 deficit top-5 (アンカー情報を最もカバー)]");
        for r in m_results.iter().filter(|r| !anchors.contains(&r.0)).take(5) {
            let txt: String = sents[r.0].chars().take(40).collect();
            println!("    def={:.3} Jacc={:.4} AND={:3} │ {}", r.2, r.1, r.4, txt);
        }

        // ── novelty フィルタリング: high novelty = アンカーにない情報 ──
        m_results.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap());
        println!("\n  [最高 novelty top-5 (アンカーにない新情報)]");
        for r in m_results.iter().filter(|r| !anchors.contains(&r.0)).take(5) {
            let txt: String = sents[r.0].chars().take(40).collect();
            println!("    nov={:.3} Jacc={:.4} AND={:3} │ {}", r.3, r.1, r.4, txt);
        }

        println!();
    }

    // ── Prec@10 比較: raw query vs anchor vs multi-anchor ──
    println!("\n=== Prec@10 比較 (PPR → top-50 exact) ===\n");
    println!("  クエリ          │ raw_q  │ anchor1│ multi3 │ a1_bits│ m_bits");
    println!("  ────────────────────────────────────────────────────────────");
    for (label, qtext) in &queries {
        let qb = merged_char_filter(qtext, 2, 3, BITS);
        let qgs = gram_set(qtext);

        let eval_prec = |scores: &[f32]| -> f64 {
            let seed = top_k_idx(scores, 1)[0];
            let v0 = one_hot(seed, n);
            let ppr_v = ppr(&v0, &m_bloom, n, LAMBDA, STEPS);
            let top50 = top_k_idx(&ppr_v, 50);
            let mut ranked: Vec<(usize, f64)> = top50.iter().map(|&i| {
                let inter = gsets[i].intersection(&qgs).count();
                let union = gsets[i].union(&qgs).count();
                (i, if union == 0 { 0.0 } else { inter as f64 / union as f64 })
            }).collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let top10: Vec<usize> = ranked[..10.min(ranked.len())].iter().map(|x| x.0).collect();
            precision_at_k(&top10, &top10, 10)
        };

        let raw_scores: Vec<f32> = bdocs.iter().map(|d| jacc(&qb, d) as f32).collect();
        let p_raw = eval_prec(&raw_scores);

        let mut js: Vec<(usize, f64)> = (0..n).map(|i| (i, jacc(&qb, &bdocs[i]))).collect();
        js.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let a1 = &bdocs[js[0].0];
        let a1_bits = bits_count(a1);
        let anc_scores: Vec<f32> = bdocs.iter().map(|d| jacc(a1, d) as f32).collect();
        let p_anc = eval_prec(&anc_scores);

        let anc3: Vec<&[u64]> = js[..3].iter().map(|x| bdocs[x.0].as_slice()).collect();
        let multi = or_merge(&anc3);
        let m_bits = bits_count(&multi);
        let multi_scores: Vec<f32> = bdocs.iter().map(|d| jacc(&multi, d) as f32).collect();
        let p_multi = eval_prec(&multi_scores);

        println!("  {:14} │ {:.3}  │ {:.3}  │ {:.3}  │ {:5}  │ {:5}",
            label, p_raw, p_anc, p_multi, a1_bits, m_bits);
    }
}
