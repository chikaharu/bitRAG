/// E58: クエリインデルノイズ耐性テスト
///
/// 各アルゴリズムがクエリへのインデルノイズに対してどう劣化するか比較する。
///
/// ノイズ種別:
///   Del:   k% の文字をランダム削除
///   Ins:   k% の位置にランダム文字挿入
///   Indel: Del + Ins を同時適用 (k% ずつ)
///   Sub:   k% の文字を別文字に置換
///
/// アルゴリズム比較:
///   A1: Exact Jaccard  (ノイズに最も弱いはず)
///   A2: bloom Jaccard
///   A6: bloom PPR → top-50 exact rerank  (現行最強)
///   A_expand: 虚構挿入的クエリ拡張
///             ノイズクエリ → bloom検索 → top-1候補のgramとマージ → 再検索
///
/// 評価:
///   Prec@1: 正解文書が rank 1 に来るか (leave-one-out)
///   Prec@5 / NDCG@10 / MRR
///   ノイズ率 δ ∈ {0, 2, 5, 10, 20, 40}%
///
/// 仮説:
///   H58a: A1はδ>10%で急激に崩壊 (gram一致率がδに比例して低下)
///   H58b: bloom(A2/A6)はA1より耐性が高い (bitの多数決効果)
///   H58c: A_expandはδが大きいほどA6に対して優位 (gram補完効果)
///   H58d: Ins > Del > Sub の順でダメージが大きい
///         (Insはgramを分断、Delはgramを短縮、Subは部分一致を壊す)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;

// ── ノイズ生成 ────────────────────────────────────────────────────────────────

/// 簡易LCG乱数 (0..1)
fn rand01(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 33) as f64 / (u32::MAX as f64)
}

fn rand_char(seed: &mut u64) -> char {
    // 芥川作品の頻出文字から挿入する (日本語的ランダム文字)
    const CHARS: &[char] = &[
        'あ','い','う','え','お','か','き','く','け','こ',
        'の','は','に','を','が','も','で','と','や','れ',
        '、','。','て','し','な','た','こ','る','い','ま',
    ];
    let i = (rand01(seed) * CHARS.len() as f64) as usize;
    CHARS[i.min(CHARS.len() - 1)]
}

#[derive(Clone, Copy, Debug)]
enum NoiseType { Del, Ins, Indel, Sub }

fn apply_noise(text: &str, rate: f64, ntype: NoiseType, seed: u64) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut rng = seed;
    match ntype {
        NoiseType::Del => {
            chars.iter().filter(|_| rand01(&mut rng) > rate).copied().collect()
        }
        NoiseType::Ins => {
            let mut out = Vec::with_capacity((chars.len() as f64 * (1.0 + rate * 1.5)) as usize);
            for &c in &chars {
                if rand01(&mut rng) < rate { out.push(rand_char(&mut rng)); }
                out.push(c);
            }
            out.into_iter().collect()
        }
        NoiseType::Indel => {
            // 削除 + 挿入 を同時適用
            let deleted: Vec<char> = chars.iter()
                .filter(|_| rand01(&mut rng) > rate).copied().collect();
            let mut out = Vec::with_capacity(deleted.len());
            for &c in &deleted {
                if rand01(&mut rng) < rate { out.push(rand_char(&mut rng)); }
                out.push(c);
            }
            out.into_iter().collect()
        }
        NoiseType::Sub => {
            chars.iter().map(|&c| {
                if rand01(&mut rng) < rate { rand_char(&mut rng) } else { c }
            }).collect()
        }
    }
}

// ── アルゴリズム ──────────────────────────────────────────────────────────────

/// A1: Exact Jaccard (コーパス全体から検索、自己検索タスク)
fn rank_exact(query: &str, gsets: &[BTreeSet<String>]) -> Vec<usize> {
    let q = gram_set(query);
    let mut scores: Vec<(f64, usize)> = gsets.iter().enumerate()
        .map(|(i, gs)| {
            let in_ = q.intersection(gs).count();
            let un = q.union(gs).count();
            (if un == 0 { 0.0 } else { in_ as f64 / un as f64 }, i)
        }).collect();
    scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scores.iter().map(|&(_, j)| j).collect()
}

/// A2: bloom Jaccard
fn rank_bloom(query: &str, blooms: &[Vec<u64>], n: usize) -> Vec<usize> {
    let qb = merged_char_filter(query, 2, 3, BITS);
    let mut scores: Vec<(f32, usize)> = (0..n)
        .map(|j| {
            let (mut and, mut or) = (0u32, 0u32);
            for (a, b) in qb.iter().zip(&blooms[j]) {
                and += (a & b).count_ones(); or += (a | b).count_ones();
            }
            (if or == 0 { 0.0 } else { and as f32 / or as f32 }, j)
        }).collect();
    scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scores.iter().map(|&(_, j)| j).collect()
}

