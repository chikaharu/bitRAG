/// E60: リランクを決定木 (CART) に置き換える
///
/// 現行A6: bloom PPR → top-50 → exact Jaccard でリランク
/// E60:    bloom PPR → top-50 → CART決定木 でリランク
///
/// 特徴量 (各クエリ-候補ペア):
///   f0: bloom_jacc   = AND / OR (bit近似)
///   f1: ppr_score    = PPR伝播スコア
///   f2: gram_and     = |Q∩D| (正確な共通gram数)
///   f3: gram_only_q  = |Q\D| (deficit)
///   f4: gram_only_d  = |D\Q| (novelty)
///   f5: idf_and      = Σ idf(g) for g∈Q∩D (IDF重み付き共起)
///   f6: rare_and     = rare gram の共起 (高IDF gram の intersection)
///   f7: doc_len      = |D|
///   f8: q_len        = |Q|
///   f9: len_ratio    = |Q| / |D|
///
/// ターゲット: exact Jaccard = |Q∩D| / |Q∪D|
///
/// 学習/評価:
///   train: 文書 0..150 の top-50 PPR候補をサンプル
///   test:  文書 150..210 の leave-one-out
///
/// 比較:
///   A_ppr:  PPRスコアのみでリランク (決定木なし)
///   A_jacc: exact Jaccard リランク (現行A6)
///   A_dt:   CART決定木 リランク (本実験)

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::BTreeSet;

const CORPUS:    &str  = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:      usize = 4096;
const N_TRAIN:   usize = 150;
const N_FEAT:    usize = 10;
const GOLD_THRESH: f64 = 0.04;
const MAX_DEPTH: usize = 6;
const MIN_LEAF:  usize = 10;

// ── 特徴量抽出 ────────────────────────────────────────────────────────────────

struct FeatCtx<'a> {
    q_gs:   &'a BTreeSet<String>,
    d_gs:   &'a BTreeSet<String>,
    q_bloom: &'a [u64],
    d_bloom: &'a [u64],
    ppr_sc: f32,
    df_map: &'a std::collections::HashMap<String, usize>,
    n_docs: usize,
    idf_median: f64,
}

fn idf_val(df: usize, n: usize) -> f64 {
    ((n as f64 + 1.0) / (df as f64 + 1.0)).ln() + 1.0
}

fn extract_features(ctx: &FeatCtx) -> [f32; N_FEAT] {
    // bloom Jaccard
    let (mut and_b, mut or_b) = (0u32, 0u32);
    for (a, b) in ctx.q_bloom.iter().zip(ctx.d_bloom.iter()) {
        and_b += (a & b).count_ones();
        or_b  += (a | b).count_ones();
    }
    let bloom_jacc = if or_b == 0 { 0.0 } else { and_b as f64 / or_b as f64 };

    // gram 集合演算
    let gram_and: Vec<&String> = ctx.q_gs.intersection(ctx.d_gs).collect();
    let gram_or_cnt = ctx.q_gs.union(ctx.d_gs).count();
    let gram_only_q = ctx.q_gs.difference(ctx.d_gs).count();
    let gram_only_d = ctx.d_gs.difference(ctx.q_gs).count();

    // IDF重み付き共起
    let idf_and: f64 = gram_and.iter().map(|g| {
        let df = *ctx.df_map.get(g.as_str()).unwrap_or(&1);
        idf_val(df, ctx.n_docs)
    }).sum();

    // rare gram 共起 (IDF > 中央値)
    let rare_and = gram_and.iter().filter(|g| {
        let df = *ctx.df_map.get(g.as_str()).unwrap_or(&1);
        idf_val(df, ctx.n_docs) > ctx.idf_median
    }).count();

    [
        bloom_jacc as f32,                      // f0
        ctx.ppr_sc,                             // f1
        gram_and.len() as f32,                  // f2
        gram_only_q as f32,                     // f3
        gram_only_d as f32,                     // f4
        idf_and as f32,                         // f5
        rare_and as f32,                        // f6
        ctx.d_gs.len() as f32,                  // f7
        ctx.q_gs.len() as f32,                  // f8
        ctx.q_gs.len() as f32 / (ctx.d_gs.len() as f32 + 1.0), // f9
    ]
}

