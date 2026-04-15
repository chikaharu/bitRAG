/// E59: クエリ×仮想gram 合同トークン類似度行列の冪乗伝播
///
/// 着想:
///   A6は文書レベルの伝播(bloom→PPR)。
///   E59では「gram(トークン)」レベルで伝播させる。
///
///   M_gram[i,j] = gram_i と gram_j の共起文書数 × IDF重み → 行正規化
///   (gramグラフ: 同じ文書によく出現するgram同士がエッジでつながる)
///
///   クエリ処理:
///     v_q  = クエリのgram IDF重み付き初期ベクトル
///     v_vt = 仮想gram(虚構挿入)を加えた拡張ベクトル
///     s_k  = M_gram^k @ v  ← gramグラフ上のk-hop伝播
///     doc_score[d] = Σ_{g∈doc_d} s_k[g]  ← gramスコアを文書に集約
///
/// 比較:
///   k=0,1,2,3 × 仮想gram有り/無し → 8設定
///   vs A6(bloom PPR→top50 exact) ベースライン
///
/// 仮説:
///   H59a: k=2が最高精度 (局所性と広がりのバランス)
///   H59b: 仮想gramがk≥2で精度を改善 (gramグラフ上で橋渡し)
///   H59c: k=0でもA6に近い精度 (gramのIDF集約が強い)
///   H59d: 大きなkでは精度低下 (拡散しすぎ)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;

const CORPUS:  &str  = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:    usize = 4096;
const ALPHA_V: f32   = 0.72;
const MIN_DF:  usize = 3;      // vocab絞り込み (行列サイズ削減)
const EVAL_N:  usize = 50;
const TOP_K:   usize = 10;

// ── gram ID ルックアップ (MIN_DFフィルタ後の vocab インデックス) ──────────────

struct FilteredVocab {
    terms:   Vec<String>,
    idx:     std::collections::HashMap<String, usize>,
    df_vals: Vec<usize>,
}

impl FilteredVocab {
    fn build(vocab: &Vocab, min_df: usize) -> Self {
        let mut terms: Vec<String> = vocab.terms.iter()
            .filter(|g| *vocab.df.get(*g).unwrap_or(&0) >= min_df)
            .cloned().collect();
        terms.sort();
        let idx: std::collections::HashMap<String, usize> =
            terms.iter().enumerate().map(|(i, g)| (g.clone(), i)).collect();
        let df_vals: Vec<usize> = terms.iter()
            .map(|g| *vocab.df.get(g).unwrap_or(&1))
            .collect();
        Self { terms, idx, df_vals }
    }
    fn size(&self) -> usize { self.terms.len() }
    fn id(&self, g: &str) -> Option<usize> { self.idx.get(g).copied() }
    fn idf(&self, gi: usize, n_docs: usize) -> f32 {
        let df = self.df_vals[gi].max(1);
        ((n_docs as f32 + 1.0) / (df as f32 + 1.0)).ln() + 1.0
    }
}

// ── gram-gram 共起行列の構築 ────────────────────────────────────────────────

fn build_gram_matrix(
    gsets:  &[BTreeSet<String>],
    fv:     &FilteredVocab,
    n_docs: usize,
) -> Vec<f32> {
    let nv = fv.size();
    let mut m = vec![0f32; nv * nv];
    for gs in gsets {
        let ids: Vec<usize> = gs.iter().filter_map(|g| fv.id(g)).collect();
        for &i in &ids {
            for &j in &ids {
                m[i * nv + j] += 1.0;
            }
        }
    }
    // IDF 重み付け (行 i に idf_i を掛ける)
    for i in 0..nv {
        let idf_i = fv.idf(i, n_docs);
        for j in 0..nv {
            m[i * nv + j] *= idf_i;
        }
    }
    // 行正規化
    for i in 0..nv {
        let s: f32 = m[i * nv..i * nv + nv].iter().sum();
        if s > 1e-12 { for j in 0..nv { m[i * nv + j] /= s; } }
    }
    m
}

/// 行列-ベクトル積 (列方向にスパース v を利用)
fn mat_vec(m: &[f32], v: &[f32], nv: usize) -> Vec<f32> {
    let mut out = vec![0f32; nv];
    for j in 0..nv {
        if v[j].abs() < 1e-12 { continue; }
        let col_start = j;
        for i in 0..nv {
            out[i] += m[i * nv + col_start] * v[j];
        }
    }
    out
}