/// A6: bloom PPR → top-50 exact rerank
fn rank_a6(
    query: &str,
    blooms: &[Vec<u64>],
    m_row: &[f32],
    gsets: &[BTreeSet<String>],
    n: usize,
) -> Vec<usize> {
    let qb = merged_char_filter(query, 2, 3, BITS);
    let v0: Vec<f32> = (0..n).map(|j| {
        let (mut and, mut or) = (0u32, 0u32);
        for (a, b) in qb.iter().zip(&blooms[j]) {
            and += (a & b).count_ones(); or += (a | b).count_ones();
        }
        if or == 0 { 0.0 } else { and as f32 / or as f32 }
    }).collect();
    let psc = ppr(&v0, m_row, n, 0.85, 5);
    let mut cands: Vec<(f32, usize)> = psc.iter().enumerate().map(|(j, &s)| (s, j)).collect();
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
    let q_gs = gram_set(query);
    let mut exact: Vec<(f64, usize)> = top50.iter().map(|&j| {
        let i = q_gs.intersection(&gsets[j]).count();
        let u = q_gs.union(&gsets[j]).count();
        (if u == 0 { 0.0 } else { i as f64 / u as f64 }, j)
    }).collect();
    exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    exact.iter().map(|&(_, j)| j).collect()
}

/// A_expand: 虚構挿入的クエリ拡張
///   1. ノイズクエリでbloom検索 → top-2候補の中でquery_docと異なるものをc1とする
///   2. ノイズクエリgramと c1 gramをマージ → 拡張クエリ
///   3. 拡張クエリでA6検索
fn rank_expand(
    query: &str,
    query_doc: usize,
    blooms: &[Vec<u64>],
    m_row: &[f32],
    gsets: &[BTreeSet<String>],
    texts: &[String],
    n: usize,
) -> Vec<usize> {
    // Step 1: bloom検索でtop候補を取得 (query_docは除外しない)
    let top_bloom = rank_bloom(query, blooms, n);
    // query_doc 以外の最上位候補を c1 とする
    let c1 = top_bloom.iter()
        .find(|&&j| j != query_doc)
        .copied()
        .unwrap_or(0);

    // Step 2: ノイズクエリ + c1 テキストをマージ
    let expanded = format!("{} {}", query, &texts[c1]);

    // Step 3: A6で再検索
    rank_a6(&expanded, blooms, m_row, gsets, n)
}

// ── 評価指標 ─────────────────────────────────────────────────────────────────

fn prec_at_k(ranked: &[usize], relevant: usize, k: usize) -> f64 {
    let hit = ranked.iter().take(k).filter(|&&j| j == relevant).count();
    hit as f64 / k as f64
}

fn ndcg_at_k(ranked: &[usize], relevant: usize, k: usize) -> f64 {
    let pos = ranked.iter().take(k).position(|&j| j == relevant);
    match pos {
        None => 0.0,
        Some(p) => 1.0 / ((p + 2) as f64).log2(),
    }
}