// ── CART 決定木 ───────────────────────────────────────────────────────────────

#[derive(Debug)]
enum Node {
    Leaf { value: f32 },
    Split { feat: usize, thresh: f32, left: Box<Node>, right: Box<Node> },
}

impl Node {
    fn predict(&self, x: &[f32; N_FEAT]) -> f32 {
        match self {
            Node::Leaf { value } => *value,
            Node::Split { feat, thresh, left, right } => {
                if x[*feat] <= *thresh { left.predict(x) }
                else                   { right.predict(x) }
            }
        }
    }
}

fn mse(ys: &[f32]) -> f64 {
    if ys.is_empty() { return 0.0; }
    let mean = ys.iter().sum::<f32>() as f64 / ys.len() as f64;
    ys.iter().map(|&y| (y as f64 - mean).powi(2)).sum::<f64>() / ys.len() as f64
}

fn mean_val(ys: &[f32]) -> f32 {
    if ys.is_empty() { return 0.0; }
    ys.iter().sum::<f32>() / ys.len() as f32
}

fn build_tree(
    xs: &[[f32; N_FEAT]],
    ys: &[f32],
    depth: usize,
) -> Node {
    if depth >= MAX_DEPTH || ys.len() < MIN_LEAF * 2 {
        return Node::Leaf { value: mean_val(ys) };
    }
    let cur_mse = mse(ys);
    if cur_mse < 1e-8 {
        return Node::Leaf { value: mean_val(ys) };
    }

    let mut best_gain = 0.0f64;
    let mut best_feat = 0usize;
    let mut best_thresh = 0.0f32;

    // 各特徴量で最良の分割を探す
    for f in 0..N_FEAT {
        // 候補閾値: ユニーク値の中点
        let mut vals: Vec<f32> = xs.iter().map(|x| x[f]).collect();
        vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        vals.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

        for w in vals.windows(2) {
            let thresh = (w[0] + w[1]) / 2.0;
            let (yl, yr): (Vec<f32>, Vec<f32>) = ys.iter().zip(xs.iter())
                .partition_map(|(&y, x)| {
                    if x[f] <= thresh { itertools_like::Left(y) } else { itertools_like::Right(y) }
                });
            if yl.len() < MIN_LEAF || yr.len() < MIN_LEAF { continue; }
            let n = ys.len() as f64;
            let gain = cur_mse
                - (yl.len() as f64 / n) * mse(&yl)
                - (yr.len() as f64 / n) * mse(&yr);
            if gain > best_gain {
                best_gain = gain;
                best_feat = f;
                best_thresh = thresh;
            }
        }
    }

    if best_gain < 1e-10 {
        return Node::Leaf { value: mean_val(ys) };
    }

    let (xs_l, ys_l, xs_r, ys_r): (Vec<_>, Vec<_>, Vec<_>, Vec<_>) = {
        let mut xl = Vec::new(); let mut yl = Vec::new();
        let mut xr = Vec::new(); let mut yr = Vec::new();
        for (x, &y) in xs.iter().zip(ys.iter()) {
            if x[best_feat] <= best_thresh { xl.push(*x); yl.push(y); }
            else                           { xr.push(*x); yr.push(y); }
        }
        (xl, yl, xr, yr)
    };

    Node::Split {
        feat:   best_feat,
        thresh: best_thresh,
        left:   Box::new(build_tree(&xs_l, &ys_l, depth + 1)),
        right:  Box::new(build_tree(&xs_r, &ys_r, depth + 1)),
    }
}

