/// E44: bloom M^k + 2段階exact再ランク — 最適 k × K 探索
/// E42(2段階) + E43(冪乗ノイズフィルタ) の統合
use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_binary, row_normalize, ppr};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const TOP_N:  usize = 20;
const REPS:   usize = 5;   // クエリ代表数

fn main() {
    let sents  = load_corpus(CORPUS);
    let n      = sents.len();
    let gsets: Vec<_> = sents.iter().map(|s| gram_set(s)).collect();
    let vocab  = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits> = gsets.iter().map(|gs| vocab.to_docbits(gs)).collect();

    // Index 構築
    let bloom_docs: Vec<Vec<u64>> = sents.iter().map(|s| merged_char_filter(s,2,3,BITS)).collect();
    let mut m_ex = build_mdoc_binary(&dbits, n); row_normalize(&mut m_ex, n);
    let mut m_bl = build_bloom_matrix(&bloom_docs, n); row_normalize(&mut m_bl, n);
    let ex_docs: Vec<Vec<u64>> = gsets.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();

    let queries: Vec<usize> = (0..REPS).map(|i| i * (n / REPS)).collect();

    println!("=== E44: bloom M^k + 2段階exact再ランク (n={}, {}bit) ===\n", n, BITS);

    // ── Part1: k別 Precision@TOP_N (bloom M^k のみ vs 2段階) ─────────────
    println!("   k   bloom-only  +exact-rerank   speedup概算");
    println!("  ────────────────────────────────────────────────");
    for k in [0usize, 1, 2, 4, 8] {
        let (pb, p2) = queries.iter().map(|&qi| {
            let v0   = one_hot(qi, n);
            let gold = top_k_idx(&apply_hops(&v0, &m_ex, n, k), TOP_N);
            let pred_bl = top_k_idx(&apply_hops(&v0, &m_bl, n, k), TOP_N);
            // 2段階: bloom top-50 → exact Jaccard 再ランク
            let cands: Vec<usize> = top_k_idx(&apply_hops(&v0, &m_bl, n, k), 50);
            let q_ex = ex_docs[qi].clone();
            let mut s2: Vec<(f64,usize)> = cands.iter()
                .map(|&i| (jacc(&q_ex, &ex_docs[i]), i)).collect();
            s2.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap());
            let pred_2s: Vec<usize> = s2.iter().map(|&(_,i)| i).collect();
            (precision_at_k(&gold, &pred_bl, TOP_N),
             precision_at_k(&gold, &pred_2s, TOP_N))
        }).fold((0.0,0.0), |acc,x| (acc.0+x.0, acc.1+x.1));
        println!("  {:2}   {:.3}       {:.3}",
            k, pb/REPS as f64, p2/REPS as f64);
    }

    println!();

    // ── Part2: PPR (λ=0.85) bloom vs exact + 2段階 ───────────────────────
    println!("  PPR    bloom-only  +exact-rerank");
    println!("  ──────────────────────────────────");
    let (pb, p2) = queries.iter().map(|&qi| {
        let v0   = one_hot(qi, n);
        let gold = top_k_idx(&ppr(&v0, &m_ex, n, 0.85, 8), TOP_N);
        let s_bl = ppr(&v0, &m_bl, n, 0.85, 8);
        let pred_bl = top_k_idx(&s_bl, TOP_N);
        let cands: Vec<usize> = top_k_idx(&s_bl, 50);
        let q_ex = ex_docs[qi].clone();
        let mut s2: Vec<(f64,usize)> = cands.iter()
            .map(|&i| (jacc(&q_ex, &ex_docs[i]), i)).collect();
        s2.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap());
        let pred_2s: Vec<usize> = s2.iter().map(|&(_,i)| i).collect();
        (precision_at_k(&gold, &pred_bl, TOP_N),
         precision_at_k(&gold, &pred_2s, TOP_N))
    }).fold((0.0,0.0), |acc,x| (acc.0+x.0, acc.1+x.1));
    println!("  λ=0.85  {:.3}       {:.3}", pb/REPS as f64, p2/REPS as f64);
}