fn mrr(ranked: &[usize], relevant: usize) -> f64 {
    let pos = ranked.iter().position(|&j| j == relevant);
    match pos {
        None => 0.0,
        Some(p) => 1.0 / (p + 1) as f64,
    }
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    let texts = load_corpus(CORPUS);
    let n = texts.len();
    println!("=== E58: クエリインデルノイズ耐性 (n={n}) ===\n");

    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab.to_docbits(g)).collect();
    let blooms: Vec<Vec<u64>> = texts.iter().map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    let rates: &[f64] = &[0.0, 0.02, 0.05, 0.10, 0.20, 0.40];
    let noise_types = [
        (NoiseType::Del,   "Del  "),
        (NoiseType::Ins,   "Ins  "),
        (NoiseType::Indel, "Indel"),
        (NoiseType::Sub,   "Sub  "),
    ];
    let n_seeds = 5usize;  // ノイズの乱数シード数 (平均を取る)
    let eval_docs = 50usize;  // 評価対象文書数

    // ── 各ノイズ種別 × 各レートで全アルゴリズムを評価 ───────────────────────
    for (ntype, nname) in &noise_types {
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("ノイズ種別: {nname}");
        println!("{:>6}  {:^22}  {:^22}  {:^22}  {:^22}", "δ",
            "A1(Exact Jacc)", "A2(bloom Jacc)", "A6(PPR→top50)", "A_expand(虚構的)");
        println!("{:>6}  {:<8}{:<8}{:<8}  {:<8}{:<8}{:<8}  {:<8}{:<8}{:<8}  {:<8}{:<8}{:<8}",
            "", "P@1", "MRR", "NDCG10",
                "P@1", "MRR", "NDCG10",
                "P@1", "MRR", "NDCG10",
                "P@1", "MRR", "NDCG10");
        println!("{}", "─".repeat(100));

        for &rate in rates {
            let mut metrics = [[0f64; 3]; 4];  // [algo][P@1, MRR, NDCG10]
            let mut total = 0usize;

            for doc_i in 0..eval_docs {
                for seed_s in 0..n_seeds {
                    let seed = (doc_i * 997 + seed_s * 31337 + 1) as u64;
                    let clean = &texts[doc_i];
                    let noisy = if rate == 0.0 {
                        clean.clone()
                    } else {
                        apply_noise(clean, rate, *ntype, seed)
                    };

                    // 各アルゴリズムで検索 (自己検索タスク: noisy query → 元文書 doc_i を rank 1 に)
                    let ranked_a1 = rank_exact(&noisy, &gsets);
                    let ranked_a2 = rank_bloom(&noisy, &blooms, n);
                    let ranked_a6 = rank_a6(&noisy, &blooms, &m_idf, &gsets, n);
                    let ranked_ax = rank_expand(&noisy, doc_i, &blooms, &m_idf, &gsets, &texts, n);

                    for (algo_idx, ranked) in [&ranked_a1, &ranked_a2, &ranked_a6, &ranked_ax].iter().enumerate() {
                        metrics[algo_idx][0] += prec_at_k(ranked, doc_i, 1);
                        metrics[algo_idx][1] += mrr(ranked, doc_i);
                        metrics[algo_idx][2] += ndcg_at_k(ranked, doc_i, 10);
                    }
                    total += 1;
                }
            }

            let t = total as f64;
            print!("{:>5.0}%  ", rate * 100.0);
            for algo in 0..4 {
                print!("{:.3}   {:.3}   {:.3}   ",
                    metrics[algo][0] / t,
                    metrics[algo][1] / t,
                    metrics[algo][2] / t);
            }
            println!();
        }
        println!();
    }

    // ── A6 vs A_expand の差分フォーカス ─────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("=== A6 vs A_expand: Prec@1 差分 (Indel ノイズ) ===");
    println!("{:>6}  {:>8}  {:>8}  {:>8}", "δ", "A6_P@1", "Ax_P@1", "Δ(Ax-A6)");
    println!("{}", "─".repeat(40));

    for &rate in rates {
        let mut p1_a6 = 0f64;
        let mut p1_ax = 0f64;
        let mut total = 0usize;

        for doc_i in 0..eval_docs {
            for seed_s in 0..n_seeds {
                let seed = (doc_i * 997 + seed_s * 31337 + 1) as u64;
                let clean = &texts[doc_i];
                let noisy = if rate == 0.0 {
                    clean.clone()
                } else {
                    apply_noise(clean, rate, NoiseType::Indel, seed)
                };

                let ranked_a6 = rank_a6(&noisy, &blooms, &m_idf, &gsets, n);
                let ranked_ax = rank_expand(&noisy, doc_i, &blooms, &m_idf, &gsets, &texts, n);

                p1_a6 += prec_at_k(&ranked_a6, doc_i, 1);
                p1_ax += prec_at_k(&ranked_ax, doc_i, 1);
                total += 1;
            }
        }

        let t = total as f64;
        let a6 = p1_a6 / t; let ax = p1_ax / t;
        let delta = ax - a6;
        let marker = if delta > 0.02 { " ← Ax優位" } else if delta < -0.02 { " ← A6優位" } else { "" };
        println!("{:>5.0}%  {:>8.3}  {:>8.3}  {:>+8.3}{}", rate * 100.0, a6, ax, delta, marker);
    }

    println!();
    println!("=== 仮説検証サマリ ===");
    println!("H58a: A1はδ>10%で崩壊 → 上表A1列のP@1で確認");
    println!("H58b: bloom(A2/A6)はA1より耐性が高い → A2/A6 vs A1 P@1比較");
    println!("H58c: A_expandはδ大でA6より優位 → 差分表で確認");
    println!("H58d: Ins > Indel > Del > Sub の劣化順 → 各ノイズ表のP@1(δ=20%)比較");
}