// partition_map の最小実装
mod itertools_like {
    pub enum Either<L, R> { Left(L), Right(R) }
    pub use Either::{Left, Right};
    pub trait PartitionMap<L, R>: Iterator {
        fn partition_map<F>(self, f: F) -> (Vec<L>, Vec<R>)
        where F: Fn(Self::Item) -> Either<L, R>;
    }
    impl<I: Iterator, L, R> PartitionMap<L, R> for I {
        fn partition_map<F>(self, f: F) -> (Vec<L>, Vec<R>)
        where F: Fn(Self::Item) -> Either<L, R> {
            let mut left = Vec::new(); let mut right = Vec::new();
            for item in self {
                match f(item) {
                    Left(l)  => left.push(l),
                    Right(r) => right.push(r),
                }
            }
            (left, right)
        }
    }
}
use itertools_like::PartitionMap;

fn tree_depth(node: &Node) -> usize {
    match node {
        Node::Leaf { .. } => 0,
        Node::Split { left, right, .. } =>
            1 + tree_depth(left).max(tree_depth(right)),
    }
}

fn tree_leaves(node: &Node) -> usize {
    match node {
        Node::Leaf { .. } => 1,
        Node::Split { left, right, .. } => tree_leaves(left) + tree_leaves(right),
    }
}

fn tree_rules(node: &Node, depth: usize, feat_names: &[&str]) {
    match node {
        Node::Leaf { value } => {
            println!("{}→ leaf: {:.4}", "  ".repeat(depth), value);
        }
        Node::Split { feat, thresh, left, right } => {
            println!("{}{} ≤ {:.4}", "  ".repeat(depth), feat_names[*feat], thresh);
            tree_rules(left,  depth + 1, feat_names);
            println!("{}{}  > {:.4}", "  ".repeat(depth), feat_names[*feat], thresh);
            tree_rules(right, depth + 1, feat_names);
        }
    }
}

// ── 検索パイプライン ─────────────────────────────────────────────────────────

fn get_top50_with_features(
    query_idx:  usize,
    query_text: &str,
    blooms:     &[Vec<u64>],
    m_doc:      &[f32],
    gsets:      &[BTreeSet<String>],
    df_map:     &std::collections::HashMap<String, usize>,
    n:          usize,
    idf_median: f64,
) -> Vec<([f32; N_FEAT], f64, usize)> {  // (features, exact_jacc, doc_idx)
    let qb = merged_char_filter(query_text, 2, 3, BITS);
    let v0: Vec<f32> = (0..n).map(|j| {
        let (mut and, mut or) = (0u32, 0u32);
        for (a, b) in qb.iter().zip(&blooms[j]) {
            and += (a & b).count_ones(); or += (a | b).count_ones();
        }
        if or == 0 { 0.0 } else { and as f32 / or as f32 }
    }).collect();
    let ppr_sc = ppr(&v0, m_doc, n, 0.85, 5);
    let mut cands: Vec<(f32, usize)> = ppr_sc.iter().enumerate()
        .filter(|&(j, _)| j != query_idx)
        .map(|(j, &s)| (s, j)).collect();
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top50: Vec<(f32, usize)> = cands[..50.min(cands.len())].to_vec();

    let q_gs = &gsets[query_idx];
    top50.iter().map(|&(psc, j)| {
        let ctx = FeatCtx {
            q_gs,
            d_gs: &gsets[j],
            q_bloom: &qb,
            d_bloom: &blooms[j],
            ppr_sc: psc,
            df_map,
            n_docs: n,
            idf_median,
        };
        let feats = extract_features(&ctx);
        let inter = q_gs.intersection(&gsets[j]).count();
        let uni   = q_gs.union(&gsets[j]).count();
        let exact = if uni == 0 { 0.0 } else { inter as f64 / uni as f64 };
        (feats, exact, j)
    }).collect()
}

// ── 評価指標 ────────────────────────────────────────────────────────────────