/// gram スコアベクトル → 文書スコア
fn gram_to_doc(
    gscores: &[f32],
    gsets:   &[BTreeSet<String>],
    fv:      &FilteredVocab,
    n_docs:  usize,
) -> Vec<f32> {
    let mut ds = vec![0f32; n_docs];
    for (d, gs) in gsets.iter().enumerate() {
        ds[d] = gs.iter().filter_map(|g| fv.id(g)).map(|gi| gscores[gi]).sum();
    }
    ds
}

/// クエリgramセット → IDF重み付き gram ベクトル
fn query_vec(gs: &BTreeSet<String>, fv: &FilteredVocab, n: usize) -> Vec<f32> {
    let nv = fv.size();
    let mut v = vec![0f32; nv];
    for g in gs {
        if let Some(gi) = fv.id(g) { v[gi] += fv.idf(gi, n); }
    }
    let s: f32 = v.iter().sum();
    if s > 1e-12 { for x in &mut v { *x /= s; } }
    v
}

/// 仮想gram: query専有 + cand専有 → 混合 gram ベクトル
fn virtual_vec(
    q_gs: &BTreeSet<String>,
    c_gs: &BTreeSet<String>,
    fv:   &FilteredVocab,
    n:    usize,
    alpha: f32,
) -> Vec<f32> {
    let nv = fv.size();
    let mut v = vec![0f32; nv];
    for g in q_gs.iter().filter(|g| !c_gs.contains(*g)) {
        if let Some(gi) = fv.id(g) { v[gi] += alpha * fv.idf(gi, n); }
    }
    for g in c_gs.iter().filter(|g| !q_gs.contains(*g)) {
        if let Some(gi) = fv.id(g) { v[gi] += (1.0 - alpha) * fv.idf(gi, n); }
    }
    let s: f32 = v.iter().sum();
    if s > 1e-12 { for x in &mut v { *x /= s; } }
    v
}

fn l1_norm(v: &mut Vec<f32>) {
    let s: f32 = v.iter().map(|x| x.abs()).sum();
    if s > 1e-12 { for x in v { *x /= s; } }
}

// ── A6 ベースライン ─────────────────────────────────────────────────────────

fn rank_a6(
    qt:     &str,
    blooms: &[Vec<u64>],
    m_doc:  &[f32],
    gsets:  &[BTreeSet<String>],
    n:      usize,
) -> Vec<usize> {
    let qb = merged_char_filter(qt, 2, 3, BITS);
    let v0: Vec<f32> = (0..n).map(|j| {
        let (mut and, mut or) = (0u32, 0u32);
        for (a, b) in qb.iter().zip(&blooms[j]) {
            and += (a & b).count_ones(); or += (a | b).count_ones();
        }
        if or == 0 { 0.0 } else { and as f32 / or as f32 }
    }).collect();
    let psc = ppr(&v0, m_doc, n, 0.85, 5);
    let mut cands: Vec<(f32, usize)> = psc.iter().enumerate().map(|(j, &s)| (s, j)).collect();
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
    let q_gs = gram_set(qt);
    let mut exact: Vec<(f64, usize)> = top50.iter().map(|&j| {
        let i = q_gs.intersection(&gsets[j]).count();
        let u = q_gs.union(&gsets[j]).count();
        (if u == 0 { 0.0 } else { i as f64 / u as f64 }, j)
    }).collect();
    exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    exact.iter().map(|&(_, j)| j).collect()
}

// ── 評価指標 ────────────────────────────────────────────────────────────────

/// ゴールドセット: doc_i のクエリに対して Jaccard(i,j) >= thresh の文書を relevant とする
fn gold_set(
    doc_i: usize,
    gsets: &[BTreeSet<String>],
    thresh: f64,
) -> Vec<usize> {
    let gi = &gsets[doc_i];
    gsets.iter().enumerate()
        .filter(|&(j, gj)| {
            if j == doc_i { return false; }
            let i = gi.intersection(gj).count();
            let u = gi.union(gj).count();
            u > 0 && (i as f64 / u as f64) >= thresh
        })
        .map(|(j, _)| j)
        .collect()
}

fn prec_at(ranked: &[usize], gold: &[usize], k: usize) -> f64 {
    let gs: std::collections::HashSet<usize> = gold.iter().copied().collect();
    let hit = ranked.iter().take(k).filter(|&&j| gs.contains(&j)).count();
    hit as f64 / k as f64
}

fn ndcg_at(ranked: &[usize], gold: &[usize], k: usize) -> f64 {
    let gs: std::collections::HashSet<usize> = gold.iter().copied().collect();
    let dcg: f64 = ranked.iter().take(k).enumerate()
        .filter(|(_, &j)| gs.contains(&j))
        .map(|(p, _)| 1.0 / ((p + 2) as f64).log2())
        .sum();
    let idcg: f64 = (0..gold.len().min(k))
        .map(|p| 1.0 / ((p + 2) as f64).log2())
        .sum();
    if idcg < 1e-12 { 0.0 } else { dcg / idcg }
}