fn gold_set(doc_i: usize, gsets: &[BTreeSet<String>], thresh: f64) -> Vec<usize> {
    let gi = &gsets[doc_i];
    gsets.iter().enumerate().filter(|&(j, gj)| {
        if j == doc_i { return false; }
        let i = gi.intersection(gj).count();
        let u = gi.union(gj).count();
        u > 0 && i as f64 / u as f64 >= thresh
    }).map(|(j, _)| j).collect()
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
        .map(|(p, _)| 1.0 / ((p + 2) as f64).log2()).sum();
    let idcg: f64 = (0..gold.len().min(k))
        .map(|p| 1.0 / ((p + 2) as f64).log2()).sum();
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
    println!("=== E60: CART決定木 リランク (n={n}, train={N_TRAIN}, test={}) ===\n",
        n - N_TRAIN);

    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let df_map = vocab.df.clone();
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab.to_docbits(g)).collect();
    let blooms: Vec<Vec<u64>> = texts.iter().map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    let mut m_doc = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_doc, n);

    // IDF 中央値 (rare gram の閾値)
    let mut all_idfs: Vec<f64> = df_map.values()
        .map(|&df| idf_val(df, n)).collect();
    all_idfs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idf_median = all_idfs[all_idfs.len() / 2];
    println!("IDF median = {idf_median:.4}");

    // ── 訓練データ収集 ────────────────────────────────────────────────────────
    print!("訓練データ収集中 (doc 0..{N_TRAIN})... ");
    let mut train_xs: Vec<[f32; N_FEAT]> = Vec::new();
    let mut train_ys: Vec<f32> = Vec::new();

    for doc_i in 0..N_TRAIN {
        let samples = get_top50_with_features(
            doc_i, &texts[doc_i], &blooms, &m_doc, &gsets,
            &df_map, n, idf_median,
        );
        for (feats, exact, _) in samples {
            train_xs.push(feats);
            train_ys.push(exact as f32);
        }
    }
    println!("{} サンプル", train_xs.len());

    // ── CART 学習 ─────────────────────────────────────────────────────────────
    print!("CART学習 (max_depth={MAX_DEPTH}, min_leaf={MIN_LEAF})... ");
    let tree = build_tree(&train_xs, &train_ys, 0);
    let depth  = tree_depth(&tree);
    let leaves = tree_leaves(&tree);
    println!("完了 (depth={depth}, leaves={leaves})");

    // 木の構造を表示 (shallow部分のみ)
    let feat_names = ["bloom_j", "ppr", "g_and", "g_onlyQ", "g_onlyD",
                      "idf_and", "rare_and", "doc_len", "q_len", "len_ratio"];
    println!("\n=== 決定木の上位ルール (depth≤3) ===");
    // depth≤3のみ表示する簡易関数
    fn print_tree_d3(node: &Node, depth: usize, feat_names: &[&str]) {
        if depth > 3 { return; }
        match node {
            Node::Leaf { value } => {
                println!("{}→ {:.4}", "  ".repeat(depth), value);
            }
            Node::Split { feat, thresh, left, right } => {
                println!("{}[{}≤{:.4}]", "  ".repeat(depth), feat_names[*feat], thresh);
                print_tree_d3(left,  depth + 1, feat_names);
                print_tree_d3(right, depth + 1, feat_names);
            }
        }
    }
    print_tree_d3(&tree, 0, &feat_names);

    // ── テスト評価 ────────────────────────────────────────────────────────────
    println!("\n=== テスト評価 (doc {N_TRAIN}..{n}) ===");
    let (mut p10_ppr, mut p10_jacc, mut p10_dt)     = (0f64, 0f64, 0f64);
    let (mut mrr_ppr, mut mrr_jacc, mut mrr_dt)     = (0f64, 0f64, 0f64);
    let (mut ndcg_ppr, mut ndcg_jacc, mut ndcg_dt)  = (0f64, 0f64, 0f64);
    let mut valid = 0usize;

    for doc_i in N_TRAIN..n {
        let gold = gold_set(doc_i, &gsets, GOLD_THRESH);
        if gold.is_empty() { continue; }
        valid += 1;

        let samples = get_top50_with_features(
            doc_i, &texts[doc_i], &blooms, &m_doc, &gsets,
            &df_map, n, idf_median,
        );

        // A_ppr: PPRスコアのみ (samples は既に PPR順)
        let ranked_ppr: Vec<usize> = samples.iter().map(|&(_, _, j)| j).collect();

        // A_jacc: exact Jaccard でリランク
        let mut jacc_scored: Vec<(f64, usize)> = samples.iter()
            .map(|&(_, exact, j)| (exact, j)).collect();
        jacc_scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let ranked_jacc: Vec<usize> = jacc_scored.iter().map(|&(_, j)| j).collect();

        // A_dt: CART決定木でリランク
        let mut dt_scored: Vec<(f32, usize)> = samples.iter()
            .map(|&(feats, _, j)| (tree.predict(&feats), j)).collect();
        dt_scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let ranked_dt: Vec<usize> = dt_scored.iter().map(|&(_, j)| j).collect();

        p10_ppr  += prec_at(&ranked_ppr,  &gold, 10);
        p10_jacc += prec_at(&ranked_jacc, &gold, 10);
        p10_dt   += prec_at(&ranked_dt,   &gold, 10);

        mrr_ppr  += mrr_gold(&ranked_ppr,  &gold);
        mrr_jacc += mrr_gold(&ranked_jacc, &gold);
        mrr_dt   += mrr_gold(&ranked_dt,   &gold);

        ndcg_ppr  += ndcg_at(&ranked_ppr,  &gold, 10);
        ndcg_jacc += ndcg_at(&ranked_jacc, &gold, 10);
        ndcg_dt   += ndcg_at(&ranked_dt,   &gold, 10);
    }

    let t = valid as f64;
    println!("有効クエリ: {valid}/{}", n - N_TRAIN);
    println!();
    println!("{:<20}  {:>7}  {:>7}  {:>7}", "手法", "P@10", "MRR", "NDCG10");
    println!("{}", "─".repeat(46));
    println!("{:<20}  {:.4}   {:.4}   {:.4}", "A_ppr  (PPRのみ)",    p10_ppr /t, mrr_ppr /t, ndcg_ppr /t);
    println!("{:<20}  {:.4}   {:.4}   {:.4}", "A_jacc (Exact J.)",   p10_jacc/t, mrr_jacc/t, ndcg_jacc/t);
    println!("{:<20}  {:.4}   {:.4}   {:.4}", "A_dt   (CART木)",     p10_dt  /t, mrr_dt  /t, ndcg_dt  /t);

    // 訓練データ上の RMSE
    let train_rmse: f64 = {
        let sq: f64 = train_xs.iter().zip(train_ys.iter())
            .map(|(x, &y)| (tree.predict(x) as f64 - y as f64).powi(2))
            .sum();
        (sq / train_xs.len() as f64).sqrt()
    };
    println!();
    println!("訓練RMSE = {train_rmse:.6} (Exact Jaccard の予測誤差)");

    // 特徴量重要度 (分割に使われた回数を数える)
    let mut feat_use = [0usize; N_FEAT];
    fn count_feats(node: &Node, counts: &mut [usize; N_FEAT]) {
        if let Node::Split { feat, left, right, .. } = node {
            counts[*feat] += 1;
            count_feats(left,  counts);
            count_feats(right, counts);
        }
    }
    count_feats(&tree, &mut feat_use);
    println!();
    println!("=== 特徴量重要度 (分割使用回数) ===");
    let mut fi: Vec<(usize, usize)> = feat_use.iter().copied().enumerate().collect();
    fi.sort_by(|a, b| b.1.cmp(&a.1));
    for (i, cnt) in &fi {
        println!("  {:>10}: {}", feat_names[*i], cnt);
    }

    println!();
    println!("=== 仮説検証 ===");
    println!("H60a: CART ≥ exact Jaccard → {}",
        if p10_dt >= p10_jacc - 0.005 { "採択(同等以上)" } else { "棄却" });
    println!("H60b: CART > PPRのみ → {}",
        if p10_dt > p10_ppr + 0.01 { "採択" } else { "棄却" });
    let h60c_msg = if fi[0].0 == 2 || fi[0].0 == 5 {
        format!("採択")
    } else {
        format!("棄却 (実際の最重要特徴量: {})", feat_names[fi[0].0])
    };
    println!("H60c: 最重要特徴量 = gram_and/idf_and → {h60c_msg}");
}