fn mrr_gold(ranked: &[usize], gold: &[usize]) -> f64 {
    let gs: std::collections::HashSet<usize> = gold.iter().copied().collect();
    ranked.iter().position(|&j| gs.contains(&j))
        .map(|p| 1.0 / (p + 1) as f64).unwrap_or(0.0)
}

// ── メイン ──────────────────────────────────────────────────────────────────

fn main() {
    let texts = load_corpus(CORPUS);
    let n = texts.len();
    println!("=== E59: gram類似度行列^k 伝播 (n={n}, min_df={MIN_DF}) ===\n");

    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab_full = Vocab::build(&gsets, n, 0);
    let fv = FilteredVocab::build(&vocab_full, MIN_DF);
    let nv = fv.size();
    println!("vocab: 全{} gram → min_df≥{MIN_DF}フィルタ後 {nv} gram", vocab_full.terms.len());
    println!("M_gram サイズ: {nv}×{nv} = {} 要素", nv * nv);

    print!("M_gram 構築中... ");
    let m_gram = build_gram_matrix(&gsets, &fv, n);
    println!("完了");

    // A6用
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab_full.to_docbits(g)).collect();
    let blooms: Vec<Vec<u64>> = texts.iter().map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    let mut m_doc = build_mdoc_idf(&dbits, &vocab_full, n);
    row_normalize(&mut m_doc, n);
    println!();

    // 設定: (hop数k, 仮想gram使用?)
    let configs: &[(usize, bool)] = &[
        (0, false), (1, false), (2, false), (3, false),
        (0, true),  (1, true),  (2, true),  (3, true),
    ];
    let nc = configs.len();
    let mut sum_p1   = vec![0f64; nc];
    let mut sum_mrr  = vec![0f64; nc];
    let mut sum_ndcg = vec![0f64; nc];
    let (mut a6_p1, mut a6_mrr, mut a6_ndcg) = (0f64, 0f64, 0f64);

    let gold_thresh = 0.04f64;  // E55と同じ閾値
    let mut valid_n = 0usize;

    println!("評価中 ({EVAL_N}文書, gold_thresh={gold_thresh})...");
    for doc_i in 0..EVAL_N {
        let gold = gold_set(doc_i, &gsets, gold_thresh);
        if gold.is_empty() { continue; }  // relevant文書がない場合はスキップ
        valid_n += 1;
        let q_gs = &gsets[doc_i];

        // A6ベースライン (doc_i 自身を除外)
        let a6r_raw = rank_a6(&texts[doc_i], &blooms, &m_doc, &gsets, n);
        let a6r: Vec<usize> = a6r_raw.into_iter().filter(|&j| j != doc_i).collect();
        a6_p1   += prec_at(&a6r, &gold, 10);
        a6_mrr  += mrr_gold(&a6r, &gold);
        a6_ndcg += ndcg_at(&a6r, &gold, 10);

        // 虚構挿入用のアンカー候補: bloom top-1 (doc_i以外)
        let qb = merged_char_filter(&texts[doc_i], 2, 3, BITS);
        let cand_idx = {
            let mut sc: Vec<(f32, usize)> = (0..n).filter(|&j| j != doc_i).map(|j| {
                let (mut and, mut or) = (0u32, 0u32);
                for (a, b) in qb.iter().zip(&blooms[j]) {
                    and += (a & b).count_ones(); or += (a | b).count_ones();
                }
                (if or == 0 { 0.0 } else { and as f32 / or as f32 }, j)
            }).collect();
            sc.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            sc.first().map(|&(_, j)| j).unwrap_or(0)
        };
        let c_gs = &gsets[cand_idx];

        let v_q = query_vec(q_gs, &fv, n);
        let v_v = virtual_vec(q_gs, c_gs, &fv, n, ALPHA_V);

        // 各設定でk-hop伝播
        for (ci, &(k, use_virt)) in configs.iter().enumerate() {
            let mut v: Vec<f32> = if use_virt {
                v_q.iter().zip(v_v.iter()).map(|(&a, &b)| 0.5 * a + 0.5 * b).collect()
            } else {
                v_q.clone()
            };
            for _ in 0..k {
                v = mat_vec(&m_gram, &v, nv);
                l1_norm(&mut v);
            }
            let ds = gram_to_doc(&v, &gsets, &fv, n);
            // doc_i を除外してランキング
            let mut ranked: Vec<(f32, usize)> = ds.iter().enumerate()
                .filter(|&(j, _)| j != doc_i)
                .map(|(j, &s)| (s, j)).collect();
            ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let ri: Vec<usize> = ranked.iter().map(|&(_, j)| j).collect();
            sum_p1[ci]   += prec_at(&ri, &gold, 10);
            sum_mrr[ci]  += mrr_gold(&ri, &gold);
            sum_ndcg[ci] += ndcg_at(&ri, &gold, 10);
        }
        if (doc_i + 1) % 10 == 0 { eprint!("  {}/{EVAL_N}\r", doc_i + 1); }
    }
    println!("有効クエリ: {valid_n}/{EVAL_N}");

    // ── 結果表示 ────────────────────────────────────────────────────────────
    let t = valid_n as f64;
    println!("\n");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("=== E59 結果 (EVAL_N={EVAL_N}, min_df={MIN_DF}) ===");
    println!("{:<22}  {:>7}  {:>7}  {:>7}", "設定", "P@10", "MRR", "NDCG10");
    println!("{}", "─".repeat(48));

    // 仮想gram無し
    for (ci, &(k, use_v)) in configs.iter().enumerate().filter(|(_, &(_, v))| !v) {
        let label = format!("k={k}  virt=no");
        println!("{:<22}  {:.4}   {:.4}   {:.4}", label, sum_p1[ci]/t, sum_mrr[ci]/t, sum_ndcg[ci]/t);
    }
    println!("{}", "─".repeat(48));
    // 仮想gram有り
    for (ci, &(k, use_v)) in configs.iter().enumerate().filter(|(_, &(_, v))| v) {
        let label = format!("k={k}  virt=yes");
        println!("{:<22}  {:.4}   {:.4}   {:.4}", label, sum_p1[ci]/t, sum_mrr[ci]/t, sum_ndcg[ci]/t);
    }
    println!("{}", "─".repeat(48));
    println!("{:<22}  {:.4}   {:.4}   {:.4}  ← ベースライン",
        "A6(bloom PPR→top50)", a6_p1/t, a6_mrr/t, a6_ndcg/t);
    println!();

    // ── 仮想gram Δ効果 ──────────────────────────────────────────────────────
    println!("=== 仮想gram追加 Δ(P@1) per hop ===");
    println!("{:>4}  {:>10}  {:>10}  {:>10}", "k", "no_virt", "with_virt", "Δ");
    println!("{}", "─".repeat(42));
    for &k in &[0usize, 1, 2, 3] {
        let ci_n = configs.iter().position(|&(kk, v)| kk == k && !v).unwrap();
        let ci_y = configs.iter().position(|&(kk, v)| kk == k &&  v).unwrap();
        let p_n = sum_p1[ci_n] / t;
        let p_y = sum_p1[ci_y] / t;
        let d   = p_y - p_n;
        let mk  = if d >  0.01 { " ← 仮想gram有効" }
                  else if d < -0.01 { " ← 逆効果" } else { "" };
        println!("{:>4}  {:>10.4}  {:>10.4}  {:>+10.4}{}", k, p_n, p_y, d, mk);
    }

    println!();
    println!("=== 仮説検証 ===");
    let best_k = [0usize,1,2,3].iter().max_by(|&&a, &&b| {
        let ca = configs.iter().position(|&(k,v)| k==a && !v).unwrap();
        let cb = configs.iter().position(|&(k,v)| k==b && !v).unwrap();
        sum_p1[ca].partial_cmp(&sum_p1[cb]).unwrap()
    }).unwrap();
    println!("H59a: k=2が最高精度 → 実際の最適k(virt=no)={best_k}");

    let virt_any = [0usize,1,2,3].iter().any(|&k| {
        let cn = configs.iter().position(|&(kk,v)| kk==k && !v).unwrap();
        let cy = configs.iter().position(|&(kk,v)| kk==k &&  v).unwrap();
        sum_p1[cy] > sum_p1[cn] + 0.01 * t
    });
    println!("H59b: 仮想gramがk≥2で改善 → {}", if virt_any { "採択" } else { "棄却" });

    let k0 = configs.iter().position(|&(k,v)| k==0 && !v).unwrap();
    println!("H59c: k=0でA6に近い精度 → k=0 P@1={:.4}  A6={:.4}  比率={:.3}",
        sum_p1[k0]/t, a6_p1/t, (sum_p1[k0]/t)/(a6_p1/t + 1e-9));

    let k3 = configs.iter().position(|&(k,v)| k==3 && !v).unwrap();
    println!("H59d: 大きなkで精度低下 → k=0={:.4}  k=3={:.4}",
        sum_p1[k0]/t, sum_p1[k3]/t);
}
